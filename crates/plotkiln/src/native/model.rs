//! The "full" figure: every attribute the native renderer reads, after
//! defaults and templates (plotly.js's `gd._fullData` and `gd._fullLayout`).
//!
//! Field names follow plotly.js attribute names. Colours are kept as the
//! strings plotly.js keeps (`'#444'`, `'rgba(0,0,0,0)'`); `color.rs` turns
//! them into SVG paint when the figure is drawn, as `Color.stroke` and
//! `Color.fill` do.

use serde_json::Value;

use super::components::colorscale::{ColorAxis, LayoutScales, Scaled};
use super::tags::TagSet;
use super::ticks::{Dtick, MinorLogLabels, TickFormat, TickMode};

/// Deprecated feature-set name: a figure with no feature tags (the phase-2
/// base, scatter traces on one pair of linear axes).
pub const FEATURE_SCATTER_LINEAR: &str = "scatter_linear";
/// Deprecated feature-set name: a figure with one or more feature tags.
/// Read [`FullFigure::features`] instead.
pub const FEATURE_TAGGED: &str = "tagged";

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
    /// `title.text && title.automargin` as `_doPlot` and `drawMainTitle`
    /// test it (phase 4, D10): `title.automargin` with a title text that
    /// is not empty, plotly.js's placeholder included (so it can hold
    /// with nothing drawn).
    pub automargin: bool,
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
    /// `pad` (phase 4, D10): the gap between the plot area and the axis
    /// lines, ticks and tick labels.
    pub pad: f64,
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

/// `ax.autorange` after range_defaults.js.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoRange {
    /// `false`: the axis keeps its `range`.
    Off,
    /// `true`.
    On,
    /// `'reversed'`.
    Reversed,
    /// `'min'`: only the minimum is computed.
    Min,
    /// `'max'`.
    Max,
    /// `'min reversed'`.
    MinReversed,
    /// `'max reversed'`.
    MaxReversed,
}

impl AutoRange {
    /// The value plotly.js stores, as JSON.
    pub fn to_json(self) -> serde_json::Value {
        use serde_json::Value;
        match self {
            AutoRange::Off => Value::Bool(false),
            AutoRange::On => Value::Bool(true),
            AutoRange::Reversed => Value::from("reversed"),
            AutoRange::Min => Value::from("min"),
            AutoRange::Max => Value::from("max"),
            AutoRange::MinReversed => Value::from("min reversed"),
            AutoRange::MaxReversed => Value::from("max reversed"),
        }
    }

    /// `ax.isReversed()`.
    pub fn is_reversed(self) -> bool {
        matches!(
            self,
            AutoRange::Reversed | AutoRange::MinReversed | AutoRange::MaxReversed
        )
    }
}

/// `ax.autorangeoptions` after autorange_options_defaults.js, as linear
/// values (`d2l` applied; the gate admits numbers only).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AutoRangeOptions {
    /// `minallowed`.
    pub minallowed: Option<f64>,
    /// `maxallowed`.
    pub maxallowed: Option<f64>,
    /// `clipmin`.
    pub clipmin: Option<f64>,
    /// `clipmax`.
    pub clipmax: Option<f64>,
    /// `include` (a single value becomes a list of one).
    pub include: Vec<f64>,
}

/// `ax.type` after `handleTypeDefaults` (autotype included).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisType {
    /// `'linear'`.
    Linear,
    /// `'date'`.
    Date,
    /// `'category'`.
    Category,
    /// `'log'`: calc values are data, linear values their base-10
    /// logarithm (phase 4, D0 (a)). The gate does not admit it yet.
    Log,
}

impl AxisType {
    /// The name plotly.js uses.
    pub fn as_str(self) -> &'static str {
        match self {
            AxisType::Linear => "linear",
            AxisType::Date => "date",
            AxisType::Category => "category",
            AxisType::Log => "log",
        }
    }
}

/// `ax._categories` with `ax._categoriesMap` on a category axis: the
/// category names in index order, and each name's index. The map is keyed
/// by the JavaScript property key, so the number `1` and the string `"1"`
/// are one category.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Categories {
    /// `_categories`, as strings (`String(name)`).
    pub names: Vec<String>,
    /// `_categoriesMap`.
    pub index: std::collections::HashMap<String, usize>,
}

