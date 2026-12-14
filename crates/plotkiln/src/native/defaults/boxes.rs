//! Defaults for box traces (phase 4, D2): ports of
//! src/traces/box/defaults.js (`supplyDefaults`, `handleSampleDefaults`,
//! `handlePointsDefaults`, `crossTraceDefaults`) and
//! src/traces/box/layout_defaults.js, with the gate for the box features
//! the native renderer does not draw (`box_feature`). Grouping goes
//! through [`super::grouping`]. The positions of boxes without a position
//! array (calc.js `getPosArrays`: `x0`, the trace name or the box count)
//! are settled here once the axis types are known ([`positions`]).
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use serde_json::Value;

use super::grouping::AlignmentGroups;
use super::scatter::{category_value_ok, period_defaults, zorder_defaults};
use super::trace::{Common, TraceOut};
use super::{fail, js_str, num, truthy, Co, Gate, Gated};
use crate::native::coerce::{is_numeric, validate};
use crate::native::color;
use crate::native::dates::{is_date_time, DateTest};
use crate::native::model::{
    AxisType, BoxLayout, BoxMean, BoxPoints, BoxPos, BoxTrace, Column, Orientation, QuartileMethod,
    Trace,
};
use crate::native::reason;
use crate::native::schema::Table;
use crate::native::symbols::symbol_number;
use crate::native::tags::Tag;

const CODE: &str = reason::BOX_FEATURE;

/// What `handleSampleDefaults` coerced that the axes read (also for a
/// trace it turned invisible).
pub(super) struct BoxSample<'a> {
    /// `traceOut.x`: the coerced array.
    pub x: Option<&'a Vec<Value>>,
    /// `traceOut.y`.
    pub y: Option<&'a Vec<Value>>,
    /// `traceOut.x0` when coerced and not null.
    pub x0: Option<Value>,
    /// `traceOut.y0`.
    pub y0: Option<Value>,
    /// `traceOut.orientation` (`None` when never coerced).
    pub orientation: Option<Orientation>,
}

/// What [`box_defaults`] fills in.
pub(super) struct BoxDefaults {
    len: usize,
    x: Column,
    y: Column,
    orientation: Orientation,
    pos0: Option<Value>,
    line_color: String,
    line_width: f64,
    fillcolor: String,
    whiskerwidth: f64,
    showwhiskers: bool,
    boxmean: BoxMean,
    sdmultiple: Option<f64>,
    width: f64,
    quartilemethod: QuartileMethod,
    notched: bool,
    notchwidth: f64,
    points: BoxPoints,
    jitter: f64,
    pointpos: f64,
    marker_symbol: u32,
    marker_opacity: f64,
    marker_size: f64,
    marker_color: String,
    marker_line_color: String,
    marker_line_width: f64,
    marker_outliercolor: String,
    marker_line_outliercolor: String,
    marker_line_outlierwidth: f64,
}

impl BoxDefaults {
    /// The box trace; grouping is filled in by [`cross_trace_defaults`],
    /// the positions by [`positions`].
    pub(super) fn finish(self, c: Common) -> BoxTrace {
        BoxTrace {
            index: c.index,
            visible: c.visible,
            name: c.name,
            showlegend: c.showlegend,
            legendgroup: c.legendgroup,
            legendrank: c.legendrank,
            legendwidth: c.legendwidth,
            opacity: c.opacity,
            len: self.len,
            x: self.x,
            y: self.y,
            orientation: self.orientation,
            pos: BoxPos::Array,
            pos0: self.pos0,
            line_color: self.line_color,
            line_width: self.line_width,
            fillcolor: self.fillcolor,
            whiskerwidth: self.whiskerwidth,
            showwhiskers: self.showwhiskers,
            boxmean: self.boxmean,
            sdmultiple: self.sdmultiple,
            width: self.width,
            quartilemethod: self.quartilemethod,
            notched: self.notched,
            notchwidth: self.notchwidth,
            points: self.points,
            jitter: self.jitter,
            pointpos: self.pointpos,
            marker_symbol: self.marker_symbol,
            marker_opacity: self.marker_opacity,
            marker_size: self.marker_size,
            marker_color: self.marker_color,
            marker_line_color: self.marker_line_color,
            marker_line_width: self.marker_line_width,
            marker_outliercolor: self.marker_outliercolor,
            marker_line_outliercolor: self.marker_line_outliercolor,
            marker_line_outlierwidth: self.marker_line_outlierwidth,
            alignmentgroup: String::new(),
            offsetgroup: String::new(),
            offset_index: 0,
            n_offset_groups: 0,
        }
    }
}

