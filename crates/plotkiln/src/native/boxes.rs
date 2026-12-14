//! Box traces on the native route (phase 4, D2): calc, cross-trace calc,
//! drawing, style and the legend swatch, ported from src/traces/box.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.
//!
//! What is ported, for the box traces the gate lets through (sample data
//! only, no precomputed statistics, `sizemode: 'quartiles'`, no selection
//! styles):
//!
//! - src/traces/box/calc.js `calc` (`getPosArrays`, `makeBins`, the
//!   quartile methods, `computeLowerFence`, `computeUpperFence`, the
//!   outlier bounds and `computeNotchSpan`), with src/lib/search.js
//!   `findBin` (listed bins) and src/lib/stats.js `mean`, `stdev` and
//!   `interp`;
//! - src/traces/box/cross_trace_calc.js `crossTraceCalc` and
//!   `setPositionOffset` (`boxmode` group and overlay, `width`, the point
//!   pads);
//! - src/traces/box/plot.js `plotBoxAndWhiskers`, `plotPoints` (with
//!   src/lib/index.js `seedPseudoRandom` and `pseudoRandom`) and
//!   `plotBoxMean`, and src/components/drawing/index.js `translatePoints`;
//! - src/traces/box/style.js `style` and the parts of
//!   src/components/drawing/index.js `singlePointStyle` box points use
//!   (suspected outliers);
//! - src/components/legend/style.js `styleBoxes` (the square swatch, and
//!   the marker swatch of a strip chart).
//!
//! The jittered point positions are in data units and depend only on calc
//! and cross-trace calc, so they are found at the end of the calc stage
//! ([`place_points`]), where the native deadline is checked.

use crate::native::autorange::{find_extremes, ExtremeOpts, ExtremesAxis, Pad};
use crate::native::bar::distinct_vals;
use crate::native::calc::CalcState;
use crate::native::color;
use crate::native::convert::make_calcdata;
use crate::native::deadline::{Expired, Ticker};
use crate::native::defaults::MAX_POINTS;
use crate::native::draw::{num, Group, Node, Path, Style};
use crate::native::geom::{to_log, AxisGeom, Extremes};
use crate::native::jsnum::{js_string, math_max, math_min, pow_js};
use crate::native::model::{
    Axis, AxisType, BoxMean, BoxPoints, BoxPos, BoxTrace, FullFigure, Legend, Orientation,
    QuartileMethod, Trace, Visible,
};
use crate::native::reason;
use crate::native::scatter::{single_point_style, PointLook};
use crate::native::symbols::{is_open, make_point_path};
use crate::native::{Failure, NotEligible};

/// One sample point of a box (`cdi.pts2` item).
#[derive(Clone, Debug, PartialEq)]
pub struct BoxPt {
    /// `v`: the value.
    pub v: f64,
    /// `i`: the index in the trace's arrays.
    pub i: usize,
    /// The position coordinate plot.js gives the point (`pt.x` of a
    /// vertical box), after jitter; NaN until [`place_points`].
    pub p: f64,
    /// `so`: a suspected outlier.
    pub so: bool,
}

/// One calcdata item of a box trace: one box.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxItem {
    /// `pos`.
    pub pos: f64,
    /// `min`.
    pub min: f64,
    /// `max`.
    pub max: f64,
    /// `mean`.
    pub mean: f64,
    /// `sd` (NaN without `boxmean: 'sd'`).
    pub sd: f64,
    /// `med`.
    pub med: f64,
    /// `q1`.
    pub q1: f64,
    /// `q3`.
    pub q3: f64,
    /// `lf`: lower fence.
    pub lf: f64,
    /// `uf`: upper fence.
    pub uf: f64,
    /// `lo`: lower outlier bound.
    pub lo: f64,
    /// `uo`: upper outlier bound.
    pub uo: f64,
    /// `ln`: lower notch.
    pub ln: f64,
    /// `un`: upper notch.
    pub un: f64,
    /// `pts.length`.
    pub npts: usize,
    /// `pts2`: the points drawn, sorted by value.
    pub pts2: Vec<BoxPt>,
}

/// What calc and cross-trace calc keep for drawing a box trace.
#[derive(Clone, Debug, Default)]
pub struct TraceCalc {
    /// Extremes on the x axis.
    pub x: Extremes,
    /// Extremes on the y axis.
    pub y: Extremes,
    /// The boxes; empty for `t.empty` (and for a trace calc skipped).
    pub boxes: Vec<BoxItem>,
    /// `t.num`: `fullLayout._numBoxes` when calc reached the trace.
    pub num: usize,
    /// `t.dPos`.
    pub d_pos: f64,
    /// `t.bPos`.
    pub b_pos: f64,
    /// `t.bdPos`.
    pub bd_pos: f64,
    /// `t.wHover`.
    pub w_hover: f64,
}

/// The position and value axes of a box trace.
fn axes<'a, A>(trace: &BoxTrace, xa: &'a A, ya: &'a A) -> (&'a A, &'a A) {
    match trace.orientation {
        Orientation::H => (ya, xa),
        Orientation::V => (xa, ya),
    }
}

/// JavaScript truthiness of a number.
fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

/// Port of src/lib/search.js `findBin` for listed bins.
fn find_bin(val: f64, bins: &[f64], linelow: bool) -> isize {
    let n = bins.len();
    let bin_size = if n > 1 {
        (bins[n - 1] - bins[0]) / (n - 1) as f64
    } else {
        1.0
    };
    let asc = bin_size >= 0.0;
    let test = |a: f64, b: f64| match (asc, linelow) {
        (true, true) => a < b,
        (true, false) => a <= b,
        (false, true) => a >= b,
        (false, false) => a > b,
    };
    let val =
        val + bin_size * 1e-9 * (if linelow { -1.0 } else { 1.0 }) * (if asc { 1.0 } else { -1.0 });
    let (mut n1, mut n2, mut c) = (0usize, n, 0);
    while n1 < n2 && c < 100 {
        c += 1;
        let m = (n1 + n2) / 2;
        if test(bins[m], val) {
            n1 = m + 1;
        } else {
            n2 = m;
        }
    }
    n1 as isize - 1
}

/// Port of src/lib/stats.js `interp`; an empty array gives NaN (plotly.js
/// reads `undefined`).
fn interp(arr: &[f64], n: f64) -> f64 {
    let len = arr.len() as f64;
    let n = n * len - 0.5;
    if n < 0.0 {
        return arr.first().copied().unwrap_or(f64::NAN);
    }
    if n > len - 1.0 {
        return arr.last().copied().unwrap_or(f64::NAN);
    }
    let frac = n % 1.0;
    frac * arr[n.ceil() as usize] + (1.0 - frac) * arr[n.floor() as usize]
}

