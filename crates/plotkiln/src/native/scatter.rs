//! Scatter traces on the native route: calc (calcdata and axis extremes)
//! and drawing (lines and markers), ported from src/traces/scatter.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.
//!
//! What is ported, for the traces the gate lets through (linear, date and
//! category axes; every `line.shape` and `line.simplify`; all marker
//! symbols with `-open` and `-dot`; per-point marker colours, opacities,
//! symbols and outlines; no fill, no text, no error bars, no colour
//! scales, `cliponaxis: true`):
//!
//! - src/traces/scatter/calc.js: `calc` (calcdata points), `calcMarkerSize`
//!   and `calcAxisExpansion`;
//! - src/plots/cartesian/autorange.js: `findExtremes` and `collapseArray`
//!   (the `ppad` and `padded` options scatter uses);
//! - src/traces/scatter/arrays_to_calcdata.js with src/lib/index.js
//!   `mergeArray` and `mergeArrayCastPositive` (per-point sizes, colours,
//!   opacities, outlines and symbols);
//! - src/traces/scatter/make_bubble_size_func.js `makeBubbleSizeFn`;
//! - src/traces/scatter/line_points.js `linePoints` (clustering, the
//!   `simplify: false` and shape cases, and off-screen clipping for every
//!   shape) and src/lib/geometry2d.js `segmentsIntersect`;
//! - src/components/drawing/index.js `steps`, `smoothopen` and
//!   `smoothclosed` (step and spline paths);
//! - src/traces/scatter/plot.js `plot`/`plotOne`/`makePoints` (the trace
//!   group, its sub-groups and their paths) and style.js;
//! - src/components/drawing/index.js `translatePoint`, `singlePointStyle`
//!   (with open markers), `makePointStyleFns`, `lineGroupStyle`,
//!   `dashLine`, `dashStyle`; the symbols themselves are in
//!   [`super::symbols`];
//! - src/plots/cartesian/set_convert.js `l2p` (pixels rounded to 2
//!   decimals, as d3.round does).
//!
//! `line.backoff` is `0` or `'auto'` here; `'auto'` backs a line off only at
//! marker symbols with a backoff (arrows), which the gate refuses when lines
//! are drawn, so `applyBackoff` never moves a point and is not ported.

use crate::native::convert::make_calcdata;
use crate::native::draw::{num, Group, Node, Path, Style};
use crate::native::geom::{AxisGeom, Bound, Extremes};
use crate::native::jsnum::js_round;
use crate::native::model::{
    Axis, AxisType, Fill, GroupNorm, LineShape, MarkerSize, Orientation, PerPoint, Scatter,
    StackOpts, Trace,
};
use crate::native::symbols::{is_open, make_point_path};

/// `FP_SAFE` in src/constants/numerical.ts: `Number.MAX_VALUE * 1e-4`.
const FP_SAFE: f64 = f64::MAX * 1e-4;

/// `minTolerance` in src/traces/scatter/constants.ts.
const MIN_TOLERANCE: f64 = 0.2;

/// `toleranceGrowth` in src/traces/scatter/constants.ts.
const TOLERANCE_GROWTH: f64 = 10.0;

/// `maxScreensAway` in src/traces/scatter/constants.ts.
const MAX_SCREENS_AWAY: f64 = 20.0;

/// What `calc` keeps for drawing: the axis extremes (`ax._extremes`
/// contributions of this trace) and the calcdata the drawing needs.
#[derive(Clone, Debug, Default)]
pub struct TraceCalc {
    /// Extremes on the x axis.
    pub x: Extremes,
    /// Extremes on the y axis.
    pub y: Extremes,
    /// The calcdata points, `_length` long: `Some((x, y))` when both
    /// coordinates are numbers, `None` for a point plotly.js stores as
    /// `{x: BADNUM, y: BADNUM}` (a gap).
    pub points: Vec<Option<(f64, f64)>>,
    /// `d.ms` per point for a bubble trace (`marker.size` an array), as
    /// `mergeArrayCastPositive` sets it: `None` where plotly.js leaves it
    /// undefined (past the end of `marker.size`). Empty otherwise.
    pub ms: Vec<Option<f64>>,
    /// `trace.uid`. When not empty, the group's class is
    /// `trace scatter trace<uid>` as plotly.js writes it; plotly.js draws
    /// it from `Lib.randstr`, so the figure code that knows the random
    /// sequence fills it in.
    pub uid: String,
    /// `d.gap` per point of a stacked trace (blank points cross-trace calc
    /// inserted, and positions without a size); empty for other traces.
    pub gaps: Vec<bool>,
    /// A stacked trace's calcdata between calc and cross-trace calc.
    pub(crate) stack_cd: Option<Vec<StackPt>>,
}

/// One calcdata point of a stacked trace: its position, size `s`,
/// original index `i` and `gap` flag (src/traces/scatter/calc.js and
/// cross_trace_calc.js); `val` is the stacked (and normalised) size.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StackPt {
    pos: f64,
    s: f64,
    i: Option<usize>,
    gap: bool,
    val: f64,
}

/// What calc needs to know about the other traces.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CalcCtx<'a> {
    /// The trace is the first of its `firstScatterGroup` (subplot, type and
    /// stack group) that calc ran on (`fullLayout._firstScatter`).
    pub first_scatter: bool,
    /// The stack group's options when the trace stacks: `getStackOpts`,
    /// which needs a linear size axis.
    pub stack: Option<&'a StackOpts>,
}

/// Port of `Lib.constrain` (src/lib/index.js), NaN as JavaScript has it.
fn constrain(v: f64, v0: f64, v1: f64) -> f64 {
    if v0 > v1 {
        js_max(v1, js_min(v0, v))
    } else {
        js_max(v0, js_min(v1, v))
    }
}

/// JavaScript truthiness of a number.
fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

/// JavaScript `a || b` for numbers.
fn or(a: f64, b: f64) -> f64 {
    if truthy(a) {
        a
    } else {
        b
    }
}

/// JavaScript `Math.max(a, b)`: NaN when either is NaN.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// JavaScript `Math.min(a, b)`: NaN when either is NaN.
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// fast-isnumeric for a number: finite.
fn is_numeric(x: f64) -> bool {
    x.is_finite()
}

// ---------------------------------------------------------------------------
// calc

/// `ppad` as `calcMarkerSize` returns it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ppad {
    /// One padding for every point.
    Scalar(f64),
    /// One padding per point (bubble charts).
    Array(Vec<f64>),
}

/// `getStackOpts` (src/traces/scatter/calc.js): the trace's stack group
/// options when it has one and the group's size axis is linear (stacking
/// needs a numeric axis; the native route has no log axes).
pub(crate) fn stack_opts<'a>(trace: &'a Scatter, xa: &Axis, ya: &Axis) -> Option<&'a StackOpts> {
    let st = trace.stack.as_ref()?;
    let size_axis = match st.orientation {
        Orientation::V => ya,
        Orientation::H => xa,
    };
    (size_axis.kind == AxisType::Linear).then_some(st)
}

/// Port of src/traces/scatter/calc.js `calc` for a trace with
/// `visible: true` and no periods: calcdata points, `calcMarkerSize`,
/// `calcAxisExpansion` and `arraysToCalcdata`'s `ms`. A stacked trace keeps
/// its sorted, gap-filled sizes for [`cross_trace_calc`], which sets its
/// points and extremes.
pub(crate) fn calc(trace: &Scatter, xa: &Axis, ya: &Axis, ctx: CalcCtx) -> TraceCalc {
    // `trace._length`: the defaults pass cut both columns to it.
    let serieslen = trace.len;
    let xv = make_calcdata(xa, &trace.x, serieslen);
    let yv = make_calcdata(ya, &trace.y, serieslen);
    let (x, y) = (&xv[..], &yv[..]);

    if let Some(st) = ctx.stack {
        return TraceCalc {
            stack_cd: Some(stack_calcdata(x, y, st)),
            ..TraceCalc::default()
        };
    }

    let ppad = calc_marker_size(trace, serieslen);
    let linear = [xa.kind == AxisType::Linear, ya.kind == AxisType::Linear];
    let (xe, ye) = calc_axis_expansion(
        trace,
        x,
        y,
        ppad,
        ctx.first_scatter,
        None,
        serieslen,
        linear,
    );

    let points = (0..serieslen)
        .map(|i| match (x[i], y[i]) {
            (Some(xv), Some(yv)) if is_numeric(xv) && is_numeric(yv) => Some((xv, yv)),
            _ => None,
        })
        .collect();

    // arrays_to_calcdata.js: `Lib.mergeArrayCastPositive(marker.size, cd, 'ms')`.
    let ms = match (&trace.marker_size, trace.mode.markers) {
        (MarkerSize::Array(a), true) => merge_array_cast_positive(a, serieslen),
        _ => Vec::new(),
    };

    TraceCalc {
        x: xe,
        y: ye,
        points,
        ms,
        ..TraceCalc::default()
    }
}

/// The stack branch of src/traces/scatter/calc.js `calc`: points with a
/// position and a size, gaps (a position without a size: size 0, or
/// interpolated with `stackgaps: 'interpolate'`), sorted by position then
/// index; positions that are not numbers are dropped.
fn stack_calcdata(x: &[Option<f64>], y: &[Option<f64>], st: &StackOpts) -> Vec<StackPt> {
    let is_v = st.orientation == Orientation::V;
    let interpolate = st.interpolate;
    let mut interpolate_gaps = false;
    let valid = |v: Option<f64>| v.filter(|v| is_numeric(*v));
    let mut cd = Vec::with_capacity(x.len());
    for i in 0..x.len() {
        let (xv, yv) = (valid(x[i]), valid(y[i]));
        let (pos, size) = if is_v { (xv, yv) } else { (yv, xv) };
        let Some(pos) = pos else {
            // `cdi[xAttr] = cdi[yAttr] = BADNUM`: removed below.
            continue;
        };
        let (s, gap) = match (xv, yv) {
            (Some(_), Some(_)) => (size.unwrap_or(f64::NAN), false),
            _ if interpolate => {
                interpolate_gaps = true;
                (f64::NAN, true)
            }
            _ => (0.0, true),
        };
        cd.push(StackPt {
            pos,
            s,
            i: Some(i),
            gap,
            val: f64::NAN,
        });
    }
    // `Lib.sort(cd, (a, b) => (a[posAttr] - b[posAttr]) || (a.i - b.i))`
    cd.sort_by(|a, b| {
        a.pos
            .partial_cmp(&b.pos)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.i.cmp(&b.i))
    });
    if interpolate_gaps && !cd.is_empty() {
        let n = cd.len();
        // first fill the beginning with constant from the first point
        let mut i = 0;
        while i < n - 1 && cd[i].gap {
            i += 1;
        }
        let mut vali = cd[i].s;
        if !truthy(vali) {
            vali = 0.0;
            cd[i].s = 0.0;
        }
        for p in cd.iter_mut().take(i) {
            p.s = vali;
        }
        // then fill the end with constant from the last point
        let mut k = n - 1;
        while k > i && cd[k].gap {
            k -= 1;
        }
        vali = cd[k].s;
        for p in cd.iter_mut().skip(k + 1) {
            p.s = vali;
        }
        // now interpolate internal gaps linearly
        while i < k {
            i += 1;
            if cd[i].gap {
                let mut j = i + 1;
                while cd[j].gap {
                    j += 1;
                }
                let pos0 = cd[i - 1].pos;
                let size0 = cd[i - 1].s;
                let m = (cd[j].s - size0) / (cd[j].pos - pos0);
                while i < j {
                    cd[i].s = size0 + (cd[i].pos - pos0) * m;
                    i += 1;
                }
            }
        }
    }
    cd
}