/// The user array of a coerced data array (template arrays are refused,
/// as in `xy_defaults`).
fn user_array<'a>(co: &Co<'a>, v: &Value, attr: &str) -> Gated<Option<&'a Vec<Value>>> {
    if !v.is_array() {
        return Ok(None);
    }
    match co.peek(attr).and_then(Value::as_array) {
        Some(a) => Ok(Some(a)),
        None => fail(reason::UNSUPPORTED_VALUE, co.path(attr)),
    }
}

/// `getDims` of handleSampleDefaults: 0 without values, 1 for a flat
/// array. Arrays of arrays (2D samples, multicategory positions) are
/// refused.
fn dims(co: &Co, a: Option<&Vec<Value>>, attr: &str) -> Gated<usize> {
    match a {
        Some(a) if !a.is_empty() => {
            if a.iter().any(Value::is_array) {
                return fail(CODE, co.path(attr));
            }
            Ok(1)
        }
        _ => Ok(0),
    }
}

/// Port of src/traces/box/defaults.js `supplyDefaults` (with
/// `handleSampleDefaults` and `handlePointsDefaults`). The defaults stop
/// (`None`) when the trace has no samples.
pub(super) fn box_defaults<'a>(
    gate: &mut Gate,
    co: &Co<'a>,
    default_color: &str,
) -> Gated<(BoxSample<'a>, Option<BoxDefaults>)> {
    // ---- handleSampleDefaults ----
    let yv = co.coerce(gate, "y", None);
    let xv = co.coerce(gate, "x", None);
    let y = user_array(co, &yv, "y")?;
    let x = user_array(co, &xv, "x")?;
    let nonempty = |v: &Value| v.as_array().is_some_and(|a| !a.is_empty());
    let q1 = co.coerce(gate, "q1", None);
    let median = co.coerce(gate, "median", None);
    let q3 = co.coerce(gate, "q3", None);
    // `_hasPreCompStats`: precomputed statistics are not ported
    if nonempty(&q1) && nonempty(&median) && nonempty(&q3) {
        return fail(CODE, co.path("q1"));
    }
    // read only with precomputed statistics
    for a in [
        "lowerfence",
        "upperfence",
        "mean",
        "sd",
        "notchspan",
        "dx",
        "dy",
    ] {
        co.skip(gate, a);
    }
    let y_dims = dims(co, y, "y")?;
    let x_dims = dims(co, x, "x")?;
    let mut sample = BoxSample {
        x,
        y,
        x0: None,
        y0: None,
        orientation: None,
    };
    let (len, dflt) = if y_dims > 0 {
        let yl = y.map_or(0, Vec::len);
        let l = if x_dims > 0 {
            yl.min(x.map_or(0, Vec::len))
        } else {
            yl
        };
        (l, "v")
    } else if x_dims > 0 {
        (x.map_or(0, Vec::len), "h")
    } else {
        (0, "v")
    };
    if len == 0 {
        // `traceOut.visible = false`: nothing else is read
        return Ok((sample, None));
    }
    let orientation =
        match js_str(&co.coerce(gate, "orientation", Some(Value::from(dflt)))).as_str() {
            "h" => Orientation::H,
            _ => Orientation::V,
        };
    sample.orientation = Some(orientation);
    let mut pos0 = None;
    match orientation {
        Orientation::V if x_dims == 0 => {
            let v = co.coerce(gate, "x0", None);
            co.skip(gate, "y0");
            if !v.is_null() {
                sample.x0 = Some(v.clone());
                pos0 = Some(v);
            }
        }
        Orientation::H if y_dims == 0 => {
            let v = co.coerce(gate, "y0", None);
            co.skip(gate, "x0");
            if !v.is_null() {
                sample.y0 = Some(v.clone());
                pos0 = Some(v);
            }
        }
        _ => {
            co.skip(gate, "x0");
            co.skip(gate, "y0");
        }
    }
    // The value column must hold the samples: a vertical box with only
    // `x` (or a horizontal one with only `y`) reads its values from
    // `y0`/`dy` steps, which is not ported.
    let (val, val_attr, pos, pos_attr) = match orientation {
        Orientation::V => (y, "y", x, "x"),
        Orientation::H => (x, "x", y, "y"),
    };
    let Some(val) = val.filter(|a| !a.is_empty()) else {
        return fail(CODE, co.path(val_attr));
    };
    // An empty position array still makes `getPosArrays` read it.
    if pos.is_some_and(Vec::is_empty) {
        return fail(CODE, co.path(pos_attr));
    }
    // calendars component
    for cal in ["xcalendar", "ycalendar"] {
        if co.peek(cal).is_some() {
            return fail(CODE, co.path(cal));
        }
    }
    let val_col = Column::Values(val[..len].to_vec());
    let pos_col = Column::Values(pos.map_or_else(Vec::new, |a| a[..len].to_vec()));
    let (xc, yc) = match orientation {
        Orientation::V => (pos_col, val_col),
        Orientation::H => (val_col, pos_col),
    };

    // ---- supplyDefaults ----
    period_defaults(gate, co)?;
    co.coerce(gate, "xhoverformat", None);
    co.coerce(gate, "yhoverformat", None);

    // `(traceIn.marker || {}).color || defaultColor`: the user value, not
    // validated
    let line_dflt = match co.peek("marker.color") {
        Some(v) if truthy(v) => match v.as_str() {
            Some(s) if color::is_valid(s) => s.to_string(),
            _ => return fail(CODE, co.path("marker.color")),
        },
        _ => default_color.to_string(),
    };
    let line_color = js_str(&co.coerce(gate, "line.color", Some(Value::from(line_dflt))));
    let line_width = num(&co.coerce(gate, "line.width", None));
    let fillcolor = js_str(&co.coerce(
        gate,
        "fillcolor",
        Some(Value::from(color::add_opacity(&line_color, 0.5))),
    ));

    let whiskerwidth = num(&co.coerce(gate, "whiskerwidth", None));
    let sizemode = js_str(&co.coerce(gate, "sizemode", None));
    if sizemode == "sd" {
        return fail(CODE, co.path("sizemode"));
    }
    let boxmean = match co.coerce(gate, "boxmean", Some(Value::Bool(false))) {
        Value::Bool(true) => BoxMean::Yes,
        Value::String(s) if s == "sd" => BoxMean::Sd,
        _ => BoxMean::No,
    };
    let showwhiskers = truthy(&co.coerce(gate, "showwhiskers", Some(Value::Bool(true))));
    let sdmultiple = if boxmean == BoxMean::Sd {
        Some(num(&co.coerce(gate, "sdmultiple", None)))
    } else {
        co.skip(gate, "sdmultiple");
        None
    };
    let width = num(&co.coerce(gate, "width", None));
    let quartilemethod = match js_str(&co.coerce(gate, "quartilemethod", None)).as_str() {
        "exclusive" => QuartileMethod::Exclusive,
        "inclusive" => QuartileMethod::Inclusive,
        _ => QuartileMethod::Linear,
    };
    // `Lib.validate(traceIn.notchwidth, attributes.notchwidth)`
    let notched_dflt = co
        .peek("notchwidth")
        .is_some_and(|v| validate(co.attr("notchwidth"), v));
    let notched = truthy(&co.coerce(gate, "notched", Some(Value::Bool(notched_dflt))));
    let notchwidth = if notched {
        num(&co.coerce(gate, "notchwidth", None))
    } else {
        co.skip(gate, "notchwidth");
        0.25
    };

    // ---- handlePointsDefaults ----
    let (outliercolor, oc_given) = co.coerce2(gate, "marker.outliercolor", None);
    let line_outliercolor = co.coerce(gate, "marker.line.outliercolor", None);
    let mode_dflt = if oc_given || truthy(&line_outliercolor) {
        "suspectedoutliers"
    } else {
        "outliers"
    };
    let mode = co.coerce(gate, "boxpoints", Some(Value::from(mode_dflt)));
    let points = match &mode {
        Value::String(s) if s == "all" => BoxPoints::All,
        Value::String(s) if s == "outliers" => BoxPoints::Outliers,
        Value::String(s) if s == "suspectedoutliers" => BoxPoints::Suspected,
        _ => BoxPoints::No,
    };
    let mut d = BoxDefaults {
        len,
        x: xc,
        y: yc,
        orientation,
        pos0,
        line_color: line_color.clone(),
        line_width,
        fillcolor,
        whiskerwidth,
        showwhiskers,
        boxmean,
        sdmultiple,
        width,
        quartilemethod,
        notched,
        notchwidth,
        points,
        jitter: 0.0,
        pointpos: 0.0,
        marker_symbol: 0,
        marker_opacity: 1.0,
        marker_size: 6.0,
        marker_color: line_color.clone(),
        marker_line_color: color::DEFAULT_LINE.to_string(),
        marker_line_width: 0.0,
        marker_outliercolor: js_str(&outliercolor),
        marker_line_outliercolor: js_str(&line_outliercolor),
        marker_line_outlierwidth: 1.0,
    };
    for a in ["selected", "unselected"] {
        if co.peek(a).is_some() {
            return fail(CODE, co.path(a));
        }
    }
    if points != BoxPoints::No {
        let all = points == BoxPoints::All;
        d.jitter = num(&co.coerce(
            gate,
            "jitter",
            Some(Value::from(if all { 0.3 } else { 0.0 })),
        ));
        d.pointpos = num(&co.coerce(
            gate,
            "pointpos",
            Some(Value::from(if all { -1.5 } else { 0.0 })),
        ));
        let symbol = co.coerce(gate, "marker.symbol", None);
        d.marker_symbol = symbol_number(&symbol);
        if d.marker_symbol != 0 {
            gate.feature(Tag::MarkerStyle, &co.path("marker.symbol"))?;
        }
        d.marker_opacity = num(&co.coerce(gate, "marker.opacity", None));
        d.marker_size = num(&co.coerce(gate, "marker.size", None));
        let angle = num(&co.coerce(gate, "marker.angle", None));
        if angle != 0.0 {
            return fail(CODE, co.path("marker.angle"));
        }
        d.marker_color =
            js_str(&co.coerce(gate, "marker.color", Some(Value::from(line_color.clone()))));
        d.marker_line_color = js_str(&co.coerce(gate, "marker.line.color", None));
        d.marker_line_width = num(&co.coerce(gate, "marker.line.width", None));
        if points == BoxPoints::Suspected {
            d.marker_line_outliercolor = js_str(&co.coerce(
                gate,
                "marker.line.outliercolor",
                Some(Value::from(d.marker_color.clone())),
            ));
            d.marker_line_outlierwidth = num(&co.coerce(gate, "marker.line.outlierwidth", None));
        } else {
            co.skip(gate, "marker.line.outlierwidth");
        }
        // hover only
        co.coerce(gate, "text", None);
        co.coerce(gate, "hovertext", None);
    } else {
        // `delete traceOut.marker`: the rest of `marker` is never read
        co.skip(gate, "marker");
        for a in ["jitter", "pointpos", "text", "hovertext"] {
            co.skip(gate, a);
        }
    }
    co.coerce(gate, "hoveron", None);
    zorder_defaults(gate, co)?;
    Ok((sample, Some(d)))
}