/// `computeLowerFence`: the last point within 1.5 IQR below q1.
fn lower_fence(q1: f64, q3: f64, vals: &[f64]) -> f64 {
    let n = vals.len();
    if n == 0 {
        return q1;
    }
    let i = (find_bin(2.5 * q1 - 1.5 * q3, vals, true) + 1).min(n as isize - 1);
    math_min(q1, vals[i.max(0) as usize])
}

/// `computeUpperFence`: the last point within 1.5 IQR above q3.
fn upper_fence(q1: f64, q3: f64, vals: &[f64]) -> f64 {
    let n = vals.len();
    if n == 0 {
        return q3;
    }
    let i = find_bin(2.5 * q3 - 1.5 * q1, vals, false).max(0);
    math_max(q3, vals[i as usize])
}

/// Port of src/traces/box/calc.js `calc` for sample data. `state.num_boxes`
/// is `fullLayout._numBoxes`, raised for a trace with at least one box.
pub fn calc(
    trace: &BoxTrace,
    xa: &Axis,
    ya: &Axis,
    state: &mut CalcState,
    ticker: &mut Ticker,
) -> Result<TraceCalc, Failure> {
    let (pa, va) = axes(trace, xa, ya);
    let (pcol, vcol) = match trace.orientation {
        Orientation::H => (&trace.y, &trace.x),
        Orientation::V => (&trace.x, &trace.y),
    };
    let num = state.num_boxes;
    // getPosArrays: the position column, `x0`, the name, or the box count
    let pos_array: Vec<Option<f64>> = match trace.pos {
        BoxPos::Num => vec![Some(num as f64); trace.len],
        BoxPos::Array | BoxPos::Single(_) => make_calcdata(pa, pcol, trace.len),
    };
    let known: Vec<f64> = pos_array.iter().flatten().copied().collect();
    let (pos_distinct, min_diff) = distinct_vals(&known);
    let d_pos = min_diff / 2.0;
    let val_array = make_calcdata(va, vcol, trace.len);

    // makeBins
    let p_len = pos_distinct.len();
    let mut bins: Vec<f64> = pos_distinct.iter().map(|x| x - d_pos).collect();
    bins.push(pos_distinct.last().copied().unwrap_or(f64::NAN) + d_pos);
    let mut per_bin: Vec<Vec<(f64, usize)>> = vec![Vec::new(); p_len];
    for (i, v) in val_array.iter().enumerate() {
        ticker.tick()?;
        let Some(v) = v.filter(|v| v.is_finite()) else {
            continue;
        };
        let n = find_bin(pos_array[i].unwrap_or(f64::NAN), &bins, false);
        if n >= 0 && (n as usize) < p_len {
            per_bin[n as usize].push((v, i));
        }
    }

    let sdmultiple = trace.sdmultiple.unwrap_or(f64::NAN);
    let mut min_lower_notch = f64::INFINITY;
    let mut max_upper_notch = f64::NEG_INFINITY;
    let mut boxes = Vec::new();
    for (k, mut pts) in per_bin.into_iter().enumerate() {
        if pts.is_empty() {
            continue;
        }
        // `sortByVal` (a stable sort)
        pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let vals: Vec<f64> = pts.iter().map(|p| p.0).collect();
        let n = vals.len();
        let mut sum = 0.0;
        for &v in &vals {
            ticker.tick()?;
            sum += v;
        }
        let mean = sum / n as f64;
        // A mean that overflows draws `undefined` into plotly.js's mean
        // path, which the port does not write (phase-4 review, R12). A
        // finite mean with an overflowing sd draws as plotly.js does.
        if trace.boxmean != BoxMean::No && !mean.is_finite() {
            return Err(Failure::NotEligible(NotEligible::new(
                reason::BOX_FEATURE,
                format!("data[{}]: the box mean overflows", trace.index),
            )));
        }
        let mut sq = 0.0;
        for &v in &vals {
            ticker.tick()?;
            sq += pow_js(v - mean, 2.0);
        }
        let sd = (sq / n as f64).sqrt() * sdmultiple;
        let med = interp(&vals, 0.5);
        let odd = n % 2 == 1;
        let (q1, q3) = match trace.quartilemethod {
            QuartileMethod::Exclusive if odd => {
                (interp(&vals[..n / 2], 0.5), interp(&vals[n / 2 + 1..], 0.5))
            }
            QuartileMethod::Inclusive if odd => {
                (interp(&vals[..n / 2 + 1], 0.5), interp(&vals[n / 2..], 0.5))
            }
            _ => (interp(&vals, 0.25), interp(&vals, 0.75)),
        };
        let lf = lower_fence(q1, q3, &vals);
        let uf = upper_fence(q1, q3, &vals);
        let span = 1.57 * (q3 - q1) / (n as f64).sqrt();
        let (ln, un) = (med - span, med + span);
        min_lower_notch = math_min(min_lower_notch, ln);
        max_upper_notch = math_max(max_upper_notch, un);
        let all = trace.points == BoxPoints::All;
        let pts2 = pts
            .iter()
            .filter(|p| all || p.0 < lf || p.0 > uf)
            .map(|&(v, i)| BoxPt {
                v,
                i,
                p: f64::NAN,
                so: false,
            })
            .collect();
        boxes.push(BoxItem {
            pos: pos_distinct[k],
            min: vals[0],
            max: vals[n - 1],
            mean,
            sd,
            med,
            q1,
            q3,
            lf,
            uf,
            lo: 4.0 * q1 - 3.0 * q3,
            uo: 4.0 * q3 - 3.0 * q1,
            ln,
            un,
            npts: n,
            pts2,
        });
    }

    let mut data = val_array;
    if trace.notched {
        let finite = |v: f64| v.is_finite().then_some(v);
        data.push(finite(min_lower_notch));
        data.push(finite(max_upper_notch));
    }
    let ext = find_extremes(
        &ExtremesAxis::of(va),
        &data,
        ExtremeOpts {
            padded: true,
            ..ExtremeOpts::default()
        },
    );
    let mut out = TraceCalc {
        boxes,
        num,
        d_pos,
        ..TraceCalc::default()
    };
    match trace.orientation {
        Orientation::H => out.x = ext,
        Orientation::V => out.y = ext,
    }
    if !out.boxes.is_empty() {
        state.num_boxes += 1;
    }
    Ok(out)
}

