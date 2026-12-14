//! Trace defaults for scatter traces: ports of src/traces/scatter
//! `defaults.js`, `cross_trace_defaults.js`,
//! `xy_defaults.js`, `marker_defaults.js`, `line_defaults.js`,
//! `line_shape_defaults.js`, `stack_defaults.js`, `period_defaults.js`,
//! src/components/errorbars/defaults.js (the `visible` decision) and
//! src/components/colorscale/helpers.js `hasColorscale`.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use serde_json::Value;

use super::colorscale;
use super::layout::Globals;
use super::trace::{Common, TraceOut};
use super::{fail, js_str, num, truthy, Co, Gate, Gated};
use crate::native::coerce::{is_numeric, is_valid_scale, js_to_number};
use crate::native::color;
use crate::native::components::colorscale::Scaled;
use crate::native::convert::clean_junk;
use crate::native::dates::{date_time_2ms, DateMs};
use crate::native::model::{
    AxisType, Column, Fill, GroupNorm, LineShape, MarkerSize, Mode, Orientation, PerPoint, Scatter,
    StackOpts, Trace,
};
use crate::native::reason;
use crate::native::symbols::{self, symbol_number};
use crate::native::tags::Tag;

/// `constants.PTS_LINESONLY`: from this many points the default mode is
/// `lines` alone.
const PTS_LINESONLY: usize = 20;

/// Port of src/traces/scatter/cross_trace_defaults.js (`scattermode` is
/// `'overlay'`): a scatter trace filled to zero or to the next trace has no
/// `opacity` (its group and legend item get none), nor does the scatter
/// trace before one filled `tonexty` or `tonextx`. Traces with `visible:
/// false` have no axes there, so they are skipped.
pub(super) fn cross_trace_defaults(out: &mut [TraceOut<'_>]) {
    for i in 0..out.len() {
        let Some(Trace::Scatter(si)) = &mut out[i].drawn else {
            continue;
        };
        let fill = si.fill;
        if matches!(fill, Fill::None | Fill::ToSelf) {
            continue;
        }
        si.opacity = None;
        if matches!(fill, Fill::ToNextY | Fill::ToNextX) {
            if let Some(Trace::Scatter(sj)) = out[..i]
                .iter_mut()
                .rev()
                .map(|t| &mut t.drawn)
                .find(|d| matches!(d, Some(Trace::Scatter(_))))
                .and_then(|d| d.as_mut())
            {
                sj.opacity = None;
            }
        }
    }
}

/// `layout._scatterStackOpts` for the one subplot while the traces are
/// read (src/traces/scatter/stack_defaults.js).
#[derive(Default)]
pub(super) struct StackState {
    /// The groups, in the order their first trace appears.
    groups: Vec<StackGroup>,
    /// Set when a trace's `orientation` reset the fill default: the earlier
    /// traces of its group (data indices) and their new default fill.
    pub(super) reset: Option<(Vec<usize>, Fill)>,
}

/// One stack group's options.
struct StackGroup {
    name: String,
    orientation: Orientation,
    groupnorm: GroupNorm,
    interpolate: bool,
    /// `orientationFound`, `groupnormFound`, `stackgapsFound`.
    found: [bool; 3],
    /// `fillDflt`.
    fill_dflt: Fill,
    /// `traces`: the data indices of the group's traces.
    members: Vec<usize>,
}

impl StackState {
    /// Port of `handleStackDefaults` once `stackgroup` is a non-empty
    /// string: reads the per-group attributes this trace decides and
    /// returns the group's default fill (`fillDflt`). `dflt_h` is
    /// `traceOut.x && !traceOut.y`.
    fn defaults(
        &mut self,
        gate: &mut Gate,
        co: &Co,
        group: &str,
        index: usize,
        dflt_h: bool,
    ) -> Gated<Fill> {
        let gi = match self.groups.iter().position(|g| g.name == group) {
            Some(gi) => gi,
            None => {
                self.groups.push(StackGroup {
                    name: group.to_string(),
                    orientation: Orientation::V,
                    groupnorm: GroupNorm::None,
                    interpolate: false,
                    found: [false; 3],
                    fill_dflt: Fill::ToNextY,
                    members: Vec::new(),
                });
                self.groups.len() - 1
            }
        };
        let g = &mut self.groups[gi];
        let first_trace = g.members.is_empty();
        g.members.push(index);
        for (k, attr) in ["orientation", "groupnorm", "stackgaps"].iter().enumerate() {
            // `traceIn[attr] !== undefined` (a JSON null counts)
            let has = co.peek(attr).is_some();
            if g.found[k] || !(has || first_trace) {
                co.skip(gate, attr);
                continue;
            }
            match k {
                0 => {
                    let d = if dflt_h { "h" } else { "v" };
                    let v = js_str(&co.coerce(gate, attr, Some(Value::from(d))));
                    g.orientation = if v == "h" {
                        Orientation::H
                    } else {
                        Orientation::V
                    };
                    g.fill_dflt = if g.orientation == Orientation::H {
                        Fill::ToNextX
                    } else {
                        Fill::ToNextY
                    };
                }
                1 => {
                    g.groupnorm = match js_str(&co.coerce(gate, attr, None)).as_str() {
                        "fraction" => GroupNorm::Fraction,
                        "percent" => GroupNorm::Percent,
                        _ => GroupNorm::None,
                    };
                }
                _ => {
                    g.interpolate = js_str(&co.coerce(gate, attr, None)) == "interpolate";
                }
            }
            if has {
                g.found[k] = true;
                if !first_trace && k == 0 {
                    let earlier = g.members[..g.members.len() - 1].to_vec();
                    self.reset = Some((earlier, g.fill_dflt));
                }
            }
        }
        Ok(self.groups[gi].fill_dflt)
    }

    /// The options of group `name` as they stand.
    pub(super) fn opts(&self, name: &str) -> StackOpts {
        let g = self
            .groups
            .iter()
            .find(|g| g.name == name)
            .expect("every stacked trace has a group");
        StackOpts {
            group: g.name.clone(),
            orientation: g.orientation,
            groupnorm: g.groupnorm,
            interpolate: g.interpolate,
        }
    }
}

/// What xy_defaults.js leaves on the trace, also when `_length` is 0.
pub(super) struct XyIn<'a> {
    pub x: Option<&'a Vec<Value>>,
    pub y: Option<&'a Vec<Value>>,
    pub x0: Option<Value>,
    pub y0: Option<Value>,
}

