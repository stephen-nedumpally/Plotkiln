//! Major tick values and labels of linear, category, date and log axes.
//!
//! Contains code ported from plotly.js (MIT, Copyright (c) 2021 Plotly, Inc.)
//! at commit 86000aab7b90ac1a6855ba09bbfe26551fc8c712 (v4.3.1), from
//! `src/plots/cartesian/axes.js` (`expandRange`, `snapToGrid`, `prepTicks`,
//! `calcTicks`, `arrayTicks`, `roundDTick`, `autoTicks`, `tickIncrement`,
//! `tickFirst`, `autoTickRound`, `formatCategory`, `formatDate`),
//! `src/lib/search.js` (`roundUp`), `src/lib/index.js` (`constrain`,
//! `bigFont`) and d3 v3's `d3.round`. Log axes: phase 4, D3.
//!
//! Only what a cartesian axis with major ticks uses is ported: no minor
//! ticks, rangebreaks, `ticklabelstep`, `ticklabelindex`, period labels,
//! `tickformatstops` or `_minDtick` (bar traces), which the native gate
//! rejects or which scatter traces do not set. Date axes (phase 3, D6) use
//! the gregorian calendar and the default locale.

use super::dates::{
    date_tick0, format_date, increment_month, ms_to_date_time, DateRound, ONEAVGMONTH, ONEAVGYEAR,
    ONEDAY, ONEHOUR, ONEMIN, ONESEC,
};
use super::deadline::{Expired, Ticker};
use super::jsnum::{increment, is_numeric, js_round, js_string, log10_js, pow10, pow_js};
use super::numfmt::{auto_tick_round_dtick, is_hidden, js_mod, LinearAxis, NumFmt};

/// `ax.tickmode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickMode {
    /// `'auto'`: spacing from the axis length and `nticks`.
    Auto,
    /// `'linear'`: `tick0` and `dtick` given.
    Linear,
    /// `'array'`: `tickvals` (and `ticktext`) given.
    Array,
}

/// `ax.exponentformat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExponentFormat {
    /// `'none'`: `1200000`.
    None,
    /// `'e'`: `1.2e+6`.
    LowerE,
    /// `'E'`: `1.2E+6`.
    UpperE,
    /// `'power'`: `1.2×10<sup>6</sup>`.
    Power,
    /// `'SI'`: `1.2M`.
    SI,
    /// `'B'` (the default): like SI, but `B` for 10^9.
    B,
    /// `'SI extended'`: SI with the prefixes q .. Q.
    SIExtended,
}

/// `ax.showexponent`, also used for `showtickprefix` and `showticksuffix`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowExponent {
    /// `'all'`.
    All,
    /// `'first'`: only on the first major tick.
    First,
    /// `'last'`: only on the last major tick.
    Last,
    /// `'none'`.
    None,
}

/// `ax.minorloglabels` (log axes): how `formatLog` labels the ticks
/// between the decades of a `'D1'` or `'D2'` axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MinorLogLabels {
    /// `'small digits'` (the default): `2`, `5` at 0.75 size.
    SmallDigits,
    /// `'complete'`: the full value, at 0.75 size.
    Complete,
    /// `'none'`: no label.
    None,
}

/// What a log axis adds to [`TickSpec`] (phase 4, D3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LogSpec {
    /// `ax.minorloglabels`.
    pub minorloglabels: MinorLogLabels,
    /// A `dtick` of `'L<f>'`, `'D1'` or `'D2'` (linear mode): the string
    /// form, and [`TickSpec::dtick`] is then NaN. `None` for a number of
    /// decades.
    pub dtick: Option<Dtick>,
}

/// Tick label settings of an axis, as the defaults pass coerced them.
#[derive(Clone, Debug, PartialEq)]
pub struct TickFormat {
    /// `exponentformat`, default `B`.
    pub exponentformat: ExponentFormat,
    /// `showexponent`, default `all`.
    pub showexponent: ShowExponent,
    /// `minexponent`, default 3.
    pub minexponent: f64,
    /// `separatethousands`, default false.
    pub separatethousands: bool,
    /// `tickprefix`, default empty.
    pub tickprefix: String,
    /// `showtickprefix`, default `all`.
    pub showtickprefix: ShowExponent,
    /// `ticksuffix`, default empty.
    pub ticksuffix: String,
    /// `showticksuffix`, default `all`.
    pub showticksuffix: ShowExponent,
    /// `layout.separators`: `[decimal, thousands]`, default `['.', ',']`.
    /// The first two characters of the string; use `'\0'` for the
    /// thousands character when the string has only one character (plotly.js
    /// then groups no digits).
    pub separators: [char; 2],
}

impl Default for TickFormat {
    fn default() -> TickFormat {
        TickFormat {
            exponentformat: ExponentFormat::B,
            showexponent: ShowExponent::All,
            minexponent: 3.0,
            separatethousands: false,
            tickprefix: String::new(),
            showtickprefix: ShowExponent::All,
            ticksuffix: String::new(),
            showticksuffix: ShowExponent::All,
            separators: ['.', ','],
        }
    }
}

/// Everything `calcTicks` reads from a linear axis.
#[derive(Clone, Debug, PartialEq)]
pub struct TickSpec {
    /// `'x'` or `'y'`: `prepTicks` aims for 80 px between x ticks and 40 px
    /// between y ticks.
    pub axis_letter: char,
    /// `ax.range` after autorange (reversed when `range[0] > range[1]`).
    pub range: [f64; 2],
    /// `ax._length` in px.
    pub length: f64,
    /// `ax.tickmode`.
    pub tickmode: TickMode,
    /// `ax.nticks`, 0 for automatic. plotly.js coerces it only in auto mode,
    /// so it is ignored in the other modes.
    pub nticks: u32,
    /// `ax.tick0` as `tick_value_defaults` coerced it (linear mode only).
    pub tick0: f64,
    /// `ax.dtick` as `tick_value_defaults` coerced it (linear mode only).
    pub dtick: f64,
    /// `ax.tickvals` (array mode).
    pub tickvals: Vec<f64>,
    /// `ax.ticktext` (array mode), as strings.
    pub ticktext: Vec<String>,
    /// Label settings.
    pub format: TickFormat,
    /// Category axes: `ax._categories`. `None` on linear axes.
    pub categories: Option<Vec<String>>,
    /// `ax.tickfont.size`, `None` when tick labels are off (`tickfont` is
    /// then not coerced); category axes space auto ticks by it.
    pub tickfont_size: Option<f64>,
    /// Date axes; `None` on linear and category axes. `range`, `tick0`,
    /// `tickvals` and a numeric `dtick` are then in ms.
    pub date: Option<DateSpec>,
    /// `ax._minDtick` and `ax._forceTick0` as bar cross-trace calc left
    /// them (`Axes.minDtick`); `None` when calc set none.
    pub min_dtick: Option<(f64, f64)>,
    /// Log axes; `None` on the others. `range` and `tickvals` are then in
    /// log units (`ax.d2l`), `tick0` a data value.
    pub log: Option<LogSpec>,
}

