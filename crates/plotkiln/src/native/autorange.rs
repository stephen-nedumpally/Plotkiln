//! Autorange on the native route: ports of src/plots/cartesian/autorange.js
//! `getAutoRange`, `applyAutorangeOptions`, `makePadFn`, `concatExtremes`
//! and `collapseArray` (with `collapseMinArray` / `collapseMaxArray`).
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use crate::native::convert::set_scale_range;
use crate::native::dates::{date_time_2ms, dflt_range, round_trip, DateMs};
use crate::native::geom::{Bound, Extremes};
use crate::native::jsnum::{math_max as js_max, math_min as js_min};
use crate::native::model::{AutoRange, AutoRangeOptions, Axis, AxisType, RangeMode};

/// `FP_SAFE` (src/constants/numerical.ts): `Number.MAX_VALUE * 1e-4`.
pub const FP_SAFE: f64 = f64::MAX * 1e-4;

/// Port of src/plots/cartesian/autorange.js `collapseArray`
/// (`collapseMinArray` when `min`, else `collapseMaxArray`).
fn collapse_array(
    array: &mut Vec<Bound>,
    new_val: f64,
    new_pad: f64,
    tozero: bool,
    extrapad: bool,
    min: bool,
) {
    let at_least_as_extreme = |v0: f64, v1: f64| if min { v0 <= v1 } else { v0 >= v1 };
    let mut include_this = true;
    let mut j = 0;
    while j < array.len() && include_this {
        let v = array[j];
        if at_least_as_extreme(v.val, new_val) && v.pad >= new_pad && (v.extrapad || !extrapad) {
            include_this = false;
            break;
        } else if at_least_as_extreme(new_val, v.val)
            && v.pad <= new_pad
            && (extrapad || !v.extrapad)
        {
            array.remove(j);
            continue;
        }
        j += 1;
    }
    if include_this {
        let clip_at_zero = tozero && new_val == 0.0;
        array.push(Bound {
            val: new_val,
            pad: if clip_at_zero { 0.0 } else { new_pad },
            extrapad: if clip_at_zero { false } else { extrapad },
        });
    }
}

/// Port of src/plots/cartesian/autorange.js `concatExtremes`: the
/// `_extremes` of the traces on an axis, merged with `collapseArray`.
pub fn concat_extremes(extremes: &[&Extremes]) -> Extremes {
    let mut out = Extremes::default();
    for e in extremes {
        for d in &e.min {
            collapse_array(&mut out.min, d.val, d.pad, false, d.extrapad, true);
        }
        for d in &e.max {
            collapse_array(&mut out.max, d.val, d.pad, false, d.extrapad, false);
        }
    }
    out
}

/// A point of `getAutoRange`: an extreme, or a replacement with `nopad`.
#[derive(Clone, Copy, Debug)]
struct Pt {
    val: f64,
    pad: f64,
    extrapad: bool,
    nopad: bool,
}

impl From<Bound> for Pt {
    fn from(b: Bound) -> Pt {
        Pt {
            val: b.val,
            pad: b.pad,
            extrapad: b.extrapad,
            nopad: false,
        }
    }
}

impl Pt {
    fn nopad(val: f64) -> Pt {
        Pt {
            val,
            pad: 0.0,
            extrapad: false,
            nopad: true,
        }
    }
}

/// Port of src/plots/cartesian/autorange.js `getAutoRange` for a linear
/// axis of `length` px (`ax._length` after `setScale`), over the extremes
/// of the traces drawn on it (one entry per trace with `visible: true`, as
/// `findExtremes` returned it; merged as `concatExtremes` does).
///
/// `makePadFn` reduces to `pt.pad + (pt.extrapad ? 5% of length : 0)` on
/// the native route (no inside tick labels, no `constrain`).
pub fn autorange(axis: &Axis, extremes: &[&Extremes], length: f64) -> [f64; 2] {
    autorange_from(axis, extremes, length, axis.range)
}