/// What `xy_defaults` reads besides [`XyIn`]: `_length` and the steps.
pub(super) struct Xy {
    pub len: usize,
    pub dx: f64,
    pub dy: f64,
}

impl XyIn<'_> {
    /// The data columns of a trace with points. The columns stay as the
    /// input gave them; calc converts them with the axis
    /// (`ax.makeCalcdata`). What each axis type accepts is checked once the
    /// axis types are known (`check_columns`).
    pub(super) fn columns(&self, xy: &Xy, co: &Co) -> Gated<(Column, Column)> {
        let len = xy.len;
        let x = match self.x {
            Some(a) => Column::Values(a[..len].to_vec()),
            None => Column::Steps {
                start: check_start_value(self.x0.as_ref(), co, "x0")?,
                step: dx_or(xy.dx),
            },
        };
        let y = match self.y {
            Some(a) => Column::Values(a[..len].to_vec()),
            None => Column::Steps {
                start: check_start_value(self.y0.as_ref(), co, "y0")?,
                step: dx_or(xy.dy),
            },
        };
        Ok((x, y))
    }
}

/// What `scatter_defaults` fills in.
pub(super) struct ScatterDefaults {
    len: usize,
    x: Column,
    y: Column,
    mode: Mode,
    marker_symbol: Value,
    marker_color: PerPoint<String>,
    marker_opacity: PerPoint<f64>,
    marker_size: MarkerSize,
    marker_sizeref: f64,
    marker_sizemin: f64,
    marker_sizemode_area: bool,
    marker_line_width: PerPoint<f64>,
    marker_line_color: PerPoint<String>,
    line_color: String,
    line_width: f64,
    line_dash: String,
    line_shape: LineShape,
    line_backoff_auto: bool,
    line_smoothing: f64,
    line_simplify: bool,
    connectgaps: bool,
    fill: Fill,
    fillcolor: String,
    stack: Option<StackOpts>,
    marker_scale: Option<Scaled>,
    marker_line_scale: Option<Scaled>,
}

impl ScatterDefaults {
    /// The scatter trace.
    pub(super) fn finish(self, c: Common) -> Scatter {
        Scatter {
            index: c.index,
            visible: c.visible,
            name: c.name,
            showlegend: c.showlegend,
            legendgroup: c.legendgroup,
            legendrank: c.legendrank,
            legendwidth: c.legendwidth,
            len: self.len,
            x: self.x,
            y: self.y,
            mode: self.mode,
            opacity: Some(c.opacity),
            marker_symbol: self.marker_symbol,
            marker_color: self.marker_color,
            marker_opacity: self.marker_opacity,
            marker_size: self.marker_size,
            marker_sizeref: self.marker_sizeref,
            marker_sizemin: self.marker_sizemin,
            marker_sizemode_area: self.marker_sizemode_area,
            marker_line_width: self.marker_line_width,
            marker_line_color: self.marker_line_color,
            line_color: self.line_color,
            line_width: self.line_width,
            line_dash: self.line_dash,
            line_shape: self.line_shape,
            line_smoothing: self.line_smoothing,
            line_simplify: self.line_simplify,
            connectgaps: self.connectgaps,
            line_backoff: self.line_backoff_auto,
            fill: self.fill,
            fillcolor: self.fillcolor,
            stack: self.stack,
            marker_scale: self.marker_scale.map(Box::new),
            marker_line_scale: self.marker_line_scale.map(Box::new),
            legend_marker_color: None,
            legend_marker_line_color: None,
        }
    }
}