impl Categories {
    /// `setCategoryIndex` for a valid (non-null) category key: its index,
    /// added at the end when new.
    pub fn set(&mut self, key: &str) -> usize {
        if let Some(&i) = self.index.get(key) {
            return i;
        }
        let i = self.names.len();
        self.names.push(key.to_string());
        self.index.insert(key.to_string(), i);
        i
    }

    /// `getCategoryIndex`.
    pub fn get(&self, key: &str) -> Option<usize> {
        self.index.get(key).copied()
    }

    /// The number of categories (`_categories.length`).
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Whether there are no categories.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// A cartesian axis (`layout.xaxis` or `layout.yaxis`).
#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    /// `'x'` or `'y'`.
    pub letter: char,
    /// `type`.
    pub kind: AxisType,
    /// Category axes: `_categories` as calc leaves them (the initial
    /// categories of `categoryorder`, then the data of the drawn traces in
    /// data order). Empty on other axes.
    pub categories: Categories,
    /// `autorange`.
    pub autorange: AutoRange,
    /// `ax.range` after the defaults pass (`cleanRange` with `limitRange`),
    /// in linear values: the range itself when `autorange` is off, and the
    /// range autorange starts from (and keeps when no trace has extremes)
    /// otherwise.
    pub range: [f64; 2],
    /// `minallowed` (`limitRange`).
    pub minallowed: Option<f64>,
    /// `maxallowed`.
    pub maxallowed: Option<f64>,
    /// `autorangeoptions`, when autorange is on.
    pub autorangeoptions: AutoRangeOptions,
    /// `rangemode`.
    pub rangemode: RangeMode,
    /// `tickmode` (`sync` is turned into `auto` as `position_defaults`
    /// does when the axis is not overlaying).
    pub tickmode: TickMode,
    /// `nticks` (auto mode).
    pub nticks: u32,
    /// `tick0` (linear mode, after `cleanTicks.tick0`). Date axes: in ms.
    pub tick0: f64,
    /// `dtick` (linear mode, after `cleanTicks.dtick`). Date axes: in ms,
    /// unless `dtick_months` is set.
    pub dtick: f64,
    /// Date axes in linear mode: `dtick` `'M<n>'` as `n` (ticks every `n`
    /// months). `None` otherwise.
    pub dtick_months: Option<f64>,
    /// Log axes in linear mode: a `dtick` of `'L<f>'`, `'D1'` or `'D2'`
    /// (then `dtick` is NaN and `tick0` 0). `None` otherwise (phase 4, D3).
    pub dtick_log: Option<Dtick>,
    /// Log axes: `minorloglabels` (`'small digits'` unless set, and when
    /// tick labels are off).
    pub minorloglabels: MinorLogLabels,
    /// Date axes: `tickformat` (the ported subset of d3-time-format,
    /// checked by the defaults pass). Empty otherwise.
    pub tickformat: String,
    /// `tickvals` (array mode), in linear values (category axes:
    /// `d2l_noadd`, NaN where plotly.js gets `undefined`).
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
    /// `ax._minDtick` and `ax._forceTick0` (linearised) as bar
    /// cross-trace calc leaves them (`Axes.minDtick`): `Some((min, first))`
    /// when grouped bars force a minimum tick spacing. Set after calc, not
    /// by the defaults pass.
    pub min_dtick: Option<(f64, f64)>,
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
    /// `orientation: 'h'`.
    pub horizontal: bool,
    /// `entrywidth` (0 for none).
    pub entrywidth: f64,
    /// `entrywidthmode: 'fraction'` (else `'pixels'`).
    pub entrywidth_fraction: bool,
    /// `title.text` (empty for none).
    pub title_text: String,
    /// `title.side` (`top` by default for a vertical legend, `left` for a
    /// horizontal one; empty without a title).
    pub title_side: String,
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

/// `line.shape` of a scatter trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineShape {
    /// `'linear'`: straight lines between points.
    Linear,
    /// `'spline'`: a Catmull-Rom spline (`line.smoothing`).
    Spline,
    /// `'hv'`: horizontal, then vertical.
    Hv,
    /// `'vh'`: vertical, then horizontal.
    Vh,
    /// `'hvh'`: horizontal to the midpoint, vertical, horizontal.
    Hvh,
    /// `'vhv'`: vertical to the midpoint, horizontal, vertical.
    Vhv,
}

