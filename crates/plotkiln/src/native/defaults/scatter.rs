//! Trace defaults for scatter traces: ports of src/plots/plots.js
//! `supplyDataDefaults` (colour counting, the trace templater) and
//! `supplyTraceDefaults`, and of src/traces/scatter `defaults.js`,
//! `xy_defaults.js`, `marker_defaults.js`, `line_defaults.js`,
//! `line_shape_defaults.js`, `stack_defaults.js`, `period_defaults.js`,
//! src/components/errorbars/defaults.js (the `visible` decision) and
//! src/components/colorscale/helpers.js `hasColorscale`.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use serde_json::Value;

use super::layout::Globals;
use super::{fail, js_str, num, truthy, Co, Gate, Gated};
use crate::native::coerce::{is_numeric, js_to_number};
use crate::native::color;
use crate::native::convert::clean_junk;
use crate::native::dates::{date_time_2ms, DateMs};
use crate::native::model::{AxisType, Column, MarkerSize, Mode, Scatter, Trace, Visible};
use crate::native::reason;
use crate::native::schema::Table;

/// `constants.PTS_LINESONLY`: from this many points the default mode is
/// `lines` alone.
const PTS_LINESONLY: usize = 20;

/// One entry of `gd._fullData` as later steps need it.
#[derive(Debug)]
pub(crate) struct TraceOut<'a> {
    /// `trace.index`.
    pub index: usize,
    /// `traceOut.visible` truthy after defaults (true or legendonly).
    pub visible: bool,
    /// `traceOut.showlegend`.
    pub showlegend: bool,
    /// `trace._input.showlegend === true`.
    pub input_showlegend_true: bool,
    /// `traceOut.legendgroup`.
    pub legendgroup: String,
    /// `traceOut.x` (the coerced array) for axis autotype and category
    /// order. Set for every trace with `visible` truthy, also one whose
    /// `_length` is 0 (plotly.js turns it invisible after coercing `x`).
    pub x: Option<&'a Vec<Value>>,
    /// `traceOut.y`.
    pub y: Option<&'a Vec<Value>>,
    /// `traceOut.x0` truthy (autotype reads it when `x` is missing).
    pub x0: Option<Value>,
    /// `traceOut.y0`.
    pub y0: Option<Value>,
    /// The trace as the native renderer draws it (visible traces only).
    pub drawn: Option<Trace>,
}

/// The template list for one trace type: `traceTemplater`'s counter.
struct Templater<'a> {
    scatter: Option<&'a Vec<Value>>,
    count: usize,
}

impl<'a> Templater<'a> {
    fn new(data_template: Option<&'a Value>) -> Templater<'a> {
        let scatter = data_template
            .and_then(|d| d.get("scatter"))
            .and_then(Value::as_array)
            .filter(|a| !a.is_empty());
        Templater { scatter, count: 0 }
    }

    /// Port of plot_template.js `traceTemplater` `newTrace` for a scatter
    /// trace: the template item for this trace, cycling.
    fn next(&mut self) -> Option<&'a Value> {
        let list = self.scatter?;
        let item = &list[self.count % list.len()];
        self.count += 1;
        item.is_object().then_some(item)
    }
}

/// Port of `plots.supplyDataDefaults` / `supplyTraceDefaults` for scatter
/// traces.
pub(crate) fn data<'a>(
    gate: &mut Gate,
    data: &'a [Value],
    data_template: Option<&'a Value>,
    bases: &'a [String],
    globals: &Globals,
) -> Gated<Vec<TraceOut<'a>>> {
    let mut templater = Templater::new(data_template);
    let mut color_cnt = 0usize;
    let mut out = Vec::with_capacity(data.len());
    for (i, trace_in) in data.iter().enumerate() {
        if !trace_in.is_object() {
            return fail(reason::UNSUPPORTED_VALUE, bases[i].clone());
        }
        let ty = trace_in
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("scatter");
        if ty != "scatter" {
            return fail(reason::TRACE_TYPE, format!("{}.type", bases[i]));
        }
        let template = templater.next();
        let co = Co::new(trace_in, template, Table::Scatter, &bases[i]);
        co.mark_read(gate, "type");
        let t = trace_defaults(gate, &co, i, color_cnt, globals)?;
        // `if(fullTrace._input.visible !== false) colorCnt++;`
        if trace_in.get("visible") != Some(&Value::Bool(false)) {
            color_cnt += 1;
        }
        out.push(t);
    }
    Ok(out)
}