/// Port of src/traces/scatter/xy_defaults.js (and the calendars
/// component's `xcalendar` / `ycalendar`, refused).
pub(super) fn xy_defaults<'a>(gate: &mut Gate, co: &Co<'a>) -> Gated<(XyIn<'a>, Xy)> {
    let x = co.coerce(gate, "x", None);
    let y = co.coerce(gate, "y", None);
    let x_raw = co
        .peek("x")
        .and_then(Value::as_array)
        .filter(|_| x.is_array());
    let y_raw = co
        .peek("y")
        .and_then(Value::as_array)
        .filter(|_| y.is_array());
    // Template data arrays are possible in principle; the gate only reads
    // user arrays.
    if x.is_array() && x_raw.is_none() {
        return fail(reason::UNSUPPORTED_VALUE, co.path("x"));
    }
    if y.is_array() && y_raw.is_none() {
        return fail(reason::UNSUPPORTED_VALUE, co.path("y"));
    }
    // calendars component: xcalendar / ycalendar.
    for cal in ["xcalendar", "ycalendar"] {
        if co.peek(cal).is_some() {
            return fail(reason::TRACE_FEATURE, co.path(cal));
        }
    }
    let mut x0 = None;
    let mut y0 = None;
    let mut dx = 1.0;
    let mut dy = 1.0;
    let len = match (x_raw, y_raw) {
        (Some(xa), Some(ya)) => {
            co.skip(gate, "x0");
            co.skip(gate, "dx");
            co.skip(gate, "y0");
            co.skip(gate, "dy");
            min_row_length(xa, co, "x")?.min(min_row_length(ya, co, "y")?)
        }
        (Some(xa), None) => {
            co.skip(gate, "x0");
            co.skip(gate, "dx");
            y0 = Some(co.coerce(gate, "y0", None));
            dy = num(&co.coerce(gate, "dy", None));
            min_row_length(xa, co, "x")?
        }
        (None, Some(ya)) => {
            co.skip(gate, "y0");
            co.skip(gate, "dy");
            x0 = Some(co.coerce(gate, "x0", None));
            dx = num(&co.coerce(gate, "dx", None));
            min_row_length(ya, co, "y")?
        }
        (None, None) => 0,
    };
    Ok((
        XyIn {
            x: x_raw,
            y: y_raw,
            x0,
            y0,
        },
        Xy { len, dx, dy },
    ))
}

/// Port of src/traces/scatter/period_defaults.js: periods are refused.
pub(super) fn period_defaults(gate: &mut Gate, co: &Co) -> Gated<()> {
    for letter in ["x", "y"] {
        let p = co.coerce(gate, &format!("{letter}period"), None);
        if truthy(&p) {
            return fail(reason::TRACE_FEATURE, co.path(&format!("{letter}period")));
        }
        co.skip(gate, &format!("{letter}period0"));
        co.skip(gate, &format!("{letter}periodalignment"));
    }
    Ok(())
}

/// `coerce('zorder')`: only 0 is drawn natively.
pub(super) fn zorder_defaults(gate: &mut Gate, co: &Co) -> Gated<()> {
    let zorder = num(&co.coerce(gate, "zorder", None));
    if zorder != 0.0 {
        return fail(reason::TRACE_FEATURE, co.path("zorder"));
    }
    Ok(())
}

/// src/components/errorbars/defaults.js: `visible` defaults to whether
/// data was given; visible error bars are refused with `code`.
pub(super) fn error_bar_defaults(gate: &mut Gate, co: &Co, code: &'static str) -> Gated<()> {
    for letter in ["y", "x"] {
        let obj = format!("error_{letter}");
        let cin = co.peek(&obj);
        let has = cin
            .map(|c| {
                c.get("array").is_some_and(|v| !v.is_null())
                    || c.get("value").is_some_and(|v| !v.is_null())
                    || c.get("type") == Some(&Value::from("sqrt"))
            })
            .unwrap_or(false);
        let v = co.coerce(gate, &format!("{obj}.visible"), Some(Value::Bool(has)));
        if truthy(&v) {
            return fail(code, co.path(&obj));
        }
        co.skip(gate, &obj);
    }
    Ok(())
}

