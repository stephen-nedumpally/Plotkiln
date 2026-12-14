//! Defaults for bar traces: ports of src/traces/bar/defaults.js
//! (`supplyDefaults`, `crossTraceDefaults`, `handleText`,
//! `validateCornerradius`), src/traces/bar/style_defaults.js,
//! src/traces/bar/layout_defaults.js and `Lib.coercePattern`, with the
//! gate for the bar features the native renderer does not draw yet
//! (`bar_feature`). Grouping goes through [`super::grouping`].
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use serde_json::Value;

use super::colorscale;
use super::grouping::AlignmentGroups;
use super::layout::Globals;
use super::scatter::{
    error_bar_defaults, has_colorscale, period_defaults, xy_defaults, zorder_defaults, XyIn,
};
use super::trace::{Common, TraceOut};
use super::{fail, js_str, num, truthy, Co, Gate, Gated};
use crate::native::coerce::{is_numeric, js_to_number};
use crate::native::color;
use crate::native::components::colorscale::Scaled;
use crate::native::jsnum::js_string;
use crate::native::model::{
    AxisType, Bar, BarLayout, BarMode, Column, Orientation, PerPoint, Trace, Visible,
};
use crate::native::reason;
use crate::native::schema::Table;

/// What [`bar_defaults`] fills in.
pub(super) struct BarDefaults {
    /// `orientation`, read by the axes' grid defaults.
    pub(super) orientation: Orientation,
    len: usize,
    x: Column,
    y: Column,
    marker_color: PerPoint<String>,
    marker_opacity: f64,
    marker_line_color: String,
    marker_line_width: f64,
    width: Option<f64>,
    offset: Option<f64>,
    alignmentgroup: String,
    offsetgroup: String,
    marker_scale: Option<Scaled>,
}

impl BarDefaults {
    /// The bar trace, with the grouping indices still to be filled in by
    /// [`cross_trace_defaults`].
    pub(super) fn finish(self, c: Common) -> Bar {
        Bar {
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
            orientation: self.orientation,
            opacity: c.opacity,
            marker_color: self.marker_color,
            marker_opacity: self.marker_opacity,
            marker_line_color: self.marker_line_color,
            marker_line_width: self.marker_line_width,
            width: self.width,
            offset: self.offset,
            alignmentgroup: self.alignmentgroup,
            offsetgroup: self.offsetgroup,
            offset_index: 0,
            n_offset_groups: 0,
            marker_scale: self.marker_scale.map(Box::new),
            legend_color: None,
        }
    }
}

/// Port of `validateCornerradius`: a number ≥ 0 (numeric strings become
/// numbers) or `"N%"` with N ≥ 0, else `undefined` (`None`).
fn validate_cornerradius(r: &Value) -> Option<Value> {
    if is_numeric(r) {
        let n = js_to_number(r);
        return (n >= 0.0).then(|| Value::from(n));
    }
    if let Value::String(s) = r {
        let s = s.trim();
        if let Some(head) = s.strip_suffix('%') {
            let h = Value::String(head.to_string());
            if is_numeric(&h) {
                let n = js_to_number(&h);
                if n >= 0.0 {
                    return Some(Value::String(format!("{}%", js_string(n))));
                }
            }
        }
    }
    None
}

/// A corner radius that draws square corners: undefined or the number 0.
/// `"0%"` is refused because the legend swatch draws a rounded path for
/// any truthy radius.
pub(super) fn square_corners(r: &Value) -> bool {
    match validate_cornerradius(r) {
        None => true,
        Some(Value::Number(n)) => n.as_f64() == Some(0.0),
        Some(_) => false,
    }
}

