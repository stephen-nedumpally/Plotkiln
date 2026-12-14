//! The calc stage on the native route: a port of the order
//! src/plots/plots.js `doCalcdata` runs, for one cartesian subplot.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.
//!
//! `doCalcdata` does, in order:
//!
//! 1. `calc` of every trace with `visible: true` and points, in `data`
//!    order (a `'legendonly'` or empty trace gets the one-point placeholder
//!    `[{x: BADNUM, y: BADNUM}]`, which the legend reads) (traces the axes depend on first, which only matters for
//!    trace types the native route does not draw);
//! 2. `doCrossTraceCalc`: each module's `crossTraceCalc` once, for the
//!    modules in the order their first trace appears (bar groups and
//!    stacks, and box widths and offsets, which also force a minimum
//!    dtick on the position axis; scatter stack groups);
//! 3. `sortAxisCategoriesByValue`, and if it reordered categories, steps 1
//!    and 2 again (gated out until by-value category orders are admitted).
//!
//! The axis extremes are what calc and cross-trace calc left in
//! `trace._extremes`; the layout loop merges them with `concatExtremes`.
//!
//! What modules share is in [`CalcState`] (phase 4, D0 (c)). `ax._minDtick`
//! starts `undefined`. Every scatter trace that calc runs on sets it to 0
//! (`calcAxisExpansion`, in calc or, for stacked traces, in scatter's
//! cross-trace calc), and `Axes.minDtick` never raises a 0, so a forced
//! minimum from bars only survives with no shown scatter trace, whichever
//! module runs first.

use crate::native::autorange::ExtremesAxis;
use crate::native::bar;
use crate::native::boxes;
use crate::native::deadline::Ticker;
use crate::native::geom::Extremes;
use crate::native::histogram;
use crate::native::model::{AxisType, FullFigure, Trace, Visible};
use crate::native::scatter;
use crate::native::Failure;

/// One trace's calc result, matched to its trace type.
#[derive(Clone, Debug)]
pub enum Calc {
    /// A scatter trace.
    Scatter(scatter::TraceCalc),
    /// A bar-like trace ([`Trace::bar_like`]).
    Bar(bar::TraceCalc),
    /// A box trace (phase 4, D2).
    Box(boxes::TraceCalc),
}

impl Calc {
    /// The trace's `_extremes` on the x axis.
    pub fn x(&self) -> &Extremes {
        match self {
            Calc::Scatter(c) => &c.x,
            Calc::Bar(c) => &c.x,
            Calc::Box(c) => &c.x,
        }
    }

    /// The trace's `_extremes` on the y axis.
    pub fn y(&self) -> &Extremes {
        match self {
            Calc::Scatter(c) => &c.y,
            Calc::Bar(c) => &c.y,
            Calc::Box(c) => &c.y,
        }
    }
}

/// `ax._minDtick` and `ax._forceTick0` as cross-trace calc leaves them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MinDtick(Option<(f64, f64)>);

impl MinDtick {
    /// The forced minimum dtick and its tick0, when `_minDtick > 0`.
    pub fn get(self) -> Option<(f64, f64)> {
        self.0.filter(|(d, _)| *d > 0.0)
    }

    /// `ax._minDtick = 0` (scatter's `calcAxisExpansion`): cancels the
    /// minimum, keeping `_forceTick0`; `Axes.minDtick` never raises a 0.
    pub fn cancel(&mut self) {
        let f0 = self.0.map_or(f64::NAN, |(_, f)| f);
        self.0 = Some((0.0, f0));
    }

    /// Port of `Axes.minDtick` (src/plots/cartesian/axes.js).
    pub(crate) fn update(&mut self, kind: AxisType, new_diff: f64, new_first: f64, allow: bool) {
        // no forced min dtick on log or category axes, and the plot itself
        // may decide to cancel (ie non-grouped bars)
        if kind == AxisType::Category || kind == AxisType::Log || !allow {
            self.cancel();
            return;
        }
        match self.0 {
            None => self.0 = Some((new_diff, new_first)),
            Some((md, f0)) if md != 0.0 && !md.is_nan() => {
                if (md / new_diff + 1e-6) % 1.0 < 2e-6
                    && (((new_first - f0) / new_diff % 1.0) + 1.000001) % 1.0 < 2e-6
                {
                    self.0 = Some((new_diff, new_first));
                } else if (new_diff / md + 1e-6) % 1.0 > 2e-6
                    || (((new_first - f0) / md % 1.0) + 1.000001) % 1.0 > 2e-6
                {
                    self.0 = Some((0.0, f0));
                }
            }
            Some(_) => {}
        }
    }
}