/// Port of src/traces/scatter/defaults.js `supplyDefaults`. `None` when
/// the trace has no points (plotly.js sets `visible: false`).
pub(super) fn scatter_defaults<'a>(
    gate: &mut Gate,
    co: &Co<'a>,
    default_color: &str,
    index: usize,
    stacks: &mut StackState,
    globals: &Globals,
) -> Gated<(XyIn<'a>, Option<ScatterDefaults>)> {
    let (xy_in, xy) = xy_defaults(gate, co)?;
    let len = xy.len;
    if len == 0 {
        return Ok((xy_in, None));
    }
    period_defaults(gate, co)?;
    zorder_defaults(gate, co)?;

    // ---- stack_defaults.js ----
    let stackgroup = co.coerce(gate, "stackgroup", None);
    let stack_fill = if truthy(&stackgroup) {
        let group = js_str(&stackgroup);
        gate.feature(Tag::Fill, &co.path("stackgroup"))?;
        let dflt_h = xy_in.x.is_some() && xy_in.y.is_none();
        Some((
            group.clone(),
            stacks.defaults(gate, co, &group, index, dflt_h)?,
        ))
    } else {
        // orientation, groupnorm, stackgaps: read only inside a stack group
        // (orientation also in scattermode 'group', which the gate rejects).
        for a in ["orientation", "groupnorm", "stackgaps"] {
            co.skip(gate, a);
        }
        None
    };

    let default_mode = if stack_fill.is_none() && len < PTS_LINESONLY {
        "lines+markers"
    } else {
        "lines"
    };
    co.coerce(gate, "text", None);
    let mode_v = js_str(&co.coerce(gate, "mode", Some(Value::from(default_mode))));
    let has_lines = mode_v.contains("lines");
    let has_markers = mode_v.contains("markers");
    if mode_v.contains("text") {
        return fail(reason::TRACE_FEATURE, co.path("mode"));
    }
    // text settings are read only in text mode.
    for a in [
        "texttemplate",
        "texttemplatefallback",
        "textposition",
        "textfont",
    ] {
        co.skip(gate, a);
    }

    let mut s = ScatterDefaults {
        len: 0,
        x: Column::Values(Vec::new()),
        y: Column::Values(Vec::new()),
        mode: Mode {
            lines: has_lines,
            markers: has_markers,
        },
        marker_symbol: Value::from("circle"),
        marker_color: PerPoint::Scalar(String::new()),
        marker_opacity: PerPoint::Scalar(1.0),
        marker_size: MarkerSize::Scalar(6.0),
        marker_sizeref: 1.0,
        marker_sizemin: 0.0,
        marker_sizemode_area: false,
        marker_line_width: PerPoint::Scalar(0.0),
        marker_line_color: PerPoint::Scalar(String::new()),
        line_color: String::new(),
        line_width: 2.0,
        line_dash: "solid".into(),
        line_shape: LineShape::Linear,
        line_backoff_auto: false,
        line_smoothing: 1.0,
        line_simplify: false,
        connectgaps: false,
        fill: Fill::None,
        fillcolor: String::new(),
        stack: stack_fill.as_ref().map(|(group, _)| StackOpts {
            group: group.clone(),
            orientation: Orientation::V,
            groupnorm: GroupNorm::None,
            interpolate: false,
        }),
        marker_scale: None,
        marker_line_scale: None,
    };

    s.len = len;
    if has_markers {
        marker_defaults(gate, co, default_color, &mut s, globals)?;
    } else {
        co.skip(gate, "marker");
    }

    if has_lines {
        line_defaults(gate, co, default_color, &mut s)?;
        // `line.backoff: 'auto'` backs a line off at arrow markers
        // (`symbolBackOffs`); applyBackoff is not ported.
        if has_markers && s.line_backoff_auto && symbols_back_off(&s.marker_symbol) {
            return fail(reason::TRACE_FEATURE, co.path("marker.symbol"));
        }
        line_shape_defaults(gate, co, &mut s)?;
        s.connectgaps = truthy(&co.coerce(gate, "connectgaps", None));
        s.line_simplify = truthy(&co.coerce(gate, "line.simplify", None));
        if !s.line_simplify {
            gate.feature(Tag::LineShape, &co.path("line.simplify"))?;
        }
    } else {
        co.skip(gate, "line");
        co.skip(gate, "connectgaps");
    }

    if has_markers {
        let clip = co.coerce(gate, "cliponaxis", None);
        if !truthy(&clip) {
            return fail(reason::TRACE_FEATURE, co.path("cliponaxis"));
        }
        let maxd = num(&co.coerce(gate, "marker.maxdisplayed", None));
        if maxd != 0.0 {
            return fail(reason::TRACE_FEATURE, co.path("marker.maxdisplayed"));
        }
    } else {
        co.skip(gate, "cliponaxis");
    }

    // `coerce('fill', stackGroupOpts ? stackGroupOpts.fillDflt : 'none')`
    let fill_dflt = stack_fill.as_ref().map_or(Fill::None, |(_, f)| *f);
    let fill_v = js_str(&co.coerce(gate, "fill", Some(Value::from(fill_dflt.as_str()))));
    s.fill = Fill::parse(&fill_v).unwrap_or(fill_dflt);
    if s.fill != Fill::None {
        gate.feature(Tag::Fill, &co.path("fill"))?;
        fillcolor_defaults(gate, co, default_color, has_markers, &mut s)?;
        if !has_lines {
            line_shape_defaults(gate, co, &mut s)?;
        }
        // coercePattern(coerce, 'fillpattern', ...): a pattern is drawn
        // only with a shape or a path.
        for a in ["fillpattern.shape", "fillpattern.path"] {
            if truthy(&co.coerce(gate, a, None)) {
                return fail(reason::TRACE_FEATURE, co.path(a));
            }
        }
        co.skip(gate, "fillpattern");
    } else {
        for a in ["fillcolor", "fillpattern", "fillgradient"] {
            co.skip(gate, a);
        }
    }
    if s.stack.is_some() && has_markers {
        refuse_stacked_marker_arrays(co, &s)?;
    }

    error_bar_defaults(gate, co, reason::TRACE_FEATURE)?;

    s.len = len;
    let (x, y) = xy_in.columns(&xy, co)?;
    s.x = x;
    s.y = y;
    Ok((xy_in, Some(s)))
}