/// Port of src/traces/scatter/cross_trace_calc.js `crossTraceCalc` for the
/// one subplot (`scattermode` is `'overlay'`): every stack group's traces
/// get the union of their positions (blank points where a trace has none,
/// `insertBlank`), their sizes stacked and normalised (`groupnorm`), and
/// their axis extremes. `stacked` lists the traces calc kept stack
/// calcdata for, with their stack options, in `data` order; `first` is
/// `firstScatter` per trace.
pub(crate) fn cross_trace_calc(
    traces: &[Trace],
    calcs: &mut [Option<TraceCalc>],
    stacked: &[(usize, &StackOpts)],
    first: &[bool],
    linear: [bool; 2],
) {
    // `for(var stackGroup in subplotStackOpts)`: groups are independent.
    let mut names: Vec<&str> = Vec::new();
    for (_, st) in stacked {
        if !names.contains(&st.group.as_str()) {
            names.push(&st.group);
        }
    }
    for name in names {
        let members: Vec<(usize, &StackOpts)> = stacked
            .iter()
            .filter(|(_, st)| st.group == name)
            .map(|(i, st)| (*i, *st))
            .collect();
        let opts = members[0].1;
        stack_group(traces, calcs, &members, opts, first, linear);
    }
}

/// One stack group of [`cross_trace_calc`].
fn stack_group(
    traces: &[Trace],
    calcs: &mut [Option<TraceCalc>],
    members: &[(usize, &StackOpts)],
    opts: &StackOpts,
    first: &[bool],
    linear: [bool; 2],
) {
    let interpolate = opts.interpolate;
    let is_v = opts.orientation == Orientation::V;
    let mut cds: Vec<Vec<StackPt>> = members
        .iter()
        .map(|(i, _)| {
            calcs[*i]
                .as_mut()
                .and_then(|c| c.stack_cd.take())
                .unwrap_or_default()
        })
        .collect();
    let n = cds.len();
    let mut has_any_blanks = vec![false; n];

    // Collect the complete set of all positions across all traces.
    let mut all: Vec<f64> = cds[0].iter().map(|p| p.pos).collect();
    for i in 1..n {
        let (mut j, mut k) = (0usize, 0usize);
        while j < cds[i].len() {
            let posj = cds[i][j].pos;
            // the current trace is missing a position from earlier traces
            while k < all.len() && posj > all[k] {
                insert_blank(&mut cds[i], j, all[k], interpolate);
                has_any_blanks[i] = true;
                j += 1;
                k += 1;
            }
            if all.get(k) != Some(&posj) {
                // earlier traces are missing a position from this one
                for (i2, cd2) in cds.iter_mut().enumerate().take(i) {
                    insert_blank(cd2, k, posj, interpolate);
                    has_any_blanks[i2] = true;
                }
                all.insert(k, posj);
            }
            k += 1;
            j += 1;
        }
        while k < all.len() {
            insert_blank(&mut cds[i], j, all[k], interpolate);
            has_any_blanks[i] = true;
            j += 1;
            k += 1;
        }
    }
    let serieslen = all.len();

    // stack (and normalize)
    for j in 0..cds[0].len() {
        let mut sumj = cds[0][j].s;
        cds[0][j].val = sumj;
        for cd in cds.iter_mut().skip(1) {
            sumj += cd[j].s;
            cd[j].val = sumj;
        }
        if opts.groupnorm != GroupNorm::None {
            let norm = if opts.groupnorm == GroupNorm::Fraction {
                sumj
            } else {
                sumj / 100.0
            };
            let norm = or(norm, 1.0);
            for cd in cds.iter_mut() {
                cd[j].val /= norm;
            }
        }
    }

    // autorange
    for (m, cd) in cds.into_iter().enumerate() {
        let idx = members[m].0;
        let trace = traces[idx]
            .as_scatter()
            .expect("a stacked trace is a scatter trace");
        let mut ppad = calc_marker_size(trace, trace.len);
        if let (Some(Ppad::Scalar(p)), true) = (&ppad, has_any_blanks[m]) {
            let p = *p;
            ppad = Some(Ppad::Array(
                cd.iter().map(|q| if q.gap { 0.0 } else { p }).collect(),
            ));
        }
        let (pos, val): (Vec<Option<f64>>, Vec<Option<f64>>) =
            cd.iter().map(|q| (Some(q.pos), Some(q.val))).unzip();
        let (x, y) = if is_v { (pos, val) } else { (val, pos) };
        // `trace._length`: the stack's length, except on the group's first
        // trace, whose `_length` cross-trace calc never changes.
        let len = if m == 0 { trace.len } else { serieslen };
        let (xe, ye) = calc_axis_expansion(
            trace,
            &x,
            &y,
            ppad,
            first[idx],
            Some(opts.orientation),
            len,
            linear,
        );
        let c = calcs[idx].as_mut().expect("a stacked trace has a calc");
        c.x = xe;
        c.y = ye;
        c.points = x
            .iter()
            .zip(&y)
            .map(|(a, b)| Some((a.unwrap(), b.unwrap())))
            .collect();
        c.gaps = cd.iter().map(|q| q.gap).collect();
    }
}

/// Port of cross_trace_calc.js `insertBlank`: a blank point at `index`.
/// One at the same position as the point before it copies that point (it
/// is ambiguous which of the two is real); otherwise its size is 0, or
/// interpolated.
fn insert_blank(cd: &mut Vec<StackPt>, index: usize, position: f64, interpolate: bool) {
    cd.insert(
        index,
        StackPt {
            pos: position,
            s: 0.0,
            i: None,
            gap: true,
            val: f64::NAN,
        },
    );
    if index > 0 && position == cd[index - 1].pos {
        let prev = cd[index - 1];
        let e = &mut cd[index];
        e.s = prev.s;
        e.i = prev.i;
        e.gap = prev.gap;
    } else if interpolate {
        cd[index].s = get_interp(cd, index, position);
    }
}

/// Port of cross_trace_calc.js `getInterp`.
fn get_interp(cd: &[StackPt], index: usize, position: f64) -> f64 {
    let pt0 = index.checked_sub(1).map(|k| cd[k]);
    let pt1 = cd.get(index + 1).copied();
    match (pt0, pt1) {
        (Some(p0), None) => p0.s,
        (None, Some(p1)) => p1.s,
        (Some(p0), Some(p1)) => p0.s + (p1.s - p0.s) * (position - p0.pos) / (p1.pos - p0.pos),
        (None, None) => 0.0,
    }
}

/// Port of src/lib/index.js `mergeArrayCastPositive` into a fresh
/// calcdata array of `len` points: `+v` when finite and positive, else 0,
/// for the first `min(array length, len)` points; the rest stay undefined.
///
/// `MarkerSize::Array` keeps `None` for entries that were not numbers; for
/// those `+v` is 0 (`null`, `''`) or NaN (other strings), both cast to 0.
fn merge_array_cast_positive(a: &[Option<f64>], len: usize) -> Vec<Option<f64>> {
    let imax = a.len().min(len);
    let mut out = vec![None; len];
    for i in 0..imax {
        let w = a[i].unwrap_or(0.0);
        out[i] = Some(if !w.is_finite() {
            0.0
        } else if w > 0.0 {
            w
        } else {
            0.0
        });
    }
    out
}

/// Port of src/traces/scatter/calc.js `calcMarkerSize`: the pixel padding
/// each marker needs (`None` without markers).
fn calc_marker_size(trace: &Scatter, serieslen: usize) -> Option<Ppad> {
    if !trace.mode.markers {
        return None;
    }
    // `1.6 * (trace.marker.sizeref || 1)`
    let sizeref = 1.6 * or(trace.marker_sizeref, 1.0);
    let area = trace.marker_sizemode_area;
    // `(v || 0)` turns BADNUM (undefined) and NaN into 0.
    let marker_trans = |v: Option<f64>| -> f64 {
        let v = or(v.unwrap_or(f64::NAN), 0.0);
        if area {
            js_max((v / sizeref).sqrt(), 3.0)
        } else {
            js_max(v / sizeref, 3.0)
        }
    };
    match &trace.marker_size {
        // `ax.makeCalcdata(trace.marker, 'size')` on a linear axis:
        // `cleanNumber` per entry, `marker.size.length` long.
        MarkerSize::Array(s) => Some(Ppad::Array(
            (0..serieslen)
                .map(|i| marker_trans(s.get(i).copied().flatten()))
                .collect(),
        )),
        MarkerSize::Scalar(v) => Some(Ppad::Scalar(marker_trans(Some(*v)))),
    }
}

/// Options of `findExtremes` that scatter sets.
pub(crate) struct ExtremeOpts {
    /// `padded`.
    pub padded: bool,
    /// `ppad`.
    pub ppad: Option<Ppad>,
    /// `tozero` (fills to zero and stacks; bars set it for their size
    /// axis).
    pub tozero: bool,
}

/// Port of src/traces/scatter/calc.js `calcAxisExpansion` for a trace with
/// no text and no error bars. `serieslen` is `trace._length`, which only
/// decides whether the trace is open-ended (`x` and `y` may be longer or
/// shorter on the first trace of a stack). `linear` says whether the x and
/// y axes are linear: plotly.js's `findExtremes` honours `tozero` only there
/// (autorange.js: `opts.tozero && (ax.type === 'linear' || ax.type === '-')`).
#[allow(clippy::too_many_arguments)]
fn calc_axis_expansion(
    trace: &Scatter,
    x: &[Option<f64>],
    y: &[Option<f64>],
    ppad: Option<Ppad>,
    first_scatter: bool,
    stack_orientation: Option<Orientation>,
    serieslen: usize,
    linear: [bool; 2],
) -> (Extremes, Extremes) {
    // `if(ppad) xOptions.ppad = yOptions.ppad = ppad;`
    let ppad = match ppad {
        Some(Ppad::Scalar(v)) if !truthy(v) => None,
        p => p,
    };
    let mut x_opts = ExtremeOpts {
        padded: true,
        ppad: ppad.clone(),
        tozero: false,
    };
    let mut y_opts = ExtremeOpts {
        padded: true,
        ppad,
        tozero: false,
    };
    let fill = trace.fill;
    // `x[0] !== x[serieslen - 1]`: undefined past the end of the array.
    // (BADNUM and a missing entry are both `undefined` there.)
    let differs = |a: &[Option<f64>]| match serieslen.checked_sub(1) {
        Some(last) => a.first().copied().flatten() != a.get(last).copied().flatten(),
        None => false,
    };
    let open_ended = serieslen < 2 || differs(x) || differs(y);

    if open_ended
        && (fill == Fill::ToZeroX
            || (fill == Fill::ToNextX
                && (first_scatter || stack_orientation == Some(Orientation::H))))
    {
        // include zero (tight) and extremes (padded) if fill to zero
        x_opts.tozero = true;
    } else if fill == Fill::ToNextY || fill == Fill::ToZeroY || !trace.mode.markers {
        // no error bars or text: x is tight for a fill to y or without
        // markers
        x_opts.padded = false;
        x_opts.ppad = Some(Ppad::Scalar(0.0));
    }

    if open_ended
        && (fill == Fill::ToZeroY
            || (fill == Fill::ToNextY
                && (first_scatter || stack_orientation == Some(Orientation::V))))
    {
        y_opts.tozero = true;
    } else if fill == Fill::ToNextX || fill == Fill::ToZeroX {
        // tight y: any x fill
        y_opts.padded = false;
    }
    x_opts.tozero &= linear[0];
    y_opts.tozero &= linear[1];
    (find_extremes(x, &x_opts), find_extremes(y, &y_opts))
}

