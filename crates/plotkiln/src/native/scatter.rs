//! Scatter traces on the native route: calc (axis extremes) and drawing
//! (lines and markers), ported from src/traces/scatter.
//!
//! Stub: filled in by the scatter work (week 2, D6).

use crate::native::draw::{Group, Node};
use crate::native::geom::{AxisGeom, Extremes};
use crate::native::model::Scatter;

/// What `calc` keeps for drawing: the axis extremes (`ax._extremes`
/// contributions of this trace) and whatever the drawing needs.
#[derive(Clone, Debug, Default)]
pub struct TraceCalc {
    /// Extremes on the x axis.
    pub x: Extremes,
    /// Extremes on the y axis.
    pub y: Extremes,
}

/// Port of src/traces/scatter/calc.js for a trace with `visible: true`.
pub fn calc(trace: &Scatter) -> TraceCalc {
    let _ = trace;
    TraceCalc::default()
}

/// Draws one trace: the `<g class="trace scatter">` group in plot-area
/// coordinates (the caller wraps it in the subplot's translated, clipped
/// group).
pub fn draw(trace: &Scatter, calc: &TraceCalc, xa: &AxisGeom, ya: &AxisGeom) -> Node {
    let _ = (trace, calc, xa, ya);
    Node::Group(Group::new("trace scatter", Vec::new()))
}
