//! Tick label text for linear axes.
//!
//! Contains code ported from plotly.js (MIT, Copyright (c) 2021 Plotly, Inc.)
//! at commit 86000aab7b90ac1a6855ba09bbfe26551fc8c712 (v4.3.1), from
//! `src/plots/cartesian/axes.js` (`tickText`, `formatLinear`, `numFormat`,
//! `autoTickRound`, `beyondSI`, `beyondSIExtended`,
//! `shouldSwitchSIToPowerFormat`) and `src/lib/index.js` (`numSeparate`).
//!
//! The strings are exactly what plotly.js stores in a tick's `text`: the
//! power format gives `"2×10<sup>−9</sup>"`, and the caller turns the
//! `<sup>` markup into a superscript as plotly.js's `svgTextUtils` does.
//! `tickformat` (d3-format) is not supported: it is a gate reason.

use super::jsnum::{js_round, js_string, log10_js, pow10, to_fixed};
use super::ticks::{ExponentFormat, ShowExponent, TickFormat, TickMode};

/// U+2212, the minus sign plotly.js puts in tick labels
/// (`constants/numerical.js` `MINUS_SIGN`).
pub const MINUS_SIGN: &str = "\u{2212}";

/// `SIPREFIXES` in axes.js, indexed by `exponent / 3 + 5`.
const SIPREFIXES: [&str; 10] = ["f", "p", "n", "μ", "m", "", "k", "M", "G", "T"];

/// `SIPREFIXES_EXTENDED` in axes.js, indexed by `exponent / 3 + 10`.
const SIPREFIXES_EXTENDED: [&str; 21] = [
    "q", "r", "y", "z", "a", "f", "p", "n", "μ", "m", "", "k", "M", "G", "T", "P", "E", "Z", "Y",
    "R", "Q",
];

/// The exponent format `numFormat` works with: an axis's `exponentformat`,
/// or `'hide'`, which `tickText` passes to leave the exponent off a label
/// while still scaling the mantissa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumFmt {
    /// One of the `exponentformat` values.
    Exp(ExponentFormat),
    /// plotly.js's internal `'hide'`.
    Hide,
}

/// Port of src/plots/cartesian/axes.js `isSIFormat`: `SI`, `SI extended` and `B`.
pub fn is_si_format(f: NumFmt) -> bool {
    matches!(
        f,
        NumFmt::Exp(ExponentFormat::SI | ExponentFormat::SIExtended | ExponentFormat::B)
    )
}

/// Port of src/plots/cartesian/axes.js `beyondSI`: outside the SI prefixes f .. T.
#[allow(clippy::manual_range_contains)] // false for NaN, as in JavaScript
pub fn beyond_si(exponent: f64) -> bool {
    exponent > 14.0 || exponent < -15.0
}

/// Port of src/plots/cartesian/axes.js `beyondSIExtended`: outside the prefixes q .. Q.
#[allow(clippy::manual_range_contains)] // false for NaN, as in JavaScript
pub fn beyond_si_extended(exponent: f64) -> bool {
    exponent > 32.0 || exponent < -30.0
}

/// Port of src/plots/cartesian/axes.js `shouldSwitchSIToPowerFormat`.
pub fn should_switch_si_to_power_format(exponent: f64, f: NumFmt) -> bool {
    if !is_si_format(f) {
        return false;
    }
    if f == NumFmt::Exp(ExponentFormat::SIExtended) {
        beyond_si_extended(exponent)
    } else {
        beyond_si(exponent)
    }
}

/// JavaScript `Math.max` of two numbers (NaN if either is NaN).
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// `_tickround` and `_tickexponent` of an axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TickRound {
    /// Number of digits after the decimal point to round labels to (may be
    /// negative): `ax._tickround`.
    pub tickround: f64,
    /// Common power of ten taken out of the labels (0 for none):
    /// `ax._tickexponent`.
    pub tickexponent: f64,
}