impl LineShape {
    /// The attribute value.
    pub fn as_str(self) -> &'static str {
        match self {
            LineShape::Linear => "linear",
            LineShape::Spline => "spline",
            LineShape::Hv => "hv",
            LineShape::Vh => "vh",
            LineShape::Hvh => "hvh",
            LineShape::Vhv => "vhv",
        }
    }

    /// The shape for an attribute value; `None` for an unknown one.
    pub fn parse(s: &str) -> Option<LineShape> {
        Some(match s {
            "linear" => LineShape::Linear,
            "spline" => LineShape::Spline,
            "hv" => LineShape::Hv,
            "vh" => LineShape::Vh,
            "hvh" => LineShape::Hvh,
            "vhv" => LineShape::Vhv,
            _ => return None,
        })
    }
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

/// A data column as the trace holds it, before the axis converts it
/// (`ax.makeCalcdata` reads it in calc, after the axis type is known).
#[derive(Clone, Debug, PartialEq)]
pub enum Column {
    /// The input array, cut to the trace's `_length`.
    Values(Vec<Value>),
    /// No array: `x0 + i * dx` (or `y0`, `dy`), `start` as the input gave
    /// it and `step` already `Number(dx) || 1`.
    Steps {
        /// `x0` / `y0` (null when absent: plotly.js then uses 0).
        start: Value,
        /// `dx` / `dy`.
        step: f64,
    },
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
    /// `legendwidth` (0 when unset: `trace.legendwidth || entrywidth`).
    pub legendwidth: f64,
    /// `trace._length`.
    pub len: usize,
    /// `x`, or `x0` and `dx`.
    pub x: Column,
    /// `y`, or `y0` and `dy`.
    pub y: Column,
    /// `mode`.
    pub mode: Mode,
    /// `opacity` (trace); `None` where cross-trace defaults remove it from
    /// a filled trace, which then gets no `opacity` style.
    pub opacity: Option<f64>,
    /// `marker.symbol` as coerced: a number or name, or an array of them
    /// (strings, numbers and nulls; read per point with
    /// [`Scatter::point_symbol`]).
    pub marker_symbol: Value,
    /// `marker.color` (markers only): one colour, or a valid colour string
    /// per point (the gate refuses arrays shorter than the trace).
    pub marker_color: PerPoint<String>,
    /// `marker.opacity`: one number, or the input array of numbers (the
    /// gate refuses arrays shorter than the trace and other entries).
    pub marker_opacity: PerPoint<f64>,
    /// `marker.size`.
    pub marker_size: MarkerSize,
    /// `marker.sizeref` (bubble only; 1 otherwise).
    pub marker_sizeref: f64,
    /// `marker.sizemin` (bubble only; 0 otherwise).
    pub marker_sizemin: f64,
    /// `marker.sizemode` is `'area'` (bubble only).
    pub marker_sizemode_area: bool,
    /// `marker.line.width` (0: no outline): one number, or the input array
    /// of numbers (as `marker.opacity`).
    pub marker_line_width: PerPoint<f64>,
    /// `marker.line.color`: one colour, or a valid colour string per point.
    pub marker_line_color: PerPoint<String>,
    /// `marker.color` coloured by a colour scale (phase 4, D4): the values
    /// and the scale. Calc turns them into `marker_color`
    /// ([`colorscale::resolve`](crate::native::components::colorscale::resolve)).
    pub marker_scale: Option<Box<Scaled>>,
    /// `marker.line.color` coloured by a colour scale, as `marker_scale`.
    pub marker_line_scale: Option<Box<Scaled>>,
    /// The legend marker's fill when it differs from the first point's
    /// colour: a marker on a colour axis, which legend/style.js draws
    /// with `Color.fill(value)` (`minExtend` drops `_colorAx`), black.
    pub legend_marker_color: Option<String>,
    /// The legend marker's line colour, as `legend_marker_color`.
    pub legend_marker_line_color: Option<String>,
    /// `line.color` (lines only).
    pub line_color: String,
    /// `line.width`.
    pub line_width: f64,
    /// `line.dash`: a named dash or a dash list in px.
    pub line_dash: String,
    /// `line.shape`.
    pub line_shape: LineShape,
    /// `line.smoothing` (read only for the spline shape; 1 otherwise).
    pub line_smoothing: f64,
    /// `line.simplify`.
    pub line_simplify: bool,
    /// `connectgaps` (false without lines).
    pub connectgaps: bool,
    /// `line.backoff` is truthy (`'auto'`; false without lines).
    pub line_backoff: bool,
    /// `fill`.
    pub fill: Fill,
    /// `fillcolor` (with a fill only).
    pub fillcolor: String,
    /// The stack group, `None` without `stackgroup`.
    pub stack: Option<StackOpts>,
}