fn trace_defaults<'a>(
    gate: &mut Gate,
    co: &Co<'a>,
    index: usize,
    color_index: usize,
    globals: &Globals,
) -> Gated<TraceOut<'a>> {
    let colorway = &globals.colorway;
    let default_color = colorway[color_index % colorway.len()].clone();

    let visible_v = co.coerce(gate, "visible", None);
    let name = js_str(&co.coerce(gate, "name", Some(Value::from(format!("trace {index}")))));

    let xaxis = js_str(&co.coerce(gate, "xaxis", None));
    let yaxis = js_str(&co.coerce(gate, "yaxis", None));
    if xaxis != "x" {
        return fail(reason::SUBPLOT, co.path("xaxis"));
    }
    if yaxis != "y" {
        return fail(reason::SUBPLOT, co.path("yaxis"));
    }

    let mut t = TraceOut {
        index,
        visible: false,
        showlegend: false,
        input_showlegend_true: co.peek("showlegend") == Some(&Value::Bool(true)),
        legendgroup: String::new(),
        x: None,
        y: None,
        x0: None,
        y0: None,
        drawn: None,
    };

    if !truthy(&visible_v) {
        // plotly.js reads nothing else of an invisible trace.
        co.consume_all(gate);
        return Ok(t);
    }
    let visible = if visible_v == "legendonly" {
        Visible::LegendOnly
    } else {
        Visible::Yes
    };

    // showLegend traits (`Registry.traceIs(traceOut, 'showLegend')`).
    let showlegend = truthy(&co.coerce(gate, "showlegend", None));
    let legend = js_str(&co.coerce(gate, "legend", None));
    if legend != "legend" {
        return fail(reason::LEGEND_LAYOUT, co.path("legend"));
    }
    if co.peek("legendwidth").is_some() {
        return fail(reason::LEGEND_LAYOUT, co.path("legendwidth"));
    }
    let legendgroup = js_str(&co.coerce(gate, "legendgroup", None));
    let group_title = js_str(&co.coerce(gate, "legendgrouptitle.text", None));
    if !group_title.is_empty() {
        return fail(reason::LEGEND_LAYOUT, co.path("legendgrouptitle.text"));
    }
    // Group title fonts are coerced by the legend only for shown traces,
    // and drawn only with a group title.
    co.skip(gate, "legendgrouptitle");
    let legendrank = num(&co.coerce(gate, "legendrank", None));

    // ---- scatter/defaults.js ----
    let (xy, drawn) = scatter_defaults(gate, co, &default_color)?;
    t.x = xy.x;
    t.y = xy.y;
    t.x0 = xy.x0;
    t.y0 = xy.y0;

    let Some(sd) = drawn else {
        // `if(!len) traceOut.visible = false;` then return: nothing else is
        // read. Opacity and hover are still coerced by supplyTraceDefaults.
        co.coerce(gate, "opacity", None);
        co.consume_all(gate);
        return Ok(t);
    };

    let opacity = num(&co.coerce(gate, "opacity", None));

    // selectedpoints: coerced for modules with selectPoints.
    if co.peek("selectedpoints").is_some() {
        return fail(reason::TRACE_FEATURE, co.path("selectedpoints"));
    }

    t.visible = true;
    t.showlegend = showlegend;
    t.legendgroup = legendgroup.clone();
    t.drawn = Some(Trace::Scatter(Scatter {
        index,
        visible,
        name,
        showlegend,
        legendgroup,
        legendrank,
        len: sd.len,
        x: sd.x,
        y: sd.y,
        mode: sd.mode,
        opacity,
        marker_color: sd.marker_color,
        marker_opacity: sd.marker_opacity,
        marker_size: sd.marker_size,
        marker_sizeref: sd.marker_sizeref,
        marker_sizemin: sd.marker_sizemin,
        marker_sizemode_area: sd.marker_sizemode_area,
        marker_line_width: sd.marker_line_width,
        marker_line_color: sd.marker_line_color,
        line_color: sd.line_color,
        line_width: sd.line_width,
        line_dash: sd.line_dash,
        connectgaps: sd.connectgaps,
    }));
    Ok(t)
}