/// Port of src/traces/box/layout_defaults.js: the settings are coerced
/// when `_modules` has the box module, that is when any trace (also a
/// hidden one) is a box. `None` otherwise (the keys are on the ignore
/// list for that case).
pub(crate) fn layout(
    gate: &mut Gate,
    layout_in: &Value,
    tmpl_layout: Option<&Value>,
    traces: &[TraceOut],
) -> Option<BoxLayout> {
    if !traces.iter().any(|t| t.box_pos.is_some()) {
        return None;
    }
    let co = Co::new(layout_in, tmpl_layout, Table::BoxLayout, "layout");
    let group = js_str(&co.coerce(gate, "boxmode", None)) == "group";
    let gap = num(&co.coerce(gate, "boxgap", None));
    let groupgap = num(&co.coerce(gate, "boxgroupgap", None));
    Some(BoxLayout {
        group,
        gap,
        groupgap,
    })
}

/// Port of src/traces/box/defaults.js `crossTraceDefaults`: in `boxmode:
/// 'group'`, every box trace with samples (legend-only ones too) goes
/// through grouping_defaults.js, which coerces `alignmentgroup` and
/// `offsetgroup` and sets `_offsetIndex`. Otherwise neither is read.
/// Hidden traces read the two keys too, under a group of their own that
/// no drawn trace shares.
pub(super) fn cross_trace_defaults(
    gate: &mut Gate,
    traces: &mut [TraceOut],
    layout: &BoxLayout,
    groups: &mut AlignmentGroups,
) {
    for t in traces.iter_mut() {
        let Some(co) = t.box_co else { continue };
        let Some(Trace::Box(b)) = t.drawn.as_mut() else {
            co.skip(gate, "alignmentgroup");
            co.skip(gate, "offsetgroup");
            continue;
        };
        if layout.group {
            b.alignmentgroup = js_str(&co.coerce(gate, "alignmentgroup", None));
            b.offsetgroup = js_str(&co.coerce(gate, "offsetgroup", None));
            b.offset_index = groups.handle(
                t.index,
                b.orientation,
                &b.alignmentgroup,
                &b.offsetgroup,
                true,
            );
        } else {
            co.skip(gate, "alignmentgroup");
            co.skip(gate, "offsetgroup");
        }
    }
}