/// `fill` of a scatter trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// `'none'`.
    None,
    /// `'tozeroy'`: down (or up) to y = 0.
    ToZeroY,
    /// `'tozerox'`: across to x = 0.
    ToZeroX,
    /// `'tonexty'`: to the previous trace's line, joined at the ends by
    /// vertical lines.
    ToNextY,
    /// `'tonextx'`: the same with horizontal lines.
    ToNextX,
    /// `'toself'`: the trace's own points as a closed shape.
    ToSelf,
    /// `'tonext'`: the area between this trace and the previous one, each
    /// closed on itself.
    ToNext,
}

impl Fill {
    /// The fill for an attribute value; `None` for an unknown one.
    pub fn parse(s: &str) -> Option<Fill> {
        Some(match s {
            "none" => Fill::None,
            "tozeroy" => Fill::ToZeroY,
            "tozerox" => Fill::ToZeroX,
            "tonexty" => Fill::ToNextY,
            "tonextx" => Fill::ToNextX,
            "toself" => Fill::ToSelf,
            "tonext" => Fill::ToNext,
            _ => return None,
        })
    }

    /// The attribute value.
    pub fn as_str(self) -> &'static str {
        match self {
            Fill::None => "none",
            Fill::ToZeroY => "tozeroy",
            Fill::ToZeroX => "tozerox",
            Fill::ToNextY => "tonexty",
            Fill::ToNextX => "tonextx",
            Fill::ToSelf => "toself",
            Fill::ToNext => "tonext",
        }
    }

    /// `LINKEDFILLS` in src/traces/scatter/link_traces.js: fills that join
    /// the previous trace.
    pub fn linked(self) -> bool {
        matches!(self, Fill::ToNextY | Fill::ToNextX | Fill::ToNext)
    }

    /// The last letter of the value when it is `x` or `y` (`ownFillDir` in
    /// plot.js).
    pub fn dir(self) -> Option<char> {
        match self {
            Fill::ToZeroY | Fill::ToNextY => Some('y'),
            Fill::ToZeroX | Fill::ToNextX => Some('x'),
            _ => None,
        }
    }
}

/// `groupnorm` of a scatter stack group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupNorm {
    /// `''`: plain sums.
    None,
    /// `'fraction'`: each position sums to 1.
    Fraction,
    /// `'percent'`: each position sums to 100.
    Percent,
}

/// The stack group of a scatter trace: `layout._scatterStackOpts` for the
/// group, as stack_defaults.js leaves it once every trace is read.
#[derive(Clone, Debug, PartialEq)]
pub struct StackOpts {
    /// `stackgroup`.
    pub group: String,
    /// `orientation` of the group.
    pub orientation: Orientation,
    /// `groupnorm` of the group.
    pub groupnorm: GroupNorm,
    /// `stackgaps` of the group is `'interpolate'` (else `'infer zero'`).
    pub interpolate: bool,
}

/// `orientation` of a bar trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Orientation {
    /// `'v'`: positions on x, sizes on y.
    V,
    /// `'h'`: positions on y, sizes on x.
    H,
}

/// A per-point or single value (`arrayOk` attributes after `mergeArray`).
#[derive(Clone, Debug, PartialEq)]
pub enum PerPoint<T> {
    /// One value for every bar or point.
    Scalar(T),
    /// One entry per input array item (the array as given; readers index
    /// it by point and the gate makes sure it covers `_length`).
    Array(Vec<T>),
}

impl<T> PerPoint<T> {
    /// The value for point `i`: the scalar, or the array entry
    /// (`mergeArray` with an array at least as long as the trace).
    pub fn at(&self, i: usize) -> &T {
        match self {
            PerPoint::Scalar(v) => v,
            PerPoint::Array(a) => &a[i],
        }
    }

