//! Bar traces on the native route: calc, cross-trace calc (grouping,
//! overlaying and stacking), drawing and the legend swatch, ported from
//! src/traces/bar.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.
//!
//! What is ported, for the bar traces the gate lets through (no `base`,
//! scalar `offset` and `width`, no text, no colorscales, no patterns, no
//! rounded corners, no `barnorm`, no error bars):
//!
//! - src/traces/bar/calc.js `calc` and arrays_to_calcdata.js (`mc`);
//! - src/traces/bar/cross_trace_calc.js `crossTraceCalc`,
//!   `setGroupPositions` (all four `barmode`s), `initBase`,
//!   `setOffsetAndWidth`, `applyAttributes`, `setBarCenterAndWidth`,
//!   `updatePositionAxis`, `setBaseAndTop`, `stackBars`,
//!   `unhideBarsWithinTrace` and the `p0`/`p1`/`s0`/`s1` part of
//!   `collectExtents`;
//! - src/traces/bar/sieve.js `Sieve` and src/lib/search.js `distinctVals`;
//! - src/plots/cartesian/axes.js `minDtick`;
//! - src/traces/bar/plot.js `plot` (the rectangle path of a static plot),
//!   style.js `style` and src/components/drawing/index.js
//!   `singlePointStyle` (the parts bars use);
//! - src/components/legend/style.js `styleBarLike` (square swatch).

use std::collections::HashMap;

use crate::native::autorange::{find_extremes, ExtremeOpts, ExtremesAxis};
use crate::native::calc::{CalcState, MinDtick};
use crate::native::convert::make_calcdata;
use crate::native::draw::{num, Group, Node, Path, Style};
use crate::native::geom::{AxisGeom, Extremes};
use crate::native::jsnum::{js_round, js_string};
use crate::native::model::{
    Axis, AxisType, Bar, BarLayout, BarMode, FullFigure, Legend, Orientation, PerPoint, Visible,
};

/// One calcdata item of a bar trace.
#[derive(Clone, Debug, PartialEq)]
pub struct BarPoint {
    /// `p`: the position, `None` for BADNUM.
    pub p: Option<f64>,
    /// `s`: the size, `None` for BADNUM.
    pub s: Option<f64>,
    /// `b`: the base the bar starts from.
    pub b: f64,
}

/// What calc and cross-trace calc keep for drawing a bar trace.
#[derive(Clone, Debug, Default)]
pub struct TraceCalc {
    /// Extremes on the x axis.
    pub x: Extremes,
    /// Extremes on the y axis.
    pub y: Extremes,
    /// The calcdata, `_length` long.
    pub bars: Vec<BarPoint>,
    /// `t.poffset` after `applyAttributes`.
    pub poffset: f64,
    /// `t.barwidth` after `applyAttributes`.
    pub barwidth: f64,
    /// `cd[0].width1`: the bin width of a histogram that collapsed to one
    /// bin (histogram/calc.js), which the sieve uses as `minDiff`.
    pub width1: Option<f64>,
}

/// Port of src/traces/bar/calc.js `calc`: positions and sizes from the
/// columns, converted by the position and size axes (`makeCalcdata`).
/// `initBase` gives every bar `b = 0` (the gate refuses `base`).
pub fn calc(trace: &Bar, xa: &Axis, ya: &Axis) -> TraceCalc {
    let (size, pos) = match trace.orientation {
        Orientation::H => (
            make_calcdata(xa, &trace.x, trace.len),
            make_calcdata(ya, &trace.y, trace.len),
        ),
        Orientation::V => (
            make_calcdata(ya, &trace.y, trace.len),
            make_calcdata(xa, &trace.x, trace.len),
        ),
    };
    let n = pos.len().min(size.len());
    TraceCalc {
        bars: (0..n)
            .map(|i| BarPoint {
                p: pos[i],
                s: size[i],
                b: 0.0,
            })
            .collect(),
        ..TraceCalc::default()
    }
}

/// `t` of one calc trace while cross-trace calc runs.
#[derive(Clone, Copy, Debug)]
struct T {
    barwidth: f64,
    poffset: f64,
    offsetindex: usize,
}