/// What a date axis adds to [`TickSpec`].
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DateSpec {
    /// A `dtick` of `'M<n>'` (linear mode): `Some(n)`, and
    /// [`TickSpec::dtick`] is then NaN. `None` for a `dtick` in ms.
    pub months: Option<f64>,
    /// `ax.tickformat` (empty for none): the d3-time-format subset that
    /// `dates::check_date_format` admits.
    pub tickformat: String,
}

/// One major tick: an entry of plotly.js's `ax._vals`.
#[derive(Clone, Debug, PartialEq)]
pub struct Tick {
    /// Position in axis (linear) units: `x`.
    pub value: f64,
    /// Label: `text`, with plotly.js's markup (`<sup>`) left in.
    pub text: String,
    /// `fontSize`: the label's font size. The axis tick font's size on
    /// every axis drawn so far (log labels change it per label, phase 4,
    /// D3); NaN when tick labels are off (`tickfont` not coerced).
    pub font_size: f64,
    /// `dx`: horizontal label offset in px (0 until log labels).
    pub dx: f64,
    /// `dy`: vertical label offset in px (0 until log labels).
    pub dy: f64,
}

impl Tick {
    /// A tick with the axis tick font and no offsets (`tickText`).
    fn new(spec: &TickSpec, value: f64, text: String) -> Tick {
        Tick {
            value,
            text,
            font_size: spec.tickfont_size.unwrap_or(f64::NAN),
            dx: 0.0,
            dy: 0.0,
        }
    }

    /// A tick from `tickText`'s object.
    fn from_obj(value: f64, t: super::numfmt::TickText) -> Tick {
        Tick {
            value,
            text: t.text,
            font_size: t.font_size,
            dx: t.dx,
            dy: t.dy,
        }
    }
}

/// Result of [`calc_ticks`].
#[derive(Clone, Debug, PartialEq)]
pub struct Ticks {
    /// `ax.dtick` after `prepTicks`.
    pub dtick: Dtick,
    /// `ax.tick0` after `prepTicks`.
    pub tick0: f64,
    /// Major ticks in the order of `ax._vals` (from `range[0]` toward
    /// `range[1]`; array mode: the order of `tickvals`).
    pub ticks: Vec<Tick>,
    /// `ax._tickround`: label rounding digits.
    pub tickround: f64,
    /// `ax._tickexponent`: power of ten taken out of the labels.
    pub tickexponent: f64,
    /// `ax._tmin`: the first tick `tickFirst` found (set even when no tick
    /// is in range). `None` in array mode, where plotly.js does not set it.
    pub tmin: Option<f64>,
    /// `ax._tmax`: the value of the last major tick, `None` without ticks.
    pub tmax: Option<f64>,
    /// Date axes: `ax._tickround`, `None` elsewhere (`tickround` is then
    /// NaN on a date axis).
    pub date_round: Option<DateRound>,
}

impl Ticks {
    /// `ax.dtick` as plotly.js holds it: a number, or `'M<n>'`.
    pub fn dtick_js(&self) -> String {
        self.dtick.js()
    }
}

/// The working copy of the axis fields `calcTicks` reads and writes.
struct Ax<'a> {
    spec: &'a TickSpec,
    dtick: f64,
    tick0: f64,
    rough_dtick: f64,
    tickround: f64,
    tickexponent: f64,
    /// Date axes: `dtick` is `'M<n>'` (and `dtick` NaN).
    months: Option<f64>,
    /// Log axes: `dtick` is `'L<f>'`, `'D1'` or `'D2'` (and `dtick` NaN).
    logd: Option<Dtick>,
    date_round: Option<DateRound>,
}

/// `ax._prevDateHead` and `ax._inCalcTicks` while date labels are made:
/// `calcTicks` writes the head of a two-part label (`Jan 2\n2024`) only
/// when it changes from the previous tick's.
struct DateHead {
    in_calc: bool,
    prev: String,
}

/// Port of src/plots/cartesian/axes.js `expandRange`: widens the range by
/// 1e-4 of its span on both ends, "so we get ticks which may have rounded
/// out".
pub fn expand_range(range: [f64; 2]) -> [f64; 2] {
    let delta = (range[1] - range[0]) * 0.0001;
    [range[0] - delta, range[1] + delta]
}

/// Port of src/plots/cartesian/axes.js `snapToGrid`: snaps `l` to
/// `tick0l + n * dtick` when it is within `1e-6 * dtick` of it.
pub fn snap_to_grid(l: f64, tick0l: f64, dtick: f64) -> f64 {
    if !(is_numeric(dtick) && is_numeric(l) && is_numeric(tick0l)) || dtick == 0.0 {
        return l;
    }
    let n_ticks = js_round((l - tick0l) / dtick);
    let ideal = tick0l + n_ticks * dtick;
    let should_snap = l != ideal && (l - ideal).abs() < dtick.abs() * 1e-6;
    if should_snap {
        ideal
    } else {
        l
    }
}

/// Port of src/lib/search.js `roundUp`: by bisection, the first value of
/// the sorted `array_in` greater than `val` (or the last one); with
/// `reverse`, the search runs the other way.
pub fn round_up(val: f64, array_in: &[f64], reverse: bool) -> f64 {
    let mut low: i64 = 0;
    let mut high: i64 = array_in.len() as i64 - 1;
    let (dlow, dhigh) = if reverse { (0, 1) } else { (1, 0) };
    let mut c = 0;
    while low < high && c < 100 {
        c += 1;
        let half = (low + high) as f64 / 2.0;
        let mid = if reverse { half.ceil() } else { half.floor() } as i64;
        if array_in[mid as usize] <= val {
            low = mid + dlow;
        } else {
            high = mid - dhigh;
        }
    }
    array_in[low as usize]
}

/// Port of src/lib/index.js `constrain`.
fn constrain(v: f64, v0: f64, v1: f64) -> f64 {
    if v0 > v1 {
        v1.max(v0.min(v))
    } else {
        v0.max(v1.min(v))
    }
}