/// Weights in the drawn-element budget ([`check_budget`]). The cost of a
/// drawn element is mostly raster area, not count: a box path holds the
/// box, the median and both whiskers and can fill the plot's height, and a
/// bar can too. Measured at the budget on the phase-4 review machine
/// (render to PNG): 10,000 notched boxes spanning the plot 0.93 s; 7,140
/// such boxes with `boxmean: 'sd'` about 1 s; 50,000 full-height bars
/// 0.7 s; 100,000 scatter markers 1.0 s.
const BOX_WEIGHT: usize = 10;
/// A box's mean line (dashed, and a diamond with `boxmean: 'sd'`).
const BOX_MEAN_WEIGHT: usize = 4;
/// A bar or a histogram bin.
const BAR_WEIGHT: usize = 2;

/// The weighted drawn-element budget of phase 4, D9, over every trace
/// (one budget since the phase-4 review, R9): a scatter point counts 1, a
/// bar and a histogram bin (after the end-bin trim) [`BAR_WEIGHT`], a box
/// [`BOX_WEIGHT`], a box mean line [`BOX_MEAN_WEIGHT`] and a drawn box
/// point 1. A figure over [`MAX_POINTS`] is refused with `trace_feature`
/// before anything is drawn. `bars` holds the bar-like calcs and `calcs`
/// the box calcs, both per trace.
pub fn check_budget(
    fig: &FullFigure,
    bars: &[Option<crate::native::bar::TraceCalc>],
    calcs: &[Option<TraceCalc>],
) -> Result<(), Failure> {
    let mut drawn = 0;
    for ((t, b), c) in fig.traces.iter().zip(bars).zip(calcs) {
        match (t, b, c) {
            (Trace::Box(bx), _, Some(c)) => {
                let per_box = BOX_WEIGHT
                    + if bx.boxmean != BoxMean::No {
                        BOX_MEAN_WEIGHT
                    } else {
                        0
                    };
                drawn +=
                    per_box * c.boxes.len() + c.boxes.iter().map(|d| d.pts2.len()).sum::<usize>();
            }
            (Trace::Histogram(_) | Trace::Bar(_), Some(b), _) => drawn += BAR_WEIGHT * b.bars.len(),
            _ => drawn += t.len(),
        }
    }
    if drawn > MAX_POINTS {
        return Err(Failure::NotEligible(NotEligible::new(
            reason::TRACE_FEATURE,
            format!(
                "data: {drawn} drawn elements (most {MAX_POINTS}; a point counts 1, a bar or \
                 histogram bin {BAR_WEIGHT}, a box {BOX_WEIGHT}, a box mean line \
                 {BOX_MEAN_WEIGHT}, a box point 1)"
            ),
        )));
    }
    Ok(())
}

/// `posAxis.c2l(v, true)` during calc (the range is the one calc starts
/// from).
fn calc_c2l(ax: &Axis, v: f64) -> f64 {
    if ax.kind == AxisType::Log {
        to_log(v, true, ax.range).unwrap_or(f64::NAN)
    } else {
        v
    }
}

/// Port of src/traces/box/cross_trace_calc.js `crossTraceCalc`: the box
/// widths and offsets of both orientations, the forced minimum dtick of
/// the position axes and the position-axis extremes. `calcs` holds one
/// entry per trace of `fig` (`None` for other trace types).
pub fn cross_trace_calc(fig: &FullFigure, calcs: &mut [Option<TraceCalc>], state: &mut CalcState) {
    let Some(layout) = fig.boxes else {
        return;
    };
    for orientation in [Orientation::V, Orientation::H] {
        let (pa, letter) = match orientation {
            Orientation::H => (&fig.yaxis, 'y'),
            Orientation::V => (&fig.xaxis, 'x'),
        };
        let list: Vec<usize> = fig
            .traces
            .iter()
            .enumerate()
            .filter(|(i, t)| match t {
                Trace::Box(b) => {
                    b.visible == Visible::Yes
                        && b.orientation == orientation
                        && calcs[*i].as_ref().is_some_and(|c| !c.boxes.is_empty())
                }
                _ => false,
            })
            .map(|(i, _)| i)
            .collect();
        // setPositionOffset
        let mut point_list = Vec::new();
        let mut shown_pts = 0;
        for &i in &list {
            for b in &calcs[i].as_ref().expect("listed").boxes {
                point_list.push(calc_c2l(pa, b.pos));
                shown_pts += b.pts2.len();
            }
        }
        if point_list.is_empty() {
            continue;
        }
        let (vals, mut min_diff) = distinct_vals(&point_list);
        if pa.kind == AxisType::Category {
            min_diff = 1.0;
        }
        let d_pos0 = min_diff / 2.0;
        state.min_dtick(letter).update(
            pa.kind,
            min_diff,
            vals.first().copied().unwrap_or(f64::NAN),
            true,
        );
        let num_total = state.num_boxes;
        let group = layout.group && num_total > 1;
        let group_fraction = 1.0 - layout.gap;
        let group_gap_fraction = 1.0 - layout.groupgap;
        // `var ppadplus; var ppadminus;` inside the loop are function
        // scoped and only set on some paths: a trace keeps the pixel pads
        // an earlier trace of this orientation set
        let (mut ppadplus, mut ppadminus): (Option<f64>, Option<f64>) = (None, None);
        for &i in &list {
            let Trace::Box(trace) = &fig.traces[i] else {
                unreachable!("listed traces are boxes")
            };
            let t = calcs[i].as_mut().expect("listed");
            let width = trace.width;
            let (d_pos, bd_pos, b_pos, w_hover);
            if truthy(width) {
                d_pos = width / 2.0;
                bd_pos = d_pos;
                w_hover = d_pos;
                b_pos = 0.0;
            } else {
                d_pos = d_pos0;
                if group {
                    let n_og = trace.n_offset_groups;
                    let num = if n_og > 0 { n_og } else { num_total } as f64;
                    let shift = if n_og > 0 { trace.offset_index } else { t.num } as f64;
                    bd_pos = d_pos * group_fraction * group_gap_fraction / num;
                    b_pos = 2.0 * d_pos * (-0.5 + (shift + 0.5) / num) * group_fraction;
                    w_hover = d_pos * group_fraction / num;
                } else {
                    bd_pos = d_pos * group_fraction * group_gap_fraction;
                    b_pos = 0.0;
                    w_hover = d_pos;
                }
            }
            t.d_pos = d_pos;
            t.b_pos = b_pos;
            t.bd_pos = bd_pos;
            t.w_hover = w_hover;

            let (pushplus, pushminus) = (d_pos, d_pos);
            let edge = b_pos + bd_pos;
            let (edgeplus, edgeminus) = (edge, edge);
            let mut padded = truthy(width);
            let has_pts = trace.points != BoxPoints::No && shown_pts > 0;
            let (mut vpadplus, mut vpadminus) = (f64::NAN, f64::NAN);
            if has_pts {
                let (pointpos, jitter) = (trace.pointpos, trace.jitter);
                let ms = trace.marker_size / 2.0;
                let mut pp = 0.0;
                if pointpos + jitter >= 0.0 {
                    pp = edge * (pointpos + jitter);
                    if pp > pushplus {
                        padded = true;
                        ppadplus = Some(ms);
                        vpadplus = pp;
                    } else if pp > edgeplus {
                        ppadplus = Some(ms);
                        vpadplus = pushplus;
                    }
                }
                if pp <= pushplus {
                    vpadplus = pushplus;
                }
                let mut pm = 0.0;
                if pointpos - jitter <= 0.0 {
                    pm = -edge * (pointpos - jitter);
                    if pm > pushminus {
                        padded = true;
                        ppadminus = Some(ms);
                        vpadminus = pm;
                    } else if pm > edgeminus {
                        ppadminus = Some(ms);
                        vpadminus = pushminus;
                    }
                }
                if pm <= pushminus {
                    vpadminus = pushminus;
                }
            } else {
                vpadplus = pushplus;
                vpadminus = pushminus;
            }
            let pos: Vec<Option<f64>> = t.boxes.iter().map(|b| Some(b.pos)).collect();
            // N.B. SVG px-space positive/negative
            let (pmin, pplus) = if letter == 'x' {
                (ppadminus, ppadplus)
            } else {
                (ppadplus, ppadminus)
            };
            let ext = find_extremes(
                &ExtremesAxis::of(pa),
                &pos,
                ExtremeOpts {
                    padded,
                    vpadminus: Some(Pad::Scalar(vpadminus)),
                    vpadplus: Some(Pad::Scalar(vpadplus)),
                    vpad_linearized: true,
                    ppadminus: pmin.map(Pad::Scalar),
                    ppadplus: pplus.map(Pad::Scalar),
                    ..ExtremeOpts::default()
                },
            );
            if letter == 'x' {
                t.x = ext;
            } else {
                t.y = ext;
            }
        }
    }
}