/// Port of src/lib/search.js `distinctVals` for numbers.
pub(crate) fn distinct_vals(vals_in: &[f64]) -> (Vec<f64>, f64) {
    let mut vals = vals_in.to_vec();
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if vals.is_empty() {
        // `(undefined - undefined) || 1`
        return (Vec::new(), 1.0);
    }
    let last = vals.len() - 1;
    let span = vals[last] - vals[0];
    let mut min_diff = if span != 0.0 && !span.is_nan() {
        span
    } else {
        1.0
    };
    let err_diff = min_diff / (if last == 0 { 1 } else { last }) as f64 / 10000.0;
    let mut new_vals = Vec::new();
    let mut pre: Option<f64> = None;
    for &v in &vals {
        match pre {
            None => {
                new_vals.push(v);
                pre = Some(v);
            }
            Some(p) => {
                let diff = v - p;
                if diff > err_diff {
                    min_diff = min_diff.min(diff);
                    new_vals.push(v);
                    pre = Some(v);
                }
            }
        }
    }
    (new_vals, min_diff)
}

/// Port of src/traces/bar/sieve.js `Sieve`.
struct Sieve {
    /// The calc traces in this sieve (indices into the figure's traces).
    traces: Vec<usize>,
    sep_neg_val: bool,
    overlap_no_merge: bool,
    positions_len: usize,
    distinct_positions: Vec<f64>,
    min_diff: f64,
    bin_width: f64,
    bins: HashMap<String, f64>,
}

impl Sieve {
    fn new(
        traces: Vec<usize>,
        calcs: &[TraceCalc],
        pos_axis: &Axis,
        sep_neg_val: bool,
        overlap_no_merge: bool,
    ) -> Sieve {
        // `bar.p`, or `bar[axLetter]` when p is undefined: the native calc
        // never sets the latter before a sieve that reads positions, so a
        // BADNUM position is skipped.
        let positions: Vec<f64> = traces
            .iter()
            .flat_map(|&i| calcs[i].bars.iter().filter_map(|b| b.p))
            .collect();
        // "for single-bin histograms - see histogram/calc"
        let width1 = traces
            .iter()
            .filter_map(|&i| calcs[i].width1.filter(|&w| truthy(w)))
            .fold(f64::INFINITY, |a, w| if w < a { w } else { a });
        let (distinct, mut min_diff) = distinct_vals(&positions);
        if width1 != f64::INFINITY {
            min_diff = if distinct.len() == 1 {
                width1
            } else {
                min_diff.min(width1)
            };
        }
        if pos_axis.kind == AxisType::Category {
            min_diff = 1.0;
        }
        Sieve {
            traces,
            sep_neg_val,
            overlap_no_merge,
            positions_len: positions.len(),
            distinct_positions: distinct,
            min_diff,
            bin_width: min_diff,
            bins: HashMap::new(),
        }
    }

    /// `getLabel`.
    fn label(&self, position: Option<f64>, group: usize, value: f64) -> String {
        let prefix = if value < 0.0 && self.sep_neg_val {
            'v'
        } else {
            '^'
        };
        let label = match position {
            None if self.overlap_no_merge => "undefined".to_string(),
            None => "NaN".to_string(),
            Some(p) if self.overlap_no_merge => js_string(p),
            Some(p) => js_string(js_round(p / self.bin_width)),
        };
        format!("{prefix}{label}g{group}")
    }

    /// `put`: stores `old + value` and returns `old` (`bins[label] || 0`).
    fn put(&mut self, position: Option<f64>, group: usize, value: f64) -> f64 {
        let label = self.label(position, group, value);
        let old = self.bins.get(&label).copied().map_or(0.0, or_zero);
        self.bins.insert(label, old + value);
        old
    }
}

/// JavaScript `x || 0` for a number.
fn or_zero(x: f64) -> f64 {
    if x.is_nan() {
        0.0
    } else {
        x
    }
}

/// JavaScript truthiness of a number.
fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

/// The state of one cross-trace calc.
struct Cross<'a> {
    fig: &'a FullFigure,
    layout: BarLayout,
    calcs: Vec<TraceCalc>,
    t: Vec<T>,
}

