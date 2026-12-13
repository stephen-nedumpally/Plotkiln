//! Data conversion on the native route: the parts of
//! src/plots/cartesian/set_convert.js that turn data and ranges into
//! numbers and pixels (`makeCalcdata`, `d2c`, `_cleanRange`, `l2p`). The
//! scale itself (`setScale`) is [`AxisGeom::new`](crate::native::geom::AxisGeom::new).
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use serde_json::Value;

use crate::native::autorange::FP_SAFE;
use crate::native::coerce::{is_js_space, is_numeric, js_to_number};
use crate::native::dates::{clean_date_range, date_time_2ms, DateMs};
use crate::native::geom::AxisGeom;
use crate::native::jsnum::{js_round, js_string, math_max as js_max, math_min as js_min};
use crate::native::model::{Axis, AxisType, Column, RangeMode};

/// `DFLTRANGEX` (src/plots/cartesian/constants.ts).
const DFLTRANGEX: [f64; 2] = [-1.0, 6.0];
/// `DFLTRANGEY`.
const DFLTRANGEY: [f64; 2] = [-1.0, 4.0];

/// d3 v3 `d3.round(x, n)`: `Math.round(x * 10^n) / 10^n`.
fn d3_round(x: f64, n: i32) -> f64 {
    let p = 10f64.powi(n);
    js_round(x * p) / p
}

/// Port of `ax.d2c` for one value: `None` where plotly.js gives `BADNUM`.
///
/// Linear: `cleanNumber`. Date: `dateTime2ms`. Category: the index of the
/// value's category, which the defaults pass has already added (see
/// [`Categories`](crate::native::model::Categories)); null has none.
pub fn d2c(ax: &Axis, v: &Value) -> Option<f64> {
    match ax.kind {
        AxisType::Linear => clean_number(v),
        AxisType::Category => category_key(v)
            .and_then(|k| ax.categories.get(&k))
            .map(|i| i as f64),
        // dt2ms; the gate admits date strings and nulls only.
        AxisType::Date => match date_time_2ms(v) {
            DateMs::Ms(x) => Some(x),
            _ => None,
        },
    }
}

/// The `_categoriesMap` key of a data value (`isValidCategory`: not null),
/// for the strings and numbers the gate lets onto a category axis.
pub fn category_key(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(js_string(n.as_f64().unwrap_or(f64::NAN))),
        _ => None,
    }
}

/// Port of `getCategoryPosition` (`ax.d2l_noadd` of a category axis), used
/// for `tickvals`: the index of an existing category, else the number.
/// The property lookup keys `null` as `"null"`.
pub fn category_position(ax: &Axis, v: &Value) -> Option<f64> {
    let key = match v {
        Value::Null => Some("null".to_string()),
        v => category_key(v),
    };
    if let Some(i) = key.and_then(|k| ax.categories.get(&k)) {
        return Some(i as f64);
    }
    is_numeric(v).then(|| js_to_number(v))
}

/// The string step of src/lib/clean_number.ts `cleanNumber`: drops the
/// `JUNK` characters, `/^['"%,$#\s']+|[, ]|['"%,$#\s']+$/g`.
pub(crate) fn clean_junk(s: &str) -> String {
    let junk = |c: char| matches!(c, '\'' | '"' | '%' | ',' | '$' | '#') || is_js_space(c);
    s.trim_matches(junk)
        .chars()
        .filter(|c| *c != ',' && *c != ' ')
        .collect()
}

/// Port of src/lib/clean_number.ts `cleanNumber` for a JSON value.
pub fn clean_number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()),
        Value::String(s) => {
            let c = Value::String(clean_junk(s));
            is_numeric(&c).then(|| js_to_number(&c))
        }
        _ => None,
    }
}