/// Port of src/traces/bar/defaults.js `handleText` with every module
/// option on (bar and histogram): text is refused with `code` wherever it
/// would be drawn.
pub(super) fn text_defaults(gate: &mut Gate, co: &Co, code: &'static str) -> Gated<()> {
    let text = co.coerce(gate, "text", None);
    let has_text = match &text {
        Value::Array(a) => a.iter().any(truthy),
        v => truthy(v),
    };
    let textposition = co.coerce(gate, "textposition", None);
    if textposition.is_array() {
        return fail(code, co.path("textposition"));
    }
    let textposition = js_str(&textposition);
    if matches!(textposition.as_str(), "inside" | "outside" | "auto") {
        if has_text {
            return fail(code, co.path("text"));
        }
        let tt = co.coerce(gate, "texttemplate", None);
        if truthy(&tt) || tt.as_array().is_some_and(|a| a.iter().any(truthy)) {
            return fail(code, co.path("texttemplate"));
        }
        let clip = co.coerce(gate, "cliponaxis", None);
        if !truthy(&clip) {
            return fail(code, co.path("cliponaxis"));
        }
    } else {
        co.skip(gate, "cliponaxis");
        co.skip(gate, "texttemplate");
    }
    // Fonts and placement of the text: read only for text, which is
    // refused above or not drawn.
    for a in [
        "textfont",
        "insidetextfont",
        "outsidetextfont",
        "constraintext",
        "textangle",
        "insidetextanchor",
        "texttemplatefallback",
    ] {
        co.skip(gate, a);
    }

    Ok(())
}

/// What [`style_defaults`] coerced.
pub(super) struct StyleIn {
    /// `marker.color`: a colour, or an array the module checks.
    pub(super) mcolor: Value,
    /// `marker.line.color`.
    pub(super) lcolor: Value,
    /// `marker.line.width`.
    pub(super) lwidth: Value,
    /// `marker.opacity`.
    pub(super) mopacity: Value,
    /// The colour scale on `marker.color` (phase 4, D4), when
    /// `hasColorscale(traceIn, 'marker')`.
    pub(super) marker_scale: Option<Scaled>,
}

/// Port of src/traces/bar/style_defaults.js (bar and histogram) and
/// `Lib.coercePattern`, refusing what is not drawn with `code`. A colour
/// scale on `marker.color` goes through [`colorscale::trace_scale`] with
/// `len` (phase 4, D4; the histogram passes 0, as its bins are known only
/// after calc).
pub(super) fn style_defaults(
    gate: &mut Gate,
    co: &Co,
    default_color: &str,
    len: usize,
    code: &'static str,
    globals: &Globals,
) -> Gated<StyleIn> {
    let mcolor = co.coerce(gate, "marker.color", Some(Value::from(default_color)));
    let marker_scale = if has_colorscale(co, "marker") {
        Some(colorscale::trace_scale(
            gate, co, "marker.", &mcolor, len, code, globals,
        )?)
    } else {
        None
    };
    let lcolor = co.coerce(
        gate,
        "marker.line.color",
        Some(Value::from(color::DEFAULT_LINE)),
    );
    if lcolor.is_array() || has_colorscale(co, "marker.line") {
        return fail(code, co.path("marker.line.color"));
    }
    let lwidth = co.coerce(gate, "marker.line.width", None);
    if lwidth.is_array() {
        return fail(code, co.path("marker.line.width"));
    }
    let mopacity = co.coerce(gate, "marker.opacity", None);
    if mopacity.is_array() {
        return fail(code, co.path("marker.opacity"));
    }
    // coercePattern: the rest of the pattern is read only with a shape or
    // a path.
    let shape = co.coerce(gate, "marker.pattern.shape", None);
    if truthy(&shape) || shape.as_array().is_some_and(|a| a.iter().any(truthy)) {
        return fail(code, co.path("marker.pattern.shape"));
    }
    let path = co.coerce(gate, "marker.pattern.path", None);
    if truthy(&path) || path.as_array().is_some_and(|a| a.iter().any(truthy)) {
        return fail(code, co.path("marker.pattern.path"));
    }
    co.skip(gate, "marker.pattern");

    Ok(StyleIn {
        mcolor,
        lcolor,
        lwidth,
        mopacity,
        marker_scale,
    })
}