/// Port of src/plots/cartesian/autorange.js `findExtremes` for a linear
/// axis with the options scatter passes (`padded`, symmetric `ppad`,
/// `tozero`; no `vpad`). Symmetric padding makes the result independent of
/// the sign of `ax._m`, so no axis is needed.
pub(crate) fn find_extremes(data: &[Option<f64>], opts: &ExtremeOpts) -> Extremes {
    let mut min_array: Vec<Bound> = Vec::new();
    let mut max_array: Vec<Bound> = Vec::new();
    let extrapad = opts.padded;
    let tozero = opts.tozero;

    // makePadAccessor: `Math.max(Number(item || 0), 0)`.
    let pad_of = |v: f64| js_max(or(v, 0.0), 0.0);
    let ppad = |i: usize| -> f64 {
        match &opts.ppad {
            None => 0.0,
            Some(Ppad::Scalar(v)) => pad_of(*v),
            Some(Ppad::Array(a)) => pad_of(a.get(i).copied().unwrap_or(0.0)),
        }
    };
    let has_array_option = matches!(opts.ppad, Some(Ppad::Array(_)));

    let reduced: Vec<Option<f64>>;
    let data: &[Option<f64>] = if !has_array_option {
        // Only the extreme data points matter.
        let mut vmin = f64::INFINITY;
        let mut vmax = f64::NEG_INFINITY;
        for v in data.iter().flatten() {
            if *v < vmin && *v > -FP_SAFE {
                vmin = *v;
            }
            if *v > vmax && *v < FP_SAFE {
                vmax = *v;
            }
        }
        reduced = vec![Some(vmin), Some(vmax)];
        &reduced
    } else {
        data
    };
    let len = data.len();

    let mut add_item = |i: usize| {
        let Some(di) = data[i] else { return };
        if !is_numeric(di) {
            return;
        }
        let ppadiplus = ppad(i);
        let ppadiminus = ppad(i);
        // `vmin = di - vpadminus(i)` with no vpad; `ax.c2l` is the identity.
        let mut dmin = di - 0.0;
        let mut dmax = di + 0.0;
        if tozero {
            dmin = js_min(0.0, dmin);
            dmax = js_max(0.0, dmax);
        }
        if good_number(dmin) {
            collapse_array(
                &mut min_array,
                dmin,
                ppadiminus,
                tozero,
                extrapad,
                |a, b| a <= b,
            );
        }
        if good_number(dmax) {
            collapse_array(&mut max_array, dmax, ppadiplus, tozero, extrapad, |a, b| {
                a >= b
            });
        }
    };

    // A few points at both ends first, then the middle.
    let i_max = len.min(6);
    for i in 0..i_max {
        add_item(i);
    }
    for i in (i_max..len).rev() {
        add_item(i);
    }

    Extremes {
        min: min_array,
        max: max_array,
    }
}

/// Port of src/plots/cartesian/autorange.js `goodNumber`.
fn good_number(v: f64) -> bool {
    is_numeric(v) && v.abs() < FP_SAFE
}

/// Port of src/plots/cartesian/autorange.js `collapseArray`
/// (`collapseMinArray` with `<=`, `collapseMaxArray` with `>=`).
fn collapse_array(
    array: &mut Vec<Bound>,
    new_val: f64,
    new_pad: f64,
    tozero: bool,
    extrapad: bool,
    at_least_as_extreme: impl Fn(f64, f64) -> bool,
) {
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

// ---------------------------------------------------------------------------
// drawing

/// Port of src/plots/cartesian/set_convert.js `l2p` (= `c2p` on a linear
/// axis): `d3.round(ax._b + ax._m * v, 2)`; `None` is BADNUM.
pub(crate) fn c2p(ax: &AxisGeom, v: f64) -> Option<f64> {
    if !is_numeric(v) {
        return None;
    }
    Some(js_round((ax.b + ax.m * v) * 100.0) / 100.0)
}

/// One trace of the scatter layer: a trace with `visible: true` and
/// points (what `getModuleCalcData` passes to the scatter module), its
/// index in `data` and its calc.
#[derive(Clone, Copy, Debug)]
pub struct LayerTrace<'a> {
    /// `trace.index`.
    pub index: usize,
    /// The trace.
    pub trace: &'a Scatter,
    /// Its calc.
    pub calc: &'a TraceCalc,
}

/// A trace's fill as plot.js leaves it: no `js-fill` path's `d` set, a
/// cleared fill (`M0,0Z`) or a fill path, with the style its datum gives.
#[derive(Clone, Debug)]
struct FillPath {
    d: String,
    style: String,
}