    /// `pickFirst` of the legend (src/components/legend/style.js): the
    /// scalar, or the first array entry.
    pub fn first(&self) -> &T {
        self.at(0)
    }
}

/// A bar trace that passed the gate (`visible` true or `legendonly`).
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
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
    /// `legendrank`.
    pub legendrank: f64,
    /// `legendwidth` (0 when unset).
    pub legendwidth: f64,
    /// `trace._length`.
    pub len: usize,
    /// `x`, or `x0` and `dx`.
    pub x: Column,
    /// `y`, or `y0` and `dy`.
    pub y: Column,
    /// `orientation`.
    pub orientation: Orientation,
    /// `opacity` (trace).
    pub opacity: f64,
    /// `marker.color`: one colour, or a valid colour string per bar (the
    /// gate refuses arrays shorter than the trace and other entries).
    pub marker_color: PerPoint<String>,
    /// `marker.opacity` (a number; arrays are refused).
    pub marker_opacity: f64,
    /// `marker.line.color` (one colour).
    pub marker_line_color: String,
    /// `marker.color` coloured by a colour scale (phase 4, D4); calc turns
    /// it into `marker_color` and `legend_color`.
    pub marker_scale: Option<Box<Scaled>>,
    /// The legend swatch colour when `marker_scale` is set (the colour in
    /// the middle of the scale), filled in after calc.
    pub legend_color: Option<String>,
    /// `marker.line.width` (one width).
    pub marker_line_width: f64,
    /// `width` (bar width in position-axis units), when set.
    pub width: Option<f64>,
    /// `offset` (shift from the position, in position-axis units), when set.
    pub offset: Option<f64>,
    /// `alignmentgroup`.
    pub alignmentgroup: String,
    /// `offsetgroup`.
    pub offsetgroup: String,
    /// `trace._offsetIndex` from `handleGroupingDefaults`.
    pub offset_index: usize,
    /// The number of offset groups in this trace's alignment group
    /// (`Object.keys(alignmentGroupOpts.offsetGroups).length`).
    pub n_offset_groups: usize,
}

/// `histfunc` of a histogram (phase 4, D1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistFunc {
    /// `'count'`.
    Count,
    /// `'sum'`.
    Sum,
    /// `'avg'`.
    Avg,
    /// `'min'`.
    Min,
    /// `'max'`.
    Max,
}

/// `histnorm` of a histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistNorm {
    /// `''`.
    None,
    /// `'percent'`.
    Percent,
    /// `'probability'`.
    Probability,
    /// `'density'`.
    Density,
    /// `'probability density'`.
    ProbabilityDensity,
}

/// `cumulative.currentbin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurrentBin {
    /// `'include'`.
    Include,
    /// `'exclude'`.
    Exclude,
    /// `'half'`.
    Half,
}

/// `cumulative` of a histogram when `cumulative.enabled`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cumulative {
    /// `direction: 'decreasing'` (else `'increasing'`).
    pub decreasing: bool,
    /// `currentbin`.
    pub currentbin: CurrentBin,
}

/// A bin size given by the user (`xbins.size`), before
/// `cleanTicks.dtick`: a positive number, or `'M<n>'` months on a date
/// axis (the gate refuses other values).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BinSize {
    /// A positive number (ms on a date axis).
    Num(f64),
    /// `'M<n>'`.
    Months(f64),
}

/// A histogram trace that passed the gate (phase 4, D1): the bar fields
/// the bar module draws it with, and what histogram calc reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Histogram {
    /// The bar part. `x` and `y` hold the input arrays whole (an absent
    /// array is empty); `len` is `trace._length` (which can exceed the
    /// position array, see histogram/defaults.js); `marker_color` holds a
    /// colour array whole, as calc indexes it by bin.
    pub bar: Bar,
    /// `histfunc`, `None` when it was not coerced (no aggregation array).
    pub histfunc: Option<HistFunc>,
    /// Whether the counter array (`y` of a vertical histogram) is given.
    pub has_counter: bool,
    /// `histnorm`.
    pub histnorm: HistNorm,
    /// `cumulative`, when enabled.
    pub cumulative: Option<Cumulative>,
    /// The bin group (an index into [`FullFigure::bin_groups`]); `None`
    /// when histogram cross-trace defaults did not run (every histogram
    /// legend-only).
    pub group: Option<usize>,
    /// `trace.bingroup === ''`.
    pub bingroup_empty: bool,
    /// `pa.r2l(trace._input.xbins.start)`, when that is defined.
    pub input_start: Option<f64>,
    /// `pa.r2l(trace._input.xbins.end)`, when that is defined.
    pub input_end: Option<f64>,
    /// `trace._input.xbins.size` is truthy.
    pub input_size: bool,
}