/// Port of src/traces/bar/defaults.js `supplyDefaults` and
/// style_defaults.js. `None` when the trace has no points.
pub(super) fn bar_defaults<'a>(
    gate: &mut Gate,
    co: &Co<'a>,
    default_color: &str,
    visible: Visible,
    globals: &Globals,
) -> Gated<(XyIn<'a>, Option<BarDefaults>)> {
    let (xy_in, xy) = xy_defaults(gate, co)?;
    let len = xy.len;
    if len == 0 {
        return Ok((xy_in, None));
    }
    period_defaults(gate, co)?;
    zorder_defaults(gate, co)?;

    // `coerce('orientation', (traceOut.x && !traceOut.y) ? 'h' : 'v')`
    let dflt = if xy_in.x.is_some() && xy_in.y.is_none() {
        "h"
    } else {
        "v"
    };
    let orientation =
        match js_str(&co.coerce(gate, "orientation", Some(Value::from(dflt)))).as_str() {
            "h" => Orientation::H,
            _ => Orientation::V,
        };

    let base = co.coerce(gate, "base", None);
    if !base.is_null() {
        return fail(reason::BAR_FEATURE, co.path("base"));
    }
    let mut scalar = |attr: &str| -> Gated<Option<f64>> {
        let v = co.coerce(gate, attr, None);
        match v {
            Value::Null => Ok(None),
            Value::Array(_) => fail(reason::BAR_FEATURE, co.path(attr)),
            v => Ok(Some(num(&v))),
        }
    };
    let offset = scalar("offset")?;
    let width = scalar("width")?;

    text_defaults(gate, co, reason::BAR_FEATURE)?;
    let st = style_defaults(gate, co, default_color, len, reason::BAR_FEATURE, globals)?;
    let marker_scale = st.marker_scale;
    let marker_color = match &st.mcolor {
        // calc fills in the colours (`colorscale::resolve`)
        _ if marker_scale.is_some() => PerPoint::Array(vec![color::DEFAULT_LINE.to_string(); len]),
        Value::Array(a) => {
            // A legend-only trace has no calcdata: its swatch would read
            // the array as one colour. Short arrays leave bars with the
            // array as their colour.
            let ok = visible == Visible::Yes
                && a.len() >= len
                && a[..len]
                    .iter()
                    .all(|v| v.as_str().is_some_and(color::is_valid));
            if !ok {
                return fail(reason::BAR_FEATURE, co.path("marker.color"));
            }
            PerPoint::Array(a[..len].iter().map(js_str).collect())
        }
        v => PerPoint::Scalar(js_str(v)),
    };

    error_bar_defaults(gate, co, reason::BAR_FEATURE)?;

    // ---- crossTraceDefaults: cornerradius and grouping ----
    let r = co.coerce(gate, "marker.cornerradius", None);
    if !r.is_null() && !square_corners(&r) {
        return fail(reason::BAR_FEATURE, co.path("marker.cornerradius"));
    }
    let alignmentgroup = js_str(&co.coerce(gate, "alignmentgroup", None));
    let offsetgroup = js_str(&co.coerce(gate, "offsetgroup", None));

    let (x, y) = xy_in.columns(&xy, co)?;
    Ok((
        xy_in,
        Some(BarDefaults {
            len,
            x,
            y,
            orientation,
            marker_color,
            marker_opacity: num(&st.mopacity),
            marker_line_color: js_str(&st.lcolor),
            marker_line_width: num(&st.lwidth),
            width,
            offset,
            alignmentgroup,
            offsetgroup,
            marker_scale,
        }),
    ))
}