impl Cross<'_> {
    /// The bar-like trace `i` (only bar-like traces are in a sieve).
    fn bar(&self, i: usize) -> &Bar {
        self.fig.traces[i]
            .bar_like()
            .expect("only bar-like traces are in a sieve")
    }

    /// Port of `setOffsetAndWidth` (with `applyAttributes`,
    /// `setBarCenterAndWidth` and `updatePositionAxis`).
    fn set_offset_and_width(&mut self, pa: &Axis, pa_md: &mut MinDtick, sieve: &mut Sieve) {
        let n_traces = sieve.traces.len();
        let overlap = sieve.positions_len != sieve.distinct_positions.len();
        let bar_group_width = sieve.min_diff * (1.0 - self.layout.gap);
        for (i, &ti) in sieve.traces.iter().enumerate() {
            let (n_og, oi) = {
                let b = self.bar(ti);
                (b.n_offset_groups as f64, b.offset_index)
            };
            let plus = if n_og > 0.0 {
                bar_group_width / n_og
            } else if overlap {
                bar_group_width / n_traces as f64
            } else {
                bar_group_width
            };
            let barwidth = plus * (1.0 - self.layout.groupgap);
            let poffset = if n_og > 0.0 {
                ((2.0 * oi as f64 + 1.0 - n_og) * plus - barwidth) / 2.0
            } else if overlap {
                ((2.0 * i as f64 + 1.0 - n_traces as f64) * plus - barwidth) / 2.0
            } else {
                -barwidth / 2.0
            };
            self.t[ti] = T {
                barwidth,
                poffset,
                offsetindex: oi,
            };
        }
        // stack bars that only differ by rounding
        sieve.bin_width = self.t[sieve.traces[0]].barwidth / 100.0;

        // applyAttributes: scalar offset and width.
        for &ti in &sieve.traces {
            let (offset, width) = {
                let b = self.bar(ti);
                (b.offset, b.width)
            };
            let t = &mut self.t[ti];
            let initial_poffset = t.poffset;
            if let Some(o) = offset {
                t.poffset = o;
            }
            if let Some(w) = width {
                let initial_barwidth = t.barwidth;
                t.barwidth = w;
                if offset.is_none() {
                    t.poffset = initial_poffset + (initial_barwidth - w) / 2.0;
                }
            }
        }

        // setBarCenterAndWidth stores `p + poffset + w / 2` for hover; the
        // drawing reads `p0`/`p1` instead, so nothing to keep here.

        // updatePositionAxis
        pa_md.update(
            pa.kind,
            sieve.min_diff,
            sieve
                .distinct_positions
                .first()
                .copied()
                .unwrap_or(f64::NAN),
            overlap,
        );
        let vpad = sieve.min_diff / 2.0;
        for &ti in &sieve.traces {
            let (width, offset) = {
                let b = self.bar(ti);
                (b.width, b.offset)
            };
            let t = self.t[ti];
            let c = &self.calcs[ti];
            let mut pts: Vec<Option<f64>> = Vec::with_capacity(c.bars.len() * 4);
            for bar in &c.bars {
                let p = bar.p.unwrap_or(f64::NAN);
                pts.push(Some(p - vpad));
                pts.push(Some(p + vpad));
            }
            if width.is_some_and(truthy) || offset.is_some_and(truthy) {
                for bar in &c.bars {
                    let l = bar.p.unwrap_or(f64::NAN) + t.poffset;
                    pts.push(Some(l));
                    pts.push(Some(l + t.barwidth));
                }
            }
            let letter = pos_letter(self.bar(ti).orientation);
            let ext = find_extremes(&self.extremes_axis(letter), &pts, ExtremeOpts::default());
            self.set_extremes(ti, letter, ext);
        }
    }

    /// The axis of `letter` as `findExtremes` reads it.
    fn extremes_axis(&self, letter: char) -> ExtremesAxis {
        ExtremesAxis::of(if letter == 'x' {
            &self.fig.xaxis
        } else {
            &self.fig.yaxis
        })
    }

    fn set_extremes(&mut self, ti: usize, letter: char, ext: Extremes) {
        if letter == 'x' {
            self.calcs[ti].x = ext;
        } else {
            self.calcs[ti].y = ext;
        }
    }

    /// Port of `setBaseAndTop`: the size axis takes zero and every top.
    fn set_base_and_top(&mut self, sieve: &Sieve) {
        for &ti in &sieve.traces {
            let c = &self.calcs[ti];
            let pts: Vec<Option<f64>> = c
                .bars
                .iter()
                .map(|bar| Some(bar.b + bar.s.unwrap_or(f64::NAN)))
                .collect();
            // `!bar.hasB || !bar.b`: no bar has a base. `findExtremes` honours
            // `tozero` on a linear axis only.
            let tozero = !c.bars.is_empty();
            let letter = size_letter(self.bar(ti).orientation);
            let opts = ExtremeOpts {
                padded: true,
                tozero,
                ..ExtremeOpts::default()
            };
            let ext = find_extremes(&self.extremes_axis(letter), &pts, opts);
            self.set_extremes(ti, letter, ext);
        }
    }

    /// Port of `stackBars` (no `barnorm`).
    fn stack_bars(&mut self, sieve: &mut Sieve) {
        for k in 0..sieve.traces.len() {
            let ti = sieve.traces[k];
            let oi = self.t[ti].offsetindex;
            let mut pts = Vec::new();
            for bar in self.calcs[ti].bars.iter_mut() {
                let Some(s) = bar.s else { continue };
                let value = s + bar.b;
                let base = sieve.put(bar.p, oi, value);
                bar.b = base;
                pts.push(Some(base + value));
            }
            let letter = size_letter(self.bar(ti).orientation);
            let opts = ExtremeOpts {
                padded: true,
                tozero: true,
                ..ExtremeOpts::default()
            };
            let ext = find_extremes(&self.extremes_axis(letter), &pts, opts);
            self.set_extremes(ti, letter, ext);
        }
    }

    /// Port of `unhideBarsWithinTrace`: bars of one trace at one position
    /// stack on each other in group mode.
    fn unhide_bars_within_trace(&mut self, sieve: &Sieve, pa: &Axis) {
        for &ti in &sieve.traces {
            let oi = self.t[ti].offsetindex;
            let mut in_trace = Sieve::new(vec![ti], &self.calcs, pa, true, true);
            for bar in self.calcs[ti].bars.iter_mut() {
                if bar.p.is_none() {
                    continue;
                }
                let value = bar.b + bar.s.unwrap_or(f64::NAN);
                let base = in_trace.put(bar.p, oi, value);
                if truthy(base) {
                    bar.b = base;
                }
            }
        }
    }

    /// Port of `setGroupPositionsInOverlayMode` (no `barnorm`).
    fn overlay(&mut self, pa: &Axis, md: &mut MinDtick, traces: &[usize]) {
        for &ti in traces {
            let mut sieve = Sieve::new(vec![ti], &self.calcs, pa, false, true);
            self.set_offset_and_width(pa, md, &mut sieve);
            self.set_base_and_top(&sieve);
        }
    }

    /// Port of `setGroupPositions` for one direction.
    fn set_group_positions(&mut self, pa: &Axis, md: &mut MinDtick, traces: &[usize]) {
        if traces.is_empty() {
            return;
        }
        match self.layout.mode {
            BarMode::Overlay => self.overlay(pa, md, traces),
            BarMode::Group => {
                // Traces with an offset are overlaid, not grouped.
                let (excluded, included): (Vec<usize>, Vec<usize>) = traces
                    .iter()
                    .partition(|&&ti| self.bar(ti).offset.is_some());
                if !included.is_empty() {
                    let mut sieve = Sieve::new(included, &self.calcs, pa, false, true);
                    self.set_offset_and_width(pa, md, &mut sieve);
                    self.unhide_bars_within_trace(&sieve, pa);
                    self.set_base_and_top(&sieve);
                }
                if !excluded.is_empty() {
                    self.overlay(pa, md, &excluded);
                }
            }
            BarMode::Stack | BarMode::Relative => {
                // No trace has a base, so every trace stacks.
                let mut sieve = Sieve::new(
                    traces.to_vec(),
                    &self.calcs,
                    pa,
                    self.layout.mode == BarMode::Relative,
                    false,
                );
                self.set_offset_and_width(pa, md, &mut sieve);
                self.stack_bars(&mut sieve);
            }
        }
        for &ti in traces {
            let t = self.t[ti];
            self.calcs[ti].poffset = t.poffset;
            self.calcs[ti].barwidth = t.barwidth;
        }
    }
}