/// [`autorange`] on a later pass of `_doPlot`: `prev` is `ax.range` as
/// the previous pass left it (it decides `axReverse` when `autorange` is
/// not a reversed mode, and is kept when no trace has extremes). The
/// result is the range `setScale` draws with (`cleanRange` and
/// `limitRange` applied). An axis with `autorange: false` keeps its range.
pub fn autorange_from(
    axis: &Axis,
    extremes: &[&Extremes],
    length: f64,
    prev: [f64; 2],
) -> [f64; 2] {
    if axis.autorange == AutoRange::Off {
        return set_scale_range(axis, axis.range);
    }
    if axis.kind == AxisType::Date {
        return set_scale_range(axis, date_auto_range(axis, extremes, length, prev));
    }
    set_scale_range(axis, get_auto_range(axis, extremes, length, prev))
}

/// `getAutoRange` on a date axis, up to the `cleanRange` of the next
/// `setScale`. With extremes, the range goes back to `ax.range` as date
/// strings (`l2r`, i.e. `ms2DateTime(v, 0)`) and is read again (`r2l`); an
/// end `ms2DateTime` cannot write (out of the date range) makes
/// `cleanRange` take the default range. With none, plotly.js leaves the
/// range as numbers (`simpleMap(ax.range, ax.r2l)`), and `cleanRange`
/// then reads each number as a date string: most ms values are not dates
/// (default range); a two- or four-digit one is a year.
fn date_auto_range(axis: &Axis, extremes: &[&Extremes], length: f64, prev: [f64; 2]) -> [f64; 2] {
    let ext = concat_extremes(extremes);
    if ext.min.is_empty() || ext.max.is_empty() {
        let mut out = [0.0; 2];
        for (o, v) in out.iter_mut().zip(prev) {
            match date_time_2ms(&serde_json::json!(v)) {
                DateMs::Ms(x) => *o = x,
                _ => return dflt_range(),
            }
        }
        return out;
    }
    let r = get_auto_range(axis, extremes, length, prev);
    match (round_trip(r[0]), round_trip(r[1])) {
        (Some(a), Some(b)) => [a, b],
        _ => dflt_range(),
    }
}