/// Port of src/plots/cartesian/axes.js `autoTickRound` (the branch for
/// numeric `dtick`, used by linear axes).
///
/// `range` is the axis range as `r2d` gives it (the plain numbers for a
/// linear axis); `minexponent` is the axis attribute (plotly.js uses 3 when
/// it is undefined).
pub fn auto_tick_round(dtick: f64, range: [f64; 2], fmt: NumFmt, minexponent: f64) -> TickRound {
    let dtick = if dtick.is_nan() { 1.0 } else { dtick };
    // 2 digits past largest digit of dtick
    let tickround = 2.0 - (log10_js(dtick) + 0.01).floor();
    let maxend = js_max(range[0].abs(), range[1].abs());
    let rangeexp = (log10_js(maxend) + 0.01).floor();
    let mut tickexponent = 0.0;
    if rangeexp.abs() > minexponent {
        let si = is_si_format(fmt);
        let ext = fmt == NumFmt::Exp(ExponentFormat::SIExtended);
        if (si && !ext && !beyond_si(rangeexp)) || (si && ext && !beyond_si_extended(rangeexp)) {
            tickexponent = 3.0 * js_round((rangeexp - 1.0) / 3.0);
        } else {
            tickexponent = rangeexp;
        }
    }
    TickRound {
        tickround,
        tickexponent,
    }
}