/// Port of src/traces/scatter/line_shape_defaults.js: `line.shape`, and
/// `line.smoothing` for a spline.
fn line_shape_defaults(gate: &mut Gate, co: &Co, s: &mut ScatterDefaults) -> Gated<()> {
    let shape = js_str(&co.coerce(gate, "line.shape", None));
    let Some(shape) = LineShape::parse(&shape) else {
        return fail(reason::TRACE_FEATURE, co.path("line.shape"));
    };
    s.line_shape = shape;
    if shape != LineShape::Linear {
        gate.feature(Tag::LineShape, &co.path("line.shape"))?;
    }
    if shape == LineShape::Spline {
        s.line_smoothing = num(&co.coerce(gate, "line.smoothing", None));
    } else {
        co.skip(gate, "line.smoothing");
    }
    Ok(())
}

/// Port of src/traces/scatter/fillcolor_defaults.js (with
/// `moduleHasFillgradient`): `fillcolor` defaults to the line colour, else
/// a single marker colour or marker outline colour, else the trace colour,
/// at half opacity. Gradients are refused.
fn fillcolor_defaults(
    gate: &mut Gate,
    co: &Co,
    default_color: &str,
    has_markers: bool,
    s: &mut ScatterDefaults,
) -> Gated<()> {
    // `traceOut.marker` exists only with markers; arrays are not inherited.
    let inherit = if has_markers {
        match (&s.marker_color, &s.marker_line_color) {
            (PerPoint::Scalar(c), _) if !c.is_empty() => c.clone(),
            (_, PerPoint::Scalar(c)) if !c.is_empty() => c.clone(),
            _ => String::new(),
        }
    } else {
        String::new()
    };
    let gtype = js_str(&co.coerce(gate, "fillgradient.type", None));
    if gtype != "none" {
        return fail(reason::TRACE_FEATURE, co.path("fillgradient"));
    }
    co.skip(gate, "fillgradient");
    let base = [s.line_color.as_str(), inherit.as_str(), default_color]
        .into_iter()
        .find(|c| !c.is_empty())
        .unwrap_or(default_color);
    let dflt = color::add_opacity(base, 0.5);
    s.fillcolor = js_str(&co.coerce(gate, "fillcolor", Some(Value::from(dflt))));
    Ok(())
}

/// The native route stacks only traces whose markers look the same at
/// every point: cross-trace calc inserts blank points without the per-point
/// values, and the stack's autorange pads them as plotly.js's
/// `calcMarkerSize(trace, trace._rawLength)` does for a single size only.
fn refuse_stacked_marker_arrays(co: &Co, s: &ScatterDefaults) -> Gated<()> {
    let arrays = [
        ("marker.symbol", s.marker_symbol.is_array()),
        ("marker.color", matches!(s.marker_color, PerPoint::Array(_))),
        (
            "marker.opacity",
            matches!(s.marker_opacity, PerPoint::Array(_)),
        ),
        ("marker.size", matches!(s.marker_size, MarkerSize::Array(_))),
        (
            "marker.line.width",
            matches!(s.marker_line_width, PerPoint::Array(_)),
        ),
        (
            "marker.line.color",
            matches!(s.marker_line_color, PerPoint::Array(_)),
        ),
    ];
    match arrays.iter().find(|(_, a)| *a) {
        Some((attr, _)) => fail(reason::TRACE_FEATURE, co.path(attr)),
        None => Ok(()),
    }
}

/// `trace.dx ? Number(trace.dx) : 1` in `makeCalcdata`.
fn dx_or(d: f64) -> f64 {
    if d == 0.0 || d.is_nan() {
        1.0
    } else {
        d
    }
}

/// `x0` / `y0` on a linear axis: the gate accepts only numbers (or none).
fn check_start_value(v: Option<&Value>, co: &Co, attr: &str) -> Gated<Value> {
    match v {
        None | Some(Value::Null) => Ok(Value::Null),
        Some(v) if is_numeric(v) => Ok(v.clone()),
        Some(_) => fail(reason::AXIS_TYPE, co.path(attr)),
    }
}

/// `Lib.minRowLength` for a 1D array; a 2D array is a multicategory column
/// and refused with `category_feature`.
fn min_row_length(a: &[Value], co: &Co, attr: &str) -> Gated<usize> {
    if a.first().is_some_and(Value::is_array) {
        return fail(reason::CATEGORY_FEATURE, co.path(attr));
    }
    Ok(a.len())
}

/// The `Object.prototype` property names: `_categoriesMap[v]` finds an
/// inherited function for them, so plotly.js mixes them up with real
/// categories.
const PROTO_KEYS: &[&str] = &[
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
];

/// A value the native route keeps on a category axis: null, a number or a
/// string that is not an `Object.prototype` name. Booleans (`true` and
/// `"true"` are one category, named by the boolean), objects and arrays
/// are refused.
pub(crate) fn category_value_ok(v: &Value) -> bool {
    match v {
        Value::Null | Value::Number(_) => true,
        Value::String(s) => !PROTO_KEYS.contains(&s.as_str()),
        _ => false,
    }
}