/// Port of `getAutoRange` proper.
fn get_auto_range(axis: &Axis, extremes: &[&Extremes], length: f64, prev: [f64; 2]) -> [f64; 2] {
    let ext = concat_extremes(extremes);
    let min_array: Vec<Pt> = ext.min.iter().map(|&b| b.into()).collect();
    let max_array: Vec<Pt> = ext.max.iter().map(|&b| b.into()).collect();

    if min_array.is_empty() || max_array.is_empty() {
        // `Lib.simpleMap(ax.range, ax.r2l)`
        return prev;
    }

    // makePadFn
    let extrappad = js_max(0.0, 0.05 * length);
    let get_pad = |pt: &Pt| -> f64 {
        if pt.nopad {
            0.0
        } else {
            pt.pad + if pt.extrapad { extrappad } else { 0.0 }
        }
    };

    let mut minmin = min_array[0].val;
    let mut maxmax = max_array[0].val;
    for p in &min_array[1..] {
        if minmin != maxmax {
            break;
        }
        minmin = js_min(minmin, p.val);
    }
    for p in &max_array[1..] {
        if minmin != maxmax {
            break;
        }
        maxmax = js_max(maxmax, p.val);
    }

    // `autorange: 'reversed'` turns into `true` after the first call; the
    // range it left is reversed, which keeps the axis reversed.
    let ax_reverse = axis.autorange.is_reversed() || prev[1] < prev[0];

    let to_zero = axis.rangemode == RangeMode::ToZero;
    let non_negative = axis.rangemode == RangeMode::NonNegative;
    let ax_len = length;
    // don't allow padding to reduce the data to < 10% of the length
    let min_span = ax_len / 10.0;

    let mut mbest = 0.0;
    let mut minbest: Option<Pt> = None;
    let mut maxbest: Option<Pt> = None;

    for minpt in &min_array {
        for maxpt in &max_array {
            let dv = maxpt.val - minpt.val;
            if dv > 0.0 {
                let dp = ax_len - get_pad(minpt) - get_pad(maxpt);
                if dp > min_span {
                    if dv / dp > mbest {
                        minbest = Some(*minpt);
                        maxbest = Some(*maxpt);
                        mbest = dv / dp;
                    }
                } else if dv / ax_len > mbest {
                    // in case of padding longer than the axis
                    // at least include the unpadded data values.
                    minbest = Some(Pt::nopad(minpt.val));
                    maxbest = Some(Pt::nopad(maxpt.val));
                    mbest = dv / ax_len;
                }
            }
        }
    }

    let new_range = if minmin == maxmax {
        let lower = minmin - 1.0;
        let upper = minmin + 1.0;
        if to_zero {
            if minmin == 0.0 {
                [0.0, 1.0]
            } else {
                let arr = if minmin > 0.0 { &max_array } else { &min_array };
                let max_pad = arr.iter().fold(0.0, |prev, pt| js_max(prev, get_pad(pt)));
                let range_end = minmin / (1.0 - js_min(0.5, max_pad / ax_len));
                if minmin > 0.0 {
                    [0.0, range_end]
                } else {
                    [range_end, 0.0]
                }
            }
        } else if non_negative {
            [js_max(0.0, lower), js_max(1.0, upper)]
        } else {
            [lower, upper]
        }
    } else {
        let (Some(mut minb), Some(mut maxb)) = (minbest, maxbest) else {
            // plotly.js would throw here; it cannot happen with finite
            // extremes (the global min and max are always kept).
            return prev;
        };
        if to_zero {
            if minb.val >= 0.0 {
                minb = Pt::nopad(0.0);
            }
            if maxb.val <= 0.0 {
                maxb = Pt::nopad(0.0);
            }
        } else if non_negative {
            if minb.val - mbest * get_pad(&minb) < 0.0 {
                minb = Pt::nopad(0.0);
            }
            if maxb.val <= 0.0 {
                maxb = Pt::nopad(1.0);
            }
        }
        // in case it changed again...
        mbest = (maxb.val - minb.val) / (ax_len - get_pad(&minb) - get_pad(&maxb));
        [
            minb.val - mbest * get_pad(&minb),
            maxb.val + mbest * get_pad(&maxb),
        ]
    };

    let mut new_range = apply_autorange_options(new_range, &axis.autorangeoptions);

    // (`ax.limitRange()` here clamps the previous range, which is replaced;
    // `setScale` clamps the new one.)

    // maintain reversal
    if ax_reverse {
        new_range.reverse();
    }
    new_range
}

/// Port of autorange.js `hasValidMinAndMax`.
fn has_valid_min_and_max(min: Option<f64>, max: Option<f64>) -> bool {
    match (min, max) {
        (Some(a), Some(b)) => a < b,
        _ => true,
    }
}

/// Port of autorange.js `applyAutorangeOptions` (with
/// `applyAutorangeMinOptions` / `applyAutorangeMaxOptions`), before the
/// range is reversed.
fn apply_autorange_options(range: [f64; 2], o: &AutoRangeOptions) -> [f64; 2] {
    let [mut min, mut max] = range;
    if !o.include.is_empty() {
        let (mut l_min, mut l_max) = (min, max);
        for &v in &o.include {
            if l_min >= v {
                l_min = v;
                min = v;
            }
            if l_max <= v {
                l_max = v;
                max = v;
            }
        }
    }
    let min = match o.minallowed {
        Some(m) if has_valid_min_and_max(o.minallowed, o.maxallowed) => m,
        _ => match o.clipmin {
            Some(c) if has_valid_min_and_max(o.clipmin, o.clipmax) => js_max(min, c),
            _ => min,
        },
    };
    let max = match o.maxallowed {
        Some(m) if has_valid_min_and_max(o.minallowed, o.maxallowed) => m,
        _ => match o.clipmax {
            Some(c) if has_valid_min_and_max(o.clipmin, o.clipmax) => js_min(max, c),
            _ => max,
        },
    };
    [min, max]
}