/// What xy_defaults.js leaves on the trace, also when `_length` is 0.
struct XyIn<'a> {
    x: Option<&'a Vec<Value>>,
    y: Option<&'a Vec<Value>>,
    x0: Option<Value>,
    y0: Option<Value>,
}

/// What `scatter_defaults` fills in.
struct ScatterDefaults {
    len: usize,
    x: Column,
    y: Column,
    mode: Mode,
    marker_color: String,
    marker_opacity: f64,
    marker_size: MarkerSize,
    marker_sizeref: f64,
    marker_sizemin: f64,
    marker_sizemode_area: bool,
    marker_line_width: f64,
    marker_line_color: String,
    line_color: String,
    line_width: f64,
    line_dash: String,
    connectgaps: bool,
}

/// Port of src/traces/scatter/defaults.js `supplyDefaults`. `None` when
/// the trace has no points (plotly.js sets `visible: false`).
fn scatter_defaults<'a>(
    gate: &mut Gate,
    co: &Co<'a>,
    default_color: &str,
) -> Gated<(XyIn<'a>, Option<ScatterDefaults>)> {
    // ---- xy_defaults.js ----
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
    let xy = XyIn {
        x: x_raw,
        y: y_raw,
        x0: x0.clone(),
        y0: y0.clone(),
    };
    if len == 0 {
        return Ok((xy, None));
    }

    // ---- period_defaults.js ----
    for letter in ["x", "y"] {
        let p = co.coerce(gate, &format!("{letter}period"), None);
        if truthy(&p) {
            return fail(reason::TRACE_FEATURE, co.path(&format!("{letter}period")));
        }
        co.skip(gate, &format!("{letter}period0"));
        co.skip(gate, &format!("{letter}periodalignment"));
    }

    let zorder = num(&co.coerce(gate, "zorder", None));
    if zorder != 0.0 {
        return fail(reason::TRACE_FEATURE, co.path("zorder"));
    }

    // ---- stack_defaults.js ----
    let stackgroup = co.coerce(gate, "stackgroup", None);
    if truthy(&stackgroup) {
        return fail(reason::TRACE_FEATURE, co.path("stackgroup"));
    }
    // orientation, groupnorm, stackgaps: read only inside a stack group
    // (orientation also in scattermode 'group', which the gate rejects).
    for a in ["orientation", "groupnorm", "stackgaps"] {
        co.skip(gate, a);
    }

    let default_mode = if len < PTS_LINESONLY {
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
        marker_color: String::new(),
        marker_opacity: 1.0,
        marker_size: MarkerSize::Scalar(6.0),
        marker_sizeref: 1.0,
        marker_sizemin: 0.0,
        marker_sizemode_area: false,
        marker_line_width: 0.0,
        marker_line_color: String::new(),
        line_color: String::new(),
        line_width: 2.0,
        line_dash: "solid".into(),
        connectgaps: false,
    };

    if has_markers {
        marker_defaults(gate, co, default_color, &mut s)?;
    } else {
        co.skip(gate, "marker");
    }

    if has_lines {
        line_defaults(gate, co, default_color, &mut s)?;
        let shape = js_str(&co.coerce(gate, "line.shape", None));
        if shape != "linear" {
            return fail(reason::TRACE_FEATURE, co.path("line.shape"));
        }
        co.skip(gate, "line.smoothing");
        s.connectgaps = truthy(&co.coerce(gate, "connectgaps", None));
        let simplify = co.coerce(gate, "line.simplify", None);
        if !truthy(&simplify) {
            return fail(reason::TRACE_FEATURE, co.path("line.simplify"));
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

    let fill = js_str(&co.coerce(gate, "fill", Some(Value::from("none"))));
    if fill != "none" {
        return fail(reason::TRACE_FEATURE, co.path("fill"));
    }
    for a in ["fillcolor", "fillpattern", "fillgradient"] {
        co.skip(gate, a);
    }

    // errorbars/defaults.js: visible defaults to whether data was given.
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
            return fail(reason::TRACE_FEATURE, co.path(&obj));
        }
        co.skip(gate, &obj);
    }

    // Data. The columns stay as the input gave them; calc converts them
    // with the axis (`ax.makeCalcdata`). What each axis type accepts is
    // checked once the axis types are known (`check_columns`).
    s.len = len;
    s.x = match x_raw {
        Some(a) => Column::Values(a[..len].to_vec()),
        None => Column::Steps {
            start: check_start_value(x0.as_ref(), co, "x0")?,
            step: dx_or(dx),
        },
    };
    s.y = match y_raw {
        Some(a) => Column::Values(a[..len].to_vec()),
        None => Column::Steps {
            start: check_start_value(y0.as_ref(), co, "y0")?,
            step: dx_or(dy),
        },
    };
    Ok((xy, Some(s)))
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
        for (letter, kind, raw, drawn_col) in [
            (
                'x',
                x,
                t.x,
                t.drawn.as_ref().and_then(Trace::as_scatter).map(|s| &s.x),
            ),
            (
                'y',
                y,
                t.y,
                t.drawn.as_ref().and_then(Trace::as_scatter).map(|s| &s.y),
            ),
        ] {
            let path = format!("data[{}].{letter}", t.index);
            match kind {
                AxisType::Linear => {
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
    }
    Ok(())
}

/// Port of colorscale/helpers.js `hasColorscale(trace, containerStr)` on
/// the input trace.
fn has_colorscale(co: &Co, container: &str) -> bool {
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
        || c.get("colorscale").is_some_and(|v| !v.is_null())
        || c.get("colorbar").is_some_and(Value::is_object)
}

/// Port of src/traces/scatter/marker_defaults.js (with `gradient: true`).
fn marker_defaults(
    gate: &mut Gate,
    co: &Co,
    default_color: &str,
    s: &mut ScatterDefaults,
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
    if !matches!(js_str(&symbol).as_str(), "circle" | "0") {
        return fail(reason::TRACE_FEATURE, co.path("marker.symbol"));
    }
    let opacity = co.coerce(
        gate,
        "marker.opacity",
        Some(Value::from(if is_bubble { 0.7 } else { 1.0 })),
    );
    if opacity.is_array() {
        return fail(reason::TRACE_FEATURE, co.path("marker.opacity"));
    }
    s.marker_opacity = num(&opacity);
    let size = co.coerce(gate, "marker.size", None);
    // Entries that plotly.js's drawing (`+v`) and its autorange padding
    // (`cleanNumber`) read differently: true, [25], "$60", "1,000"; not
    // ported (review, week 2). Other strings ("x") are NaN to both.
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
    if mcolor.is_array() || has_colorscale(co, "marker") {
        return fail(reason::TRACE_FEATURE, co.path("marker.color"));
    }
    s.marker_color = js_str(&mcolor);

    // selected / unselected: interaction only.
    let default_mlc = match line_color_in {
        Some(v) if truthy(v) && js_str(v) != s.marker_color => js_str(v),
        _ if is_bubble => color::BACKGROUND.to_string(),
        _ => color::DEFAULT_LINE.to_string(),
    };
    let mlc = co.coerce(gate, "marker.line.color", Some(Value::from(default_mlc)));
    if mlc.is_array() || has_colorscale(co, "marker.line") {
        return fail(reason::TRACE_FEATURE, co.path("marker.line.color"));
    }
    s.marker_line_color = js_str(&mlc);
    let mlw = co.coerce(
        gate,
        "marker.line.width",
        Some(Value::from(if is_bubble { 1 } else { 0 })),
    );
    if mlw.is_array() {
        return fail(reason::TRACE_FEATURE, co.path("marker.line.width"));
    }
    s.marker_line_width = num(&mlw);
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
    // 'auto' backs lines off only at arrow markers, which the gate rejects.
    if backoff.is_array() || (backoff != "auto" && num(&backoff) != 0.0) {
        return fail(reason::TRACE_FEATURE, co.path("line.backoff"));
    }
    Ok(())
}