/// `roundBase10` in axes.js.
const ROUND_BASE10: [f64; 3] = [2.0, 5.0, 10.0];
/// `roundBase24` in axes.js.
const ROUND_BASE24: [f64; 5] = [1.0, 2.0, 3.0, 6.0, 12.0];
/// `roundBase60` in axes.js.
const ROUND_BASE60: [f64; 6] = [1.0, 2.0, 5.0, 10.0, 15.0, 30.0];
/// `roundDays` in axes.js.
const ROUND_DAYS: [f64; 5] = [1.0, 2.0, 3.0, 7.0, 14.0];

/// Port of src/plots/cartesian/axes.js `roundDTick`.
pub fn round_dtick(rough_dtick: f64, base: f64, rounding_set: &[f64]) -> f64 {
    base * round_up(rough_dtick / base, rounding_set, false)
}

/// Port of src/plots/cartesian/axes.js `autoTicks` (the linear branch):
/// returns `(tick0, dtick)`, a round spacing near `rough_dtick`.
pub fn auto_ticks(rough_dtick: f64) -> (f64, f64) {
    // getBase(10)
    let base = pow10(log10_js(rough_dtick).floor());
    let mut dtick = round_dtick(rough_dtick, base, &ROUND_BASE10);
    // prevent infinite loops
    if dtick == 0.0 {
        dtick = 1.0;
    }
    (0.0, dtick)
}

/// Port of src/plots/cartesian/axes.js `autoTicks` (the log branch, major
/// ticks): `rng` is the range in log units. Ticks every `ceil` decades
/// when the rough spacing is over 0.7 decades; within one decade, `'L<f>'`
/// ticks linear in data; otherwise `'D2'` or `'D1'`.
pub fn auto_ticks_log(rough_dtick: f64, rng: [f64; 2]) -> (f64, Dtick) {
    let dtick = if rough_dtick > 0.7 {
        // only show powers of 10
        Dtick::Num(rough_dtick.ceil())
    } else if (rng[1] - rng[0]).abs() < 1.0 {
        // span is less than one power of 10
        let nt = 1.5 * ((rng[1] - rng[0]) / rough_dtick).abs();
        // ticks on a linear scale, labeled fully (getBase reads the new
        // roughDTick)
        let rough = (pow_js(10.0, rng[1]) - pow_js(10.0, rng[0])).abs() / nt;
        let base = pow10(log10_js(rough).floor());
        Dtick::Log(round_dtick(rough, base, &ROUND_BASE10))
    } else if rough_dtick > 0.3 {
        // include intermediates between powers of 10, labeled with small
        // digits: 2 and 5
        Dtick::D2
    } else {
        // all digits
        Dtick::D1
    };
    // `if(ax.dtick === 0) ax.dtick = 1`
    let dtick = if dtick == Dtick::Num(0.0) {
        Dtick::Num(1.0)
    } else {
        dtick
    };
    (0.0, dtick)
}

/// `roundLog1` in axes.js: approximate positions of the digits 1 to 9 in
/// a decade.
const ROUND_LOG1: [f64; 11] = [
    -0.046, 0.0, 0.301, 0.477, 0.602, 0.699, 0.778, 0.845, 0.903, 0.954, 1.0,
];
/// `roundLog2` in axes.js: approximate positions of 1, 2 and 5.
const ROUND_LOG2: [f64; 5] = [-0.301, 0.0, 0.301, 0.699, 1.0];

/// d3 v3 `d3.round(x, n)`.
fn d3_round(x: f64, n: i32) -> f64 {
    if n != 0 {
        let k = pow_js(10.0, f64::from(n));
        js_round(x * k) / k
    } else {
        js_round(x)
    }
}

/// `Math.log(v) / Math.LN10`.
fn log10(v: f64) -> f64 {
    log10_js(v)
}

/// Port of src/plots/cartesian/axes.js `tickIncrement` for a log axis:
/// `x` in log units; a number of decades, `'L<f>'` (`f` in data units) or
/// `'D1'` / `'D2'`.
pub fn tick_increment_log(x: f64, dtick: Dtick, axrev: bool) -> f64 {
    let ax_sign = if axrev { -1.0 } else { 1.0 };
    match dtick {
        Dtick::Num(d) => increment(x, ax_sign * d),
        Dtick::Log(f) => log10(pow_js(10.0, x) + ax_sign * f),
        Dtick::D1 | Dtick::D2 => {
            let tickset: &[f64] = if dtick == Dtick::D2 {
                &ROUND_LOG2
            } else {
                &ROUND_LOG1
            };
            let x2 = x + ax_sign * 0.01;
            let frac = round_up(js_mod(x2, 1.0), tickset, axrev);
            x2.floor() + log10(d3_round(pow_js(10.0, frac), 1))
        }
        // not a log dtick
        Dtick::Months(_) => f64::NAN,
    }
}

/// Port of src/plots/cartesian/axes.js `tickFirst` for a log axis:
/// `range` in log units, `tick0` the data value (`r2l` is `cleanNumber`).
pub fn tick_first_log(range: [f64; 2], tick0: f64, dtick: Dtick) -> f64 {
    let axrev = range[1] < range[0];
    let r0 = expand_range(range)[0];
    let s_round = |v: f64| if axrev { v.floor() } else { v.ceil() };
    match dtick {
        Dtick::Num(d) => tick_first(range, tick0, d),
        Dtick::Log(f) => log10(s_round((pow_js(10.0, r0) - tick0) / f) * f + tick0),
        Dtick::D1 | Dtick::D2 => {
            let tickset: &[f64] = if dtick == Dtick::D2 {
                &ROUND_LOG2
            } else {
                &ROUND_LOG1
            };
            let frac = round_up(js_mod(r0, 1.0), tickset, axrev);
            r0.floor() + log10(d3_round(pow_js(10.0, frac), 1))
        }
        // not a log dtick
        Dtick::Months(_) => f64::NAN,
    }
}

/// `ax.dtick` in the forms plotly.js holds it (phase 4, D0 (a)): a number
/// (linear units; ms on date axes), `'M<n>'` months on date axes, and on
/// log axes `'L<f>'` (ticks `f` apart in data units) and `'D1'` / `'D2'`
/// (digits 1 to 9, or 2 and 5, of each decade).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dtick {
    /// A number: linear units, ms on a date axis, decades on a log axis.
    Num(f64),
    /// `'M<n>'` (date axes).
    Months(f64),
    /// `'L<f>'` (log axes).
    Log(f64),
    /// `'D1'` (log axes): every digit of each decade.
    D1,
    /// `'D2'` (log axes): 1, 2 and 5 of each decade.
    D2,
}

