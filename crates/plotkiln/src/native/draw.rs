//! The draw tree: what the layout steps produce and `svg.rs` writes.
//!
//! The tree mirrors the parts of plotly.js's SVG that paint something
//! (groups with a class, translate, clip and opacity; paths; rects; text).
//! Each node carries its `style` text already in the form plotly.js writes
//! it (`fill: rgb(31, 119, 180); fill-opacity: 1;`), built with
//! [`Style`], so the writer only escapes and joins.

use crate::native::color;
use crate::native::jsnum::js_string;
use crate::native::model::Font;
use crate::native::rich::Rich;

/// A node of the draw tree.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// `<g>`.
    Group(Group),
    /// `<path>`.
    Path(Path),
    /// `<rect>`.
    Rect(Rect),
    /// `<text>`.
    Text(Text),
}

/// `<g class transform clip-path style>`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    /// `class` (empty for none).
    pub class: String,
    /// `transform="translate(x,y)"`.
    pub translate: Option<(f64, f64)>,
    /// `clip-path="url(#id)"`: the id of a [`Clip`] in [`Document::clips`].
    pub clip: Option<String>,
    /// `shape-rendering="crispEdges"` (bar trace groups whose bars touch).
    pub crisp: bool,
    /// `style` text (for example `opacity: 0.5;`), empty for none.
    pub style: String,
    /// Children in paint order.
    pub children: Vec<Node>,
}

impl Group {
    /// A group with a class and children.
    pub fn new(class: impl Into<String>, children: Vec<Node>) -> Group {
        Group {
            class: class.into(),
            children,
            ..Group::default()
        }
    }
}

/// `<path class d transform style>`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    /// `class`.
    pub class: String,
    /// Path data, numbers already formatted as plotly.js writes them.
    pub d: String,
    /// `transform="translate(x,y)"`.
    pub translate: Option<(f64, f64)>,
    /// `style` text.
    pub style: String,
    /// Writes `transform` after `d` (paths whose `d` plotly.js sets
    /// first, such as the bar legend swatch).
    pub transform_last: bool,
}

/// `<rect class x y width height style>`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rect {
    /// `class`.
    pub class: String,
    /// `x`.
    pub x: f64,
    /// `y`.
    pub y: f64,
    /// `width`.
    pub width: f64,
    /// `height`.
    pub height: f64,
    /// `shape-rendering="crispEdges"` (plotly.js sets it on the legend
    /// background, which changes how a fractional border is rasterised).
    pub crisp: bool,
    /// `style` text.
    pub style: String,
}

/// `<text>`: plain or rich text (`tspan`s from [`Rich`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// `class`.
    pub class: String,
    /// `x`.
    pub x: f64,
    /// `y` (baseline).
    pub y: f64,
    /// `text-anchor`: `start`, `middle` or `end`.
    pub anchor: &'static str,
    /// `dy`, where plotly.js writes one on this element (the figure title's
    /// `0em`, `0.35em` or `0.7em`).
    pub dy: Option<&'static str>,
    /// `transform` text (for example `translate(109.25,0)` or
    /// `rotate(-90,40,260)`), as plotly.js writes it.
    pub transform: Option<String>,
    /// The font (family, size, weight, style).
    pub font: Font,
    /// Fill colour (CSS colour string); opacity comes from it.
    pub fill: String,
    /// The text. Rich text with `<br>` has `tspan.line` children at `x`,
    /// `y`.
    pub text: Rich,
}

/// One `<clipPath id><rect/></clipPath>`.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    /// `id`.
    pub id: String,
    /// The rectangle.
    pub x: f64,
    /// See `x`.
    pub y: f64,
    /// See `x`.
    pub width: f64,
    /// See `x`.
    pub height: f64,
}

/// One `<stop>` of a gradient, as drawing/index.js `gradientWithBounds`
/// writes it.
#[derive(Clone, Debug, PartialEq)]
pub struct GradientStop {
    /// `offset`: the `stopFormatter` text with its `%`.
    pub offset: String,
    /// `stop-color`: `Color.rgb` of the colour.
    pub color: String,
    /// `stop-opacity`: the colour's alpha.
    pub opacity: f64,
}

