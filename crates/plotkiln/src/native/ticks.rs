//! Major tick values and labels of linear and category axes.
//!
//! Contains code ported from plotly.js (MIT, Copyright (c) 2021 Plotly, Inc.)
//! at commit 86000aab7b90ac1a6855ba09bbfe26551fc8c712 (v4.3.1), from
//! `src/plots/cartesian/axes.js` (`expandRange`, `snapToGrid`, `prepTicks`,
//! `calcTicks`, `arrayTicks`, `roundDTick`, `autoTicks`, `tickIncrement`,
//! `tickFirst`, `autoTickRound`, `formatCategory`) and `src/lib/search.js`
//! (`roundUp`), `src/lib/index.js` (`constrain`, `bigFont`).
//!
//! Only what a linear cartesian axis with major ticks uses is ported: no
//! minor ticks, rangebreaks, `ticklabelstep`, `ticklabelindex`, period
//! labels, `tickformat` or `_minDtick` (bar traces), which the native gate
//! rejects or which scatter traces do not set.

use super::jsnum::{increment, is_numeric, js_round, log10_js, pow10};
use super::numfmt::{auto_tick_round, LinearAxis, NumFmt};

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
}

/// One major tick: an entry of plotly.js's `ax._vals`.
#[derive(Clone, Debug, PartialEq)]
pub struct Tick {
    /// Position in axis (linear) units: `x`.
    pub value: f64,
    /// Label: `text`, with plotly.js's markup (`<sup>`) left in.
    pub text: String,
}

/// Result of [`calc_ticks`].
#[derive(Clone, Debug, PartialEq)]
pub struct Ticks {
    /// `ax.dtick` after `prepTicks`.
    pub dtick: f64,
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
}

/// The working copy of the axis fields `calcTicks` reads and writes.
struct Ax<'a> {
    spec: &'a TickSpec,
    dtick: f64,
    tick0: f64,
    rough_dtick: f64,
    tickround: f64,
    tickexponent: f64,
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
        let has_dtick = self.dtick != 0.0 && !self.dtick.is_nan();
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
            let (tick0, dtick) = if spec.categories.is_some() {
                // autoTicks, category branch
                (0.0, self.rough_dtick.max(1.0).ceil())
            } else {
                auto_ticks(self.rough_dtick)
            };
            self.tick0 = tick0;
            self.dtick = dtick;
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
        let tr = auto_tick_round(
            self.dtick,
            rng,
            NumFmt::Exp(spec.format.exponentformat),
            spec.format.minexponent,
        );
        self.tickround = tr.tickround;
        self.tickexponent = tr.tickexponent;
    }

    fn fmt(&self) -> LinearAxis<'_> {
        LinearAxis {
            format: &self.spec.format,
            tickmode: self.spec.tickmode,
            range: self.spec.range,
            dtick: self.dtick,
            tickround: self.tickround,
            tickexponent: self.tickexponent,
            tickvals: &self.spec.tickvals,
            ticktext: &self.spec.ticktext,
            categories: self.spec.categories.as_deref(),
        }
    }

    /// Port of src/plots/cartesian/axes.js `arrayTicks` (major ticks).
    fn array_ticks(&self) -> Vec<Tick> {
        let spec = self.spec;
        let ex = expand_range(spec.range);
        let tick_min = ex[0].min(ex[1]);
        let tick_max = ex[0].max(ex[1]);
        let in_range = |v: f64| v > tick_min && v < tick_max;
        let vals = &spec.tickvals;
        let first_idx = vals.iter().position(|&v| in_range(v));
        let last_idx = vals.iter().rposition(|&v| in_range(v));
        let f = self.fmt();
        vals.iter()
            .enumerate()
            .filter(|(_, &v)| in_range(v))
            .map(|(i, &v)| Tick {
                value: v,
                text: f.tick_text(
                    v,
                    i < spec.ticktext.len(),
                    Some(i) == first_idx,
                    Some(i) == last_idx,
                ),
            })
            .collect()
    }
}

/// Port of src/plots/cartesian/axes.js `calcTicks` for the major ticks of a
/// linear axis (tickmode auto, linear and array).
///
/// `spec.range` must be the range after autorange (`ax.range`), and
/// `spec.length` the final `ax._length`.
pub fn calc_ticks(spec: &TickSpec) -> Ticks {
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
    };
    ax.prep_ticks();

    if spec.tickmode == TickMode::Array {
        let ticks = ax.array_ticks();
        return Ticks {
            dtick: ax.dtick,
            tick0: ax.tick0,
            ticks,
            tickround: ax.tickround,
            tickexponent: ax.tickexponent,
            tmin: None,
            tmax: None,
        };
    }

    let ex = expand_range(rng);
    let start_tick = ex[0];
    let mut end_tick = ex[1];
    let dtick = ax.dtick;
    let mut x0 = tick_first(rng, ax.tick0, dtick);
    if let Some(cats) = &spec.categories {
        // tickFirst: no ticks outside the category list
        x0 = constrain(x0, 0.0, cats.len() as f64 - 1.0);
    }
    let tmin = Some(x0);

    // (value, first)
    let mut vals: Vec<(f64, bool)> = Vec::new();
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
        while if axrev { x >= end_tick } else { x <= end_tick } {
            // no more than one tick per pixel, and each value different
            if vals.len() as f64 > max_ticks || prev_x == Some(x) {
                break;
            }
            prev_x = Some(x);
            vals.push((snap_to_grid(x, tick0l, dtick), x == x0));
            x = tick_increment(x, dtick, axrev);
        }
    }

    let tmax = vals.last().map(|v| v.0);
    let n = vals.len();
    let f = ax.fmt();
    let ticks = vals
        .iter()
        .enumerate()
        .map(|(i, &(value, first))| Tick {
            value,
            text: f.tick_text(value, false, first, i + 1 == n),
        })
        .collect();
    Ticks {
        dtick: ax.dtick,
        tick0: ax.tick0,
        ticks,
        tickround: ax.tickround,
        tickexponent: ax.tickexponent,
        tmin,
        tmax,
    }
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
            dtick: num(&c["dtick"]),
            tickvals: c["tickvals"].as_array().unwrap().iter().map(num).collect(),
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
            let got = calc_ticks(&spec);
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
            if !same(got.dtick, num(&out["dtick"])) {
                problems.push(format!("dtick {} != {}", got.dtick, out["dtick"]));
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
        };
        let t = calc_ticks(&spec);
        assert_eq!(t.dtick, 0.5);
        let texts: Vec<&str> = t.ticks.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(texts, ["0", "0.5", "1", "1.5", "2"]);
    }
}