/// Draws the scatter layer of one subplot: the `<g class="trace scatter">`
/// groups in plot-area coordinates (the caller wraps them in the subplot's
/// translated, clipped group), in the order plotly.js leaves them.
///
/// Port of src/traces/scatter/plot.js `plot` for a static plot:
/// link_traces.js `linkTraces` (stack groups and fills to the next trace
/// kept together, which may reorder the groups), `createFills`, `plotOne`
/// for each trace with `makePoints`, then style.js `style`.
pub fn draw_layer(items: &[LayerTrace<'_>], xa: &AxisGeom, ya: &AxisGeom) -> Vec<Node> {
    let order = link_order(items);
    let n = items.len();
    // linkTraces: `_prevtrace`, `_nexttrace` and `_ownfill`, by position in
    // `items`.
    let mut prev: Vec<Option<usize>> = vec![None; n];
    let mut next: Vec<Option<usize>> = vec![None; n];
    let mut own: Vec<bool> = vec![false; n];
    let mut prevtraces: Vec<(&str, usize)> = Vec::new();
    for &k in &order {
        let t = items[k].trace;
        let group = stack_group_name(t);
        if t.fill.linked() {
            let p = prevtraces
                .iter()
                .rev()
                .find(|(g, _)| *g == group)
                .map(|x| x.1);
            prev[k] = p;
            if let Some(p) = p {
                next[p] = Some(k);
            }
        }
        own[k] = match t.fill {
            Fill::None => false,
            Fill::ToZeroX | Fill::ToZeroY | Fill::ToSelf => true,
            Fill::ToNextX | Fill::ToNextY | Fill::ToNext => prev[k].is_none(),
        };
        prevtraces.push((group, k));
    }

    // plotOne for each trace in the sorted order: a trace fills its own
    // `_ownFill`, or the `_nextFill` of the trace it links to.
    let mut own_fill: Vec<Option<FillPath>> = vec![None; n];
    let mut next_fill: Vec<Option<FillPath>> = vec![None; n];
    let mut prev_revpath: Vec<Option<String>> = vec![None; n];
    let mut lines: Vec<Vec<Node>> = vec![Vec::new(); n];
    for &k in &order {
        let it = items[k];
        let trace = it.trace;
        // `prevtrace._prevRevpath || ''`
        let prev_rev = prev[k]
            .and_then(|p| prev_revpath[p].clone())
            .unwrap_or_default();
        let tonext = prev[k].is_some();
        // `ownFillDir`: the last letter of `trace.fill`, for every fill,
        // `tonext*` included; it decides how gaps join below.
        let own_dir = trace.fill.dir();
        // `singleFillStyle` on a drawn fill, then the style.js pass over
        // every js-fill: `stroke-width: 0`, then the fill (already set)
        // when the path's datum is calcdata.
        let drawn = || {
            Style::new()
                .fill(&trace.fillcolor)
                .prop("stroke-width", FILL_STROKE_WIDTH)
                .build()
        };
        let cleared = || {
            Style::new()
                .prop("stroke-width", FILL_STROKE_WIDTH)
                .fill(&trace.fillcolor)
                .build()
        };

        let mut segments = Vec::new();
        let (mut fullpath, mut revpath) = (String::new(), String::new());
        if trace.mode.lines || trace.fill != Fill::None {
            segments = line_points(
                &it.calc.points,
                xa,
                ya,
                &LineOpts {
                    connect_gaps: trace.connectgaps,
                    // `Math.max(line.width || 1, 3) / 4`, with `line.width`
                    // undefined when the trace has no lines.
                    base_tolerance: if trace.mode.lines {
                        js_max(or(trace.line_width, 1.0), 3.0) / 4.0
                    } else {
                        0.75
                    },
                    shape: trace.line_shape,
                    simplify: trace.line_simplify,
                    backoff: trace.line_backoff,
                    fill: trace.fill != Fill::None,
                },
            );
            let rev_shape = match trace.line_shape {
                LineShape::Hv => LineShape::Vh,
                LineShape::Vh => LineShape::Hv,
                s => s,
            };
            let line_style = line_group_style(trace);
            for seg in &segments {
                let thispath = line_path(trace.line_shape, trace.line_smoothing, seg);
                let reversed: Vec<Pt> = seg.iter().rev().copied().collect();
                let thisrev = line_path(rev_shape, trace.line_smoothing, &reversed);
                if fullpath.is_empty() {
                    fullpath = thispath.clone();
                    revpath = thisrev;
                } else if own_dir.is_some() {
                    // for fills with fill direction: ignore gaps
                    fullpath += &format!("L{}", &thispath[1..]);
                    revpath = format!("{thisrev}L{}", &revpath[1..]);
                } else {
                    fullpath += &format!("Z{thispath}");
                    revpath = format!("{thisrev}Z{revpath}");
                }
                if trace.mode.lines {
                    lines[k].push(Node::Path(Path {
                        transform_last: false,
                        class: "js-line".into(),
                        d: thispath,
                        translate: None,
                        style: line_style.clone(),
                    }));
                }
            }
        }

        let clear = "M0,0Z".to_string();
        if !segments.is_empty() {
            if own[k] {
                let d = if let Some(dir) = own_dir {
                    // fill to zero: the trace path, joined at both ends to
                    // the axis
                    let first = segments[0][0];
                    let last_seg = &segments[segments.len() - 1];
                    let last = last_seg[last_seg.len() - 1];
                    let (mut p0, mut p1) = ((first.x, first.y), (last.x, last.y));
                    if dir == 'y' {
                        let z = c2p(ya, 0.0).unwrap_or(f64::NAN);
                        p0.1 = z;
                        p1.1 = z;
                    } else {
                        let z = c2p(xa, 0.0).unwrap_or(f64::NAN);
                        p0.0 = z;
                        p1.0 = z;
                    }
                    format!(
                        "M{}L{}L{}",
                        pair(p1.0, p1.1),
                        pair(p0.0, p0.1),
                        &fullpath[1..]
                    )
                } else {
                    // fill to self: join the path to itself
                    format!("{fullpath}Z")
                };
                own_fill[k] = Some(FillPath { d, style: drawn() });
            } else if tonext {
                let p = prev[k].expect("tonext has a previous trace");
                next_fill[p] = Some(if !fullpath.is_empty() && !prev_rev.is_empty() {
                    let d = if trace.fill == Fill::ToNext {
                        format!("{fullpath}Z{prev_rev}Z")
                    } else {
                        format!("{fullpath}L{}Z", &prev_rev[1..])
                    };
                    FillPath { d, style: drawn() }
                } else {
                    FillPath {
                        d: clear.clone(),
                        style: cleared(),
                    }
                });
            }
            prev_revpath[k] = Some(revpath);
        } else {
            if own[k] {
                // The path keeps the `<g>`'s string datum, so style.js only
                // sets the stroke width.
                own_fill[k] = Some(FillPath {
                    d: clear.clone(),
                    style: Style::new().prop("stroke-width", FILL_STROKE_WIDTH).build(),
                });
            } else if tonext {
                let p = prev[k].expect("tonext has a previous trace");
                next_fill[p] = Some(FillPath {
                    d: clear.clone(),
                    style: cleared(),
                });
            }
            prev_revpath[k] = None;
        }
    }

    order
        .iter()
        .map(|&k| {
            let it = items[k];
            let mut fills = Vec::new();
            // `fillData`: '_ownFill' then '_nextFill', each a `<g>` holding
            // its `path.js-fill` (one whose `d` was never set is removed).
            for (has, fp) in [(own[k], &own_fill[k]), (next[k].is_some(), &next_fill[k])] {
                if !has {
                    continue;
                }
                let children = fp
                    .iter()
                    .map(|f| {
                        Node::Path(Path {
                            transform_last: false,
                            class: "js-fill".into(),
                            d: f.d.clone(),
                            translate: None,
                            style: f.style.clone(),
                        })
                    })
                    .collect();
                fills.push(Node::Group(Group::new("", children)));
            }
            trace_group(it, fills, std::mem::take(&mut lines[k]), xa, ya)
        })
        .collect()
}

/// `stroke-width` of a `js-fill` path: d3 sets the number 0, which the
/// fallback's DOM writes as `0` (a browser's CSSOM would write `0px`; the
/// same picture).
const FILL_STROKE_WIDTH: &str = "0";

/// `trace.stackgroup || ''`.
fn stack_group_name(t: &Scatter) -> &str {
    t.stack.as_ref().map_or("", |s| s.group.as_str())
}

/// The order link_traces.js `linkTraces` leaves the traces in: each trace
/// gets a group index (its stack group's, the previous unstacked group's
/// for a fill to the next trace, or a new one), and when the indices are
/// out of order the traces are sorted by group index, then `data` index.
fn link_order(items: &[LayerTrace<'_>]) -> Vec<usize> {
    let mut group_indices: Vec<(&str, usize)> = Vec::new();
    let mut needs_sort = false;
    let mut prev_group_index: Option<usize> = None;
    let mut next_group_index = 0;
    let mut prev_unstacked: Option<usize> = None;
    let mut gi = Vec::with_capacity(items.len());
    for it in items {
        let group = stack_group_name(it.trace);
        let group_index = if !group.is_empty() {
            match group_indices.iter().find(|(g, _)| *g == group) {
                Some((_, i)) => *i,
                None => {
                    group_indices.push((group, next_group_index));
                    next_group_index += 1;
                    next_group_index - 1
                }
            }
        } else if let (true, Some(p)) = (it.trace.fill.linked(), prev_unstacked) {
            p
        } else {
            prev_unstacked = Some(next_group_index);
            next_group_index += 1;
            next_group_index - 1
        };
        if prev_group_index.is_some_and(|p| group_index < p) {
            needs_sort = true;
        }
        prev_group_index = Some(group_index);
        gi.push(group_index);
    }
    let mut order: Vec<usize> = (0..items.len()).collect();
    if needs_sort {
        order.sort_by_key(|&k| (gi[k], items[k].index));
    }
    order
}

/// One trace's `<g class="trace scatter">`: its fills, lines and markers
/// (`makePoints`), styled as style.js leaves them.
fn trace_group(
    it: LayerTrace<'_>,
    fills: Vec<Node>,
    lines: Vec<Node>,
    xa: &AxisGeom,
    ya: &AxisGeom,
) -> Node {
    let (trace, calc) = (it.trace, it.calc);
    let class = if calc.uid.is_empty() {
        "trace scatter".to_string()
    } else {
        format!("trace scatter trace{}", calc.uid)
    };

    let mut points = Vec::new();
    if trace.mode.markers {
        // A stack that interpolates its gaps draws no markers at the
        // points it made up (`gapFilter`).
        let gap_filter = trace.stack.as_ref().is_some_and(|s| s.interpolate);
        let bubble = matches!(trace.marker_size, MarkerSize::Array(_));
        for (i, p) in calc.points.iter().enumerate() {
            if gap_filter && calc.gaps.get(i).copied().unwrap_or(false) {
                continue;
            }
            // translatePoint: a point with no pixel position is removed.
            let Some((x, y)) = p else { continue };
            let (Some(px), Some(py)) = (c2p(xa, *x), c2p(ya, *y)) else {
                continue;
            };
            if !is_numeric(px) || !is_numeric(py) {
                continue;
            }
            let r = if bubble {
                bubble_size(trace, calc.ms.get(i).copied().flatten())
            } else {
                // `(marker.size || 6) / 2`
                let size = match trace.marker_size {
                    MarkerSize::Scalar(s) => s,
                    MarkerSize::Array(_) => f64::NAN,
                };
                or(size, 6.0) / 2.0
            };
            let look = point_look(trace, i);
            points.push(Node::Path(Path {
                transform_last: false,
                class: "point".into(),
                d: make_point_path(look.symbol, r),
                translate: str_translate(px, py),
                style: single_point_style(&look),
            }));
        }
    }

    let children = vec![
        Node::Group(Group::new("fills", fills)),
        Node::Group(Group::new("errorbars", Vec::new())),
        Node::Group(Group::new("lines", lines)),
        Node::Group(Group::new("points", points)),
        Node::Group(Group::new("text", Vec::new())),
    ];
    Node::Group(Group {
        class,
        translate: None,
        clip: None,
        crisp: false,
        // `.style('stroke-miterlimit', 2)` on enter, then
        // `.style('opacity', trace.opacity)`.
        style: Style::new()
            .prop("stroke-miterlimit", "2")
            .opacity_opt(trace.opacity)
            .build(),
        children,
    })
}

/// `Lib.strTranslate(x, y)` as a path's `transform`: none when both are 0.
fn str_translate(x: f64, y: f64) -> Option<(f64, f64)> {
    if truthy(x) || truthy(y) {
        Some((x, y))
    } else {
        None
    }
}

/// `pathfn` of plot.js for a line shape: `Drawing.steps` for the step
/// shapes, `smoothopen` (or `smoothclosed` when the first and last points
/// are the same) for the spline, `'M' + pts.join('L')` otherwise.
fn line_path(shape: LineShape, smoothing: f64, pts: &[Pt]) -> String {
    match shape {
        LineShape::Linear => path_linear(pts),
        LineShape::Spline => {
            let last = pts[pts.len() - 1];
            if pts.len() > 1 && pts[0].x == last.x && pts[0].y == last.y {
                smooth_closed(&pts[1..], smoothing)
            } else {
                smooth_open(pts, smoothing)
            }
        }
        _ => steps(shape, pts),
    }
}

/// `d3.round(p, 2)`.
fn round2(p: f64) -> f64 {
    js_round(p * 100.0) / 100.0
}

/// A point as JavaScript prints `[x, y]`.
fn pair(x: f64, y: f64) -> String {
    format!("{},{}", num(x), num(y))
}

/// Port of src/components/drawing/index.js `steps(shape)` applied to the
/// points. `applyBackoff` on the last point moves nothing here (see the
/// module notes).
fn steps(shape: LineShape, pts: &[Pt]) -> String {
    let r = |v: f64| num(round2(v));
    let mut path = format!("M{},{}", r(pts[0].x), r(pts[0].y));
    for w in pts.windows(2) {
        let (p0, p1) = (w[0], w[1]);
        match shape {
            LineShape::Hv => path += &format!("H{}V{}", r(p1.x), r(p1.y)),
            LineShape::Vh => path += &format!("V{}H{}", r(p1.y), r(p1.x)),
            LineShape::Hvh => {
                path += &format!("H{}V{}H{}", r((p0.x + p1.x) / 2.0), r(p1.y), r(p1.x))
            }
            LineShape::Vhv => {
                path += &format!("V{}H{}V{}", r((p0.y + p1.y) / 2.0), r(p1.x), r(p1.y))
            }
            // STEPLINEAR
            _ => path += &format!("L{},{}", r(p1.x), r(p1.y)),
        }
    }
    path
}

/// `CatmullRomExp` in src/components/drawing/index.js.
const CATMULL_ROM_EXP: f64 = 0.5;

/// Port of src/components/drawing/index.js `makeTangent`: the two control
/// points around `this`, rounded to 2 decimals.
fn make_tangent(prev: Pt, this: Pt, next: Pt, smoothness: f64) -> [(f64, f64); 2] {
    let d1x = prev.x - this.x;
    let d1y = prev.y - this.y;
    let d2x = next.x - this.x;
    let d2y = next.y - this.y;
    let d1a = (d1x * d1x + d1y * d1y).powf(CATMULL_ROM_EXP / 2.0);
    let d2a = (d2x * d2x + d2y * d2y).powf(CATMULL_ROM_EXP / 2.0);
    let numx = (d2a * d2a * d1x - d1a * d1a * d2x) * smoothness;
    let numy = (d2a * d2a * d1y - d1a * d1a * d2y) * smoothness;
    let denom1 = 3.0 * d2a * (d1a + d2a);
    let denom2 = 3.0 * d1a * (d1a + d2a);
    // `denom && num / denom`: 0 (or NaN) when the denominator is falsy.
    let q = |n: f64, d: f64| if truthy(d) { n / d } else { d };
    [
        (
            round2(this.x + q(numx, denom1)),
            round2(this.y + q(numy, denom1)),
        ),
        (
            round2(this.x - q(numx, denom2)),
            round2(this.y - q(numy, denom2)),
        ),
    ]
}

/// Port of src/components/drawing/index.js `smoothopen`.
fn smooth_open(pts: &[Pt], smoothness: f64) -> String {
    if pts.len() < 3 {
        return path_linear(pts);
    }
    let n = pts.len();
    let tangents: Vec<_> = (1..n - 1)
        .map(|i| make_tangent(pts[i - 1], pts[i], pts[i + 1], smoothness))
        .collect();
    let p = |pt: Pt| pair(pt.x, pt.y);
    let t = |c: (f64, f64)| pair(c.0, c.1);
    let mut path = format!("M{}Q{} {}", p(pts[0]), t(tangents[0][0]), p(pts[1]));
    for i in 2..n - 1 {
        path += &format!(
            "C{} {} {}",
            t(tangents[i - 2][1]),
            t(tangents[i - 1][0]),
            p(pts[i])
        );
    }
    path += &format!("Q{} {}", t(tangents[n - 3][1]), p(pts[n - 1]));
    path
}

/// Port of src/components/drawing/index.js `smoothclosed`.
fn smooth_closed(pts: &[Pt], smoothness: f64) -> String {
    if pts.len() < 3 {
        return path_linear(pts) + "Z";
    }
    let last = pts.len() - 1;
    let mut tangents = vec![make_tangent(pts[last], pts[0], pts[1], smoothness)];
    for i in 1..last {
        tangents.push(make_tangent(pts[i - 1], pts[i], pts[i + 1], smoothness));
    }
    tangents.push(make_tangent(pts[last - 1], pts[last], pts[0], smoothness));
    let p = |pt: Pt| pair(pt.x, pt.y);
    let t = |c: (f64, f64)| pair(c.0, c.1);
    let mut path = format!("M{}", p(pts[0]));
    for i in 1..=last {
        path += &format!(
            "C{} {} {}",
            t(tangents[i - 1][1]),
            t(tangents[i][0]),
            p(pts[i])
        );
    }
    path += &format!(
        "C{} {} {}Z",
        t(tangents[last][1]),
        t(tangents[0][0]),
        p(pts[0])
    );
    path
}

/// The line path of plot.js for the linear shape: `'M' + pts.join('L')`.
fn path_linear(pts: &[Pt]) -> String {
    let mut s = String::with_capacity(pts.len() * 16);
    for (k, p) in pts.iter().enumerate() {
        s.push(if k == 0 { 'M' } else { 'L' });
        s.push_str(&num(p.x));
        s.push(',');
        s.push_str(&num(p.y));
    }
    s
}

/// The style a `js-line` path ends with: `vector-effect` set on enter (a
/// static plot gets `none`), then `Drawing.lineGroupStyle`, then the
/// transition's `opacity: 1`.
///
/// Port of src/components/drawing/index.js `lineGroupStyle` and
/// `dashLine`.
fn line_group_style(trace: &Scatter) -> String {
    // `lw || line.width || 0`
    let lw = or(trace.line_width, 0.0);
    let dash = dash_style(&trace.line_dash, lw);
    let mut s = Style::new()
        .prop("vector-effect", "none")
        .fill_none()
        .stroke(&trace.line_color);
    // d3 removes a style property set to ''.
    if !dash.is_empty() {
        s = s.dasharray(&dash);
    }
    s.stroke_width(or(lw, 0.0)).opacity(1.0).build()
}

/// Port of src/components/drawing/index.js `dashStyle`: named dashes
/// scaled by `max(lineWidth, 3)`; any other value is the user's dash list.
pub fn dash_style(dash: &str, line_width: f64) -> String {
    // `lineWidth = +lineWidth || 1`
    let lw = or(line_width, 1.0);
    let dlw = js_max(lw, 3.0);
    let n = |k: f64| format!("{}px", num(k * dlw));
    match dash {
        "solid" => String::new(),
        "dot" => format!("{},{}", n(1.0), n(1.0)),
        "dash" => format!("{},{}", n(3.0), n(3.0)),
        "longdash" => format!("{},{}", n(5.0), n(5.0)),
        "dashdot" => format!("{},{},{},{}", n(3.0), n(1.0), n(1.0), n(1.0)),
        "longdashdot" => format!("{},{},{},{}", n(5.0), n(2.0), n(1.0), n(2.0)),
        other => other.to_string(),
    }
}

/// What `Drawing.singlePointStyle` reads for one marker, resolved: the
/// symbol number, `d.mo` (or `marker.opacity`), the line width after
/// `(d.mlw + 1 || ...) - 1 || 0`, the line colour (`d.mlc` or
/// `marker.line.color`) and the fill colour (`d.mc` or `marker.color`).
pub(crate) struct PointLook<'a> {
    pub symbol: u32,
    pub opacity: f64,
    pub line_width: f64,
    pub line_color: &'a str,
    pub fill: &'a str,
}

/// The style `Drawing.singlePointStyle` gives one marker: `opacity`, the
/// stroke width (`dashLine` for `marker.line.dash: 'solid'` sets no dash
/// array but sets `stroke-width`), then for an open symbol the stroke in
/// the fill colour, `stroke-width: (lineWidth || 1)px` and `fill: none`;
/// otherwise the fill, and the stroke when the line width is not 0.
///
/// Port of src/components/drawing/index.js `singlePointStyle`.
pub(crate) fn single_point_style(p: &PointLook<'_>) -> String {
    // `dashLine` sets `stroke-width: lineWidth` first; the open marker's
    // `(lineWidth || 1)` later changes its value, not its place.
    let s = Style::new().opacity(p.opacity);
    if is_open(p.symbol) {
        s.stroke_width(or(p.line_width, 1.0))
            .stroke(p.fill)
            .fill_none()
            .build()
    } else {
        let mut s = s.stroke_width(p.line_width).fill(p.fill);
        if truthy(p.line_width) {
            s = s.stroke(p.line_color);
        }
        s.build()
    }
}

/// `castPositive` of `Lib.mergeArrayCastPositive` (src/lib/index.js).
fn cast_positive(w: f64) -> f64 {
    if !w.is_finite() || w <= 0.0 {
        0.0
    } else {
        w
    }
}

/// The marker look of point `i` of a scatter trace: `arraysToCalcdata`
/// (src/traces/scatter/arrays_to_calcdata.js) fills `d.mo`, `d.mc`,
/// `d.mlc`, `d.mlw` and `d.mx` from arrays, and `singlePointStyle` falls
/// back to the trace's scalars.
fn point_look(trace: &Scatter, i: usize) -> PointLook<'_> {
    let opacity = match &trace.marker_opacity {
        PerPoint::Scalar(o) => *o,
        PerPoint::Array(a) => cast_positive(a[i]),
    };
    // `(d.mlw + 1 || markerLineWidth + 1 || ...) - 1 || 0`
    let line_width = match &trace.marker_line_width {
        PerPoint::Scalar(w) => or(or(w + 1.0, f64::NAN) - 1.0, 0.0),
        PerPoint::Array(a) => or(cast_positive(a[i]), 0.0),
    };
    // `'mc' in d ? d.mc : marker.color || marker.colors || 'rgba(0,0,0,0)'`
    let fill = match &trace.marker_color {
        PerPoint::Scalar(c) if c.is_empty() => "rgba(0,0,0,0)",
        PerPoint::Scalar(c) => c.as_str(),
        PerPoint::Array(a) => a[i].as_str(),
    };
    PointLook {
        symbol: trace.point_symbol(i),
        opacity,
        line_width,
        line_color: trace.marker_line_color.at(i).as_str(),
        fill,
    }
}