/// Checks the data of every trace against the axis types the layout
/// defaults chose. A linear axis reads its columns as numbers
/// (`cleanNumber`): anything but a number or a numeric string is refused,
/// as are strings that only `cleanNumber`'s clean-up makes numeric. A
/// category axis keeps strings and numbers ([`category_value_ok`]) and
/// refuses `x0`/`dx` steps (`makeCalcdata` would add `x0` as a category).
pub(crate) fn check_columns(traces: &[TraceOut], x: AxisType, y: AxisType) -> Gated<()> {
    for t in traces {
        // histograms are checked by `histogram::check_columns`
        if matches!(t.drawn, Some(Trace::Histogram(_))) {
            continue;
        }
        for (letter, kind, raw, drawn_col) in [
            ('x', x, t.x, t.drawn.as_ref().map(|s| s.columns().0)),
            ('y', y, t.y, t.drawn.as_ref().map(|s| s.columns().1)),
        ] {
            let path = format!("data[{}].{letter}", t.index);
            match kind {
                // a log axis reads its columns as a linear one does (d2c is
                // cleanNumber; c2l takes the logarithm later)
                AxisType::Linear | AxisType::Log => {
                    let Some(Column::Values(a)) = drawn_col else {
                        continue;
                    };
                    for v in a {
                        match v {
                            Value::Null | Value::Number(_) => {}
                            Value::String(_) if is_numeric(v) => {}
                            _ => return fail(reason::AXIS_TYPE, path),
                        }
                    }
                }
                AxisType::Category => {
                    if let Some(Column::Steps { .. }) = drawn_col {
                        return fail(
                            reason::CATEGORY_FEATURE,
                            format!("data[{}].{letter}0", t.index),
                        );
                    }
                    // findCategories reads the whole array of every trace on
                    // the axis, also one with no points.
                    if let Some(a) = raw {
                        if let Some(i) = a.iter().position(|v| !category_value_ok(v)) {
                            return fail(reason::CATEGORY_FEATURE, format!("{path}[{i}]"));
                        }
                    }
                }
                AxisType::Date => {
                    // d2c = dt2ms: a date string, or BADNUM (a gap) for
                    // null. Numbers and numeric strings are read as local
                    // ms, other strings are BADNUM too; both refused, as
                    // are two-digit years and `x0`/`dx` steps.
                    let a = match drawn_col {
                        None => continue,
                        Some(Column::Values(a)) => a,
                        Some(Column::Steps { .. }) => {
                            return fail(
                                reason::DATE_FEATURE,
                                format!("data[{}].{letter}0", t.index),
                            );
                        }
                    };
                    for (i, v) in a.iter().enumerate() {
                        let ok = match v {
                            Value::Null => true,
                            Value::String(_) => matches!(date_time_2ms(v), DateMs::Ms(_)),
                            _ => false,
                        };
                        if !ok {
                            return fail(reason::DATE_FEATURE, format!("{path}[{i}]"));
                        }
                    }
                }
            }
        }
        check_stack_positions(t, x, y)?;
        // Bars along a log position axis (widths and offsets in log
        // units) are not ported; bars whose size axis is log are.
        if let Some(Trace::Bar(b)) = &t.drawn {
            let (pos_axis, letter) = match b.orientation {
                Orientation::V => (x, 'x'),
                Orientation::H => (y, 'y'),
            };
            if pos_axis == AxisType::Log {
                return fail(
                    reason::BAR_FEATURE,
                    format!("data[{}].{letter} (log position axis)", t.index),
                );
            }
        }
    }
    Ok(())
}

/// A stacked trace on a log size axis is refused. A stacked trace (its
/// size axis linear) needs a point with a position:
/// plotly.js's cross-trace calc would otherwise read the placeholder
/// calcdata point `{x: BADNUM, y: BADNUM}` as a position. Once the axis
/// types are checked, a position is valid exactly when it is not null.
fn check_stack_positions(t: &TraceOut, x: AxisType, y: AxisType) -> Gated<()> {
    let Some(Trace::Scatter(sc)) = &t.drawn else {
        return Ok(());
    };
    let Some(st) = &sc.stack else {
        return Ok(());
    };
    let (size_axis, pos) = match st.orientation {
        Orientation::V => (y, &sc.x),
        Orientation::H => (x, &sc.y),
    };
    // calc.js stacks on linear and log size axes; the native stacking
    // (scatter.rs `stack_opts`) is ported for linear ones only
    if size_axis == AxisType::Log {
        return fail(
            reason::TRACE_FEATURE,
            format!("data[{}].stackgroup (log axis)", t.index),
        );
    }
    if size_axis != AxisType::Linear {
        return Ok(());
    }
    if let Column::Values(a) = pos {
        if a.iter().all(Value::is_null) {
            return fail(
                reason::TRACE_FEATURE,
                format!("data[{}].stackgroup", t.index),
            );
        }
    }
    Ok(())
}

/// Port of colorscale/helpers.js `hasColorscale(trace, containerStr)` on
/// the input trace.
pub(super) fn has_colorscale(co: &Co, container: &str) -> bool {
    let Some(Value::Object(c)) = co.peek(container) else {
        return false;
    };
    let array_with_number = match c.get("color") {
        Some(Value::Array(a)) => a.iter().any(is_numeric),
        _ => false,
    };
    let numeric = |k: &str| c.get(k).is_some_and(is_numeric);
    array_with_number
        || c.get("showscale") == Some(&Value::Bool(true))
        || (numeric("cmin") && numeric("cmax"))
        || c.get("colorscale").is_some_and(is_valid_scale)
        || c.get("colorbar").is_some_and(Value::is_object)
}