/// A colour axis as calc leaves it (`fullLayout._colorAxes` after
/// `Colorscale.calc`): filled by the colour-scale component (phase 4, D4).
#[derive(Clone, Debug, PartialEq)]
pub struct ColorAxisCalc {
    /// The colour axis id (`coloraxis`, `coloraxis2`, ...).
    pub id: String,
    /// `cmin` after calc.
    pub cmin: f64,
    /// `cmax` after calc.
    pub cmax: f64,
}

/// What calc and cross-trace calc share across trace modules, in the
/// order the modules run (phase 4, D0 (c)): the fields plotly.js keeps on
/// the axes and on `fullLayout` during `doCalcdata`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CalcState {
    /// `ax._minDtick` and `ax._forceTick0` of the x and y axes. Scatter
    /// calc cancels them; bar-like and box cross-trace calc set them
    /// through `Axes.minDtick`.
    pub min_dtick: [MinDtick; 2],
    /// Colour axes gathered across traces (D4); empty until then.
    pub color_axes: Vec<ColorAxisCalc>,
    /// `fullLayout._numBoxes`: box traces calc ran on (D2).
    pub num_boxes: usize,
    /// `fullLayout._numViolins`: violin traces calc ran on (D5).
    pub num_violins: usize,
}

impl CalcState {
    /// `_minDtick` of the axis `letter`.
    pub fn min_dtick(&mut self, letter: char) -> &mut MinDtick {
        &mut self.min_dtick[usize::from(letter == 'y')]
    }
}

/// Runs calc and cross-trace calc for every trace of `fig`, in `data`
/// order. The result has one entry per entry of `fig.traces`.
pub fn calc_all(fig: &FullFigure) -> Vec<Calc> {
    calc_figure(fig).calcs
}

/// What the calc stage leaves for the layout loop.
#[derive(Clone, Debug)]
pub struct CalcOut {
    /// One entry per entry of `fig.traces`.
    pub calcs: Vec<Calc>,
    /// The state the modules shared.
    pub state: CalcState,
}

impl CalcOut {
    /// `xaxis._minDtick` and `_forceTick0` when the minimum is forced
    /// (bars at regular positions).
    pub fn x_min_dtick(&self) -> Option<(f64, f64)> {
        self.state.min_dtick[0].get()
    }

    /// The same for the y axis.
    pub fn y_min_dtick(&self) -> Option<(f64, f64)> {
        self.state.min_dtick[1].get()
    }

    /// `fig` with the axis minimums of [`CalcOut`] written in (what
    /// prepTicks reads as `ax._minDtick` and `ax._forceTick0`), or `None`
    /// when no axis has one.
    pub fn with_min_dtick(&self, fig: &FullFigure) -> Option<FullFigure> {
        let (x, y) = (self.x_min_dtick(), self.y_min_dtick());
        if x.is_none() && y.is_none() {
            return None;
        }
        let mut f = fig.clone();
        f.xaxis.min_dtick = x;
        f.yaxis.min_dtick = y;
        Some(f)
    }
}

/// A trace module, as `fullLayout._modules` lists them: in the order their
/// first trace appears in `data`. Cross-trace calc runs per module in this
/// order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Module {
    /// `scatter`.
    Scatter,
    /// `bar` (bar-like traces share it in cross-trace calc).
    Bar,
    /// `box`.
    Box,
}

impl Module {
    /// The module of a trace.
    pub fn of(t: &Trace) -> Module {
        match t {
            Trace::Scatter(_) => Module::Scatter,
            // histograms are drawn by the bar module (`bar` and
            // `histogram` share `crossTraceCalc` through `traceIs('bar')`)
            Trace::Bar(_) | Trace::Histogram(_) => Module::Bar,
            Trace::Box(_) => Module::Box,
        }
    }
}

/// `fullLayout._modules`: the modules of `traces`, in order of first
/// appearance.
pub fn modules(traces: &[Trace]) -> Vec<Module> {
    let mut out = Vec::new();
    for t in traces {
        let m = Module::of(t);
        if !out.contains(&m) {
            out.push(m);
        }
    }
    out
}

/// [`calc_all`] with the state calc and cross-trace calc leave behind.
///
/// Panics where histogram calc refuses the figure (see
/// [`try_calc_figure`]).
pub fn calc_figure(fig: &FullFigure) -> CalcOut {
    match try_calc_figure(fig) {
        Ok(c) => c,
        Err(e) => panic!("histogram calc failed: {e:?}"),
    }
}