/// Port of src/traces/bar/layout_defaults.js (the histogram module runs
/// the same function). `None` without a visible bar-like trace (plotly.js
/// then deletes `barmode` and reads nothing else; the bar layout keys are
/// on the ignore list for that case). `kinds` are the x and y axis types.
pub(crate) fn layout(
    gate: &mut Gate,
    layout_in: &Value,
    tmpl_layout: Option<&Value>,
    traces: &[TraceOut],
    kinds: (AxisType, AxisType),
) -> Gated<Option<BarLayout>> {
    // `traceIs(trace, 'bar') && trace.visible`: the drawn bar-like traces
    // (a trace with no points was turned invisible).
    let bar_like = traces
        .iter()
        .filter(|t| t.drawn.as_ref().is_some_and(|d| d.bar_like().is_some()))
        .count();
    if bar_like == 0 {
        return Ok(None);
    }
    // `shouldBeGapless`: a histogram on a position axis that is not a
    // category axis.
    let gapless = traces.iter().any(|t| match &t.drawn {
        Some(Trace::Histogram(h)) => {
            let pa = match h.bar.orientation {
                Orientation::V => kinds.0,
                Orientation::H => kinds.1,
            };
            pa != AxisType::Category
        }
        _ => false,
    });
    let co = Co::new(layout_in, tmpl_layout, Table::BarLayout, "layout");
    let mode = match js_str(&co.coerce(gate, "barmode", None)).as_str() {
        "overlay" => BarMode::Overlay,
        "stack" => BarMode::Stack,
        "relative" => BarMode::Relative,
        _ => BarMode::Group,
    };
    if mode != BarMode::Overlay {
        let norm = co.coerce(gate, "barnorm", None);
        if truthy(&norm) {
            return fail(reason::BAR_FEATURE, co.path("barnorm"));
        }
    }
    // `gappedAnyway`: in group mode, a second bar-like trace on the
    // subplot. The other modes' test (`usedSubplots.length > 0`, on an
    // object) is never true.
    let gapped_anyway = mode == BarMode::Group && bar_like >= 2;
    let dflt = if gapless && !gapped_anyway { 0.0 } else { 0.2 };
    let gap = num(&co.coerce(gate, "bargap", Some(Value::from(dflt))));
    let groupgap = num(&co.coerce(gate, "bargroupgap", None));
    let r = co.coerce(gate, "barcornerradius", None);
    if !square_corners(&r) {
        return fail(reason::BAR_FEATURE, co.path("barcornerradius"));
    }
    Ok(Some(BarLayout {
        mode,
        gap,
        groupgap,
    }))
}

/// The grouping part of src/traces/bar/defaults.js `crossTraceDefaults`
/// (`marker.cornerradius` is read with the layout): every bar trace with
/// points, in `data` order, through grouping_defaults.js, which sets
/// `_offsetIndex`.
pub(super) fn cross_trace_defaults(
    traces: &mut [TraceOut],
    mode: BarMode,
    groups: &mut AlignmentGroups,
) {
    for t in traces.iter_mut() {
        let Some(Trace::Bar(b)) = t.drawn.as_mut() else {
            continue;
        };
        b.offset_index = groups.handle(
            t.index,
            b.orientation,
            &b.alignmentgroup,
            &b.offsetgroup,
            mode == BarMode::Group,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cornerradius_values() {
        assert_eq!(
            validate_cornerradius(&Value::from(3)),
            Some(Value::from(3.0))
        );
        assert_eq!(
            validate_cornerradius(&Value::from("4")),
            Some(Value::from(4.0))
        );
        assert_eq!(validate_cornerradius(&Value::from(-1)), None);
        assert_eq!(
            validate_cornerradius(&Value::from(" 10% ")),
            Some(Value::from("10%"))
        );
        assert_eq!(validate_cornerradius(&Value::from("-5%")), None);
        assert_eq!(validate_cornerradius(&Value::from("x")), None);
        assert!(square_corners(&Value::Null));
        assert!(square_corners(&Value::from(0)));
        assert!(square_corners(&Value::from("0")));
        assert!(!square_corners(&Value::from("0%")));
        assert!(!square_corners(&Value::from(2)));
    }
}