/// Port of src/traces/scatter/make_bubble_size_func.js `makeBubbleSizeFn`
/// (factor 2) applied to `d.ms`: the marker radius, 0 for sizes that are
/// not positive numbers.
fn bubble_size(trace: &Scatter, ms: Option<f64>) -> f64 {
    let size_ref = or(trace.marker_sizeref, 1.0);
    let size_min = or(trace.marker_sizemin, 0.0);
    let v = ms.unwrap_or(f64::NAN) / 2.0;
    let base = if trace.marker_sizemode_area {
        (v / size_ref).sqrt()
    } else {
        v / size_ref
    };
    if is_numeric(base) && base > 0.0 {
        js_max(base, size_min)
    } else {
        0.0
    }
}

// ---------------------------------------------------------------------------
// line_points.js

/// A pixel point `[x, y]`. `id` stands in for JavaScript object identity:
/// `linePoints` compares points with `!==`, and every `getPt` call makes a
/// new array.
#[derive(Clone, Copy, Debug)]
struct Pt {
    x: f64,
    y: f64,
    id: u64,
}

/// Port of src/lib/geometry2d.js `segmentsIntersect`.
// The comparisons are written as in JavaScript: a NaN `t` or `u` is not
// rejected, which `RangeInclusive::contains` would change.
#[allow(clippy::too_many_arguments, clippy::manual_range_contains)]
fn segments_intersect(
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    x3: f64,
    y3: f64,
    x4: f64,
    y4: f64,
) -> Option<(f64, f64)> {
    let a = x2 - x1;
    let b = x3 - x1;
    let c = x4 - x3;
    let d = y2 - y1;
    let e = y3 - y1;
    let f = y4 - y3;
    let det = a * f - c * d;
    if det == 0.0 {
        return None;
    }
    let t = (b * f - c * e) / det;
    let u = (b * d - a * e) / det;
    if u < 0.0 || u > 1.0 || t < 0.0 || t > 1.0 {
        return None;
    }
    Some((x1 + a * t, y1 + d * t))
}

/// The state `linePoints` keeps in closure variables.
struct LinePoints<'a> {
    d: &'a [Option<(f64, f64)>],
    xa: &'a AxisGeom,
    ya: &'a AxisGeom,
    x_len: f64,
    y_len: f64,
    base_tolerance: f64,
    shape: LineShape,
    x_edge0: f64,
    x_edge1: f64,
    y_edge0: f64,
    y_edge1: f64,
    edges: [[f64; 4]; 4],
    pts: Vec<Pt>,
    pti: usize,
    /// `latestXFrac` / `latestYFrac` (undefined until the first `addPt`).
    latest: Option<(f64, f64)>,
    last_far_pt: Option<Pt>,
    /// `lastXEdge` / `lastYEdge`; NaN stands for `undefined`, which behaves
    /// the same in every expression they appear in.
    last_x_edge: f64,
    last_y_edge: f64,
    next_id: u64,
}

impl LinePoints<'_> {
    fn new_pt(&mut self, x: f64, y: f64) -> Pt {
        self.next_id += 1;
        Pt {
            x,
            y,
            id: self.next_id,
        }
    }

    /// `getPt`: one calcdata point in pixels; `None` (false) for a gap.
    fn get_pt(&mut self, index: usize) -> Option<Pt> {
        let (x, y) = (*self.d.get(index)?)?;
        let x = c2p(self.xa, x)?;
        let y = c2p(self.ya, y)?;
        Some(self.new_pt(x, y))
    }

    /// `crossesViewport`.
    fn crosses_viewport(x_frac0: f64, y_frac0: f64, x_frac1: f64, y_frac1: f64) -> bool {
        let dx = x_frac1 - x_frac0;
        let dy = y_frac1 - y_frac0;
        let dx0 = 0.5 - x_frac0;
        let dy0 = 0.5 - y_frac0;
        let norm2 = dx * dx + dy * dy;
        let dot = dx * dx0 + dy * dy0;
        if dot > 0.0 && dot < norm2 {
            let cross = dx0 * dy - dy0 * dx;
            if cross * cross < norm2 {
                return true;
            }
        }
        false
    }

    /// `getTolerance`: the clustering tolerance, larger off screen.
    fn get_tolerance(&self, pt: Pt, next_pt: Option<Pt>) -> f64 {
        let x_frac = pt.x / self.x_len;
        let y_frac = pt.y / self.y_len;
        let mut off = [-x_frac, x_frac - 1.0, -y_frac, y_frac - 1.0]
            .into_iter()
            .fold(0.0, js_max);
        if truthy(off) {
            if let Some((lx, ly)) = self.latest {
                if Self::crosses_viewport(x_frac, y_frac, lx, ly) {
                    off = 0.0;
                }
            }
        }
        if truthy(off) {
            if let Some(n) = next_pt {
                if Self::crosses_viewport(x_frac, y_frac, n.x / self.x_len, n.y / self.y_len) {
                    off = 0.0;
                }
            }
        }
        (1.0 + TOLERANCE_GROWTH * off) * self.base_tolerance
    }

    /// `getEdgeIntersections`: the function `linePoints` picks for the
    /// line shape.
    fn edge_intersections(&mut self, pt1: Pt, pt2: Pt) -> Vec<Pt> {
        match self.shape {
            LineShape::Linear | LineShape::Spline => self.linear_edge_intersections(pt1, pt2),
            LineShape::Hv | LineShape::Vh => self.hv_edge_intersections(pt1, pt2),
            LineShape::Hvh => self.aba_edge_intersections(0, pt1, pt2),
            LineShape::Vhv => self.aba_edge_intersections(1, pt1, pt2),
        }
    }

    /// `onlyConstrainedPoint`: the point moved onto the clipping box, or
    /// `None` when it is inside.
    fn only_constrained_point(&self, pt: Pt) -> Option<(f64, f64)> {
        if pt.x < self.x_edge0 || pt.x > self.x_edge1 || pt.y < self.y_edge0 || pt.y > self.y_edge1
        {
            Some((
                constrain(pt.x, self.x_edge0, self.x_edge1),
                constrain(pt.y, self.y_edge0, self.y_edge1),
            ))
        } else {
            None
        }
    }

    /// `sameEdge`.
    fn same_edge(&self, p1: (f64, f64), p2: (f64, f64)) -> bool {
        (p1.0 == p2.0 && (p1.0 == self.x_edge0 || p1.0 == self.x_edge1))
            || (p1.1 == p2.1 && (p1.1 == self.y_edge0 || p1.1 == self.y_edge1))
    }

    /// `getHVEdgeIntersections`: for the hv and vh shapes each dimension
    /// is constrained on its own.
    fn hv_edge_intersections(&mut self, pt1: Pt, pt2: Pt) -> Vec<Pt> {
        let p1 = self.only_constrained_point(pt1);
        let p2 = self.only_constrained_point(pt2);
        if let (Some(a), Some(b)) = (p1, p2) {
            if self.same_edge(a, b) {
                return Vec::new();
            }
        }
        [p1, p2]
            .into_iter()
            .flatten()
            .map(|(x, y)| self.new_pt(x, y))
            .collect()
    }

    /// `getABAEdgeIntersections(dim, limit0, limit1)`: for hvh and vhv one
    /// intersection point may move beyond the clipping box (by at most a
    /// factor of 2) so the midpoint line stays in place.
    fn aba_edge_intersections(&mut self, dim: usize, pt1: Pt, pt2: Pt) -> Vec<Pt> {
        let (limit0, limit1) = if dim == 0 {
            (self.x_edge0, self.x_edge1)
        } else {
            (self.y_edge0, self.y_edge1)
        };
        let mut p1 = self.only_constrained_point(pt1);
        let mut p2 = self.only_constrained_point(pt2);
        if let (Some(a), Some(b)) = (p1, p2) {
            if self.same_edge(a, b) {
                return Vec::new();
            }
        }
        let get = |p: (f64, f64)| if dim == 0 { p.0 } else { p.1 };
        let raw1 = (pt1.x, pt1.y);
        let raw2 = (pt2.x, pt2.y);
        let mid_shift = 2.0 * constrain((get(raw1) + get(raw2)) / 2.0, limit0, limit1)
            - (get(p1.unwrap_or(raw1)) + get(p2.unwrap_or(raw2)));
        if truthy(mid_shift) {
            let shift = |p: &mut (f64, f64)| {
                if dim == 0 {
                    p.0 += mid_shift;
                } else {
                    p.1 += mid_shift;
                }
            };
            match (&mut p1, &mut p2) {
                (Some(a), Some(b)) => {
                    // `(midShift > 0 === ptInt1[dim] > ptInt2[dim]) ? ptInt1 : ptInt2`
                    if (mid_shift > 0.0) == (get(*a) > get(*b)) {
                        shift(a);
                    } else {
                        shift(b);
                    }
                }
                (Some(a), None) | (None, Some(a)) => shift(a),
                (None, None) => {}
            }
        }
        [p1, p2]
            .into_iter()
            .flatten()
            .map(|(x, y)| self.new_pt(x, y))
            .collect()
    }

    /// `getLinearEdgeIntersections` (also used for the spline shape).
    fn linear_edge_intersections(&mut self, pt1: Pt, pt2: Pt) -> Vec<Pt> {
        let mut out: Vec<Pt> = Vec::new();
        for edge in self.edges {
            let Some((ix, iy)) = segments_intersect(
                pt1.x, pt1.y, pt2.x, pt2.y, edge[0], edge[1], edge[2], edge[3],
            ) else {
                continue;
            };
            if out.is_empty() || (ix - out[0].x).abs() > 1.0 || (iy - out[0].y).abs() > 1.0 {
                let p = self.new_pt(ix, iy);
                if !out.is_empty() && pt_dist(p, pt1) < pt_dist(out[0], pt1) {
                    out.insert(0, p);
                } else {
                    out.push(p);
                }
            }
        }
        out
    }

    /// `getClosestCorner`.
    fn closest_corner(&mut self, pt1: Pt, pt2: Pt) -> Pt {
        let dx = pt2.x - pt1.x;
        let m = (pt2.y - pt1.y) / dx;
        let b = (pt1.y * pt2.x - pt2.y * pt1.x) / dx;
        if b > 0.0 {
            let x = if m > 0.0 { self.x_edge0 } else { self.x_edge1 };
            self.new_pt(x, self.y_edge1)
        } else {
            let x = if m > 0.0 { self.x_edge1 } else { self.x_edge0 };
            self.new_pt(x, self.y_edge0)
        }
    }

    /// `pts[pti++] = pt`.
    fn push(&mut self, pt: Pt) {
        if self.pti < self.pts.len() {
            self.pts[self.pti] = pt;
        } else {
            self.pts.push(pt);
        }
        self.pti += 1;
    }

    /// `updateEdge`.
    fn update_edge(&mut self, pt: Pt) {
        let (x, y) = (pt.x, pt.y);
        let prev = self.pts[self.pti - 1];
        let x_same = x == prev.x;
        let y_same = y == prev.y;
        if x_same && y_same {
            return;
        }
        if self.pti > 1 {
            let prev2 = self.pts[self.pti - 2];
            let x_same2 = x == prev2.x;
            let y_same2 = y == prev2.y;
            if x_same && (x == self.x_edge0 || x == self.x_edge1) && x_same2 {
                if y_same2 {
                    self.pti -= 1;
                } else {
                    self.pts[self.pti - 1] = pt;
                }
            } else if y_same && (y == self.y_edge0 || y == self.y_edge1) && y_same2 {
                if x_same2 {
                    self.pti -= 1;
                } else {
                    self.pts[self.pti - 1] = pt;
                }
            } else {
                self.push(pt);
            }
        } else {
            self.push(pt);
        }
    }

    /// `updateEdgesForReentry`.
    fn update_edges_for_reentry(&mut self, pt: Pt) {
        let prev = self.pts[self.pti - 1];
        if prev.x != pt.x && prev.y != pt.y {
            let corner = self.new_pt(self.last_x_edge, self.last_y_edge);
            self.update_edge(corner);
        }
        self.update_edge(pt);
        self.last_far_pt = None;
        self.last_x_edge = 0.0;
        self.last_y_edge = 0.0;
    }

    /// `addPt` (without the backoff bookkeeping, unused here).
    fn add_pt(&mut self, pt: Pt) {
        self.latest = Some((pt.x / self.x_len, pt.y / self.y_len));
        let x_edge = if pt.x < self.x_edge0 {
            self.x_edge0
        } else if pt.x > self.x_edge1 {
            self.x_edge1
        } else {
            0.0
        };
        let y_edge = if pt.y < self.y_edge0 {
            self.y_edge0
        } else if pt.y > self.y_edge1 {
            self.y_edge1
        } else {
            0.0
        };
        if truthy(x_edge) || truthy(y_edge) {
            if self.pti == 0 {
                // A far first point: push it toward the screen.
                let p = self.new_pt(or(x_edge, pt.x), or(y_edge, pt.y));
                self.push(p);
            } else if let Some(far) = self.last_far_pt {
                // Both this point and the last are far: do we cross the
                // nearby region?
                let ints = self.edge_intersections(far, pt);
                if ints.len() > 1 {
                    self.update_edges_for_reentry(ints[0]);
                    self.push(ints[1]);
                }
            } else {
                // Leaving the nearby region: add the point where we left.
                let prev = self.pts[self.pti - 1];
                // JavaScript would push `undefined` when rounding leaves no
                // intersection; that cannot be drawn, so it is skipped.
                if let Some(&edge_pt) = self.edge_intersections(prev, pt).first() {
                    self.push(edge_pt);
                }
            }

            let last_pt = self.pts[self.pti - 1];
            if truthy(x_edge) && truthy(y_edge) && (last_pt.x != x_edge || last_pt.y != y_edge) {
                // Beyond a new corner: add the corner too, for the winding.
                if let Some(far) = self.last_far_pt {
                    if self.last_x_edge != x_edge && self.last_y_edge != y_edge {
                        if truthy(self.last_x_edge) && truthy(self.last_y_edge) {
                            let c = self.closest_corner(far, pt);
                            self.update_edge(c);
                        } else {
                            let c = self
                                .new_pt(or(self.last_x_edge, x_edge), or(self.last_y_edge, y_edge));
                            self.update_edge(c);
                        }
                    } else if truthy(self.last_x_edge) && truthy(self.last_y_edge) {
                        let c = self.new_pt(self.last_x_edge, self.last_y_edge);
                        self.update_edge(c);
                    }
                }
                let c = self.new_pt(x_edge, y_edge);
                self.update_edge(c);
            } else if truthy(self.last_x_edge - x_edge) && truthy(self.last_y_edge - y_edge) {
                let c = self.new_pt(or(x_edge, self.last_x_edge), or(y_edge, self.last_y_edge));
                self.update_edge(c);
            }
            self.last_far_pt = Some(pt);
            self.last_x_edge = x_edge;
            self.last_y_edge = y_edge;
        } else {
            if let Some(far) = self.last_far_pt {
                // Back in range: add the entry point first.
                if let Some(&entry) = self.edge_intersections(far, pt).first() {
                    self.update_edges_for_reentry(entry);
                }
            }
            self.push(pt);
        }
    }
}