/// The letter of the position axis.
fn pos_letter(o: Orientation) -> char {
    match o {
        Orientation::V => 'x',
        Orientation::H => 'y',
    }
}

/// The letter of the size axis.
fn size_letter(o: Orientation) -> char {
    match o {
        Orientation::V => 'y',
        Orientation::H => 'x',
    }
}

/// Port of src/traces/bar/cross_trace_calc.js `crossTraceCalc` for the one
/// subplot. `calcs` holds the calc result of every trace of `fig` (entries
/// of other trace types are ignored); returns the calcs of the bar-like
/// traces ([`crate::native::model::Trace::bar_like`]: bars and histograms), in
/// the same order (`None` for other traces). `Axes.minDtick` updates
/// `state`'s `_minDtick` of the position axes.
pub fn cross_trace_calc(
    fig: &FullFigure,
    calcs: Vec<Option<TraceCalc>>,
    state: &mut CalcState,
) -> Vec<Option<TraceCalc>> {
    let Some(layout) = fig.bar else {
        return calcs;
    };
    let n = fig.traces.len();
    let present: Vec<bool> = calcs.iter().map(Option::is_some).collect();
    let mut cross = Cross {
        fig,
        layout,
        calcs: calcs.into_iter().map(Option::unwrap_or_default).collect(),
        t: vec![
            T {
                barwidth: f64::NAN,
                poffset: f64::NAN,
                offsetindex: 0,
            };
            n
        ],
    };
    let mut vert = Vec::new();
    let mut horz = Vec::new();
    for (i, t) in fig.traces.iter().enumerate() {
        if let Some(b) = t.bar_like() {
            if b.visible == Visible::Yes {
                match b.orientation {
                    Orientation::V => vert.push(i),
                    Orientation::H => horz.push(i),
                }
            }
        }
    }
    cross.set_group_positions(&fig.xaxis, &mut state.min_dtick[0], &vert);
    cross.set_group_positions(&fig.yaxis, &mut state.min_dtick[1], &horz);
    cross
        .calcs
        .into_iter()
        .zip(present)
        .map(|(c, p)| p.then_some(c))
        .collect()
}