/// One entry of `fullLayout._histogramBinOpts` after cross-trace
/// defaults: the histograms that share bins, and the bin attributes found
/// on them.
#[derive(Clone, Debug, PartialEq)]
pub struct BinGroup {
    /// The group's name (`bingroup`, or the generated one), for messages.
    pub name: String,
    /// The member traces, as indices into [`FullFigure::traces`], in the
    /// group's order.
    pub traces: Vec<usize>,
    /// `start` (linearized: ms on a date axis) and `startFound`.
    pub start: Option<f64>,
    /// `end` and `endFound`.
    pub end: Option<f64>,
    /// `size` and `sizeFound`.
    pub size: Option<BinSize>,
    /// `nbins` (0 when unset).
    pub nbins: f64,
}

/// `barmode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarMode {
    /// `'group'`.
    Group,
    /// `'overlay'`.
    Overlay,
    /// `'stack'`.
    Stack,
    /// `'relative'`.
    Relative,
}

/// The bar module's layout settings, coerced when the figure has a visible
/// bar trace (`barnorm` and `barcornerradius` are refused when set).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarLayout {
    /// `barmode`.
    pub mode: BarMode,
    /// `bargap`.
    pub gap: f64,
    /// `bargroupgap`.
    pub groupgap: f64,
}

/// `boxpoints` of a box trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxPoints {
    /// `false`: no points, whiskers to the extremes.
    No,
    /// `'all'`: every sample point.
    All,
    /// `'outliers'`: the points beyond the fences.
    Outliers,
    /// `'suspectedoutliers'`: the outliers, those within the outlier
    /// bounds (`lo`, `uo`) styled as suspected.
    Suspected,
}

/// `boxmean` of a box trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxMean {
    /// `false` (or never coerced).
    No,
    /// `true`: the mean line.
    Yes,
    /// `'sd'`: the mean line and the standard deviation diamond.
    Sd,
}

/// `quartilemethod` of a box trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuartileMethod {
    /// `'linear'`.
    Linear,
    /// `'exclusive'`.
    Exclusive,
    /// `'inclusive'`.
    Inclusive,
}

/// Where the boxes of a trace sit on the position axis
/// (src/traces/box/calc.js `getPosArrays`).
#[derive(Clone, Debug, PartialEq)]
pub enum BoxPos {
    /// The position column (`x` of a vertical box) holds one position per
    /// sample.
    Array,
    /// One position for every sample: `x0` / `y0`, or the trace `name`
    /// where the axis reads it as a position.
    Single(Value),
    /// One position for every sample: `fullLayout._numBoxes` when calc
    /// reaches the trace.
    Num,
}