/// `ptDist`.
fn pt_dist(p1: Pt, p2: Pt) -> f64 {
    let dx = p1.x - p2.x;
    let dy = p1.y - p2.y;
    (dx * dx + dy * dy).sqrt()
}

/// Port of src/traces/scatter/line_points.js `linePoints` on linear and
/// date axes (the default `backoff: 'auto'` step is [`backoff_split`]):
/// the line segments in pixels, with clusters of nearly collinear points
/// reduced to their extremes (linear shape with `simplify` only) and lines
/// far off screen clipped to a box `maxScreensAway` plot sizes around the
/// plot.
fn line_points(
    d: &[Option<(f64, f64)>],
    xa: &AxisGeom,
    ya: &AxisGeom,
    opts: &LineOpts,
) -> Vec<Vec<Pt>> {
    let connect_gaps = opts.connect_gaps;
    let x_len = xa.length;
    let y_len = ya.length;
    let len = d.len();
    let x_edge0 = -x_len * MAX_SCREENS_AWAY;
    let x_edge1 = x_len * (1.0 + MAX_SCREENS_AWAY);
    let y_edge0 = -y_len * MAX_SCREENS_AWAY;
    let y_edge1 = y_len * (1.0 + MAX_SCREENS_AWAY);
    let mut lp = LinePoints {
        d,
        xa,
        ya,
        x_len,
        y_len,
        base_tolerance: opts.base_tolerance,
        shape: opts.shape,
        x_edge0,
        x_edge1,
        y_edge0,
        y_edge1,
        edges: [
            [x_edge0, y_edge0, x_edge1, y_edge0],
            [x_edge1, y_edge0, x_edge1, y_edge1],
            [x_edge1, y_edge1, x_edge0, y_edge1],
            [x_edge0, y_edge1, x_edge0, y_edge0],
        ],
        pts: Vec::with_capacity(len),
        pti: 0,
        latest: None,
        last_far_pt: None,
        last_x_edge: f64::NAN,
        last_y_edge: f64::NAN,
        next_id: 0,
    };
    let mut segments = Vec::new();

    // `for(i = 0; i < len; i++)`: every point of the trace.
    let mut i = 0;
    while i < len {
        let Some(mut cluster_start) = lp.get_pt(i) else {
            i += 1;
            continue;
        };
        lp.pti = 0;
        lp.last_far_pt = None;
        lp.add_pt(cluster_start);

        // `for(i++; i < len; i++)`: one segment.
        i += 1;
        while i < len {
            let Some(mut cluster_high) = lp.get_pt(i) else {
                if connect_gaps {
                    i += 1;
                    continue;
                }
                break;
            };
            // No decimation for a nonlinear shape or without `simplify`.
            if opts.shape != LineShape::Linear || !opts.simplify {
                lp.add_pt(cluster_high);
                i += 1;
                continue;
            }
            let mut next_pt = lp.get_pt(i + 1);
            let cluster_ref_dist = pt_dist(cluster_high, cluster_start);
            // #3147: the very first and last points always stay for fills.
            if !(opts.fill && (lp.pti == 0 || lp.pti == len - 1))
                && cluster_ref_dist < lp.get_tolerance(cluster_high, next_pt) * MIN_TOLERANCE
            {
                i += 1;
                continue;
            }
            let unit = (
                (cluster_high.x - cluster_start.x) / cluster_ref_dist,
                (cluster_high.y - cluster_start.y) / cluster_ref_dist,
            );
            let mut cluster_low = cluster_start;
            let mut cluster_high_val = cluster_ref_dist;
            let mut cluster_low_val = 0.0;
            let mut cluster_min_dev: f64 = 0.0;
            let mut cluster_max_dev: f64 = 0.0;
            let mut cluster_high_first = false;
            let mut cluster_end = cluster_high;
            let mut this_pt: Option<Pt> = None;

            // `for(i++; i < d.length; i++)`: one cluster.
            i += 1;
            while i < len {
                this_pt = next_pt;
                next_pt = lp.get_pt(i + 1);
                let Some(tp) = this_pt else {
                    if connect_gaps {
                        i += 1;
                        continue;
                    }
                    break;
                };
                let tv = (tp.x - cluster_start.x, tp.y - cluster_start.y);
                let dev = tv.0 * unit.1 - tv.1 * unit.0;
                cluster_min_dev = js_min(cluster_min_dev, dev);
                cluster_max_dev = js_max(cluster_max_dev, dev);
                if cluster_max_dev - cluster_min_dev > lp.get_tolerance(tp, next_pt) {
                    break;
                }
                cluster_end = tp;
                let this_val = tv.0 * unit.0 + tv.1 * unit.1;
                if this_val > cluster_high_val {
                    cluster_high_val = this_val;
                    cluster_high = tp;
                    cluster_high_first = false;
                } else if this_val < cluster_low_val {
                    cluster_low_val = this_val;
                    cluster_low = tp;
                    cluster_high_first = true;
                }
                i += 1;
            }

            if cluster_high_first {
                lp.add_pt(cluster_high);
                if cluster_end.id != cluster_low.id {
                    lp.add_pt(cluster_low);
                }
            } else {
                if cluster_low.id != cluster_start.id {
                    lp.add_pt(cluster_low);
                }
                if cluster_end.id != cluster_high.id {
                    lp.add_pt(cluster_high);
                }
            }
            lp.add_pt(cluster_end);

            if i >= len {
                break;
            }
            let Some(tp) = this_pt else { break };
            lp.add_pt(tp);
            cluster_start = tp;
            i += 1;
        }

        if let Some(far) = lp.last_far_pt {
            let p = lp.new_pt(or(lp.last_x_edge, far.x), or(lp.last_y_edge, far.y));
            lp.update_edge(p);
        }
        segments.push(lp.pts[..lp.pti].to_vec());
        i += 1;
    }
    // The backoff pass runs for a truthy `line.backoff` and shapes that do
    // not end in h or v.
    if opts.backoff && matches!(opts.shape, LineShape::Linear | LineShape::Spline) {
        backoff_split(segments)
    } else {
        segments
    }
}