/// What the bar drawing needs from the figure: `style.js` sets
/// `shape-rendering: crispEdges` on gapless or stacked bars.
#[derive(Clone, Copy, Debug)]
pub struct DrawOpts {
    /// `fullLayout.barmode === 'stack' && barcount > 1`.
    pub stacked: bool,
    /// `bargap === 0 && bargroupgap === 0`.
    pub gapless: bool,
    /// `shouldDisplayZeros` (plot.js): a zero-height bar with a line width
    /// is drawn for bars, while a histogram's stays blank.
    pub display_zeros: bool,
}

impl DrawOpts {
    /// The options for `fig` (for a bar trace); `barcount` counts the
    /// drawn traces of the bar layer, histograms included.
    pub fn new(fig: &FullFigure) -> DrawOpts {
        let barcount = fig
            .traces
            .iter()
            .filter(|t| t.bar_like().is_some() && t.visible() == Visible::Yes && !t.is_empty())
            .count();
        match fig.bar {
            Some(l) => DrawOpts {
                stacked: l.mode == BarMode::Stack && barcount > 1,
                gapless: l.gap == 0.0 && l.groupgap == 0.0,
                display_zeros: true,
            },
            None => DrawOpts {
                stacked: false,
                gapless: false,
                display_zeros: true,
            },
        }
    }
}

/// `marker.color` of bar `i`: `di.mc || marker.color`.
fn bar_color(trace: &Bar, i: usize) -> &str {
    match &trace.marker_color {
        PerPoint::Scalar(c) => c,
        PerPoint::Array(a) => &a[i],
    }
}