/// `JITTERCOUNT`: points either side of a point that count for its
/// jitter.
const JITTER_COUNT: usize = 5;
/// `JITTERSPREAD`: the fraction of the spread to count as dense.
const JITTER_SPREAD: f64 = 0.01;

/// src/lib/index.js `seedPseudoRandom` and `pseudoRandom`.
struct PseudoRandom(u64);

impl PseudoRandom {
    fn seeded() -> PseudoRandom {
        PseudoRandom(2_000_000_000)
    }

    fn next(&mut self) -> f64 {
        loop {
            let last = self.0;
            self.0 = (69069 * self.0 + 1) % 4_294_967_296;
            // don't let consecutive values be too close together
            if (self.0 as i64 - last as i64).abs() >= 429_496_729 {
                return self.0 as f64 / 4_294_967_296.0;
            }
        }
    }
}

/// The point positions and suspected-outlier flags of plot.js
/// `plotPoints`, for every shown box trace with points: in data units,
/// from calc and cross-trace calc only.
pub fn place_points(fig: &FullFigure, calcs: &mut [Option<TraceCalc>]) -> Result<(), Expired> {
    let mut ticker = Ticker::default();
    for (t, c) in fig.traces.iter().zip(calcs.iter_mut()) {
        let (Trace::Box(trace), Some(c)) = (t, c) else {
            continue;
        };
        if trace.visible != Visible::Yes || trace.points == BoxPoints::No {
            continue;
        }
        let mut rng = PseudoRandom::seeded();
        let (b_pos, bd_pos) = (c.b_pos, c.bd_pos);
        for d in &mut c.boxes {
            let n = d.pts2.len();
            // normally use IQR, but if this is 0 or too small, use max-min
            let typical_spread = math_max((d.max - d.min) / 10.0, d.q3 - d.q1);
            let min_spread = typical_spread * 1e-9;
            let spread_limit = typical_spread * JITTER_SPREAD;
            let mut factors = Vec::with_capacity(n);
            let mut max_factor: f64 = 0.0;
            let jitter = truthy(trace.jitter);
            let mut new_jitter = f64::NAN;
            if jitter {
                if typical_spread == 0.0 {
                    max_factor = 1.0;
                    factors = vec![1.0; n];
                } else {
                    for i in 0..n {
                        ticker.tick()?;
                        let i0 = i.saturating_sub(JITTER_COUNT);
                        let i1 = (n - 1).min(i + JITTER_COUNT);
                        let mut pmin = d.pts2[i0].v;
                        let mut pmax = d.pts2[i1].v;
                        if trace.points != BoxPoints::All {
                            if d.pts2[i].v < d.lf {
                                pmax = math_min(pmax, d.lf);
                            } else {
                                pmin = math_max(pmin, d.uf);
                            }
                        }
                        let mut f =
                            (spread_limit * (i1 - i0) as f64 / (pmax - pmin + min_spread)).sqrt();
                        if f.is_nan() {
                            f = 0.0;
                        }
                        // Lib.constrain(|f|, 0, 1)
                        f = math_max(0.0, math_min(1.0, f.abs()));
                        factors.push(f);
                        max_factor = math_max(f, max_factor);
                    }
                }
                new_jitter = trace.jitter * 2.0 / if truthy(max_factor) { max_factor } else { 1.0 };
            }
            for (i, pt) in d.pts2.iter_mut().enumerate() {
                ticker.tick()?;
                let offset = if jitter {
                    new_jitter * factors[i] * (rng.next() - 0.5)
                } else {
                    0.0
                };
                pt.p = d.pos + b_pos + bd_pos * (trace.pointpos + offset);
                pt.so = trace.points == BoxPoints::Suspected && pt.v < d.uo && pt.v > d.lo;
            }
        }
    }
    Ok(())
}

/// A pixel coordinate as JavaScript prints `ax.c2p(...)`: `undefined` for
/// BADNUM.
fn px(v: Option<f64>) -> String {
    v.map_or_else(|| "undefined".to_string(), num)
}

/// `Lib.constrain` with `Math.min`/`Math.max` (NaN wins).
fn constrain(v: f64, v0: f64, v1: f64) -> f64 {
    if v0 > v1 {
        math_max(v1, math_min(v0, v))
    } else {
        math_max(v0, math_min(v1, v))
    }
}

