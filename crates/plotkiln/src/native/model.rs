//! The "full" figure: every attribute the native renderer reads, after
//! defaults and templates (plotly.js's `gd._fullData` and `gd._fullLayout`).
//!
//! Field names follow plotly.js attribute names. Colours are kept as the
//! strings plotly.js keeps (`'#444'`, `'rgba(0,0,0,0)'`); `color.rs` turns
//! them into SVG paint when the figure is drawn, as `Color.stroke` and
//! `Color.fill` do.

use super::ticks::{TickFormat, TickMode};

/// Scatter traces on one pair of linear axes.
pub const FEATURE_SCATTER_LINEAR: &str = "scatter_linear";

/// A font as `Lib.coerceFont` fills it in.
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    /// `family`.
    pub family: String,
    /// `size` in px.
    pub size: f64,
    /// `color`.
    pub color: String,
    /// `weight`: `'normal'`, `'bold'` or a number written as plotly.js
    /// writes it (`String(v)`).
    pub weight: String,
    /// `style`: `'normal'` or `'italic'`.
    pub style: String,
}

/// `layout.title`.
#[derive(Clone, Debug, PartialEq)]
pub struct Title {
    /// `title.text`. Empty when the user gave none (plotly.js then has its
    /// placeholder text, which it does not draw outside edit mode).
    pub text: String,
    /// `title.font`.
    pub font: Font,
    /// `title.x`.
    pub x: f64,
    /// `title.y`; `None` for `'auto'`.
    pub y: Option<f64>,
    /// `title.xanchor`: `auto`, `left`, `center`, `right`.
    pub xanchor: String,
    /// `title.yanchor`: `auto`, `top`, `middle`, `bottom`.
    pub yanchor: String,
    /// `title.xref`: `container` or `paper`.
    pub xref: String,
    /// `title.yref`: `container` or `paper`.
    pub yref: String,
    /// `title.pad`: `[t, r, b, l]`.
    pub pad: [f64; 4],
}

/// `layout.margin` after `sanitizeMargins`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Margin {
    /// `l`.
    pub l: f64,
    /// `r`.
    pub r: f64,
    /// `t`.
    pub t: f64,
    /// `b`.
    pub b: f64,
}

/// `ax.ticks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickSide {
    /// `''`: no tick marks.
    None,
    /// `'outside'`.
    Outside,
    /// `'inside'`.
    Inside,
}

/// `ax.rangemode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeMode {
    /// `'normal'`.
    Normal,
    /// `'tozero'`.
    ToZero,
    /// `'nonnegative'`.
    NonNegative,
}

/// A cartesian axis (`layout.xaxis` or `layout.yaxis`).
#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    /// `'x'` or `'y'`.
    pub letter: char,
    /// `autorange: 'reversed'`.
    pub reversed: bool,
    /// `rangemode`.
    pub rangemode: RangeMode,
    /// `tickmode` (`sync` is turned into `auto` as `position_defaults`
    /// does when the axis is not overlaying).
    pub tickmode: TickMode,
    /// `nticks` (auto mode).
    pub nticks: u32,
    /// `tick0` (linear mode, after `cleanTicks.tick0`).
    pub tick0: f64,
    /// `dtick` (linear mode, after `cleanTicks.dtick`).
    pub dtick: f64,
    /// `tickvals` (array mode).
    pub tickvals: Vec<f64>,
    /// `ticktext` (array mode), as strings.
    pub ticktext: Vec<String>,
    /// Label settings, with `layout.separators` filled in.
    pub format: TickFormat,
    /// `ticks`.
    pub ticks: TickSide,
    /// `ticklen` (5 unless set).
    pub ticklen: f64,
    /// `tickwidth` (1 unless set).
    pub tickwidth: f64,
    /// `tickcolor`.
    pub tickcolor: String,
    /// `showticklabels`.
    pub showticklabels: bool,
    /// `tickfont`.
    pub tickfont: Font,
    /// `tickangle`; `None` for `'auto'`.
    pub tickangle: Option<f64>,
    /// `autotickangles` (x axes with `tickangle: 'auto'`).
    pub autotickangles: Vec<f64>,
    /// `ticklabeloverflow`.
    pub ticklabeloverflow: String,
    /// `title.text`; empty when the user gave none.
    pub title_text: String,
    /// `title.text` differs from plotly.js's placeholder
    /// (`fullLayout._dfltTitle`): the user gave a title, possibly `""`,
    /// and plotly.js then counts its depth in the automargin push.
    pub title_given: bool,
    /// `title.font`.
    pub title_font: Font,
    /// `title.standoff`, `None` when not set (plotly.js then uses its own
    /// spacing).
    pub title_standoff: Option<f64>,
    /// `color`.
    pub color: String,
    /// `showline`.
    pub showline: bool,
    /// `linecolor`.
    pub linecolor: String,
    /// `linewidth`.
    pub linewidth: f64,
    /// `showgrid`.
    pub showgrid: bool,
    /// `gridcolor`.
    pub gridcolor: String,
    /// `gridwidth`.
    pub gridwidth: f64,
    /// `zeroline`.
    pub zeroline: bool,
    /// `zerolinecolor`.
    pub zerolinecolor: String,
    /// `zerolinewidth`.
    pub zerolinewidth: f64,
    /// `automargin`: which parts may push the margins. Empty when off.
    /// `true` means all of `height`, `width`, `left`, `right`, `top`,
    /// `bottom`; a flaglist names some.
    pub automargin: Vec<String>,
}