/// Port of `ax.makeCalcdata(trace, axLetter)` for a column `len` points
/// long: `d2c` per value, or `x0 + i * dx` when the trace has no array.
pub fn make_calcdata(ax: &Axis, col: &Column, len: usize) -> Vec<Option<f64>> {
    match col {
        Column::Values(a) => a.iter().take(len).map(|v| d2c(ax, v)).collect(),
        Column::Steps { start, step } => {
            // `var v0 = ('x0' in trace) ? ax.d2c(trace.x0, 0, cal) : 0;`
            let v0 = if start.is_null() {
                0.0
            } else {
                d2c(ax, start).unwrap_or(f64::NAN)
            };
            (0..len).map(|i| Some(v0 + i as f64 * step)).collect()
        }
    }
}

/// The default range `_cleanRange` (src/plots/cartesian/set_convert.js)
/// falls back to on a linear axis: `DFLTRANGEX` or `DFLTRANGEY`, from 0
/// with `rangemode` `tozero` or `nonnegative`.
pub fn default_range(letter: char, rangemode: RangeMode) -> [f64; 2] {
    let mut d = if letter == 'y' {
        DFLTRANGEY
    } else {
        DFLTRANGEX
    };
    if rangemode != RangeMode::Normal {
        d[0] = 0.0;
    }
    d
}

/// Port of `_cleanRange` for a linear range of two numbers: each end kept
/// within `FP_SAFE`, and equal ends split by 1 or 1 ppm, whichever is
/// bigger. (Ranges with a missing or non-numeric end take the default
/// range; the defaults pass does that with [`default_range`].)
pub fn clean_range(mut r: [f64; 2]) -> [f64; 2] {
    for i in 0..2 {
        // NaN stays NaN, as in the if-chain of set_convert.js
        r[i] = r[i].clamp(-FP_SAFE, FP_SAFE);
        if r[0] == r[1] {
            // somewhat arbitrary: split by 1 or 1ppm, whichever is bigger
            let inc = js_max(1.0, (r[0] * 1e-6).abs());
            r[0] -= inc;
            r[1] += inc;
        }
    }
    r
}

/// Port of `ax.limitRange` (set_convert.js) on a linear axis: clamps a
/// range to `minallowed` / `maxallowed`, keeping its direction.
pub fn limit_range(
    mut range: [f64; 2],
    minallowed: Option<f64>,
    maxallowed: Option<f64>,
) -> [f64; 2] {
    if minallowed.is_none() && maxallowed.is_none() {
        return range;
    }
    let mut rng = range;
    let axrev = rng[1] < rng[0];
    if axrev {
        rng.reverse();
    }
    let (lo, hi) = (usize::from(axrev), usize::from(!axrev));
    if let Some(min) = minallowed {
        if rng[0] < min {
            range[lo] = min;
            rng[0] = min;
        }
    }
    if let Some(max) = maxallowed {
        if rng[1] > max {
            range[hi] = max;
            rng[1] = max;
        }
    }
    // If clamping collapsed or inverted the range, extend the opposite end
    // so we preserve the original orientation.
    if rng[0] >= rng[1] {
        if let Some(min) = minallowed {
            let mut top = min + 1.0;
            if let Some(max) = maxallowed {
                top = js_min(top, max);
            }
            range[hi] = top;
        } else if let Some(max) = maxallowed {
            range[lo] = max - 1.0;
        }
    }
    range
}

/// What `setScale` does to `ax.range` before using it: `cleanRange`
/// (`_cleanRange`, then `limitRange`). Date axes have no `minallowed` or
/// `maxallowed` on the native route.
pub fn set_scale_range(axis: &Axis, range: [f64; 2]) -> [f64; 2] {
    if axis.kind == AxisType::Date {
        return clean_date_range(range);
    }
    limit_range(clean_range(range), axis.minallowed, axis.maxallowed)
}

/// Port of `l2p` (src/plots/cartesian/set_convert.js): px inside the plot
/// area, rounded to 2 decimals with `d3.round` (`AxisGeom::l2p` does not
/// round).
pub fn l2p(geom: &AxisGeom, v: f64) -> f64 {
    d3_round(geom.b + geom.m * v, 2)
}