/// Draws one trace: the `<g class="trace bars">` group in plot-area
/// coordinates.
///
/// Port of src/traces/bar/plot.js `plot` for a static plot (no pixel
/// rounding, blank bars drawn as `M0,0Z`) followed by style.js `style`.
pub fn draw(trace: &Bar, calc: &TraceCalc, xa: &AxisGeom, ya: &AxisGeom, opts: DrawOpts) -> Node {
    let horizontal = trace.orientation == Orientation::H;
    let (sa, pa) = if horizontal { (xa, ya) } else { (ya, xa) };
    // getXY: `c2p(v, true)`, which clips non-positive values far off
    // screen on a log axis (the same as `c2p(v)` on the others)
    let px = |ax: &AxisGeom, v: f64| ax.c2p(v, true).unwrap_or(f64::NAN);
    // helpers.getLineWidth with no `mlw`.
    let lw = if trace.marker_line_width.is_nan() {
        0.0
    } else {
        trace.marker_line_width
    };
    let mut points = Vec::with_capacity(calc.bars.len());
    for (i, di) in calc.bars.iter().enumerate() {
        // collectExtents
        let p0 = di.p.unwrap_or(f64::NAN) + calc.poffset;
        let p1 = p0 + calc.barwidth;
        let s0 = di.b;
        let s1 = s0 + di.s.unwrap_or(f64::NAN);
        // getXY
        let (sp0, sp1, pp0, pp1) = (px(sa, s0), px(sa, s1), px(pa, p0), px(pa, p1));
        let (x0, x1, y0, y1) = if horizontal {
            (sp0, sp1, pp0, pp1)
        } else {
            (pp0, pp1, sp0, sp1)
        };
        let mut is_blank = (if horizontal { x1 - x0 } else { y1 - y0 }) == 0.0;
        if is_blank && opts.display_zeros && truthy(lw) {
            is_blank = false;
        }
        if !is_blank {
            is_blank = !(x0.is_finite() && x1.is_finite() && y0.is_finite() && y1.is_finite());
        }
        let d = if ((x1 - x0) * (y1 - y0)).is_nan() || is_blank {
            "M0,0Z".to_string()
        } else {
            format!(
                "M{},{}V{}H{}V{}Z",
                num(x0),
                num(y0),
                num(y1),
                num(x1),
                num(y0)
            )
        };
        // singlePointStyle
        let line_width = if is_blank { 0.0 } else { lw };
        let mut style = Style::new()
            .prop("vector-effect", "none")
            .opacity(trace.marker_opacity)
            .stroke_width(line_width)
            .fill(bar_color(trace, i));
        if truthy(lw) {
            style = style.stroke(&trace.marker_line_color);
        }
        points.push(Node::Group(Group::new(
            "point",
            vec![Node::Path(Path {
                transform_last: false,
                class: String::new(),
                d,
                translate: None,
                style: style.build(),
            })],
        )));
    }
    let mut g = Group::new(
        "trace bars",
        vec![Node::Group(Group::new("points", points))],
    );
    g.crisp = opts.stacked || (opts.gapless && !truthy(trace.marker_line_width));
    g.style = Style::new().opacity(trace.opacity).build();
    Node::Group(g)
}

/// `constants.MAX_MARKER_LINE_WIDTH` of the legend style.
const MAX_MARKER_LINE_WIDTH: f64 = 5.0;