impl Dtick {
    /// The numeric `dtick`, NaN for the string forms (what arithmetic on
    /// a string `dtick` gives in JavaScript).
    pub fn num(self) -> f64 {
        match self {
            Dtick::Num(v) => v,
            _ => f64::NAN,
        }
    }

    /// `ax.dtick` as JavaScript prints it: the number, or the string.
    pub fn js(self) -> String {
        match self {
            Dtick::Num(v) => js_string(v),
            Dtick::Months(n) => format!("M{}", js_string(n)),
            Dtick::Log(f) => format!("L{}", js_string(f)),
            Dtick::D1 => "D1".to_string(),
            Dtick::D2 => "D2".to_string(),
        }
    }
}

/// Port of src/plots/cartesian/axes.js `autoTicks` (the date branch, major
/// ticks, gregorian calendar, no rangebreaks): returns `(tick0, dtick)`
/// with `tick0` in ms. `tickformat` moves week ticks to Monday when it
/// shows a weekday number or week of the year (`/%[uVW]/`).
pub fn auto_ticks_date(rough_dtick: f64, tickformat: &str) -> (f64, Dtick) {
    // getBase uses the (divided) rough dtick
    let get_base = |r: f64| pow10(log10_js(r).floor());
    let rough_x2 = 2.0 * rough_dtick;
    let mut tick0 = date_tick0(0);
    let dtick = if rough_x2 > ONEAVGYEAR {
        let r = rough_dtick / ONEAVGYEAR;
        Dtick::Months(12.0 * round_dtick(r, get_base(r), &ROUND_BASE10))
    } else if rough_x2 > ONEAVGMONTH {
        let r = rough_dtick / ONEAVGMONTH;
        Dtick::Months(round_dtick(r, 1.0, &ROUND_BASE24))
    } else if rough_x2 > ONEDAY {
        // get week ticks on Sunday (Monday for %u, %V, %W)
        let monday = ["%u", "%V", "%W"].iter().any(|p| tickformat.contains(p));
        tick0 = date_tick0(if monday { 2 } else { 1 });
        Dtick::Num(round_dtick(rough_dtick, ONEDAY, &ROUND_DAYS))
    } else if rough_x2 > ONEHOUR {
        Dtick::Num(round_dtick(rough_dtick, ONEHOUR, &ROUND_BASE24))
    } else if rough_x2 > ONEMIN {
        Dtick::Num(round_dtick(rough_dtick, ONEMIN, &ROUND_BASE60))
    } else if rough_x2 > ONESEC {
        Dtick::Num(round_dtick(rough_dtick, ONESEC, &ROUND_BASE60))
    } else {
        // milliseconds
        Dtick::Num(round_dtick(
            rough_dtick,
            get_base(rough_dtick),
            &ROUND_BASE10,
        ))
    };
    (tick0, dtick)
}

/// Port of the date branch of src/plots/cartesian/axes.js `autoTickRound`:
/// how much of the date the labels show, from `dtick` and how specific
/// `tick0` is.
pub fn date_tick_round(tick0: f64, dtick: Dtick) -> DateRound {
    // take off a leading minus (year < 0) so the length is consistent;
    // ms2DateTime's BADNUM would throw in plotly.js (`.replace` of
    // undefined); the gate keeps tick0 in range
    let strip = |v: f64| {
        let s = ms_to_date_time(v, 0.0).unwrap_or_default();
        match s.strip_prefix('-') {
            Some(t) => t.to_string(),
            None => s,
        }
    };
    let tick0str = strip(tick0);
    let len = tick0str.len();
    match dtick {
        Dtick::Months(n) => {
            // any tick0 more specific than a year: always show the full date
            if len > 10 || tick0str.get(5..).unwrap_or("") != "01-01" {
                DateRound::Day
            } else if n % 12.0 == 0.0 {
                // show the month unless ticks are full multiples of a year
                DateRound::Year
            } else {
                DateRound::Month
            }
        }
        Dtick::Num(d) => {
            if (d >= ONEDAY && len <= 10) || d >= ONEDAY * 15.0 {
                DateRound::Day
            } else if (d >= ONEMIN && len <= 16) || d >= ONEHOUR {
                DateRound::Minute
            } else if (d >= ONESEC && len <= 19) || d >= ONEMIN {
                DateRound::Second
            } else {
                // digits of fractional seconds: of two adjacent ticks one
                // has the most digits
                let tick1len = strip(tick0 + d).len();
                let tr = len.max(tick1len) as i64 - 20;
                DateRound::Digits(if tr < 0 { 4 } else { tr as u32 })
            }
        }
        // not a date dtick
        Dtick::Log(_) | Dtick::D1 | Dtick::D2 => DateRound::Day,
    }
}

/// Port of src/plots/cartesian/axes.js `tickIncrement` for a date `dtick`.
pub fn tick_increment_date(x: f64, dtick: Dtick, axrev: bool) -> f64 {
    let ax_sign = if axrev { -1.0 } else { 1.0 };
    match dtick {
        Dtick::Num(d) => increment(x, ax_sign * d),
        Dtick::Months(n) => increment_month(x, ax_sign * n),
        // not a date dtick
        Dtick::Log(_) | Dtick::D1 | Dtick::D2 => f64::NAN,
    }
}

/// Port of src/plots/cartesian/axes.js `tickFirst` for a date `dtick`.
pub fn tick_first_date(range: [f64; 2], tick0: f64, dtick: Dtick) -> f64 {
    let n = match dtick {
        Dtick::Num(d) => return tick_first(range, tick0, d),
        Dtick::Months(n) => n,
        // not a date dtick
        Dtick::Log(_) | Dtick::D1 | Dtick::D2 => return f64::NAN,
    };
    let axrev = range[1] < range[0];
    let r0 = expand_range(range)[0];
    // This algorithm should work for *any* nonlinear (but close to linear!)
    // tick spacing. Limit to 10 iterations, for gregorian months it's
    // normally <=3.
    let mut t0 = tick0;
    for _ in 0..10 {
        let t1 = tick_increment_date(t0, dtick, axrev);
        if (t1 - r0) * (t0 - r0) <= 0.0 {
            // t1 and t0 are on opposite sides of r0
            return if axrev { t0.min(t1) } else { t0.max(t1) };
        }
        let mult = (r0 - (t0 + t1) / 2.0) / (t1 - t0);
        let k = js_round(mult).abs();
        let new_dtick = Dtick::Months(if k == 0.0 || k.is_nan() { 1.0 } else { k } * n);
        t0 = tick_increment_date(t0, new_dtick, if mult < 0.0 { !axrev } else { axrev });
    }
    // Lib.error('tickFirst did not converge')
    t0
}

