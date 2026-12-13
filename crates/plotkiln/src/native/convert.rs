//! Data conversion on the native route: the parts of
//! src/plots/cartesian/set_convert.js that turn data and ranges into
//! numbers and pixels (`makeCalcdata`, `d2c`, `_cleanRange`, `l2p`). The
//! scale itself (`setScale`) is [`AxisGeom::new`](crate::native::geom::AxisGeom::new).
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use serde_json::Value;

use crate::native::coerce::{is_numeric, js_to_number};
use crate::native::geom::AxisGeom;
use crate::native::jsnum::js_round;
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
/// Linear: `cleanNumber` (numbers and numeric strings).
pub fn d2c(ax: &Axis, v: &Value) -> Option<f64> {
    match ax.kind {
        AxisType::Linear => clean_number(v),
        AxisType::Date | AxisType::Category => unreachable!("gate admits linear axes only"),
    }
}

/// Port of src/lib/index.js `cleanNumber` for a JSON value.
pub fn clean_number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()),
        Value::String(_) if is_numeric(v) => Some(js_to_number(v)),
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

/// Port of `_cleanRange` (src/plots/cartesian/set_convert.js) for a linear
/// axis without a range: the default range.
pub fn default_range(axis: &Axis) -> [f64; 2] {
    let mut d = if axis.letter == 'y' {
        DFLTRANGEY
    } else {
        DFLTRANGEX
    };
    if axis.rangemode != RangeMode::Normal {
        d[0] = 0.0;
    }
    d
}

/// Port of `l2p` (src/plots/cartesian/set_convert.js): px inside the plot
/// area, rounded to 2 decimals with `d3.round` (`AxisGeom::l2p` does not
/// round).
pub fn l2p(geom: &AxisGeom, v: f64) -> f64 {
    d3_round(geom.b + geom.m * v, 2)
}