/// One `<linearGradient>` (drawing/index.js `gradientWithBounds`, type
/// `'linear'`), referenced by a fill or stroke `url(#id)`.
#[derive(Clone, Debug, PartialEq)]
pub struct LinearGradient {
    /// `id` (`'g' + _uid + '-' + gradientID`).
    pub id: String,
    /// `x1`, `y1`, `x2`, `y2` as written (numbers in user space,
    /// percentages in the bounding box).
    pub x1: String,
    /// See `x1`.
    pub y1: String,
    /// See `x1`.
    pub x2: String,
    /// See `x1`.
    pub y2: String,
    /// `gradientUnits`: `userSpaceOnUse` when true, else
    /// `objectBoundingBox`.
    pub user_space: bool,
    /// The stops, in offset order.
    pub stops: Vec<GradientStop>,
}

/// What goes in `<defs>`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Defs {
    /// Clip paths referenced by groups.
    pub clips: Vec<Clip>,
    /// Gradients referenced by fills (colour bars, gradient markers).
    pub gradients: Vec<LinearGradient>,
}

impl Defs {
    /// No definitions: the writer then leaves `<defs>` out.
    pub fn is_empty(&self) -> bool {
        self.clips.is_empty() && self.gradients.is_empty()
    }
}

/// A whole figure.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    /// Figure width in px.
    pub width: f64,
    /// Figure height in px.
    pub height: f64,
    /// `paper_bgcolor`.
    pub paper_bgcolor: String,
    /// Clip paths and gradients.
    pub defs: Defs,
    /// Content in paint order (after the paper background).
    pub children: Vec<Node>,
}

/// Builds `style` text in plotly.js's order and number format.
#[derive(Default)]
pub struct Style(String);

impl Style {
    /// An empty style.
    pub fn new() -> Style {
        Style::default()
    }

    fn push(mut self, name: &str, value: &str) -> Style {
        self.0.push_str(name);
        self.0.push_str(": ");
        self.0.push_str(value);
        self.0.push_str("; ");
        self
    }

    /// `fill` and `fill-opacity` (`Color.fill`).
    pub fn fill(self, cstr: &str) -> Style {
        let p = color::fill(cstr);
        self.push("fill", &p.color)
            .push("fill-opacity", &p.opacity_text())
    }

    /// `fill: none`.
    pub fn fill_none(self) -> Style {
        self.push("fill", "none")
    }

    /// `stroke` and `stroke-opacity` (`Color.stroke`).
    pub fn stroke(self, cstr: &str) -> Style {
        let p = color::stroke(cstr);
        self.push("stroke", &p.color)
            .push("stroke-opacity", &p.opacity_text())
    }

    /// `stroke-width: Npx`.
    pub fn stroke_width(self, w: f64) -> Style {
        let v = format!("{}px", js_string(w));
        self.push("stroke-width", &v)
    }

    /// `stroke-dasharray` (already formatted, as `Drawing.dashStyle` gives it).
    pub fn dasharray(self, d: &str) -> Style {
        self.push("stroke-dasharray", d)
    }

    /// `opacity`.
    pub fn opacity(self, o: f64) -> Style {
        self.push("opacity", &js_string(o))
    }

    /// `opacity` when set (d3 removes the property for `undefined`).
    pub fn opacity_opt(self, o: Option<f64>) -> Style {
        match o {
            Some(o) => self.opacity(o),
            None => self,
        }
    }

    /// Any other property.
    pub fn prop(self, name: &str, value: &str) -> Style {
        self.push(name, value)
    }

    /// The style text (with the trailing space removed).
    pub fn build(self) -> String {
        self.0.trim_end().to_string()
    }
}

/// A number in path data and attributes, as d3 writes it (`String(x)`).
pub fn num(x: f64) -> String {
    js_string(x)
}