/// Port of src/plots/cartesian/axes.js `tickIncrement` for numeric `dtick`.
pub fn tick_increment(x: f64, dtick: f64, axrev: bool) -> f64 {
    let ax_sign = if axrev { -1.0 } else { 1.0 };
    increment(x, ax_sign * dtick)
}

/// Port of src/plots/cartesian/axes.js `tickFirst` for numeric `dtick`:
/// the first tick at or past the (slightly widened) start of the range.
pub fn tick_first(range: [f64; 2], tick0: f64, dtick: f64) -> f64 {
    let axrev = range[1] < range[0];
    let r0 = expand_range(range)[0];
    let q = (r0 - tick0) / dtick;
    let n = if axrev { q.floor() } else { q.ceil() };
    n * dtick + tick0
}

impl Ax<'_> {
    /// Port of src/plots/cartesian/axes.js `prepTicks` for a linear axis.
    fn prep_ticks(&mut self) {
        let spec = self.spec;
        let rng = spec.range;
        // `!ax.dtick`: in array mode dtick is never coerced (undefined)
        let has_dtick = self.months.is_some()
            || self.logd.is_some()
            || (self.dtick != 0.0 && !self.dtick.is_nan());
        if spec.tickmode == TickMode::Auto || !has_dtick {
            let mut nt = if spec.tickmode == TickMode::Auto {
                spec.nticks as f64
            } else {
                0.0
            };
            if nt == 0.0 {
                if spec.categories.is_some() {
                    // `ax.tickfont ? Lib.bigFont(ax.tickfont.size || 12) : 15`
                    let min_px = match spec.tickfont_size {
                        Some(fs) => {
                            js_round(1.2 * if fs != 0.0 && !fs.is_nan() { fs } else { 12.0 })
                        }
                        None => 15.0,
                    };
                    nt = spec.length / min_px;
                } else {
                    let min_px = if spec.axis_letter == 'y' { 40.0 } else { 80.0 };
                    nt = constrain(spec.length / min_px, 4.0, 9.0) + 1.0;
                }
            }
            // a couple of extra digits for filling in ticks when we have
            // explicit tickvals without tick text
            if spec.tickmode == TickMode::Array {
                nt *= 100.0;
            }
            self.rough_dtick = (rng[1] - rng[0]).abs() / nt;
            if let Some(d) = &spec.date {
                let (tick0, dtick) = auto_ticks_date(self.rough_dtick, &d.tickformat);
                self.tick0 = tick0;
                self.set_date_dtick(dtick);
                self.force_min_dtick();
                return self.prep_date_end();
            }
            if spec.log.is_some() {
                // autoTicks, log branch; `_minDtick` is 0 on log axes
                // (`Axes.minDtick`), so nothing is forced
                let (tick0, dtick) = auto_ticks_log(self.rough_dtick, rng);
                self.tick0 = tick0;
                self.set_log_dtick(dtick);
            } else {
                let (tick0, dtick) = if spec.categories.is_some() {
                    // autoTicks, category branch
                    (0.0, self.rough_dtick.max(1.0).ceil())
                } else {
                    auto_ticks(self.rough_dtick)
                };
                self.tick0 = tick0;
                self.dtick = dtick;
                self.force_min_dtick();
            }
        }
        if spec.date.is_some() {
            return self.prep_date_end();
        }
        // check for missing tick0
        if self.tick0 == 0.0 || self.tick0.is_nan() {
            self.tick0 = 0.0;
        }
        if spec.categories.is_some() {
            // autoTickRound: `ax._tickround = null`
            self.tickround = f64::NAN;
            self.tickexponent = 0.0;
            return;
        }
        // `ax.range.map(ax.r2d)`: fromLog on a log axis
        let range_d = if spec.log.is_some() {
            rng.map(|r| pow_js(10.0, r))
        } else {
            rng
        };
        let tr = auto_tick_round_dtick(
            self.dtick_form(),
            range_d,
            NumFmt::Exp(spec.format.exponentformat),
            spec.format.minexponent,
        );
        self.tickround = tr.tickround;
        self.tickexponent = tr.tickexponent;
    }

    /// The forced minimum of `prepTicks`: `if(ax._minDtick > 0 &&
    /// ax.dtick < ax._minDtick * 2)` use `_minDtick` and `_forceTick0`
    /// (`ax.l2r` is the identity on linear axes; on date axes the ms
    /// round trip through a date string is exact to the millisecond). A
    /// `'M<n>'` dtick compares false.
    fn force_min_dtick(&mut self) {
        if let Some((md, f0)) = self.spec.min_dtick {
            if md > 0.0 && self.months.is_none() && self.dtick < md * 2.0 {
                self.dtick = md;
                self.tick0 = f0;
            }
        }
    }

    /// `ax.dtick` as plotly.js holds it.
    fn dtick_form(&self) -> Dtick {
        match (self.months, self.logd) {
            (Some(n), _) => Dtick::Months(n),
            (None, Some(d)) => d,
            (None, None) => Dtick::Num(self.dtick),
        }
    }

    /// Sets `ax.dtick` on a log axis.
    fn set_log_dtick(&mut self, d: Dtick) {
        match d {
            Dtick::Num(v) => {
                self.dtick = v;
                self.logd = None;
            }
            _ => {
                self.dtick = f64::NAN;
                self.logd = Some(d);
            }
        }
    }

    fn set_date_dtick(&mut self, d: Dtick) {
        match d {
            Dtick::Num(v) => {
                self.dtick = v;
                self.months = None;
            }
            Dtick::Months(n) => {
                self.dtick = f64::NAN;
                self.months = Some(n);
            }
            // not a date dtick
            Dtick::Log(_) | Dtick::D1 | Dtick::D2 => {
                self.dtick = f64::NAN;
                self.months = None;
            }
        }
    }

    /// The end of `prepTicks` on a date axis.
    fn prep_date_end(&mut self) {
        // check for missing tick0 (`'2000-01-01'`; a date tick0 is a
        // non-empty string, so only a missing one is replaced)
        if self.tick0.is_nan() {
            self.tick0 = date_tick0(0);
        }
        // ensure we don't try to make ticks below our minimum precision
        // (`'M<n>' < 0.1` is false)
        if self.months.is_none() && self.dtick < 0.1 {
            self.dtick = 0.1;
        }
        self.tickround = f64::NAN;
        self.tickexponent = 0.0;
        self.date_round = Some(date_tick_round(self.tick0, self.dtick_form()));
    }

    /// Port of src/plots/cartesian/axes.js `tickText` with axes.js
    /// `formatDate` for a date axis, `hover` false. `head` carries
    /// `_prevDateHead` and `_inCalcTicks` from tick to tick.
    fn date_text(
        &self,
        x: f64,
        no_suffix_prefix: bool,
        first: bool,
        last: bool,
        head: &mut DateHead,
    ) -> String {
        let spec = self.spec;
        let d = spec.date.as_ref().expect("a date axis");
        let array_mode = spec.tickmode == TickMode::Array;
        if array_mode {
            let minc = (spec.range[1] - spec.range[0]).abs() / 10000.0;
            for (i, t) in spec.ticktext.iter().enumerate() {
                let tv = spec.tickvals.get(i).copied().unwrap_or(f64::NAN);
                if (x - tv).abs() < minc {
                    return t.clone();
                }
            }
        }
        // formatDate
        let fmt = d.tickformat.as_str();
        let mut tr = self.date_round.unwrap_or(DateRound::Digits(4));
        // only apply extra precision if no explicit format was provided
        let extra_precision = fmt.is_empty() && array_mode;
        if extra_precision {
            tr = match tr {
                DateRound::Year => DateRound::Month,
                DateRound::Month => DateRound::Day,
                DateRound::Day => DateRound::Minute,
                DateRound::Minute => DateRound::Second,
                DateRound::Second | DateRound::Digits(_) => DateRound::Digits(4),
            };
        }
        let full = format_date(x, fmt, tr);
        let (mut date_str, mut head_str) = match full.split_once('\n') {
            Some((a, b)) => (a.to_string(), Some(b.to_string())),
            None => (full, None),
        };
        if extra_precision {
            // if extra precision led to trailing zeros, strip them off
            if head_str.is_some() && (date_str == "00:00:00" || date_str == "00:00") {
                date_str = head_str.take().unwrap_or_default();
            } else if date_str.encode_utf16().count() == 8 {
                if let Some(t) = date_str.strip_suffix(":00") {
                    date_str = t.to_string();
                }
            }
        }
        if let Some(h) = head_str.filter(|h| !h.is_empty()) {
            if !head.in_calc || head.prev != h {
                date_str.push_str("<br>");
                date_str.push_str(&h);
                head.prev = h;
            }
            // else '<br> ' for labels on top: the gate keeps the side
            // at its default and ticklabelposition 'outside'
        }
        let f = &spec.format;
        if !no_suffix_prefix {
            if !f.tickprefix.is_empty() && !is_hidden(f.showtickprefix, first, last) {
                date_str = format!("{}{date_str}", f.tickprefix);
            }
            if !f.ticksuffix.is_empty() && !is_hidden(f.showticksuffix, first, last) {
                date_str.push_str(&f.ticksuffix);
            }
        }
        date_str
    }

    fn fmt(&self) -> LinearAxis<'_> {
        LinearAxis {
            format: &self.spec.format,
            tickmode: self.spec.tickmode,
            range: self.spec.range,
            dtick: self.dtick_form(),
            tickround: self.tickround,
            tickexponent: self.tickexponent,
            tickvals: &self.spec.tickvals,
            ticktext: &self.spec.ticktext,
            categories: self.spec.categories.as_deref(),
            log: self.spec.log.map(|l| l.minorloglabels),
            letter: self.spec.axis_letter,
            font_size: self.spec.tickfont_size.unwrap_or(f64::NAN),
        }
    }

    /// Port of src/plots/cartesian/axes.js `arrayTicks` (major ticks).
    /// Checks the native deadline as it goes (phase-4 review, R1).
    fn array_ticks(&mut self) -> Result<Vec<Tick>, Expired> {
        let spec = self.spec;
        // array ticks on log axes always show the full number (if no
        // explicit ticktext overrides it)
        if spec.log.is_some() && !matches!(self.logd, Some(Dtick::Log(_))) {
            let lo = spec.range[0].min(spec.range[1]);
            self.set_log_dtick(Dtick::Log(pow10(lo.floor() - 1.0)));
        }
        let ex = expand_range(spec.range);
        let tick_min = ex[0].min(ex[1]);
        let tick_max = ex[0].max(ex[1]);
        let in_range = |v: f64| v > tick_min && v < tick_max;
        let vals = &spec.tickvals;
        let first_idx = vals.iter().position(|&v| in_range(v));
        let last_idx = vals.iter().rposition(|&v| in_range(v));
        let f = self.fmt();
        // arrayTicks runs before calcTicks sets `_inCalcTicks`, which is
        // then false (or undefined): every head is written
        let mut head = DateHead {
            in_calc: false,
            prev: String::new(),
        };
        let mut ticker = Ticker::default();
        vals.iter()
            .enumerate()
            .filter(|(_, &v)| in_range(v))
            .map(|(i, &v)| {
                ticker.tick()?;
                let (nsp, first, last) = (
                    i < spec.ticktext.len(),
                    Some(i) == first_idx,
                    Some(i) == last_idx,
                );
                Ok(if spec.date.is_some() {
                    Tick::new(spec, v, self.date_text(v, nsp, first, last, &mut head))
                } else {
                    Tick::from_obj(v, f.tick_text_obj(v, nsp, first, last))
                })
            })
            .collect()
    }
}