/// Port of src/lib/index.js `numSeparate`: replaces the decimal point of a
/// number string with `separators[0]` and, when `separators[1]` is not
/// `'\0'`, groups the integer digits in threes with it. Integers of four
/// digits are grouped only when `separatethousands` is set (plotly.js
/// leaves years alone); numbers with a fractional part always are.
pub fn num_separate(value: &str, separators: [char; 2], separatethousands: bool) -> String {
    let decimal_sep = separators[0];
    let thou_sep = separators[1];
    let mut parts = value.split('.');
    let mut x1: Vec<char> = parts.next().unwrap_or("").chars().collect();
    let second = parts.next();
    let has_frac = second.is_some();
    let x2 = match second {
        Some(f) => format!("{decimal_sep}{f}"),
        None => String::new(),
    };
    if thou_sep != '\0' && (has_frac || x1.len() > 4 || separatethousands) {
        // while (/(\d+)(\d{3})/.test(x1)) x1 = x1.replace(that, '$1' + thouSep + '$2')
        // The leftmost match starts at the first run of 4 or more digits,
        // and the greedy \d+ puts the separator before its last 3 digits.
        let mut guard = 0;
        loop {
            guard += 1;
            if guard > 1000 {
                break;
            }
            let mut found = None;
            let mut i = 0;
            while i < x1.len() {
                if x1[i].is_ascii_digit() {
                    let start = i;
                    while i < x1.len() && x1[i].is_ascii_digit() {
                        i += 1;
                    }
                    if i - start >= 4 {
                        found = Some(i - 3);
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            match found {
                Some(at) => x1.insert(at, thou_sep),
                None => break,
            }
        }
    }
    let mut out: String = x1.into_iter().collect();
    out.push_str(&x2);
    out
}

/// Removes what `/\.?0+$/` matches: the trailing zeros and a decimal point
/// just before them.
fn strip_trailing_zeros(s: &str) -> &str {
    let t = s.trim_end_matches('0');
    if t.len() == s.len() {
        return s;
    }
    t.strip_suffix('.').unwrap_or(t)
}

/// Everything `tickText` reads from a linear axis: the settings and the
/// values `prepTicks` computed.
#[derive(Clone, Copy, Debug)]
pub struct LinearAxis<'a> {
    /// Label settings.
    pub format: &'a TickFormat,
    /// `ax.tickmode`.
    pub tickmode: TickMode,
    /// `ax.range` (linear: the numbers themselves).
    pub range: [f64; 2],
    /// `ax.dtick` after `prepTicks`.
    pub dtick: f64,
    /// `ax._tickround` after `prepTicks`.
    pub tickround: f64,
    /// `ax._tickexponent` after `prepTicks`.
    pub tickexponent: f64,
    /// `ax.tickvals` (array mode).
    pub tickvals: &'a [f64],
    /// `ax.ticktext` (array mode).
    pub ticktext: &'a [String],
    /// `ax._categories` on a category axis (labels by `formatCategory`).
    pub categories: Option<&'a [String]>,
}

/// Port of `isHidden` inside axes.js `tickText` (with `hover` false).
pub(crate) fn is_hidden(show: ShowExponent, first: bool, last: bool) -> bool {
    match show {
        ShowExponent::All => false,
        ShowExponent::First => !first,
        ShowExponent::Last => !last,
        ShowExponent::None => true,
    }
}

impl LinearAxis<'_> {
    /// Port of src/plots/cartesian/axes.js `tickText` for a linear axis
    /// with `hover` false: the label of the tick at `x`. `first` and
    /// `last` are the position flags for showexponent / showtickprefix /
    /// showticksuffix `'first'` and `'last'`.
    pub fn tick_text(&self, x: f64, no_suffix_prefix: bool, first: bool, last: bool) -> String {
        let array_mode = self.tickmode == TickMode::Array;
        let extra_precision = array_mode;

        if array_mode {
            let minc = (self.range[1] - self.range[0]).abs() / 10000.0;
            let mut i = 0;
            while i < self.ticktext.len() {
                let tv = self.tickvals.get(i).copied().unwrap_or(f64::NAN);
                if (x - tv).abs() < minc {
                    break;
                }
                i += 1;
            }
            if i < self.ticktext.len() {
                return self.ticktext[i].clone();
            }
        }

        let f = self.format;
        let mut text = if let Some(cats) = self.categories {
            // formatCategory: `String(ax._categories[Math.round(x)] ?? '')`
            let i = js_round(x);
            if i >= 0.0 && (i as usize) < cats.len() {
                cats[i as usize].clone()
            } else {
                String::new()
            }
        } else {
            // formatLinear
            let mut hide =
                f.exponentformat != ExponentFormat::None && is_hidden(f.showexponent, first, last);
            if f.showexponent == ShowExponent::All && (x / self.dtick).abs() < 1e-6 {
                hide = true;
            }
            self.num_format(x, hide, extra_precision)
        };

        if !no_suffix_prefix {
            if !f.tickprefix.is_empty() && !is_hidden(f.showtickprefix, first, last) {
                text = format!("{}{}", f.tickprefix, text);
            }
            if !f.ticksuffix.is_empty() && !is_hidden(f.showticksuffix, first, last) {
                text.push_str(&f.ticksuffix);
            }
        }
        text
    }

    /// Port of src/plots/cartesian/axes.js `numFormat` without
    /// `tickformat`. `hide` is the `'hide'` override; `hover` is the
    /// extra-precision path, which `tickText` also takes for array ticks.
    pub fn num_format(&self, v: f64, hide: bool, hover: bool) -> String {
        let f = self.format;
        let mut is_neg = v < 0.0;
        let mut tick_round = self.tickround;
        let fmt0 = if hide {
            NumFmt::Hide
        } else {
            NumFmt::Exp(f.exponentformat)
        };
        let mut fmt = fmt0;
        let mut exponent = self.tickexponent;

        if hover {
            // a dummy axis to get the rounding and exponent for this value
            let (dtick, range) = if f.showexponent == ShowExponent::None {
                (self.dtick, self.range)
            } else {
                let v1 = if v == 0.0 || v.is_nan() { 1.0 } else { v };
                let dt = if v.is_finite() { v.abs() } else { 1.0 };
                let dt = if dt == 0.0 || dt.is_nan() { 1.0 } else { dt };
                (dt, [0.0, v1])
            };
            let ah = auto_tick_round(dtick, range, fmt, f.minexponent);
            let tr = if ah.tickround.is_nan() {
                0.0
            } else {
                ah.tickround
            };
            tick_round = tr + 4.0;
            exponent = ah.tickexponent;
        }

        if fmt == NumFmt::Exp(ExponentFormat::None) {
            exponent = 0.0;
        }

        let mut v = v.abs();
        let e = pow10(-tick_round) / 2.0;
        let mut s: String;
        if v < e {
            // 0 is just 0, but may get exponent if it's the last tick
            s = "0".into();
            is_neg = false;
        } else {
            if exponent != 0.0 && !exponent.is_nan() {
                v *= pow10(-exponent);
                tick_round += exponent;
            }
            s = if tick_round == 0.0 {
                js_string(js_round(v))
            } else if tick_round < 0.0 {
                let m = pow10(-tick_round);
                js_string(js_round(v / m) * m)
            } else {
                let digits = if tick_round.is_nan() {
                    0
                } else {
                    tick_round.min(20.0) as u32
                };
                strip_trailing_zeros(&to_fixed(v, digits)).to_string()
            };
            s = num_separate(&s, f.separators, f.separatethousands);
        }

        if exponent != 0.0 && !exponent.is_nan() && fmt != NumFmt::Hide {
            if should_switch_si_to_power_format(exponent, fmt) {
                fmt = NumFmt::Exp(ExponentFormat::Power);
            }
            let is_power = fmt == NumFmt::Exp(ExponentFormat::Power);
            let signed = if exponent < 0.0 {
                format!("{MINUS_SIGN}{}", js_string(-exponent))
            } else if !is_power {
                format!("+{}", js_string(exponent))
            } else {
                js_string(exponent)
            };
            match fmt {
                NumFmt::Exp(ExponentFormat::LowerE) => {
                    s.push('e');
                    s.push_str(&signed);
                }
                NumFmt::Exp(ExponentFormat::UpperE) => {
                    s.push('E');
                    s.push_str(&signed);
                }
                NumFmt::Exp(ExponentFormat::Power) => {
                    s.push_str(&format!("×10<sup>{signed}</sup>"));
                }
                NumFmt::Exp(ExponentFormat::B) if exponent == 9.0 => s.push('B'),
                NumFmt::Exp(ExponentFormat::SIExtended) => {
                    s.push_str(si_prefix(&SIPREFIXES_EXTENDED, exponent / 3.0 + 10.0));
                }
                NumFmt::Exp(ExponentFormat::SI | ExponentFormat::B) => {
                    s.push_str(si_prefix(&SIPREFIXES, exponent / 3.0 + 5.0));
                }
                _ => {}
            }
        }

        if is_neg {
            format!("{MINUS_SIGN}{s}")
        } else {
            s
        }
    }
}

/// `PREFIXES[i]`, or `"undefined"` as JavaScript concatenates a missing
/// array element.
fn si_prefix(table: &[&'static str], i: f64) -> &'static str {
    if i >= 0.0 && i == i.trunc() && (i as usize) < table.len() {
        table[i as usize]
    } else {
        "undefined"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn num_separate_matches_plotly() {
        // values from node with plotly.js src/lib/index.js numSeparate
        let d = ['.', ','];
        assert_eq!(num_separate("3000", d, true), "3,000");
        assert_eq!(num_separate("3000", d, false), "3000");
        assert_eq!(num_separate("30000", d, false), "30,000");
        assert_eq!(num_separate("1234.56", ['|', ','], false), "1,234|56");
        assert_eq!(num_separate("1234567.5", [',', ' '], false), "1 234 567,5");
        assert_eq!(num_separate("1e+21", d, true), "1e+21");
        assert_eq!(num_separate("12345", ['.', '\0'], true), "12345");
    }

    #[test]
    fn strip_matches_regex() {
        assert_eq!(strip_trailing_zeros("100.000"), "100");
        assert_eq!(strip_trailing_zeros("100.500"), "100.5");
        assert_eq!(strip_trailing_zeros("1e+30"), "1e+3");
        assert_eq!(strip_trailing_zeros("12"), "12");
    }

    #[test]
    fn auto_tick_round_basic() {
        let r = auto_tick_round(
            20000.0,
            [-107041.49108734402, 7048.491087344028],
            NumFmt::Exp(ExponentFormat::B),
            3.0,
        );
        assert_eq!(r.tickround, -2.0);
        assert_eq!(r.tickexponent, 3.0);
    }
}