/// A numeric `arrayOk` marker attribute (`marker.opacity`,
/// `marker.line.width`): the number, or an array of JSON numbers at least as
/// long as the trace (tag `marker_style`). Shorter arrays leave points
/// without `d.mo` / `d.mlw` and other entries convert differently in
/// `mergeArrayCastPositive` and `Lib.mean`; both are refused.
fn per_point_numbers(
    gate: &mut Gate,
    co: &Co,
    attr: &str,
    v: &Value,
    len: usize,
) -> Gated<PerPoint<f64>> {
    match v {
        Value::Array(a) => {
            if a.len() < len.max(1) || !a.iter().all(Value::is_number) {
                return fail(reason::TRACE_FEATURE, co.path(attr));
            }
            gate.feature(Tag::MarkerStyle, &co.path(attr))?;
            Ok(PerPoint::Array(a.iter().map(js_to_number).collect()))
        }
        v => Ok(PerPoint::Scalar(num(v))),
    }
}

/// A colour `arrayOk` marker attribute (`marker.color`,
/// `marker.line.color`) without a colour scale: the colour, or an array of
/// valid colour strings at least as long as the trace (tag `marker_style`).
fn per_point_colors(
    gate: &mut Gate,
    co: &Co,
    attr: &str,
    v: &Value,
    len: usize,
) -> Gated<PerPoint<String>> {
    match v {
        Value::Array(a) => {
            let valid = |c: &Value| c.as_str().is_some_and(color::is_valid);
            if a.len() < len.max(1) || !a.iter().all(valid) {
                return fail(reason::TRACE_FEATURE, co.path(attr));
            }
            gate.feature(Tag::MarkerStyle, &co.path(attr))?;
            Ok(PerPoint::Array(a.iter().map(js_str).collect()))
        }
        v => Ok(PerPoint::Scalar(js_str(v))),
    }
}

/// Whether any point's symbol has a line backoff (the arrows), checked
/// over the whole `marker.symbol` array and its fallback.
fn symbols_back_off(symbol: &Value) -> bool {
    let backs = |v: &Value| symbols::symbol(symbol_number(v)).backoff > 0.0;
    match symbol {
        Value::Array(a) => backs(symbol) || a.iter().any(backs),
        v => backs(v),
    }
}

