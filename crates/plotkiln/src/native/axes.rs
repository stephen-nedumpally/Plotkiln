//! Cartesian axes on the native route: autorange, ticks and labels, axis
//! automargin pushes and the axis drawing (grid, zero line, ticks, labels,
//! lines, titles), plus the figure title.
//!
//! Stub: filled in by the axes work (week 2, D4/D5/D7).

use crate::native::draw::Node;
use crate::native::geom::{AxisGeom, Extremes, Push, Size};
use crate::native::model::{Axis, FullFigure};
use crate::native::text::Measurer;
use crate::native::NotEligible;

/// Port of `getAutoRange` (src/plots/cartesian/autorange.js) for a linear
/// axis of `length` px, over the extremes of the traces drawn on it.
pub fn autorange(axis: &Axis, extremes: &[&Extremes], length: f64) -> [f64; 2] {
    let _ = (axis, extremes, length);
    [-1.0, 6.0]
}

/// One axis laid out on a plot area: scale, ticks and their labels (with
/// the settled tick angle and label boxes).
#[derive(Clone, Debug)]
pub struct AxisLayout {
    /// Scale and position.
    pub geom: AxisGeom,
}

/// Lays out an axis with `range` on a plot area of `size`: `setScale`,
/// `calcTicks`, label text and boxes, `fixLabelOverlaps` (auto angle).
pub fn layout(
    axis: &Axis,
    range: [f64; 2],
    size: &Size,
    fig: &FullFigure,
    m: &Measurer,
) -> Result<AxisLayout, NotEligible> {
    let _ = (fig, m);
    Ok(AxisLayout {
        geom: AxisGeom::new(axis.letter, range, size),
    })
}

/// The axis automargin push (end of `Axes.drawOne`), or `None` when
/// `automargin` is off.
pub fn push(axis: &Axis, al: &AxisLayout, fig: &FullFigure, size: &Size) -> Option<Push> {
    let _ = (axis, al, fig, size);
    None
}

/// The drawn parts of one axis, each placed in its plotly.js layer by the
/// caller.
#[derive(Clone, Debug, Default)]
pub struct AxisNodes {
    /// Grid lines (`gridlayer`).
    pub grid: Vec<Node>,
    /// Zero line (`zerolinelayer`).
    pub zeroline: Vec<Node>,
    /// Axis line (`xlines-above` / `ylines-above`).
    pub line: Vec<Node>,
    /// Tick marks and tick labels (`xaxislayer-above`).
    pub ticks: Vec<Node>,
    /// Axis title (`infolayer`).
    pub title: Vec<Node>,
}

/// Draws one laid-out axis.
pub fn draw(
    axis: &Axis,
    al: &AxisLayout,
    fig: &FullFigure,
    size: &Size,
    m: &Measurer,
) -> AxisNodes {
    let _ = (axis, al, fig, size, m);
    AxisNodes::default()
}

/// The figure title (`Titles.draw` for `gtitle`), or `None` without one.
pub fn figure_title(fig: &FullFigure, size: &Size, m: &Measurer) -> Option<Node> {
    let _ = (fig, size, m);
    None
}