/// The options plot.js passes to `linePoints`.
struct LineOpts {
    connect_gaps: bool,
    base_tolerance: f64,
    shape: LineShape,
    simplify: bool,
    /// `line.backoff` is truthy.
    backoff: bool,
    /// `trace.fill && trace.fill !== 'none'`.
    fill: bool,
}

/// The end of `linePoints` for `line.backoff: 'auto'` (scatter's default)
/// with circle markers. `Drawing.applyBackoff` then moves no point (the
/// circle's backoff is 0), so the comparison `xy[0] !== end[0] || xy[1]
/// !== end[1]` is true only where a segment's second or later point has a
/// NaN coordinate (`NaN !== NaN`). When it is, plotly.js replaces every
/// segment with its consecutive pairs, dropping one-point segments; usvg
/// stops a path at its first NaN, so this decides which pieces are drawn
/// (review, phase 2).
fn backoff_split(segments: Vec<Vec<Pt>>) -> Vec<Vec<Pt>> {
    let trimmed = segments
        .iter()
        .any(|seg| seg.iter().skip(1).any(|p| p.x.is_nan() || p.y.is_nan()));
    if !trimmed {
        return segments;
    }
    segments
        .iter()
        .flat_map(|seg| seg.windows(2).map(|w| w.to_vec()))
        .collect()
}

#[cfg(test)]
mod tests {
    //! Scatter calc and drawing against plotly.js: every figure of
    //! `tests/figures/native` (but the ones the gate rejects) and the extra
    //! figures in `tests/data/scatter/figures` go through the defaults pass,
    //! [`calc`] and [`draw`]. The extremes must give plotly.js's autorange
    //! (`range` in the goldens) through a local port of `getAutoRange`, and
    //! the trace groups must be the text of plotly.js's SVG
    //! (`tests/data/scatter/svg`, written by
    //! `tests/data/scatter/make_expected.py` from the fallback route).

    use std::path::PathBuf;

    use serde_json::Value;

    use super::*;
    use crate::native::draw::Document;
    use crate::native::geom::Size;
    use crate::native::model::{AutoRange, AutoRangeOptions};
    use crate::native::model::{FullFigure, RangeMode, Visible};