/// The positions of boxes without a position array, once the axis types
/// are known: calc.js `getPosArrays` takes `x0` (`y0`), else the trace
/// name where the position axis reads it (any name on a category axis, a
/// numeric one on a linear or log axis, a date on a date axis), else
/// `fullLayout._numBoxes`. The one position fills the position column, so
/// the column checks and the category order see it as plotly.js's calc
/// does. Also refuses what the box port does not draw: a category value
/// axis, the box count as a date, a sorted category order over a box
/// without a position array (plotly.js's `findCategories` throws there).
pub(crate) fn positions(
    traces: &mut [TraceOut],
    kinds: (AxisType, AxisType),
    sorted_categories: (bool, bool),
) -> Gated<()> {
    for t in traces.iter_mut() {
        let Some(Trace::Box(b)) = t.drawn.as_mut() else {
            continue;
        };
        let (pos_kind, val_kind, pos_letter, sorted) = match b.orientation {
            Orientation::V => (kinds.0, kinds.1, 'x', sorted_categories.0),
            Orientation::H => (kinds.1, kinds.0, 'y', sorted_categories.1),
        };
        let val_letter = if pos_letter == 'x' { 'y' } else { 'x' };
        if val_kind == AxisType::Category {
            return fail(
                CODE,
                format!("data[{}].{val_letter} (category axis)", b.index),
            );
        }
        let pos_col = if pos_letter == 'x' {
            &mut b.x
        } else {
            &mut b.y
        };
        let has_array = matches!(pos_col, Column::Values(a) if !a.is_empty());
        if has_array {
            b.pos = BoxPos::Array;
            continue;
        }
        if sorted {
            return fail(
                CODE,
                format!("data[{}].{pos_letter} (sorted categories)", b.index),
            );
        }
        let name = Value::String(b.name.clone());
        if pos_kind == AxisType::Date && b.pos0.is_none() && is_date_time(&name) == DateTest::Unsure
        {
            return fail(CODE, format!("data[{}].name", b.index));
        }
        let pos = if let Some(v) = &b.pos0 {
            BoxPos::Single(v.clone())
        } else if pos_kind == AxisType::Category
            || (is_numeric(&name) && matches!(pos_kind, AxisType::Linear | AxisType::Log))
            || (pos_kind == AxisType::Date && is_date_time(&name) == DateTest::Yes)
        {
            BoxPos::Single(name)
        } else {
            if pos_kind == AxisType::Date {
                return fail(
                    CODE,
                    format!("data[{}].name (box count on a date axis)", b.index),
                );
            }
            BoxPos::Num
        };
        if let BoxPos::Single(v) = &pos {
            if pos_kind == AxisType::Category && !category_value_ok(v) {
                return fail(
                    reason::CATEGORY_FEATURE,
                    format!("data[{}].{pos_letter}0", b.index),
                );
            }
            *pos_col = Column::Values(vec![v.clone(); b.len]);
        }
        b.pos = pos;
    }
    Ok(())
}