/// A box trace that passed the gate (`visible` true or `legendonly`,
/// phase 4, D2).
#[derive(Clone, Debug, PartialEq)]
pub struct BoxTrace {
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
    /// `legendrank`.
    pub legendrank: f64,
    /// `legendwidth` (0 when unset).
    pub legendwidth: f64,
    /// `opacity`.
    pub opacity: f64,
    /// `trace._length`.
    pub len: usize,
    /// `x`. On the position axis without an array, the one position
    /// repeated `_length` times ([`BoxPos::Single`]) or empty
    /// ([`BoxPos::Num`]).
    pub x: Column,
    /// `y`, as `x`.
    pub y: Column,
    /// `orientation`.
    pub orientation: Orientation,
    /// How the positions are found.
    pub pos: BoxPos,
    /// `x0` (vertical) or `y0` (horizontal) when coerced and not null: the
    /// position of a box without a position array.
    pub pos0: Option<Value>,
    /// `line.color`.
    pub line_color: String,
    /// `line.width`.
    pub line_width: f64,
    /// `fillcolor`.
    pub fillcolor: String,
    /// `whiskerwidth`.
    pub whiskerwidth: f64,
    /// `showwhiskers`.
    pub showwhiskers: bool,
    /// `boxmean`.
    pub boxmean: BoxMean,
    /// `sdmultiple` (`None` when not coerced: `sd` is then NaN).
    pub sdmultiple: Option<f64>,
    /// `width` (0: automatic).
    pub width: f64,
    /// `quartilemethod`.
    pub quartilemethod: QuartileMethod,
    /// `notched`.
    pub notched: bool,
    /// `notchwidth`.
    pub notchwidth: f64,
    /// `boxpoints`.
    pub points: BoxPoints,
    /// `jitter`.
    pub jitter: f64,
    /// `pointpos`.
    pub pointpos: f64,
    /// `marker.symbol` as a symbol number.
    pub marker_symbol: u32,
    /// `marker.opacity`.
    pub marker_opacity: f64,
    /// `marker.size`.
    pub marker_size: f64,
    /// `marker.color`.
    pub marker_color: String,
    /// `marker.line.color`.
    pub marker_line_color: String,
    /// `marker.line.width`.
    pub marker_line_width: f64,
    /// `marker.outliercolor`.
    pub marker_outliercolor: String,
    /// `marker.line.outliercolor`.
    pub marker_line_outliercolor: String,
    /// `marker.line.outlierwidth`.
    pub marker_line_outlierwidth: f64,
    /// `alignmentgroup` (read in `boxmode: 'group'`).
    pub alignmentgroup: String,
    /// `offsetgroup` (read in `boxmode: 'group'`).
    pub offsetgroup: String,
    /// `_offsetIndex` (grouping_defaults.js).
    pub offset_index: usize,
    /// The number of offset groups in the trace's alignment group.
    pub n_offset_groups: usize,
}

/// The box module's layout settings (box/layout_defaults.js), coerced
/// when the figure has a box trace.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxLayout {
    /// `boxmode` is `'group'` (else `'overlay'`).
    pub group: bool,
    /// `boxgap`.
    pub gap: f64,
    /// `boxgroupgap`.
    pub groupgap: f64,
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
    /// The bar settings, `None` without a visible bar-like trace.
    pub bar: Option<BarLayout>,
    /// The box settings, `None` without a box trace (phase 4, D2).
    pub boxes: Option<BoxLayout>,
    /// The histogram bin groups (`fullLayout._histogramBinOpts`).
    pub bin_groups: Vec<BinGroup>,
    /// Traces with `visible` true or `'legendonly'`, in `data` order.
    pub traces: Vec<Trace>,
    /// The feature tags the gate admitted (empty for the phase-2 base).
    pub features: TagSet,
    /// The colour axes the drawn traces use (`layout.coloraxis*`, phase 4,
    /// D4), in the order the traces first name them.
    pub color_axes: Vec<ColorAxis>,
    /// `layout.colorscale` (the scales `autocolorscale` picks from).
    pub layout_scales: LayoutScales,
}

/// A trace that passed the gate. The set of trace types is closed: every
/// stage matches on it exhaustively, so adding a type is a compile error
/// everywhere it must be handled.
#[derive(Clone, Debug, PartialEq)]
pub enum Trace {
    /// `type: 'scatter'`.
    Scatter(Scatter),
    /// `type: 'bar'` (phase 3, D7).
    Bar(Bar),
    /// `type: 'histogram'` (phase 4, D1).
    Histogram(Histogram),
    /// `type: 'box'` (phase 4, D2).
    Box(BoxTrace),
}

impl Trace {
    /// The bar fields of a bar-like trace: a trace bar's cross-trace calc
    /// and drawing take (phase 4, D0 (c)): a bar, or a histogram's bar
    /// part (D1).
    pub fn bar_like(&self) -> Option<&Bar> {
        match self {
            Trace::Bar(b) => Some(b),
            Trace::Histogram(h) => Some(&h.bar),
            Trace::Scatter(_) | Trace::Box(_) => None,
        }
    }

