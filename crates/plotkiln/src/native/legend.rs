//! The legend on the native route: item measurement, the legend box and
//! its margin push, and drawing (src/components/legend).
//!
//! Stub: filled in by the legend work (week 2, D8).

use crate::native::draw::{Clip, Node};
use crate::native::geom::{Push, Size};
use crate::native::model::{FullFigure, Legend};
use crate::native::text::Measurer;
use crate::native::NotEligible;

/// The measured legend (`legend._width`, `legend._height` and the item
/// positions).
#[derive(Clone, Debug, Default)]
pub struct LegendLayout {
    /// `legend._width`.
    pub width: f64,
    /// `legend._height`.
    pub height: f64,
}

/// Port of `computeLegendDimensions` (src/components/legend/draw.js) for a
/// vertical legend on a plot area of `size`. A legend that would scroll
/// (taller than the plot area) is not eligible.
pub fn measure(
    legend: &Legend,
    fig: &FullFigure,
    size: &Size,
    m: &Measurer,
) -> Result<LegendLayout, NotEligible> {
    let _ = (legend, fig, size, m);
    Ok(LegendLayout::default())
}

/// The `Plots.autoMargin(gd, 'legend', ...)` push of the legend, or `None`
/// when the legend does not push.
pub fn push(legend: &Legend, ll: &LegendLayout, fig: &FullFigure, size: &Size) -> Option<Push> {
    let _ = (legend, ll, fig, size);
    None
}

/// Draws the legend: the `<g class="legend">` group in figure coordinates,
/// and the clip paths it uses.
pub fn draw(
    legend: &Legend,
    ll: &LegendLayout,
    fig: &FullFigure,
    size: &Size,
    m: &Measurer,
) -> (Node, Vec<Clip>) {
    let _ = (legend, ll, fig, size, m);
    (
        Node::Group(crate::native::draw::Group::new("legend", Vec::new())),
        Vec::new(),
    )
}