impl Axis {
    /// Whether `automargin` is on for the given flag.
    pub fn automargin_has(&self, flag: &str) -> bool {
        self.automargin.iter().any(|f| f == flag)
    }
}

/// `layout.legend` when it is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Legend {
    /// `font`.
    pub font: Font,
    /// `bgcolor`.
    pub bgcolor: String,
    /// `bordercolor`.
    pub bordercolor: String,
    /// `borderwidth`.
    pub borderwidth: f64,
    /// `x` (paper fraction).
    pub x: f64,
    /// `y` (paper fraction).
    pub y: f64,
    /// `xanchor`: `left`, `center`, `right` or `auto`.
    pub xanchor: String,
    /// `yanchor`: `top`, `middle`, `bottom` or `auto`.
    pub yanchor: String,
    /// `traceorder` flags: `grouped`, `reversed`.
    pub grouped: bool,
    /// `traceorder` contains `reversed`.
    pub reversed: bool,
    /// `tracegroupgap` (grouped only).
    pub tracegroupgap: f64,
    /// `valign`.
    pub valign: String,
    /// `itemwidth`.
    pub itemwidth: f64,
    /// `itemsizing: 'constant'`: legend symbols at a fixed size instead of
    /// the trace's own.
    pub itemsizing_constant: bool,
    /// `title.text` (empty for none). Only `title.side: 'top'` is drawn.
    pub title_text: String,
    /// `title.font` (defaults to the item font at `bigFont` size).
    pub title_font: Font,
}

/// Mode flags of a scatter trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    /// `lines`.
    pub lines: bool,
    /// `markers`.
    pub markers: bool,
}

/// `visible`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visible {
    /// `true`: drawn and in the legend.
    Yes,
    /// `'legendonly'`: in the legend only.
    LegendOnly,
}

/// `marker.size`: one size or one per point.
#[derive(Clone, Debug, PartialEq)]
pub enum MarkerSize {
    /// A number for every point.
    Scalar(f64),
    /// A bubble chart: one entry per point; `None` where the input was not
    /// a number.
    Array(Vec<Option<f64>>),
}

/// A scatter trace that passed the gate (`visible` true or `legendonly`).
#[derive(Clone, Debug, PartialEq)]
pub struct Scatter {
    /// Position in `data` (`trace.index`).
    pub index: usize,
    /// `visible`.
    pub visible: Visible,
    /// `name`.
    pub name: String,
    /// `showlegend`.
    pub showlegend: bool,
    /// `legendgroup`.
    pub legendgroup: String,
    /// `legendrank` (orders legend items; default 1000).
    pub legendrank: f64,
    /// `x` values (`None` where the input is not a number), `_length`
    /// entries long. Built from `x0` and `dx` when `x` is missing.
    pub x: Vec<Option<f64>>,
    /// `y` values, as `x`.
    pub y: Vec<Option<f64>>,
    /// `mode`.
    pub mode: Mode,
    /// `opacity` (trace).
    pub opacity: f64,
    /// `marker.color` (markers only).
    pub marker_color: String,
    /// `marker.opacity`.
    pub marker_opacity: f64,
    /// `marker.size`.
    pub marker_size: MarkerSize,
    /// `marker.sizeref` (bubble only; 1 otherwise).
    pub marker_sizeref: f64,
    /// `marker.sizemin` (bubble only; 0 otherwise).
    pub marker_sizemin: f64,
    /// `marker.sizemode` is `'area'` (bubble only).
    pub marker_sizemode_area: bool,
    /// `marker.line.width` (0: no outline).
    pub marker_line_width: f64,
    /// `marker.line.color`.
    pub marker_line_color: String,
    /// `line.color` (lines only).
    pub line_color: String,
    /// `line.width`.
    pub line_width: f64,
    /// `line.dash`: a named dash or a dash list in px.
    pub line_dash: String,
    /// `connectgaps`.
    pub connectgaps: bool,
}

/// A figure that passed the gate.
#[derive(Clone, Debug, PartialEq)]
pub struct FullFigure {
    /// Figure width in CSS px.
    pub width: f64,
    /// Figure height in CSS px.
    pub height: f64,
    /// `layout.font`.
    pub font: Font,
    /// `layout.title`.
    pub title: Title,
    /// `layout.margin`.
    pub margin: Margin,
    /// `paper_bgcolor`.
    pub paper_bgcolor: String,
    /// `plot_bgcolor`.
    pub plot_bgcolor: String,
    /// `minreducedwidth`: the plot area is never narrower.
    pub minreducedwidth: f64,
    /// `minreducedheight`: the plot area is never shorter.
    pub minreducedheight: f64,
    /// `separators`: decimal then thousands character.
    pub separators: String,
    /// `showlegend` after legend defaults.
    pub showlegend: bool,
    /// `layout.legend` when shown.
    pub legend: Option<Legend>,
    /// `layout.xaxis`.
    pub xaxis: Axis,
    /// `layout.yaxis`.
    pub yaxis: Axis,
    /// Scatter traces with `visible` true or `'legendonly'`, in `data`
    /// order.
    pub traces: Vec<Scatter>,
}

impl FullFigure {
    /// The feature set this figure belongs to.
    pub fn feature_set(&self) -> &'static str {
        FEATURE_SCATTER_LINEAR
    }
}