/// Port of src/traces/scatter/marker_defaults.js (with `gradient: true`).
fn marker_defaults(
    gate: &mut Gate,
    co: &Co,
    default_color: &str,
    s: &mut ScatterDefaults,
    globals: &Globals,
) -> Gated<()> {
    let is_bubble = co.peek("marker.size").is_some_and(Value::is_array);
    let line_color_in = co.peek("line.color");
    if line_color_in.is_some_and(Value::is_array) {
        return fail(reason::TRACE_FEATURE, co.path("line.color"));
    }
    let default_color = match line_color_in {
        Some(v) if truthy(v) => js_str(v),
        _ => default_color.to_string(),
    };

    let symbol = co.coerce(gate, "marker.symbol", None);
    match &symbol {
        // Entries `symbolNumber` reads: names, numbers and numeric
        // strings; null falls back to the whole array, as `d.mx ||
        // marker.symbol` does.
        Value::Array(a) => {
            if !a
                .iter()
                .all(|v| v.is_string() || v.is_number() || v.is_null())
            {
                return fail(reason::TRACE_FEATURE, co.path("marker.symbol"));
            }
            gate.feature(Tag::MarkerStyle, &co.path("marker.symbol"))?;
        }
        v => {
            if symbol_number(v) != 0 {
                gate.feature(Tag::MarkerStyle, &co.path("marker.symbol"))?;
            }
        }
    }
    s.marker_symbol = symbol;
    let opacity = co.coerce(
        gate,
        "marker.opacity",
        Some(Value::from(if is_bubble { 0.7 } else { 1.0 })),
    );
    s.marker_opacity = per_point_numbers(gate, co, "marker.opacity", &opacity, s.len)?;
    let size = co.coerce(gate, "marker.size", None);
    // Entries that plotly.js's drawing (`+v`) and its autorange padding
    // (`cleanNumber`) read differently: true, [25], "$60", "1,000"; not
    // ported (review, phase 2). Other strings ("x") are NaN to both.
    if let Value::Array(a) = &size {
        let differs = |v: &Value| match v {
            Value::Bool(_) | Value::Array(_) | Value::Object(_) => true,
            Value::String(t) => !is_numeric(v) && is_numeric(&Value::String(clean_junk(t))),
            _ => false,
        };
        if a.iter().any(differs) {
            return fail(reason::TRACE_FEATURE, co.path("marker.size"));
        }
    }
    s.marker_size = match &size {
        Value::Array(a) => MarkerSize::Array(
            a.iter()
                .map(|v| is_numeric(v).then(|| js_to_number(v)))
                .collect(),
        ),
        v => MarkerSize::Scalar(num(v)),
    };
    let angle = co.coerce(gate, "marker.angle", None);
    if angle.is_array() || num(&angle) != 0.0 {
        return fail(reason::TRACE_FEATURE, co.path("marker.angle"));
    }
    if js_str(&co.coerce(gate, "marker.angleref", None)) != "up" {
        return fail(reason::TRACE_FEATURE, co.path("marker.angleref"));
    }
    let standoff = co.coerce(gate, "marker.standoff", None);
    if standoff.is_array() || num(&standoff) != 0.0 {
        return fail(reason::TRACE_FEATURE, co.path("marker.standoff"));
    }
    let mcolor = co.coerce(
        gate,
        "marker.color",
        Some(Value::from(default_color.clone())),
    );
    if has_colorscale(co, "marker") {
        let scaled = colorscale::trace_scale(
            gate,
            co,
            "marker.",
            &mcolor,
            s.len,
            reason::TRACE_FEATURE,
            globals,
        )?;
        // calc fills in the colours (`colorscale::resolve`)
        s.marker_color = PerPoint::Array(vec![color::DEFAULT_LINE.to_string(); s.len]);
        s.marker_scale = Some(scaled);
    } else {
        s.marker_color = per_point_colors(gate, co, "marker.color", &mcolor, s.len)?;
    }

    // selected / unselected: interaction only.
    // `traceOut.marker.color !== lineColor` (an array is never equal).
    let same_as_marker = |v: &Value| match &s.marker_color {
        PerPoint::Scalar(c) => js_str(v) == *c,
        PerPoint::Array(_) => false,
    };
    let default_mlc = match line_color_in {
        Some(v) if truthy(v) && !same_as_marker(v) => js_str(v),
        _ if is_bubble => color::BACKGROUND.to_string(),
        _ => color::DEFAULT_LINE.to_string(),
    };
    let mlc = co.coerce(gate, "marker.line.color", Some(Value::from(default_mlc)));
    if has_colorscale(co, "marker.line") {
        let scaled = colorscale::trace_scale(
            gate,
            co,
            "marker.line.",
            &mlc,
            s.len,
            reason::TRACE_FEATURE,
            globals,
        )?;
        s.marker_line_color = PerPoint::Array(vec![color::DEFAULT_LINE.to_string(); s.len]);
        s.marker_line_scale = Some(scaled);
    } else {
        s.marker_line_color = per_point_colors(gate, co, "marker.line.color", &mlc, s.len)?;
    }
    let mlw = co.coerce(
        gate,
        "marker.line.width",
        Some(Value::from(if is_bubble { 1 } else { 0 })),
    );
    s.marker_line_width = per_point_numbers(gate, co, "marker.line.width", &mlw, s.len)?;
    if js_str(&co.coerce(gate, "marker.line.dash", None)) != "solid" {
        return fail(reason::TRACE_FEATURE, co.path("marker.line.dash"));
    }

    if is_bubble {
        s.marker_sizeref = num(&co.coerce(gate, "marker.sizeref", None));
        s.marker_sizemin = num(&co.coerce(gate, "marker.sizemin", None));
        s.marker_sizemode_area = js_str(&co.coerce(gate, "marker.sizemode", None)) == "area";
    } else {
        for a in ["marker.sizeref", "marker.sizemin", "marker.sizemode"] {
            co.skip(gate, a);
        }
    }

    let gtype = co.coerce(gate, "marker.gradient.type", None);
    if gtype.is_array() || js_str(&gtype) != "none" {
        return fail(reason::TRACE_FEATURE, co.path("marker.gradient.type"));
    }
    co.skip(gate, "marker.gradient.color");
    Ok(())
}

/// Port of src/traces/scatter/line_defaults.js (with `backoff: true`).
fn line_defaults(
    gate: &mut Gate,
    co: &Co,
    default_color: &str,
    s: &mut ScatterDefaults,
) -> Gated<()> {
    let marker_color = co.peek("marker.color");
    co.coerce(gate, "line.color", Some(Value::from(default_color)));
    if has_colorscale(co, "line") {
        return fail(reason::TRACE_FEATURE, co.path("line.color"));
    }
    let dflt = match marker_color {
        Some(v) if !v.is_array() && truthy(v) => js_str(v),
        _ => default_color.to_string(),
    };
    let lc = co.coerce(gate, "line.color", Some(Value::from(dflt)));
    if lc.is_array() {
        return fail(reason::TRACE_FEATURE, co.path("line.color"));
    }
    s.line_color = js_str(&lc);
    s.line_width = num(&co.coerce(gate, "line.width", None));
    s.line_dash = js_str(&co.coerce(gate, "line.dash", None));
    let backoff = co.coerce(gate, "line.backoff", None);
    // 'auto' backs lines off only at arrow markers, which the gate rejects
    // (`symbols_back_off`).
    if backoff.is_array() || (backoff != "auto" && num(&backoff) != 0.0) {
        return fail(reason::TRACE_FEATURE, co.path("line.backoff"));
    }
    s.line_backoff_auto = backoff == "auto";
    Ok(())
}