/// The marker look of a box point (`singlePointStyle`; `d.so` takes the
/// outlier styles).
fn point_look(trace: &BoxTrace, so: bool) -> PointLook<'_> {
    if so {
        PointLook {
            symbol: trace.marker_symbol,
            opacity: trace.marker_opacity,
            line_width: trace.marker_line_outlierwidth,
            line_color: &trace.marker_line_outliercolor,
            fill: &trace.marker_outliercolor,
        }
    } else {
        // `(markerLineWidth + 1 || ...) - 1 || 0`
        let a = trace.marker_line_width + 1.0;
        let w = if truthy(a) { a - 1.0 } else { 0.0 };
        PointLook {
            symbol: trace.marker_symbol,
            opacity: trace.marker_opacity,
            line_width: if w.is_nan() { 0.0 } else { w },
            line_color: &trace.marker_line_color,
            fill: if trace.marker_color.is_empty() {
                "rgba(0,0,0,0)"
            } else {
                &trace.marker_color
            },
        }
    }
}

/// `singlePointStyle` for a box point: as [`single_point_style`], but a
/// box marker has no `line.dash`, so no `dashLine` call puts
/// `stroke-width` first on an open symbol.
fn point_style(look: &PointLook<'_>) -> String {
    if is_open(look.symbol) {
        let w = if truthy(look.line_width) {
            look.line_width
        } else {
            1.0
        };
        Style::new()
            .opacity(look.opacity)
            .stroke(look.fill)
            .stroke_width(w)
            .fill_none()
            .build()
    } else {
        single_point_style(look)
    }
}

/// `(marker.size || 6) / 2`.
fn marker_radius(size: f64) -> f64 {
    (if truthy(size) { size } else { 6.0 }) / 2.0
}

/// Draws one trace: the `<g class="trace boxes">` group in plot-area
/// coordinates, or `None` for a trace with no box (plot.js removes its
/// group).
///
/// Port of src/traces/box/plot.js `plot` for a static plot, followed by
/// style.js `style`.
pub fn draw(trace: &BoxTrace, calc: &TraceCalc, xa: &AxisGeom, ya: &AxisGeom) -> Option<Node> {
    if calc.boxes.is_empty() {
        return None;
    }
    let horizontal = trace.orientation == Orientation::H;
    let (pa, va) = axes(trace, xa, ya);
    let wd_pos = calc.bd_pos * trace.whiskerwidth;
    let wd_pos = if truthy(wd_pos) { wd_pos } else { 0.0 };
    let bd = calc.bd_pos;
    let nw = if trace.notched {
        1.0 - 2.0 * trace.notchwidth
    } else {
        1.0
    };
    let use_extremes = trace.points == BoxPoints::No;
    // `l2p(...) + bPosPxOffset`: BADNUM + 0 is NaN
    let l2p = |v: f64| pa.l2p(v).unwrap_or(f64::NAN);
    let c2p = |v: f64| va.c2p(v, true);

    let box_style = Style::new()
        .prop("vector-effect", "none")
        .stroke_width(trace.line_width)
        .stroke(&trace.line_color)
        .fill(&trace.fillcolor)
        .build();
    let mut box_paths = Vec::with_capacity(calc.boxes.len());
    let mut mean_paths = Vec::new();
    for d in &calc.boxes {
        let lcenter = pa.c2l(d.pos + calc.b_pos, true).unwrap_or(f64::NAN);
        let pos0 = num(l2p(lcenter - bd));
        let pos1 = num(l2p(lcenter + bd));
        let posc = num(l2p(lcenter));
        let posw0 = num(l2p(lcenter - wd_pos));
        let posw1 = num(l2p(lcenter + wd_pos));
        let posm0 = num(l2p(lcenter - bd * nw));
        let posm1 = num(l2p(lcenter + bd * nw));
        let q1v = c2p(d.q1);
        let q3v = c2p(d.q3);
        let (q1n, q3n) = (q1v.unwrap_or(f64::NAN), q3v.unwrap_or(f64::NAN));
        let m = num(constrain(
            c2p(d.med).unwrap_or(f64::NAN),
            math_min(q1n, q3n) + 1.0,
            math_max(q1n, q3n) - 1.0,
        ));
        let (q1, q3) = (px(q1v), px(q3v));
        let lf = px(c2p(if use_extremes { d.min } else { d.lf }));
        let uf = px(c2p(if use_extremes { d.max } else { d.uf }));
        let ln = px(c2p(d.ln));
        let un = px(c2p(d.un));
        let whiskers = trace.showwhiskers;
        let caps = trace.whiskerwidth != 0.0;
        let d_attr = if horizontal {
            let mut s = format!("M{m},{posm0}V{posm1}M{q1},{pos0}V{pos1}");
            if trace.notched {
                s += &format!("H{ln}L{m},{posm1}L{un},{pos1}");
            }
            s += &format!("H{q3}V{pos0}");
            if trace.notched {
                s += &format!("H{un}L{m},{posm0}L{ln},{pos0}");
            }
            s += "Z";
            if whiskers {
                s += &format!("M{q1},{posc}H{lf}M{q3},{posc}H{uf}");
                if caps {
                    s += &format!("M{lf},{posw0}V{posw1}M{uf},{posw0}V{posw1}");
                }
            }
            s
        } else {
            let mut s = format!("M{posm0},{m}H{posm1}M{pos0},{q1}H{pos1}");
            if trace.notched {
                s += &format!("V{ln}L{posm1},{m}L{pos1},{un}");
            }
            s += &format!("V{q3}H{pos0}");
            if trace.notched {
                s += &format!("V{un}L{posm0},{m}L{pos0},{ln}");
            }
            s += "Z";
            if whiskers {
                s += &format!("M{posc},{q1}V{lf}M{posc},{q3}V{uf}");
                if caps {
                    s += &format!("M{posw0},{lf}H{posw1}M{posw0},{uf}H{posw1}");
                }
            }
            s
        };
        box_paths.push(Node::Path(Path {
            transform_last: false,
            class: "box".into(),
            d: d_attr,
            translate: None,
            style: box_style.clone(),
        }));

        if trace.boxmean != BoxMean::No {
            let m = px(c2p(d.mean));
            let sl = px(c2p(d.mean - d.sd));
            let sh = px(c2p(d.mean + d.sd));
            let sd = trace.boxmean == BoxMean::Sd;
            let d_attr = if horizontal {
                let mut s = format!("M{m},{pos0}V{pos1}");
                if sd {
                    s += &format!("m0,0L{sl},{posc}L{m},{pos0}L{sh},{posc}Z");
                }
                s
            } else {
                let mut s = format!("M{pos0},{m}H{pos1}");
                if sd {
                    s += &format!("m0,0L{posc},{sl}L{pos0},{m}L{posc},{sh}Z");
                }
                s
            };
            let w = trace.line_width;
            mean_paths.push(Node::Path(Path {
                transform_last: false,
                class: "mean".into(),
                d: d_attr,
                translate: None,
                style: Style::new()
                    .fill_none()
                    .prop("vector-effect", "non-scaling-stroke")
                    .prop("stroke-width", &js_string(w))
                    .dasharray(&format!("{}px,{}px", js_string(2.0 * w), js_string(w)))
                    .stroke(&trace.line_color)
                    .build(),
            }));
        }
    }

    let mut children = box_paths;
    if trace.points != BoxPoints::No {
        let r = marker_radius(trace.marker_size);
        let path = make_point_path(trace.marker_symbol, r);
        let normal = point_style(&point_look(trace, false));
        let outlier = point_style(&point_look(trace, true));
        for d in &calc.boxes {
            let pts = d
                .pts2
                .iter()
                .map(|pt| {
                    let (x, y) = if horizontal {
                        (pt.v, pt.p)
                    } else {
                        (pt.p, pt.v)
                    };
                    // translatePoint: `c2p` without clipping, and no
                    // transform unless both are numbers
                    let translate = match (xa.c2p(x, false), ya.c2p(y, false)) {
                        (Some(x), Some(y)) if truthy(x) || truthy(y) => Some((x, y)),
                        _ => None,
                    };
                    Node::Path(Path {
                        transform_last: false,
                        class: "point".into(),
                        d: path.clone(),
                        translate,
                        style: if pt.so {
                            outlier.clone()
                        } else {
                            normal.clone()
                        },
                    })
                })
                .collect();
            children.push(Node::Group(Group::new("points", pts)));
        }
    }
    children.extend(mean_paths);
    let mut g = Group::new("trace boxes", children);
    g.style = Style::new().opacity(trace.opacity).build();
    Some(Node::Group(g))
}