/// [`calc_figure`], or the late refusal (or deadline) from histogram calc.
pub fn try_calc_figure(fig: &FullFigure) -> Result<CalcOut, Failure> {
    let mut state = CalcState::default();
    // histogram calc keeps state across the traces of a bin group, and
    // reads no other module's calc, so it runs first, in `data` order
    let mut hists = histogram::calc_all(fig)?;
    // 1: calc
    let mut scatters = Vec::with_capacity(fig.traces.len());
    let mut bars = Vec::with_capacity(fig.traces.len());
    let mut boxes = Vec::with_capacity(fig.traces.len());
    let mut ticker = Ticker::default();
    // `fullLayout._firstScatter`: the first trace calc runs on per
    // `firstScatterGroup` (one subplot here, so type and stack group).
    let mut first_groups: Vec<&str> = Vec::new();
    let mut first = vec![false; fig.traces.len()];
    let mut stacked = Vec::new();
    for (i, t) in fig.traces.iter().enumerate() {
        match t {
            Trace::Scatter(s) => {
                // plots.js calci: only `visible: true` traces with points
                // are calc'd; the others keep a calc for the legend, with
                // no stack and extremes the axes skip.
                let shown = s.visible == Visible::Yes && s.len > 0;
                let mut ctx = scatter::CalcCtx {
                    first_scatter: false,
                    stack: None,
                };
                if shown {
                    let group = s.stack.as_ref().map_or("", |st| st.group.as_str());
                    if !first_groups.contains(&group) {
                        first_groups.push(group);
                        first[i] = true;
                    }
                    ctx.first_scatter = first[i];
                    ctx.stack = scatter::stack_opts(s, &fig.xaxis, &fig.yaxis);
                    match ctx.stack {
                        Some(st) => stacked.push((i, st)),
                        None => {
                            // calcAxisExpansion: "cancel minimum tick
                            // spacings (only applies to bars and boxes)"
                            state.min_dtick[0].cancel();
                            state.min_dtick[1].cancel();
                        }
                    }
                }
                scatters.push(Some(scatter::calc(s, &fig.xaxis, &fig.yaxis, ctx)));
                bars.push(None);
                boxes.push(None);
            }
            Trace::Bar(b) => {
                scatters.push(None);
                bars.push(Some(bar::calc(b, &fig.xaxis, &fig.yaxis)));
                boxes.push(None);
            }
            Trace::Histogram(_) => {
                // a `'legendonly'` or empty histogram has no bins
                scatters.push(None);
                bars.push(Some(hists[i].take().unwrap_or_default()));
                boxes.push(None);
            }
            Trace::Box(b) => {
                scatters.push(None);
                bars.push(None);
                // a `'legendonly'` box is not calc'd (no boxes, and its
                // extremes are skipped)
                let c = if b.visible == Visible::Yes {
                    boxes::calc(b, &fig.xaxis, &fig.yaxis, &mut state, &mut ticker)
                        .map_err(|_| Failure::Deadline)?
                } else {
                    boxes::TraceCalc::default()
                };
                boxes.push(Some(c));
            }
        }
    }
    // D9: the weighted drawn-element budget, once box calc has found the
    // boxes and the points it draws
    boxes::check_budget(fig, &boxes)?;
    // 2: doCrossTraceCalc, module by module in `_modules` order.
    let mut bars = Some(bars);
    let mut bar_calcs = Vec::new();
    for module in modules(&fig.traces) {
        match module {
            Module::Bar => {
                let b = bars.take().unwrap_or_default();
                bar_calcs = bar::cross_trace_calc(fig, b, &mut state);
            }
            Module::Box => boxes::cross_trace_calc(fig, &mut boxes, &mut state),
            Module::Scatter => {
                if !stacked.is_empty() {
                    scatter::cross_trace_calc(
                        &fig.traces,
                        &mut scatters,
                        &stacked,
                        &first,
                        [ExtremesAxis::of(&fig.xaxis), ExtremesAxis::of(&fig.yaxis)],
                    );
                    // calcAxisExpansion of each stacked trace
                    state.min_dtick[0].cancel();
                    state.min_dtick[1].cancel();
                }
            }
        }
    }
    if let Some(b) = bars {
        bar_calcs = b;
    }
    // plot.js `plotPoints`: the box points' jittered positions
    boxes::place_points(fig, &mut boxes).map_err(|_| Failure::Deadline)?;
    let calcs = scatters
        .into_iter()
        .zip(bar_calcs)
        .zip(boxes)
        .map(|((s, b), x)| match (s, b, x) {
            (Some(s), _, _) => Calc::Scatter(s),
            (None, Some(b), _) => Calc::Bar(b),
            (None, None, Some(x)) => Calc::Box(x),
            (None, None, None) => unreachable!("every trace has a calc"),
        })
        .collect();
    Ok(CalcOut { calcs, state })
}

/// The extremes `concatExtremes` reads on one axis: those of traces with
/// `visible: true` (a `'legendonly'` trace's extremes are skipped).
pub fn shown_extremes<'a>(fig: &FullFigure, calcs: &'a [Calc], letter: char) -> Vec<&'a Extremes> {
    fig.traces
        .iter()
        .zip(calcs)
        .filter(|(t, _)| t.visible() == Visible::Yes)
        .map(|(_, c)| if letter == 'x' { c.x() } else { c.y() })
        .collect()
}