    /// The scatter layer's items: `shown` traces with their calcs.
    fn layer_items<'a>(
        full: &'a FullFigure,
        shown: &[usize],
        cs: &'a [TraceCalc],
    ) -> Vec<LayerTrace<'a>> {
        shown
            .iter()
            .map(|&index| LayerTrace {
                index,
                trace: full.traces[index].as_scatter().unwrap(),
                calc: &cs[index],
            })
            .collect()
    }

    /// Every trace's scatter calc after cross-trace calc.
    fn scatter_calcs(full: &FullFigure) -> Vec<TraceCalc> {
        crate::native::calc::calc_all(full)
            .into_iter()
            .map(|c| match c {
                crate::native::calc::Calc::Scatter(c) => c,
                crate::native::calc::Calc::Bar(_) => unreachable!("scatter fixtures only"),
            })
            .collect()
    }
    use crate::native::supply_defaults as supply;
    use crate::native::svg;

    /// Native figures the gate rejects (none since rich text landed).
    const SKIP: &[&str] = &[];

    /// Extra figures whose axes have an explicit range (to put points
    /// outside it). The gate rejects explicit ranges, so the test drops them
    /// before the defaults pass and draws on plotly.js's axes; their
    /// extremes are not checked against the range.
    fn explicit_range(name: &str) -> bool {
        name.starts_with("outside_")
    }

    fn tests_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
    }

    fn load(p: PathBuf) -> Value {
        let s = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        serde_json::from_str(&s).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }

    struct Fixture {
        name: String,
        figure: Value,
        golden: Value,
        svg: Vec<String>,
    }

    fn json_names(dir: PathBuf) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .filter_map(|e| {
                let n = e.ok()?.file_name().into_string().ok()?;
                n.strip_suffix(".json").map(str::to_string)
            })
            .collect();
        names.sort();
        names
    }

    fn fixtures() -> Vec<Fixture> {
        let t = tests_dir();
        let data = t.join("data/scatter");
        let mut out = Vec::new();
        for name in json_names(t.join("figures/native")) {
            if SKIP.contains(&name.as_str()) {
                continue;
            }
            let figure = load(t.join(format!("figures/native/{name}.json")));
            // figures with bars go through the whole layout in bar.rs's
            // tests: their autorange needs the bar extremes
            let bars = figure["data"]
                .as_array()
                .is_some_and(|d| d.iter().any(|t| t["type"] == "bar"));
            if bars {
                continue;
            }
            out.push(Fixture {
                figure,
                golden: load(t.join(format!("goldens/{name}.json"))),
                svg: svg_groups(&data, &name),
                name,
            });
        }
        for name in json_names(data.join("figures")) {
            out.push(Fixture {
                figure: load(data.join(format!("figures/{name}.json"))),
                golden: load(data.join(format!("goldens/{name}.json"))),
                svg: svg_groups(&data, &name),
                name,
            });
        }
        out
    }

    fn svg_groups(data: &std::path::Path, name: &str) -> Vec<String> {
        let v = load(data.join(format!("svg/{name}.json")));
        v["traces"]
            .as_array()
            .expect("traces")
            .iter()
            .map(|s| s.as_str().expect("string").to_string())
            .collect()
    }

    fn full_figure(f: &Fixture) -> FullFigure {
        let mut fig = f.figure.clone();
        if explicit_range(&f.name) {
            for ax in ["xaxis", "yaxis"] {
                if let Some(o) = fig["layout"][ax].as_object_mut() {
                    o.remove("range");
                }
            }
        }
        let w = f.golden["figure"]["width"].as_f64().unwrap();
        let h = f.golden["figure"]["height"].as_f64().unwrap();
        supply(&fig, w, h).unwrap_or_else(|e| panic!("{}: not eligible: {e:?}", f.name))
    }

    fn size(g: &Value) -> Size {
        let s = &g["figure"]["_size"];
        let n = |k: &str| s[k].as_f64().unwrap();
        Size {
            l: n("l"),
            r: n("r"),
            t: n("t"),
            b: n("b"),
            w: n("w"),
            h: n("h"),
            p: n("p"),
        }
    }

    fn golden_range(g: &Value, letter: &str) -> [f64; 2] {
        let a = &g["axes"][letter];
        // a date range is date strings; `_rl` holds them in ms
        let r = if a["range"][0].is_string() {
            &a["_rl"]
        } else {
            &a["range"]
        };
        [r[0].as_f64().unwrap(), r[1].as_f64().unwrap()]
    }

    // ---- getAutoRange, for the test only (axes.rs owns the real one) ----

    #[derive(Clone, Copy, Debug)]
    struct Pt {
        val: f64,
        pad: f64,
        extrapad: bool,
        nopad: bool,
    }

    /// Port of src/plots/cartesian/autorange.js `concatExtremes` (traces
    /// only) and `getAutoRange` for a linear axis without inside tick
    /// labels, rangebreaks, constraints or autorange options.
    fn get_auto_range(
        extremes: &[&Extremes],
        ax_len: f64,
        rangemode: RangeMode,
        reversed: bool,
        dflt: [f64; 2],
    ) -> [f64; 2] {
        let mut min_array = Vec::new();
        let mut max_array = Vec::new();
        for e in extremes {
            for d in &e.min {
                collapse_array(&mut min_array, d.val, d.pad, false, d.extrapad, |a, b| {
                    a <= b
                });
            }
            for d in &e.max {
                collapse_array(&mut max_array, d.val, d.pad, false, d.extrapad, |a, b| {
                    a >= b
                });
            }
        }
        if min_array.is_empty() || max_array.is_empty() {
            return dflt;
        }
        let to_pt = |b: &Bound| Pt {
            val: b.val,
            pad: b.pad,
            extrapad: b.extrapad,
            nopad: false,
        };
        let min_array: Vec<Pt> = min_array.iter().map(to_pt).collect();
        let max_array: Vec<Pt> = max_array.iter().map(to_pt).collect();

        // makePadFn
        let extrappad = 0.05 * ax_len;
        let get_pad = |pt: &Pt| {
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

        let to_zero = rangemode == RangeMode::ToZero;
        let non_negative = rangemode == RangeMode::NonNegative;
        let min_span = ax_len / 10.0;
        let mut mbest = 0.0;
        let mut minbest: Option<Pt> = None;
        let mut maxbest: Option<Pt> = None;
        for minpt in &min_array {
            for maxpt in &max_array {
                let dv = maxpt.val - minpt.val - 0.0;
                if dv > 0.0 {
                    let dp = ax_len - get_pad(minpt) - get_pad(maxpt);
                    if dp > min_span {
                        if dv / dp > mbest {
                            minbest = Some(*minpt);
                            maxbest = Some(*maxpt);
                            mbest = dv / dp;
                        }
                    } else if dv / ax_len > mbest {
                        minbest = Some(Pt {
                            nopad: true,
                            ..*minpt
                        });
                        maxbest = Some(Pt {
                            nopad: true,
                            ..*maxpt
                        });
                        mbest = dv / ax_len;
                    }
                }
            }
        }

        let mut new_range;
        if minmin == maxmax {
            let lower = minmin - 1.0;
            let upper = minmin + 1.0;
            if to_zero {
                if minmin == 0.0 {
                    new_range = [0.0, 1.0];
                } else {
                    let arr = if minmin > 0.0 { &max_array } else { &min_array };
                    let max_pad = arr.iter().fold(0.0, |prev, pt| js_max(prev, get_pad(pt)));
                    let range_end = minmin / (1.0 - js_min(0.5, max_pad / ax_len));
                    new_range = if minmin > 0.0 {
                        [0.0, range_end]
                    } else {
                        [range_end, 0.0]
                    };
                }
            } else if non_negative {
                new_range = [js_max(0.0, lower), js_max(1.0, upper)];
            } else {
                new_range = [lower, upper];
            }
        } else {
            let zero = Pt {
                val: 0.0,
                pad: 0.0,
                extrapad: false,
                nopad: true,
            };
            let mut minb = minbest.expect("minbest");
            let mut maxb = maxbest.expect("maxbest");
            if to_zero {
                if minb.val >= 0.0 {
                    minb = zero;
                }
                if maxb.val <= 0.0 {
                    maxb = zero;
                }
            } else if non_negative {
                if minb.val - mbest * get_pad(&minb) < 0.0 {
                    minb = zero;
                }
                if maxb.val <= 0.0 {
                    maxb = Pt { val: 1.0, ..zero };
                }
            }
            mbest = (maxb.val - minb.val - 0.0) / (ax_len - get_pad(&minb) - get_pad(&maxb));
            new_range = [
                minb.val - mbest * get_pad(&minb),
                maxb.val + mbest * get_pad(&maxb),
            ];
        }
        if reversed {
            new_range.reverse();
        }
        new_range
    }

    /// A number as a golden file shows it: plotly.js prints it
    /// (`String(x)`, shortest round trip), `plotkiln inspect` parses that
    /// with serde_json and writes it again, and this test parses the golden.
    /// serde_json's default float parser is not correctly rounded, so a
    /// number that needs 17 significant digits can come back one unit in
    /// the last place off (`119.62499999999999` reads as `119.625`).
    fn as_golden(x: f64) -> f64 {
        let lossy = |s: &str| serde_json::from_str::<f64>(s).unwrap_or(f64::NAN);
        let once = lossy(&crate::native::jsnum::js_string(x));
        lossy(&serde_json::to_string(&once).unwrap_or_default())
    }

    /// Whether `got` is bit-exact with the golden's `want`, and whether it
    /// is what the golden shows for `got` (see [`as_golden`]).
    fn same_as_printed(got: f64, want: f64) -> (bool, bool) {
        if got == want {
            return (true, true);
        }
        (false, as_golden(got).to_bits() == want.to_bits())
    }

    /// The range the native route gets for one axis: this trace module's
    /// extremes through `getAutoRange` on plotly.js's final axis length.
    fn native_range(f: &Fixture, full: &FullFigure, calcs: &[TraceCalc], letter: &str) -> [f64; 2] {
        let (ax, dflt) = if letter == "x" {
            (&full.xaxis, [-1.0, 6.0])
        } else {
            (&full.yaxis, [-1.0, 4.0])
        };
        let ext: Vec<&Extremes> = full
            .traces
            .iter()
            .zip(calcs)
            .filter(|(t, _)| t.visible() == Visible::Yes)
            .map(|(_, c)| if letter == "x" { &c.x } else { &c.y })
            .collect();
        let len = f.golden["axes"][letter]["_length"].as_f64().unwrap();
        // This test's own port covers the phase-2 axes; an explicit range,
        // `min`/`max` modes, allowed bounds or autorange options go
        // through the renderer's autorange.rs, which ports the rest.
        // Date axes write the range back as strings, also autorange.rs.
        let plain = matches!(ax.autorange, AutoRange::On | AutoRange::Reversed)
            && ax.kind != crate::native::model::AxisType::Date
            && ax.autorangeoptions == AutoRangeOptions::default()
            && ax.minallowed.is_none()
            && ax.maxallowed.is_none()
            && ax.range[0] <= ax.range[1];
        if plain {
            get_auto_range(&ext, len, ax.rangemode, ax.autorange.is_reversed(), dflt)
        } else {
            crate::native::autorange::autorange_from(ax, &ext, len, ax.range)
        }
    }

    #[test]
    fn extremes_give_plotly_autorange() {
        let mut checked = 0;
        let mut exact = 0;
        let mut printed = 0;
        let mut mismatches = Vec::new();
        for f in fixtures() {
            if explicit_range(&f.name) {
                continue;
            }
            let full = full_figure(&f);
            let calcs = scatter_calcs(&full);
            for letter in ["x", "y"] {
                let got = native_range(&f, &full, &calcs, letter);
                let want = golden_range(&f.golden, letter);
                checked += 1;
                let (e0, p0) = same_as_printed(got[0], want[0]);
                let (e1, p1) = same_as_printed(got[1], want[1]);
                if e0 && e1 {
                    exact += 1;
                } else if p0 && p1 {
                    printed += 1;
                } else {
                    mismatches.push(format!(
                        "{}: {letter} range: native {:?} != plotly.js {:?}",
                        f.name, got, want
                    ));
                }
            }
        }
        println!(
            "autorange from extremes: {exact}/{checked} axes bit-exact, {printed}/{checked} \
             equal up to the golden's float parsing, {}/{checked} wrong",
            mismatches.len()
        );
        for m in &mismatches {
            println!("{m}");
        }
        assert!(mismatches.is_empty(), "{} mismatches", mismatches.len());
    }

    /// One SVG element: tag name and attributes.
    #[derive(Debug, PartialEq)]
    struct Elem {
        tag: String,
        attrs: Vec<(String, String)>,
    }

    impl Elem {
        fn attr(&self, k: &str) -> &str {
            self.attrs
                .iter()
                .find(|(n, _)| n == k)
                .map_or("", |(_, v)| v.as_str())
        }
    }

    /// The opening tags of an SVG fragment.
    fn elems(s: &str) -> Vec<Elem> {
        let mut out = Vec::new();
        for part in s.split('<').skip(1) {
            if part.starts_with('/') {
                continue;
            }
            let body = &part[..part.find('>').unwrap()];
            let body = body.trim_end_matches('/');
            let tag_end = body.find(' ').unwrap_or(body.len());
            let mut attrs = Vec::new();
            let mut rest = &body[tag_end..];
            while let Some(eq) = rest.find("=\"") {
                let name = rest[..eq].trim().to_string();
                let after = &rest[eq + 2..];
                let close = after.find('"').unwrap();
                attrs.push((name, after[..close].to_string()));
                rest = &after[close + 1..];
            }
            out.push(Elem {
                tag: body[..tag_end].to_string(),
                attrs,
            });
        }
        out
    }

    /// The uid in plotly.js's trace class (`trace scatter trace<uid>`).
    fn uid_of(group: &str) -> String {
        let e = elems(group);
        let class = e[0].attr("class");
        class
            .strip_prefix("trace scatter trace")
            .unwrap_or("")
            .to_string()
    }

    fn serialise(node: Node, w: f64, h: f64) -> String {
        let doc = Document {
            width: w,
            height: h,
            paper_bgcolor: "#fff".into(),
            clips: Vec::new(),
            children: vec![node],
        };
        let s = svg::write_plotly_text(&doc);
        let i = s.find("<g class=\"trace scatter").expect("trace group");
        s[i..s.len() - "</svg>".len()].to_string()
    }

    /// k/n counters per checked item.
    #[derive(Default)]
    struct Count {
        names: Vec<&'static str>,
        k: Vec<usize>,
        n: Vec<usize>,
    }

    impl Count {
        fn add(&mut self, name: &'static str, ok: bool) {
            let i = match self.names.iter().position(|n| *n == name) {
                Some(i) => i,
                None => {
                    self.names.push(name);
                    self.k.push(0);
                    self.n.push(0);
                    self.names.len() - 1
                }
            };
            self.n[i] += 1;
            if ok {
                self.k[i] += 1;
            }
        }
    }

    #[test]
    fn trace_groups_match_plotly_svg() {
        let mut count = Count::default();
        let mut mismatches = Vec::new();
        for f in fixtures() {
            let full = full_figure(&f);
            let size = size(&f.golden);
            // The native route's own ranges, except where the figure sets
            // one (the gate would reject it; the test draws on it anyway).
            let calcs = scatter_calcs(&full);
            let range = |letter: &str| {
                if explicit_range(&f.name) {
                    golden_range(&f.golden, letter)
                } else {
                    native_range(&f, &full, &calcs, letter)
                }
            };
            let xa = AxisGeom::new('x', range("x"), &size);
            let ya = AxisGeom::new('y', range("y"), &size);
            for (letter, ax) in [("x", &xa), ("y", &ya)] {
                let g = &f.golden["axes"][letter];
                let num = |k: &str| g[k].as_f64().unwrap();
                let ok = same_as_printed(ax.m, num("_m")).1
                    && same_as_printed(ax.b, num("_b")).1
                    && ax.length == num("_length")
                    && ax.offset == num("_offset");
                count.add("axis scale (_m, _b, _length, _offset)", ok);
                if !ok {
                    mismatches.push(format!(
                        "{}: {letter} axis: native m {} b {} != plotly.js {} {}",
                        f.name, ax.m, ax.b, g["_m"], g["_b"]
                    ));
                }
            }
            let mut uid_calcs = calcs.clone();
            let shown: Vec<usize> = (0..full.traces.len())
                .filter(|&i| full.traces[i].visible() == Visible::Yes && !full.traces[i].is_empty())
                .collect();
            let order = link_order(&layer_items(&full, &shown, &calcs));
            let drawn: Vec<usize> = order.iter().map(|&k| shown[k]).collect();
            count.add("trace group count", drawn.len() == f.svg.len());
            if drawn.len() != f.svg.len() {
                mismatches.push(format!(
                    "{}: {} trace groups != plotly.js {}",
                    f.name,
                    drawn.len(),
                    f.svg.len()
                ));
                continue;
            }
            for (&index, want) in drawn.iter().zip(&f.svg) {
                uid_calcs[index].uid = uid_of(&want.replace(" transform=\"\"", ""));
            }
            let nodes = draw_layer(&layer_items(&full, &shown, &uid_calcs), &xa, &ya);
            for (k, (node, want)) in nodes.into_iter().zip(&f.svg).enumerate() {
                // A point at the plot origin gets `transform=""` from
                // plotly.js (`strTranslate(0, 0)` is ''); the draw tree has
                // no empty transform and svg.rs writes no empty attribute.
                // Same picture; counted, then compared without it.
                let empty = want.matches(" transform=\"\"").count();
                for _ in 0..empty {
                    count.add("point at the origin (transform=\"\" not written)", true);
                }
                let want = &want.replace(" transform=\"\"", "");
                let got = serialise(node, full.width, full.height);
                count.add("trace group text", got == *want);
                compare_parts(&f.name, k, &got, want, &mut count, &mut mismatches);
                if got != *want && !mismatches.iter().any(|m| m.starts_with(&f.name)) {
                    mismatches.push(format!(
                        "{} trace {k}: text differs\n  native:   {got}\n  plotly.js: {want}",
                        f.name
                    ));
                }
            }
        }
        for (i, n) in count.names.iter().enumerate() {
            println!("{n}: {}/{} exact", count.k[i], count.n[i]);
        }
        for m in &mismatches {
            println!("{m}");
        }
        assert!(mismatches.is_empty(), "{} mismatches", mismatches.len());
    }

    /// Compares the paths of one trace group item by item, recording counts
    /// and the first few mismatches.
    fn compare_parts(
        name: &str,
        k: usize,
        got: &str,
        want: &str,
        count: &mut Count,
        mismatches: &mut Vec<String>,
    ) {
        let g = elems(got);
        let w = elems(want);
        let report = |what: &str, a: &str, b: &str, mismatches: &mut Vec<String>| {
            if mismatches.iter().filter(|m| m.starts_with(name)).count() < 8 {
                mismatches.push(format!(
                    "{name} trace {k}: {what}: native {a:?} != plotly.js {b:?}"
                ));
            }
        };
        let ok = g[0].attr("style") == w[0].attr("style");
        count.add("trace group style", ok);
        if !ok {
            report(
                "group style",
                g[0].attr("style"),
                w[0].attr("style"),
                mismatches,
            );
        }
        let paths = |e: &[Elem], class: &str| -> Vec<(String, String, String)> {
            e.iter()
                .filter(|x| x.tag == "path" && x.attr("class") == class)
                .map(|x| {
                    (
                        x.attr("d").to_string(),
                        x.attr("transform").to_string(),
                        x.attr("style").to_string(),
                    )
                })
                .collect()
        };
        for (class, label) in [("js-line", "line"), ("point", "point")] {
            let gp = paths(&g, class);
            let wp = paths(&w, class);
            let ok = gp.len() == wp.len();
            count.add(
                if class == "js-line" {
                    "line path count"
                } else {
                    "point count"
                },
                ok,
            );
            if !ok {
                report(
                    &format!("{label} count"),
                    &gp.len().to_string(),
                    &wp.len().to_string(),
                    mismatches,
                );
                continue;
            }
            for (i, (a, b)) in gp.iter().zip(&wp).enumerate() {
                let (dk, tk, sk) = if class == "js-line" {
                    ("line d", "line transform", "line style")
                } else {
                    ("point d", "point transform", "point style")
                };
                count.add(dk, a.0 == b.0);
                if a.0 != b.0 {
                    report(&format!("{label} {i} d"), &a.0, &b.0, mismatches);
                }
                if class == "point" {
                    count.add(tk, a.1 == b.1);
                    if a.1 != b.1 {
                        report(&format!("{label} {i} transform"), &a.1, &b.1, mismatches);
                    }
                }
                count.add(sk, a.2 == b.2);
                if a.2 != b.2 {
                    report(&format!("{label} {i} style"), &a.2, &b.2, mismatches);
                }
            }
        }
    }

    #[test]
    fn dash_style_scales_named_dashes() {
        assert_eq!(dash_style("solid", 2.0), "");
        assert_eq!(dash_style("dot", 0.0), "3px,3px");
        assert_eq!(dash_style("dash", 4.0), "12px,12px");
        assert_eq!(dash_style("dashdot", 2.5), "9px,3px,3px,3px");
        assert_eq!(dash_style("longdashdot", 5.0), "25px,10px,5px,10px");
        assert_eq!(dash_style("longdash", 7.25), "36.25px,36.25px");
        assert_eq!(dash_style("5px,10px", 3.0), "5px,10px");
    }

    #[test]
    fn circle_path_rounds_radius() {
        let circle = |r| make_point_path(0, r);
        assert_eq!(circle(3.0), "M3,0A3,3 0 1,1 0,-3A3,3 0 0,1 3,0Z");
        assert_eq!(
            circle(6.324555),
            "M6.32,0A6.32,6.32 0 1,1 0,-6.32A6.32,6.32 0 0,1 6.32,0Z"
        );
        assert_eq!(circle(0.0), "M0,0A0,0 0 1,1 0,-0A0,0 0 0,1 0,0Z");
    }
}