/// `constants.MAX_MARKER_LINE_WIDTH` of the legend style.
const MAX_MARKER_LINE_WIDTH: f64 = 5.0;
/// `CST_MARKER_SIZE` of the legend style.
const CST_MARKER_SIZE: f64 = 12.0;

/// The swatch path of `styleBoxes`: `path.legendbox`, a square in the
/// box's line and fill, or for a strip chart (all points, transparent
/// box) the marker.
pub fn legend_swatch(trace: &BoxTrace, legend: &Legend, center: f64, cst_line_width: f64) -> Node {
    let constant = legend.itemsizing_constant;
    let translate = (center != 0.0).then_some((center, 0.0));
    if trace.points == BoxPoints::All
        && color::opacity(&trace.fillcolor) == 0.0
        && color::opacity(&trace.line_color) == 0.0
    {
        let size = if constant {
            CST_MARKER_SIZE
        } else {
            math_max(2.0, math_min(16.0, trace.marker_size))
        };
        return Node::Path(Path {
            class: "legendbox".into(),
            d: make_point_path(trace.marker_symbol, marker_radius(size)),
            translate,
            style: point_style(&point_look(trace, false)),
            transform_last: true,
        });
    }
    // boundLineWidth(undefined, trace.line, MAX_MARKER_LINE_WIDTH,
    // CST_MARKER_LINE_WIDTH)
    let w = if trace.line_width > 0.0 {
        if constant {
            cst_line_width
        } else {
            trace.line_width.min(MAX_MARKER_LINE_WIDTH)
        }
    } else {
        0.0
    };
    let mut style = Style::new().stroke_width(w).fill(&trace.fillcolor);
    if truthy(w) {
        style = style.stroke(&trace.line_color);
    }
    Node::Path(Path {
        class: "legendbox".into(),
        d: "M6,6H-6V-6H6Z".into(),
        translate,
        style: style.build(),
        transform_last: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_bin_matches_plotly() {
        let bins = [0.0, 1.0, 2.0, 3.0];
        assert_eq!(find_bin(1.0, &bins, false), 1);
        assert_eq!(find_bin(1.0, &bins, true), 0);
        assert_eq!(find_bin(-1.0, &bins, false), -1);
        assert_eq!(find_bin(9.0, &bins, false), 3);
        assert_eq!(find_bin(f64::NAN, &bins, false), -1);
        assert_eq!(find_bin(5.0, &[5.0], false), 0);
    }

    #[test]
    fn interp_follows_stats_js() {
        assert_eq!(interp(&[1.0, 2.0, 3.0, 4.0], 0.5), 2.5);
        assert_eq!(interp(&[1.0, 2.0, 3.0, 4.0], 0.25), 1.5);
        assert_eq!(interp(&[7.0], 0.25), 7.0);
        assert!(interp(&[], 0.5).is_nan());
    }

    #[test]
    fn pseudo_random_sequence() {
        let mut r = PseudoRandom::seeded();
        let a = r.next();
        // (69069 * 2e9 + 1) % 2^32 = 2087346689... checked against JS
        assert!((0.0..1.0).contains(&a));
        let mut prev = a;
        for _ in 0..100 {
            let b = r.next();
            assert!(((b - prev) * 4_294_967_296.0).abs() >= 429_496_729.0);
            prev = b;
        }
    }

    /// D9: the binning and quartile loops check the native deadline.
    #[test]
    fn calc_checks_the_deadline() {
        let y: Vec<f64> = (0..50_000).map(|i| f64::from(i % 97)).collect();
        let fig = serde_json::json!({"data": [{"type": "box", "y": y, "boxpoints": "all"}]});
        let full = supply(&fig, 700.0, 500.0).expect("eligible");
        assert!(crate::native::calc::try_calc_figure(&full).is_ok());
        let _g = crate::native::deadline::set(Some(std::time::Instant::now()));
        assert!(matches!(
            crate::native::calc::try_calc_figure(&full),
            Err(Failure::Deadline)
        ));
    }

    /// D9: the weighted drawn-element budget counts boxes, mean lines and
    /// points.
    #[test]
    fn drawn_element_budget() {
        let n = 2 * 8_000;
        let fig = |mean: bool| {
            serde_json::json!({"data": [{
                "type": "box",
                "x": (0..n).map(|i| i / 2).collect::<Vec<i32>>(),
                "y": (0..n).map(|i| i % 2).collect::<Vec<i32>>(),
                "boxpoints": false,
                "boxmean": mean,
            }]})
        };
        // 8,000 boxes: 80,000 without mean lines, 112,000 with
        let ok = supply(&fig(false), 700.0, 500.0).expect("eligible");
        assert!(crate::native::calc::try_calc_figure(&ok).is_ok());
        let over = supply(&fig(true), 700.0, 500.0).expect("eligible");
        match crate::native::calc::try_calc_figure(&over) {
            Err(Failure::NotEligible(ne)) => {
                assert_eq!(ne.reason, reason::TRACE_FEATURE);
                assert!(ne.detail.contains("112000 drawn elements"), "{}", ne.detail);
            }
            other => panic!("expected a refusal, got {:?}", other.map(|_| ())),
        }
        // one budget over every trace: 50,000 bars count 100,000 and fit;
        // one more scatter point does not
        let bars = |extra: usize| {
            serde_json::json!({"data": [
                {"type": "bar", "x": (0..50_000).collect::<Vec<i32>>(), "y": vec![1; 50_000]},
                {"x": (0..extra).collect::<Vec<usize>>(), "y": vec![1; extra]},
            ]})
        };
        let ok = supply(&bars(0), 700.0, 500.0).expect("eligible");
        assert!(crate::native::calc::try_calc_figure(&ok).is_ok());
        let over = supply(&bars(1), 700.0, 500.0).expect("eligible");
        match crate::native::calc::try_calc_figure(&over) {
            Err(Failure::NotEligible(ne)) => {
                assert!(ne.detail.contains("100001 drawn elements"), "{}", ne.detail)
            }
            other => panic!("expected a refusal, got {:?}", other.map(|_| ())),
        }
    }

    #[test]
    fn an_overflowing_box_mean_is_refused() {
        let fig = serde_json::json!({"data": [{
            "type": "box", "y": [1.7e308, 1.7e308], "boxmean": true,
        }]});
        let f = supply(&fig, 700.0, 500.0).expect("eligible");
        match crate::native::calc::try_calc_figure(&f) {
            Err(Failure::NotEligible(ne)) => {
                assert_eq!(ne.reason, reason::BOX_FEATURE);
                assert!(ne.detail.contains("mean overflows"), "{}", ne.detail);
            }
            other => panic!("expected a refusal, got {:?}", other.map(|_| ())),
        }
    }

    // ---- against plotly.js ------------------------------------------------

    use std::path::PathBuf;
    use std::sync::Arc;

    use serde_json::Value;

    use crate::fonts::{FontConfig, Fonts};
    use crate::native::calc::{calc_figure, Calc};
    use crate::native::supply_defaults as supply;

    fn tests_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
    }

    fn load(p: PathBuf) -> Value {
        let s = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        serde_json::from_str(&s).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }

    /// The fixtures of `tests/figures/native` with a box trace, with their
    /// goldens and plotly.js's trace groups.
    fn box_fixtures() -> Vec<(String, Value, Value, Value)> {
        let t = tests_dir();
        let mut names: Vec<String> = std::fs::read_dir(t.join("figures/native"))
            .unwrap()
            .filter_map(|e| {
                let n = e.ok()?.file_name().into_string().ok()?;
                n.strip_suffix(".json").map(str::to_string)
            })
            .collect();
        names.sort();
        let mut out = Vec::new();
        for name in names {
            let fig = load(t.join(format!("figures/native/{name}.json")));
            let boxes = fig["data"]
                .as_array()
                .is_some_and(|d| d.iter().any(|t| t["type"] == "box"));
            if !boxes {
                continue;
            }
            let golden = load(t.join(format!("goldens/{name}.json")));
            let svg = load(t.join(format!("data/scatter/svg/{name}.json")));
            out.push((name, fig, golden, svg));
        }
        out
    }

    fn supplied(name: &str, fig: &Value, golden: &Value) -> FullFigure {
        let w = golden["figure"]["width"].as_f64().unwrap();
        let h = golden["figure"]["height"].as_f64().unwrap();
        let full = supply(fig, w, h).unwrap_or_else(|e| panic!("{name}: not eligible: {e:?}"));
        crate::native::components::colorscale::with_colors(full)
    }

    /// A number of the golden (`null` or absent for NaN and BADNUM).
    fn num_of(v: Option<&Value>) -> Option<f64> {
        v.and_then(Value::as_f64)
    }

    fn same(a: f64, b: f64) -> bool {
        a == b || (a - b).abs() <= 1e-9 * a.abs().max(b.abs())
    }

    /// A native number against the golden's (`null` for NaN).
    fn check(bad: &mut Vec<String>, ctx: &str, k: &str, ours: f64, theirs: Option<&Value>) {
        let w = num_of(theirs);
        let ok = match w {
            Some(w) => same(ours, w),
            None => !ours.is_finite(),
        };
        if !ok {
            bad.push(format!("{ctx}.{k}: native {ours} != plotly.js {w:?}"));
        }
    }

    /// calc and cross-trace calc: every box's statistics, its points with
    /// their jittered positions, `t` and the trace's `_extremes`, against
    /// plotly.js's calcdata.
    #[test]
    fn calcdata_matches_plotly() {
        let fixtures = box_fixtures();
        assert!(fixtures.len() >= 40, "only {} box figures", fixtures.len());
        let mut bad = Vec::new();
        let mut boxes = 0;
        let mut points = 0;
        for (name, fig, golden, _) in &fixtures {
            let full = supplied(name, fig, golden);
            let out = calc_figure(&full);
            let gcd = golden["calcdata"].as_array().expect("calcdata");
            let gtr = golden["traces"].as_array().expect("traces");
            let shown: Vec<(&Value, &Value)> = gcd
                .iter()
                .zip(gtr)
                .filter(|(_, t)| t["visible"] != false)
                .collect();
            for (t, (c, (gc, gt))) in full.traces.iter().zip(out.calcs.iter().zip(shown)) {
                let Calc::Box(c) = c else { continue };
                if gt["visible"] != true {
                    continue;
                }
                let ctx = format!("{name} trace {}", t.index());
                let gp = gc["points"].as_array().cloned().unwrap_or_default();
                let empty = gc["t"]["empty"] == true;
                if empty != c.boxes.is_empty() || (!empty && gp.len() != c.boxes.len()) {
                    bad.push(format!(
                        "{ctx}: {} boxes, plotly.js {} (empty {empty})",
                        c.boxes.len(),
                        gp.len()
                    ));
                    continue;
                }
                for (i, (b, g)) in c.boxes.iter().zip(&gp).enumerate() {
                    boxes += 1;
                    let cx = format!("{ctx} [{i}]");
                    for (k, v) in [
                        ("pos", b.pos),
                        ("q1", b.q1),
                        ("med", b.med),
                        ("q3", b.q3),
                        ("lf", b.lf),
                        ("uf", b.uf),
                        ("lo", b.lo),
                        ("uo", b.uo),
                        ("mean", b.mean),
                        ("sd", b.sd),
                        ("ln", b.ln),
                        ("un", b.un),
                        ("min", b.min),
                        ("max", b.max),
                    ] {
                        check(&mut bad, &cx, k, v, g.get(k));
                    }
                    if num_of(g.get("npts")) != Some(b.npts as f64) {
                        bad.push(format!("{cx}.npts: native {}", b.npts));
                    }
                    if num_of(g.get("npts2")) != Some(b.pts2.len() as f64) {
                        bad.push(format!("{cx}.npts2: native {}", b.pts2.len()));
                    }
                    let Some(gpts) = g["pts2"].as_array() else {
                        continue;
                    };
                    let horizontal =
                        matches!(t, Trace::Box(bt) if bt.orientation == Orientation::H);
                    for (j, (p, gpt)) in b.pts2.iter().zip(gpts).enumerate() {
                        points += 1;
                        let px = format!("{cx}.pts2[{j}]");
                        check(&mut bad, &px, "v", p.v, gpt.get("v"));
                        if num_of(gpt.get("i")) != Some(p.i as f64) {
                            bad.push(format!("{px}.i: native {}", p.i));
                        }
                        let (pk, vk) = if horizontal { ("y", "x") } else { ("x", "y") };
                        if t.visible() == Visible::Yes && gpt.get(pk).is_some() {
                            check(&mut bad, &px, pk, p.p, gpt.get(pk));
                            check(&mut bad, &px, vk, p.v, gpt.get(vk));
                        }
                        if (gpt["so"] == true) != p.so {
                            bad.push(format!("{px}.so: native {}", p.so));
                        }
                    }
                }
                if !empty {
                    let gt_t = &gc["t"];
                    check(&mut bad, &ctx, "t.num", c.num as f64, gt_t.get("num"));
                    for (k, v) in [
                        ("dPos", c.d_pos),
                        ("bPos", c.b_pos),
                        ("bdPos", c.bd_pos),
                        ("wHover", c.w_hover),
                    ] {
                        check(&mut bad, &ctx, &format!("t.{k}"), v, gt_t.get(k));
                    }
                }
                for (letter, ex) in [("x", &c.x), ("y", &c.y)] {
                    let ge = &gt["_extremes"][letter];
                    for (side, ours) in [("min", &ex.min), ("max", &ex.max)] {
                        let theirs = ge[side].as_array().cloned().unwrap_or_default();
                        let ok = ours.len() == theirs.len()
                            && ours.iter().zip(&theirs).all(|(o, g)| {
                                num_of(g.get("val")).is_some_and(|v| same(o.val, v))
                                    && num_of(g.get("pad")).is_some_and(|p| same(o.pad, p))
                                    && g["extrapad"] == o.extrapad
                            });
                        if !ok {
                            bad.push(format!(
                                "{ctx} _extremes.{letter}.{side}: native {ours:?} != plotly.js {theirs:?}"
                            ));
                        }
                    }
                }
            }
        }
        assert!(boxes > 80, "only {boxes} boxes");
        assert!(points > 500, "only {points} points");
        assert!(
            bad.is_empty(),
            "{} mismatches:\n{}",
            bad.len(),
            bad.join("\n")
        );
    }

    /// The whole native layout: the box trace groups of the native SVG are
    /// the text of plotly.js's.
    #[test]
    fn trace_groups_match_plotly_svg() {
        let fonts = Arc::new(Fonts::new(FontConfig::default()));
        let mut bad = Vec::new();
        let mut groups = 0;
        for (name, fig, golden, svg) in &box_fixtures() {
            let full = supplied(name, fig, golden);
            let doc = crate::native::plot::layout_figure(&full, &fonts)
                .unwrap_or_else(|e| panic!("{name}: {e:?}"));
            let text = crate::native::svg::write_plotly_text(&doc);
            // with the bar and scatter groups of the figures that mix them
            for (key, kind) in [("boxes", "boxes"), ("bars", "bars"), ("traces", "scatter")] {
                let want: Vec<String> = svg[key]
                    .as_array()
                    .map(|a| a.iter().map(|s| plain(s.as_str().unwrap())).collect())
                    .unwrap_or_default();
                let got: Vec<String> = groups_of(&text, kind)
                    .into_iter()
                    .map(str::to_string)
                    .collect();
                groups += want.len();
                if got != want {
                    let first = got
                        .iter()
                        .zip(&want)
                        .find(|(a, b)| a != b)
                        .map(|(a, b)| format!("\n  native   {a}\n  plotly.js {b}"))
                        .unwrap_or_else(|| {
                            format!(" ({} groups, plotly.js {})", got.len(), want.len())
                        });
                    bad.push(format!("{name} {kind}:{first}"));
                }
            }
        }
        assert!(groups > 50, "only {groups} groups");
        assert!(
            bad.is_empty(),
            "{} mismatches:\n{}",
            bad.len(),
            bad.join("\n")
        );
    }

    /// A plotly.js trace group without its uid class and empty transforms.
    fn plain(group: &str) -> String {
        let mut s = group.replace(" transform=\"\"", "");
        let key = "<g class=\"trace scatter trace";
        if let Some(i) = s.find(key) {
            let start = i + key.len() - " trace".len();
            let end = start + s[start..].find('"').unwrap();
            s.replace_range(start..end, "");
        }
        s
    }

    /// The `<g class="trace KIND ...">` groups of an SVG, as text.
    fn groups_of<'a>(svg: &'a str, kind: &str) -> Vec<&'a str> {
        let key = format!("<g class=\"trace {kind}");
        let mut out = Vec::new();
        let mut pos = 0;
        while let Some(i) = svg[pos..].find(&key).map(|i| i + pos) {
            let mut depth = 0i32;
            let mut j = i;
            loop {
                let lt = j + svg[j..].find('<').unwrap();
                let gt = lt + svg[lt..].find('>').unwrap();
                let tag = &svg[lt..=gt];
                if tag.starts_with("</g") {
                    depth -= 1;
                } else if tag.starts_with("<g") && !tag.ends_with("/>") {
                    depth += 1;
                }
                j = gt + 1;
                if depth == 0 {
                    break;
                }
            }
            out.push(&svg[i..j]);
            pos = j;
        }
        out
    }
}