/// Port of src/plots/cartesian/axes.js `calcTicks` for the major ticks of a
/// linear axis (tickmode auto, linear and array).
///
/// `spec.range` must be the range after autorange (`ax.range`), and
/// `spec.length` the final `ax._length`.
///
/// Checks the native deadline in its loops (phase-4 review, R1).
pub fn calc_ticks(spec: &TickSpec) -> Result<Ticks, Expired> {
    let rng = spec.range;
    let axrev = rng[1] < rng[0];
    let max_ticks = 1000f64.max(spec.length);

    let (dtick0, tick00) = match spec.tickmode {
        TickMode::Linear => (spec.dtick, spec.tick0),
        // auto: overwritten by autoTicks; array: `ax.dtick` is undefined
        TickMode::Auto => (spec.dtick, spec.tick0),
        TickMode::Array => (f64::NAN, 0.0),
    };
    let mut ax = Ax {
        spec,
        dtick: dtick0,
        tick0: tick00,
        rough_dtick: f64::NAN,
        tickround: f64::NAN,
        tickexponent: 0.0,
        months: match (&spec.date, spec.tickmode) {
            (Some(d), TickMode::Linear) => d.months,
            _ => None,
        },
        logd: match (&spec.log, spec.tickmode) {
            (Some(l), TickMode::Linear) => l.dtick,
            _ => None,
        },
        date_round: None,
    };
    ax.prep_ticks();

    if spec.tickmode == TickMode::Array {
        let ticks = ax.array_ticks()?;
        return Ok(Ticks {
            dtick: ax.dtick_form(),
            tick0: ax.tick0,
            ticks,
            tickround: ax.tickround,
            tickexponent: ax.tickexponent,
            tmin: None,
            tmax: None,
            date_round: ax.date_round,
        });
    }

    let ex = expand_range(rng);
    let start_tick = ex[0];
    let mut end_tick = ex[1];
    let dtick = ax.dtick;
    let is_date = spec.date.is_some();
    let is_log = spec.log.is_some();
    let ddtick = ax.dtick_form();
    // D1 / D2: labels between the decades get no prefix or suffix
    let is_dlog = is_log && matches!(ddtick, Dtick::D1 | Dtick::D2);
    let mut x0 = if is_date {
        tick_first_date(rng, ax.tick0, ddtick)
    } else if is_log {
        tick_first_log(rng, ax.tick0, ddtick)
    } else {
        tick_first(rng, ax.tick0, dtick)
    };
    if let Some(cats) = &spec.categories {
        // tickFirst: no ticks outside the category list
        x0 = constrain(x0, 0.0, cats.len() as f64 - 1.0);
    }
    let tmin = Some(x0);

    // (value, first, simpleLabel)
    let mut vals: Vec<(f64, bool, bool)> = Vec::new();
    // No visible ticks? Quit.
    if (x0 < start_tick) == axrev {
        if let Some(cats) = &spec.categories {
            end_tick = if axrev {
                end_tick.max(-0.5)
            } else {
                end_tick.min(cats.len() as f64 - 0.5)
            };
        }
        let tick0l = ax.tick0;
        let mut prev_x: Option<f64> = None;
        let mut x = x0;
        let mut ticker = Ticker::default();
        while if axrev { x >= end_tick } else { x <= end_tick } {
            ticker.tick()?;
            // no more than one tick per pixel, and each value different
            if vals.len() as f64 > max_ticks || prev_x == Some(x) {
                break;
            }
            prev_x = Some(x);
            if is_date {
                // snapToGrid only on linear axes (tick0l undefined)
                vals.push((x, x == x0, false));
                x = tick_increment_date(x, ddtick, axrev);
            } else if is_log {
                // `isDLog && (x !== (x | 0))`
                vals.push((x, x == x0, is_dlog && x != x.trunc()));
                x = tick_increment_log(x, ddtick, axrev);
            } else {
                vals.push((snap_to_grid(x, tick0l, dtick), x == x0, false));
                x = tick_increment(x, dtick, axrev);
            }
        }
    }

    let tmax = vals.last().map(|v| v.0);
    let n = vals.len();
    let f = ax.fmt();
    // `_prevDateHead = ''`, `_inCalcTicks = true`
    let mut head = DateHead {
        in_calc: true,
        prev: String::new(),
    };
    let mut ticker = Ticker::default();
    let ticks = vals
        .iter()
        .enumerate()
        .map(|(i, &(value, first, simple))| {
            ticker.tick()?;
            Ok(if is_date {
                let text = ax.date_text(value, false, first, i + 1 == n, &mut head);
                Tick::new(spec, value, text)
            } else {
                Tick::from_obj(value, f.tick_text_obj(value, simple, first, i + 1 == n))
            })
        })
        .collect::<Result<Vec<_>, Expired>>()?;
    Ok(Ticks {
        dtick: ax.dtick_form(),
        tick0: ax.tick0,
        ticks,
        tickround: ax.tickround,
        tickexponent: ax.tickexponent,
        tmin,
        tmax,
        date_round: ax.date_round,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn show(v: &Value) -> ShowExponent {
        match v.as_str().unwrap_or("all") {
            "first" => ShowExponent::First,
            "last" => ShowExponent::Last,
            "none" => ShowExponent::None,
            _ => ShowExponent::All,
        }
    }

    /// Numbers are stored as JavaScript printed them (`String(x)`), so they
    /// parse exactly; `null` (undefined in plotly.js) is NaN.
    fn num(v: &Value) -> f64 {
        match v {
            Value::String(s) => crate::native::jsnum::parse_js(s),
            Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
            _ => f64::NAN,
        }
    }

    fn opt(v: &Value) -> Option<f64> {
        let x = num(v);
        (!x.is_nan()).then_some(x)
    }

    fn spec_of(c: &Value) -> TickSpec {
        let f = &c["format"];
        let seps: Vec<char> = f["separators"].as_str().unwrap_or(".,").chars().collect();
        let is_log = c["type"].as_str() == Some("log");
        // A log case's string dtick ('D1', 'L0.5') goes in LogSpec, and
        // TickSpec::dtick is then NaN; tickvals are data, d2l'd as
        // axes.rs tick_spec does.
        let log_dtick = c["dtick_in"].as_str().and_then(|d| match d {
            "D1" => Some(Dtick::D1),
            "D2" => Some(Dtick::D2),
            _ => d
                .strip_prefix('L')
                .map(|f| Dtick::Log(crate::native::jsnum::parse_js(f))),
        });
        let tickvals: Vec<f64> = c["tickvals"].as_array().unwrap().iter().map(num).collect();
        TickSpec {
            axis_letter: c["axis_letter"].as_str().unwrap().chars().next().unwrap(),
            range: [num(&c["range"][0]), num(&c["range"][1])],
            length: num(&c["length"]),
            tickmode: match c["tickmode"].as_str().unwrap() {
                "linear" => TickMode::Linear,
                "array" => TickMode::Array,
                _ => TickMode::Auto,
            },
            nticks: c["nticks"].as_u64().unwrap_or(0) as u32,
            tick0: num(&c["tick0"]),
            dtick: match (log_dtick, &c["dtick_in"]) {
                (Some(_), _) => f64::NAN,
                (None, Value::String(d)) => crate::native::jsnum::parse_js(d),
                _ => num(&c["dtick"]),
            },
            tickvals: if is_log {
                let r = [num(&c["range"][0]), num(&c["range"][1])];
                tickvals
                    .iter()
                    .map(|&v| crate::native::geom::to_log(v, false, r).unwrap_or(f64::NAN))
                    .collect()
            } else {
                tickvals
            },
            ticktext: c["ticktext"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect(),
            format: TickFormat {
                exponentformat: match f["exponentformat"].as_str().unwrap() {
                    "none" => ExponentFormat::None,
                    "e" => ExponentFormat::LowerE,
                    "E" => ExponentFormat::UpperE,
                    "power" => ExponentFormat::Power,
                    "SI" => ExponentFormat::SI,
                    "SI extended" => ExponentFormat::SIExtended,
                    _ => ExponentFormat::B,
                },
                showexponent: show(&f["showexponent"]),
                minexponent: num(&f["minexponent"]),
                separatethousands: f["separatethousands"].as_bool().unwrap_or(false),
                tickprefix: f["tickprefix"].as_str().unwrap_or("").to_string(),
                showtickprefix: show(&f["showtickprefix"]),
                ticksuffix: f["ticksuffix"].as_str().unwrap_or("").to_string(),
                showticksuffix: show(&f["showticksuffix"]),
                separators: [
                    seps.first().copied().unwrap_or('.'),
                    seps.get(1).copied().unwrap_or('\0'),
                ],
            },
            categories: None,
            tickfont_size: Some(12.0),
            date: None,
            min_dtick: None,
            log: is_log.then(|| LogSpec {
                minorloglabels: match c["minorloglabels"].as_str() {
                    Some("complete") => MinorLogLabels::Complete,
                    Some("none") => MinorLogLabels::None,
                    _ => MinorLogLabels::SmallDigits,
                },
                dtick: log_dtick,
            }),
        }
    }

    fn same(a: f64, b: f64) -> bool {
        a == b || (a.is_nan() && b.is_nan())
    }

    fn short(s: String) -> String {
        if s.len() > 600 {
            let mut end = 600;
            while !s.is_char_boundary(end) {
                end -= 1;
            }
            format!("{}...", &s[..end])
        } else {
            s
        }
    }

    /// Every case of tests/data/ticks_golden.json (written by
    /// tools/tick_goldens.mjs from plotly.js itself) must give exactly the
    /// tick values, labels, dtick, tick0, _tickround, _tickexponent, _tmin
    /// and _tmax plotly.js computed.
    #[test]
    fn golden_cases_match_plotly() {
        let text = include_str!("../../tests/data/ticks_golden.json");
        let doc: Value = serde_json::from_str(text).unwrap();
        let cases = doc["cases"].as_array().unwrap();
        assert!(cases.len() >= 150, "only {} golden cases", cases.len());
        let mut failures = Vec::new();
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let spec = spec_of(c);
            let got = calc_ticks(&spec).unwrap();
            let out = &c["out"];
            let want_vals: Vec<f64> = out["values"].as_array().unwrap().iter().map(num).collect();
            let want_text: Vec<&str> = out["texts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect();
            let got_vals: Vec<f64> = got.ticks.iter().map(|t| t.value).collect();
            let got_text: Vec<&str> = got.ticks.iter().map(|t| t.text.as_str()).collect();
            let mut problems = Vec::new();
            if got_vals != want_vals {
                problems.push(short(format!("values {got_vals:?} != {want_vals:?}")));
            }
            if got_text != want_text {
                problems.push(short(format!("texts {got_text:?} != {want_text:?}")));
            }
            if let Some(d) = out["dtick_out"].as_str() {
                if got.dtick.js() != d {
                    problems.push(format!("dtick {} != {d}", got.dtick.js()));
                }
            } else if !same(got.dtick.num(), num(&out["dtick"])) {
                problems.push(format!("dtick {} != {}", got.dtick.js(), out["dtick"]));
            }
            if !same(got.tick0, num(&out["tick0"])) {
                problems.push(format!("tick0 {} != {}", got.tick0, out["tick0"]));
            }
            if !same(got.tickround, num(&out["tickround"])) {
                problems.push(format!(
                    "tickround {} != {}",
                    got.tickround, out["tickround"]
                ));
            }
            if !same(got.tickexponent, num(&out["tickexponent"])) {
                problems.push(format!(
                    "tickexponent {} != {}",
                    got.tickexponent, out["tickexponent"]
                ));
            }
            if got.tmin != opt(&out["tmin"]) {
                problems.push(format!("tmin {:?} != {}", got.tmin, out["tmin"]));
            }
            if got.tmax != opt(&out["tmax"]) {
                problems.push(format!("tmax {:?} != {}", got.tmax, out["tmax"]));
            }
            if !problems.is_empty() {
                failures.push(format!("{name}: {}", problems.join("; ")));
            }
        }
        assert!(
            failures.is_empty(),
            "{} of {} golden cases differ:\n{}",
            failures.len(),
            cases.len(),
            failures.join("\n")
        );
    }

    #[test]
    fn round_up_matches_plotly() {
        // node, with lib/search.js roundUp: 1.3 2 2.1 7 NaN 10 11 -> 2 5 5 10 2 10 10
        assert_eq!(round_up(1.3, &ROUND_BASE10, false), 2.0);
        assert_eq!(round_up(2.0, &ROUND_BASE10, false), 5.0);
        assert_eq!(round_up(2.1, &ROUND_BASE10, false), 5.0);
        assert_eq!(round_up(7.0, &ROUND_BASE10, false), 10.0);
        assert_eq!(round_up(f64::NAN, &ROUND_BASE10, false), 2.0);
        assert_eq!(round_up(10.0, &ROUND_BASE10, false), 10.0);
        assert_eq!(round_up(11.0, &ROUND_BASE10, false), 10.0);
    }

    #[test]
    fn simple_axis() {
        let spec = TickSpec {
            axis_letter: 'x',
            range: [-0.12852664576802508, 2.128526645768025],
            length: 540.0,
            tickmode: TickMode::Auto,
            nticks: 0,
            tick0: 0.0,
            dtick: 0.0,
            tickvals: vec![],
            ticktext: vec![],
            format: TickFormat::default(),
            categories: None,
            tickfont_size: Some(12.0),
            date: None,
            min_dtick: None,
            log: None,
        };
        let t = calc_ticks(&spec).unwrap();
        assert_eq!(t.dtick, Dtick::Num(0.5));
        let texts: Vec<&str> = t.ticks.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(texts, ["0", "0.5", "1", "1.5", "2"]);
    }
}
