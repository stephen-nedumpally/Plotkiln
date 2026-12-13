//! The calc stage on the native route: a port of the order
//! src/plots/plots.js `doCalcdata` runs, for one cartesian subplot.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.
//!
//! `doCalcdata` does, in order:
//!
//! 1. `calc` of every trace with `visible: true` or `'legendonly'`, in
//!    `data` order (traces the axes depend on first, which only matters for
//!    trace types the native route does not draw);
//! 2. `doCrossTraceCalc`: each module's `crossTraceCalc` once, for the
//!    modules in the order their first trace appears (bar groups and
//!    stacks; scatter has none on the native route);
//! 3. `sortAxisCategoriesByValue`, and if it reordered categories, steps 1
//!    and 2 again (gated out until by-value category orders are admitted).
//!
//! The axis extremes are what calc and cross-trace calc left in
//! `trace._extremes`; the layout loop merges them with `concatExtremes`.

use crate::native::geom::Extremes;
use crate::native::model::{FullFigure, Trace, Visible};
use crate::native::scatter;

/// One trace's calc result, matched to its trace type.
#[derive(Clone, Debug)]
pub enum Calc {
    /// A scatter trace.
    Scatter(scatter::TraceCalc),
}

impl Calc {
    /// The trace's `_extremes` on the x axis.
    pub fn x(&self) -> &Extremes {
        match self {
            Calc::Scatter(c) => &c.x,
        }
    }

    /// The trace's `_extremes` on the y axis.
    pub fn y(&self) -> &Extremes {
        match self {
            Calc::Scatter(c) => &c.y,
        }
    }
}

/// Runs calc and cross-trace calc for every trace of `fig`, in `data`
/// order. The result has one entry per entry of `fig.traces`.
pub fn calc_all(fig: &FullFigure) -> Vec<Calc> {
    // 1: calc
    let calcs: Vec<Calc> = fig
        .traces
        .iter()
        .map(|t| match t {
            Trace::Scatter(s) => Calc::Scatter(scatter::calc(s, &fig.xaxis, &fig.yaxis)),
        })
        .collect();
    // 2: doCrossTraceCalc: no module on the native route has one yet.
    calcs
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