    /// The trace layer class (`_module.layerName || name + 'layer'`).
    pub fn layer_class(&self) -> &'static str {
        match self {
            Trace::Scatter(_) => "scatterlayer",
            Trace::Bar(_) | Trace::Histogram(_) => "barlayer",
            Trace::Box(_) => "boxlayer",
        }
    }

    /// Position in `data`.
    pub fn index(&self) -> usize {
        match self {
            Trace::Scatter(t) => t.index,
            Trace::Bar(t) => t.index,
            Trace::Histogram(t) => t.bar.index,
            Trace::Box(t) => t.index,
        }
    }

    /// `visible`.
    pub fn visible(&self) -> Visible {
        match self {
            Trace::Scatter(t) => t.visible,
            Trace::Bar(t) => t.visible,
            Trace::Histogram(t) => t.bar.visible,
            Trace::Box(t) => t.visible,
        }
    }

    /// `name`.
    pub fn name(&self) -> &str {
        match self {
            Trace::Scatter(t) => &t.name,
            Trace::Bar(t) => &t.name,
            Trace::Histogram(t) => &t.bar.name,
            Trace::Box(t) => &t.name,
        }
    }

    /// `showlegend`.
    pub fn showlegend(&self) -> bool {
        match self {
            Trace::Scatter(t) => t.showlegend,
            Trace::Bar(t) => t.showlegend,
            Trace::Histogram(t) => t.bar.showlegend,
            Trace::Box(t) => t.showlegend,
        }
    }

    /// `legendgroup`.
    pub fn legendgroup(&self) -> &str {
        match self {
            Trace::Scatter(t) => &t.legendgroup,
            Trace::Bar(t) => &t.legendgroup,
            Trace::Histogram(t) => &t.bar.legendgroup,
            Trace::Box(t) => &t.legendgroup,
        }
    }

    /// `legendrank`.
    pub fn legendrank(&self) -> f64 {
        match self {
            Trace::Scatter(t) => t.legendrank,
            Trace::Bar(t) => t.legendrank,
            Trace::Histogram(t) => t.bar.legendrank,
            Trace::Box(t) => t.legendrank,
        }
    }

    /// `legendwidth` (0 when unset).
    pub fn legendwidth(&self) -> f64 {
        match self {
            Trace::Scatter(t) => t.legendwidth,
            Trace::Bar(t) => t.legendwidth,
            Trace::Histogram(t) => t.bar.legendwidth,
            Trace::Box(t) => t.legendwidth,
        }
    }

    /// `trace._length`.
    pub fn len(&self) -> usize {
        match self {
            Trace::Scatter(t) => t.len,
            Trace::Bar(t) => t.len,
            Trace::Histogram(t) => t.bar.len,
            Trace::Box(t) => t.len,
        }
    }

    /// Whether `trace._length` is 0.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The `x` and `y` columns.
    pub fn columns(&self) -> (&Column, &Column) {
        match self {
            Trace::Scatter(t) => (&t.x, &t.y),
            Trace::Bar(t) => (&t.x, &t.y),
            Trace::Histogram(t) => (&t.bar.x, &t.bar.y),
            Trace::Box(t) => (&t.x, &t.y),
        }
    }

    /// The scatter trace, if it is one.
    pub fn as_scatter(&self) -> Option<&Scatter> {
        match self {
            Trace::Scatter(t) => Some(t),
            Trace::Bar(_) | Trace::Histogram(_) | Trace::Box(_) => None,
        }
    }
}

impl FullFigure {
    /// Deprecated: the feature-set name, `scatter_linear` when the figure
    /// has no feature tags and `tagged` otherwise. Read
    /// [`FullFigure::features`] instead.
    pub fn feature_set(&self) -> &'static str {
        if self.features.is_empty() {
            FEATURE_SCATTER_LINEAR
        } else {
            FEATURE_TAGGED
        }
    }
}

impl Scatter {
    /// The symbol number of point `i`:
    /// `Drawing.symbolNumber(d.mx || marker.symbol) || 0`, where `d.mx` is
    /// the array entry (`mergeArray`) when `marker.symbol` is an array.
    pub fn point_symbol(&self, i: usize) -> u32 {
        use super::symbols::symbol_number;
        if let Value::Array(a) = &self.marker_symbol {
            if let Some(mx) = a.get(i) {
                if super::defaults::truthy(mx) {
                    return symbol_number(mx);
                }
            }
            // `+array` joins the entries with commas, so an array of two or
            // more gives NaN, which `symbolNumber` makes 0. Answered here
            // without joining: per point that join made large traces
            // quadratic (review, phase 3).
            if a.len() >= 2 {
                return 0;
            }
        }
        symbol_number(&self.marker_symbol)
    }
}
