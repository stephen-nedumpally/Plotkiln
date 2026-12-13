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
//!    stacks, which also force a minimum dtick on the position axis;
//!    scatter stack groups);
//! 3. `sortAxisCategoriesByValue`, and if it reordered categories, steps 1
//!    and 2 again (gated out until by-value category orders are admitted).
//!
//! The axis extremes are what calc and cross-trace calc left in
//! `trace._extremes`; the layout loop merges them with `concatExtremes`.
//!
//! `ax._minDtick` starts `undefined`. Every scatter trace that calc runs
//! on sets it to 0 (`calcAxisExpansion`), and `Axes.minDtick` never raises
//! a 0, so a forced minimum from bars only survives with no shown scatter
//! trace, whichever module runs first.

use crate::native::bar;
use crate::native::geom::Extremes;
use crate::native::model::{AxisType, FullFigure, Trace, Visible};
use crate::native::scatter;

/// One trace's calc result, matched to its trace type.
#[derive(Clone, Debug)]
pub enum Calc {
    /// A scatter trace.
    Scatter(scatter::TraceCalc),
    /// A bar trace.
    Bar(bar::TraceCalc),
}

impl Calc {
    /// The trace's `_extremes` on the x axis.
    pub fn x(&self) -> &Extremes {
        match self {
            Calc::Scatter(c) => &c.x,
            Calc::Bar(c) => &c.x,
        }
    }

    /// The trace's `_extremes` on the y axis.
    pub fn y(&self) -> &Extremes {
        match self {
            Calc::Scatter(c) => &c.y,
            Calc::Bar(c) => &c.y,
        }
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
    /// `xaxis._minDtick` and `_forceTick0` when the minimum is forced
    /// (bars at regular positions).
    pub x_min_dtick: Option<(f64, f64)>,
    /// The same for the y axis.
    pub y_min_dtick: Option<(f64, f64)>,
}

impl CalcOut {
    /// `fig` with the axis minimums of [`CalcOut`] written in (what
    /// prepTicks reads as `ax._minDtick` and `ax._forceTick0`), or `None`
    /// when no axis has one.
    pub fn with_min_dtick(&self, fig: &FullFigure) -> Option<FullFigure> {
        if self.x_min_dtick.is_none() && self.y_min_dtick.is_none() {
            return None;
        }
        let mut f = fig.clone();
        f.xaxis.min_dtick = self.x_min_dtick;
        f.yaxis.min_dtick = self.y_min_dtick;
        Some(f)
    }
}

/// [`calc_all`] with the axis settings cross-trace calc leaves behind.
pub fn calc_figure(fig: &FullFigure) -> CalcOut {
    // 1: calc
    let mut scatters = Vec::with_capacity(fig.traces.len());
    let mut bars = Vec::with_capacity(fig.traces.len());
    // `fullLayout._firstScatter`: the first trace calc runs on per
    // `firstScatterGroup` (one subplot here, so type and stack group).
    let mut first_groups: Vec<&str> = Vec::new();
    let mut first = vec![false; fig.traces.len()];
    let mut stacked = Vec::new();
    let mut scatter_shown = false;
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
                    scatter_shown = true;
                    let group = s.stack.as_ref().map_or("", |st| st.group.as_str());
                    if !first_groups.contains(&group) {
                        first_groups.push(group);
                        first[i] = true;
                    }
                    ctx.first_scatter = first[i];
                    ctx.stack = scatter::stack_opts(s, &fig.xaxis, &fig.yaxis);
                    if let Some(st) = ctx.stack {
                        stacked.push((i, st));
                    }
                }
                scatters.push(Some(scatter::calc(s, &fig.xaxis, &fig.yaxis, ctx)));
                bars.push(None);
            }
            Trace::Bar(b) => {
                scatters.push(None);
                bars.push(Some(bar::calc(b, &fig.xaxis, &fig.yaxis)));
            }
        }
    }
    // 2: doCrossTraceCalc. Bars and scatter stacks touch different traces,
    // so their order does not matter.
    let (bars, xmd, ymd) = bar::cross_trace_calc(fig, bars);
    if !stacked.is_empty() {
        scatter::cross_trace_calc(
            &fig.traces,
            &mut scatters,
            &stacked,
            &first,
            [
                fig.xaxis.kind == AxisType::Linear,
                fig.yaxis.kind == AxisType::Linear,
            ],
        );
    }
    let (xmd, ymd) = if scatter_shown {
        (None, None)
    } else {
        (xmd.get(), ymd.get())
    };
    let calcs = scatters
        .into_iter()
        .zip(bars)
        .map(|(s, b)| match (s, b) {
            (Some(s), _) => Calc::Scatter(s),
            (None, Some(b)) => Calc::Bar(b),
            (None, None) => unreachable!("every trace has a calc"),
        })
        .collect();
    CalcOut {
        calcs,
        x_min_dtick: xmd,
        y_min_dtick: ymd,
    }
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