/// The swatch path of `styleBarLike`: `path.legendundefined` (plotly.js
/// classes it with `'legend' + desiredType`, and `desiredType` is
/// undefined for bars).
pub fn legend_swatch(trace: &Bar, legend: &Legend, center: f64, cst_line_width: f64) -> Node {
    // boundLineWidth(d0.mlw, marker.line, MAX_MARKER_LINE_WIDTH,
    // CST_MARKER_LINE_WIDTH) with no `mlw`.
    let w = if trace.marker_line_width > 0.0 {
        if legend.itemsizing_constant {
            cst_line_width
        } else {
            trace.marker_line_width.min(MAX_MARKER_LINE_WIDTH)
        }
    } else {
        0.0
    };
    // `fillColor = mcc || d0.mc || marker.color`: the first bar's colour
    // (a legend-only trace has no calcdata, and the gate keeps colour
    // arrays off it).
    // A bar coloured by a scale: `styleBarLike` fills the swatch with the
    // colour in the middle of the scale (phase 4, D4).
    let fill = match (&trace.legend_color, &trace.marker_color) {
        (Some(c), _) => c.as_str(),
        (None, PerPoint::Scalar(c)) => c.as_str(),
        (None, PerPoint::Array(a)) => a.first().map_or("", String::as_str),
    };
    let mut style = Style::new().stroke_width(w).fill(fill);
    if truthy(w) {
        style = style.stroke(&trace.marker_line_color);
    }
    Node::Path(Path {
        class: "legendundefined".into(),
        d: "M6,6H-6V-6H6Z".into(),
        translate: (center != 0.0).then_some((center, 0.0)),
        style: style.build(),
        transform_last: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinct_vals_merges_rounding_errors() {
        let (v, d) = distinct_vals(&[3.0, 1.0, 2.0, 1.0 + 1e-9, 2.0]);
        assert_eq!(v, vec![1.0, 2.0, 3.0]);
        assert_eq!(d, 1.0);
        let (v, d) = distinct_vals(&[5.0]);
        assert_eq!(v, vec![5.0]);
        assert_eq!(d, 1.0);
        let (v, d) = distinct_vals(&[]);
        assert!(v.is_empty());
        assert_eq!(d, 1.0);
        let (_, d) = distinct_vals(&[0.0, 0.5, 2.0]);
        assert_eq!(d, 0.5);
    }

    #[test]
    fn min_dtick_rules() {
        let mut m = MinDtick::default();
        m.update(AxisType::Linear, 2.0, 0.0, true);
        assert_eq!(m.get(), Some((2.0, 0.0)));
        // 2 is a multiple of 1 and 0 can shift to 1: replace.
        m.update(AxisType::Linear, 1.0, 1.0, true);
        assert_eq!(m.get(), Some((1.0, 1.0)));
        // 3 is a multiple of 1 and 4 shifts onto 1: the forcing stands.
        m.update(AxisType::Linear, 3.0, 4.0, true);
        assert_eq!(m.get(), Some((1.0, 1.0)));
        // 1.5 is no multiple: cancelled for good.
        m.update(AxisType::Linear, 1.5, 0.0, true);
        assert_eq!(m.get(), None);
        m.update(AxisType::Linear, 1.0, 0.0, true);
        assert_eq!(m.get(), None);
        let mut c = MinDtick::default();
        c.update(AxisType::Category, 1.0, 0.0, true);
        assert_eq!(c.get(), None);
        let mut n = MinDtick::default();
        n.update(AxisType::Linear, 1.0, 0.0, false);
        n.update(AxisType::Linear, 1.0, 0.0, true);
        assert_eq!(n.get(), None);
    }

    #[test]
    fn sieve_labels_match_plotly() {
        let s = Sieve {
            traces: vec![],
            sep_neg_val: true,
            overlap_no_merge: false,
            positions_len: 0,
            distinct_positions: vec![],
            min_diff: 1.0,
            bin_width: 0.008,
            bins: HashMap::new(),
        };
        assert_eq!(s.label(Some(1.0), 0, -2.0), "v125g0");
        assert_eq!(s.label(Some(-0.0), 1, 2.0), "^0g1");
        assert_eq!(s.label(None, 0, 1.0), "^NaNg0");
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

    /// The fixtures of `tests/figures/native` with a bar trace, with their
    /// goldens (`tools/make_goldens.py`) and plotly.js's trace groups
    /// (`tests/data/scatter/make_expected.py`).
    fn bar_fixtures() -> Vec<(String, Value, Value, Value)> {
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
            let bars = fig["data"].as_array().is_some_and(|d| {
                d.iter()
                    .any(|t| t["type"] == "bar" || t["type"] == "histogram")
            });
            // log-axis figures too: scatter.rs's own test scales linearly
            let log = ["xaxis", "yaxis"]
                .iter()
                .any(|k| fig["layout"][k]["type"] == "log");
            if !bars && !log {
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

    /// A number of the golden (`null` or absent for BADNUM).
    fn num_of(v: Option<&Value>) -> Option<f64> {
        v.and_then(Value::as_f64)
    }

    fn same(a: f64, b: f64) -> bool {
        a == b || (a - b).abs() <= 1e-9 * a.abs().max(b.abs())
    }

    /// calc and cross-trace calc: every bar's `p`, `s` and `b`, the trace's
    /// `t.poffset` and `t.barwidth` and its `_extremes`, against plotly.js's
    /// calcdata (the forced minimum dtick shows in the axes test's `tick0`
    /// and `dtick`).
    #[test]
    fn calcdata_matches_plotly() {
        let fixtures = bar_fixtures();
        assert!(fixtures.len() >= 30, "only {} bar figures", fixtures.len());
        let mut bad = Vec::new();
        let mut points = 0;
        for (name, fig, golden, _) in &fixtures {
            let full = supplied(name, fig, golden);
            let out = calc_figure(&full);
            // calcdata and _fullData have an entry for every trace; the
            // native figure keeps the ones whose `visible` is truthy
            let gcd = golden["calcdata"].as_array().expect("calcdata");
            let gtr = golden["traces"].as_array().expect("traces");
            let shown: Vec<(&Value, &Value)> = gcd
                .iter()
                .zip(gtr)
                .filter(|(_, t)| t["visible"] != false)
                .collect();
            for (t, (c, (gc, gt))) in full.traces.iter().zip(out.calcs.iter().zip(shown)) {
                let Calc::Bar(c) = c else { continue };
                // plotly.js runs no calc for a legendonly trace (its
                // calcdata is one BADNUM placeholder)
                if gt["visible"] != true {
                    continue;
                }
                let ctx = format!("{name} trace {}", t.index());
                let gp = gc["points"].as_array().expect("points");
                if gp.len() != c.bars.len() {
                    bad.push(format!(
                        "{ctx}: {} bars, plotly.js {}",
                        c.bars.len(),
                        gp.len()
                    ));
                    continue;
                }
                for (i, (b, g)) in c.bars.iter().zip(gp).enumerate() {
                    points += 1;
                    let pair = |k: &str, v: Option<f64>| {
                        let w = num_of(g.get(k));
                        match (v, w) {
                            (Some(a), Some(b)) if same(a, b) => None,
                            (None, None) => None,
                            _ => Some(format!("{ctx} [{i}].{k}: native {v:?} != plotly.js {w:?}")),
                        }
                    };
                    bad.extend(pair("p", b.p));
                    bad.extend(pair("s", b.s));
                    bad.extend(pair("b", Some(b.b)));
                }
                // histogram/calc.js: `width1` on a single bin
                let w1 = gp.first().and_then(|g| num_of(g.get("width1")));
                match (c.width1, w1) {
                    (Some(a), Some(b)) if same(a, b) => {}
                    (None, None) => {}
                    (a, b) => bad.push(format!("{ctx} width1: native {a:?} != plotly.js {b:?}")),
                }
                for (k, v) in [("poffset", c.poffset), ("barwidth", c.barwidth)] {
                    let w = num_of(gc["t"].get(k));
                    if !w.is_some_and(|w| same(v, w)) {
                        bad.push(format!("{ctx} t.{k}: native {v} != plotly.js {w:?}"));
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
        assert!(points > 100, "only {points} bars");
        assert!(
            bad.is_empty(),
            "{} mismatches:\n{}",
            bad.len(),
            bad.join("\n")
        );
    }

    /// The whole native layout: the bar and scatter trace groups of the
    /// native SVG are the text of plotly.js's.
    #[test]
    fn trace_groups_match_plotly_svg() {
        let fonts = Arc::new(Fonts::new(FontConfig::default()));
        let mut bad = Vec::new();
        let mut groups = 0;
        for (name, fig, golden, svg) in &bar_fixtures() {
            let full = supplied(name, fig, golden);
            let doc = crate::native::plot::layout_figure(&full, &fonts)
                .unwrap_or_else(|e| panic!("{name}: {e:?}"));
            let text = crate::native::svg::write_plotly_text(&doc);
            for (key, kind) in [("bars", "bars"), ("traces", "scatter")] {
                // plotly.js names a scatter group by the trace's random
                // uid, and writes `transform=""` for a point at the origin;
                // the native route writes neither (scatter.rs's tests count
                // both)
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
        assert!(groups > 40, "only {groups} groups");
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

    /// The `<g class="trace KIND ...">` groups of an SVG, as text (the
    /// reader of make_expected.py).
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
