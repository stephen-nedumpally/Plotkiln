//! Legend defaults: a port of src/components/legend/defaults.js
//! (`groupDefaults` for the one legend `legend`), with the gate for the
//! legend layouts the native renderer does not draw yet.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use serde_json::Value;

use super::layout::Globals;
use super::scatter::TraceOut;
use super::{check_text, fail, js_str, num, number, truthy, Co, FontDflt, Gate, Gated};
use crate::native::jsnum::js_round;
use crate::native::model::{Fill, Font, Legend};
use crate::native::reason;
use crate::native::schema::Table;

/// Returns the legend when it is shown.
pub(crate) fn legend(
    gate: &mut Gate,
    layout_in: &Value,
    tmpl_layout: Option<&Value>,
    globals: &Globals,
    traces: &[TraceOut],
    stack_bars: bool,
) -> Gated<Option<Legend>> {
    let lay = Co::new(layout_in, tmpl_layout, Table::Layout, "layout");
    let input = match layout_in.get("legend") {
        Some(v @ Value::Object(_)) => v,
        Some(Value::Null) | None => &super::NULL,
        Some(_) => return fail(reason::UNSUPPORTED_VALUE, "layout.legend"),
    };
    let tmpl = tmpl_layout
        .and_then(|t| t.get("legend"))
        .filter(|v| v.is_object());
    let co = Co::new(input, tmpl, Table::Legend, "layout.legend");

    let item_font = co.font(gate, "font", Some(&FontDflt::from_font(&globals.font)))?;
    let bgcolor = js_str(&co.coerce(
        gate,
        "bgcolor",
        Some(Value::from(globals.paper_bgcolor.clone())),
    ));
    let bordercolor = js_str(&co.coerce(gate, "bordercolor", None));

    let visible = truthy(&co.coerce(gate, "visible", None));
    if !visible {
        co.consume_all(gate);
        lay.skip(gate, "showlegend");
        return Ok(None);
    }
    // grouptitlefont: drawn only with group titles, which the gate rejects.
    co.skip(gate, "grouptitlefont");

    let mut count = 0usize;
    let mut really_has_trace = false;
    let mut grouped = false;
    // `defaultOrder` gains 'reversed' for a visible bar trace in barmode
    // 'stack' or a trace filled to the next one, and 'grouped' for a trace
    // with a legend group.
    let mut reversed_dflt = false;
    for t in traces.iter().filter(|t| t.visible) {
        if stack_bars && matches!(t.drawn, Some(crate::native::model::Trace::Bar(_))) {
            reversed_dflt = true;
        }
        // `['tonextx', 'tonexty'].indexOf(trace.fill) !== -1`
        if let Some(crate::native::model::Trace::Scatter(sc)) = &t.drawn {
            if matches!(sc.fill, Fill::ToNextX | Fill::ToNextY) {
                reversed_dflt = true;
            }
        }
        // Every scatter trace has `_dfltShowLegend`, and the scatter module's
        // `showlegend` default is true, so a visible trace always counts.
        count += 1;
        if t.showlegend {
            really_has_trace = true;
            if t.input_showlegend_true {
                count += 1;
            }
        }
        if !t.legendgroup.is_empty() {
            grouped = true;
        }
    }

    let showlegend = truthy(&lay.coerce(
        gate,
        "showlegend",
        Some(Value::Bool(really_has_trace && count > 1)),
    ));
    if !showlegend {
        co.consume_all(gate);
        return Ok(None);
    }
    co.skip(gate, "uirevision");

    let borderwidth = num(&co.coerce(gate, "borderwidth", None));
    let orientation = js_str(&co.coerce(gate, "orientation", None));
    if orientation != "v" {
        return fail(reason::LEGEND_LAYOUT, co.path("orientation"));
    }
    let yref = js_str(&co.coerce(gate, "yref", None));
    let xref = js_str(&co.coerce(gate, "xref", None));
    if yref != "paper" {
        return fail(reason::LEGEND_LAYOUT, co.path("yref"));
    }
    if xref != "paper" {
        return fail(reason::LEGEND_LAYOUT, co.path("xref"));
    }
    // Vertical legend on paper refs: x 1.02, y 1, xanchor left, yanchor auto.
    let x = num(&co.coerce_with(gate, &number("x", -2.0, 3.0), "x", Some(Value::from(1.02))));
    let y = num(&co.coerce_with(gate, &number("y", -2.0, 3.0), "y", Some(Value::from(1))));
    if x != 1.02 {
        return fail(reason::LEGEND_LAYOUT, co.path("x"));
    }
    if y != 1.0 {
        return fail(reason::LEGEND_LAYOUT, co.path("y"));
    }

    let traceorder = js_str(&co.coerce(
        gate,
        "traceorder",
        Some(Value::from(match (grouped, reversed_dflt) {
            (true, true) => "grouped+reversed",
            (true, false) => "grouped",
            (false, true) => "reversed",
            (false, false) => "normal",
        })),
    ));
    let flags: Vec<&str> = traceorder.split('+').collect();
    let is_grouped = flags.contains(&"grouped");
    let reversed = flags.contains(&"reversed");
    let tracegroupgap = if is_grouped {
        num(&co.coerce(gate, "tracegroupgap", None))
    } else {
        co.skip(gate, "tracegroupgap");
        0.0
    };

    let entrywidth = co.coerce(gate, "entrywidth", None);
    if co.peek("entrywidth").is_some() && num(&entrywidth) != 0.0 {
        return fail(reason::LEGEND_LAYOUT, co.path("entrywidth"));
    }
    co.coerce(gate, "entrywidthmode", None);
    if num(&co.coerce(gate, "indentation", None)) != 0.0 {
        return fail(reason::LEGEND_LAYOUT, co.path("indentation"));
    }
    let itemsizing_constant = js_str(&co.coerce(gate, "itemsizing", None)) == "constant";
    let itemwidth = num(&co.coerce(gate, "itemwidth", None));
    if itemwidth != 30.0 {
        return fail(reason::LEGEND_LAYOUT, co.path("itemwidth"));
    }
    if co.peek("itemheight").is_some() {
        return fail(reason::LEGEND_LAYOUT, co.path("itemheight"));
    }
    co.skip(gate, "itemheight");

    let xanchor = js_str(&co.coerce(gate, "xanchor", Some(Value::from("left"))));
    let yanchor = js_str(&co.coerce(gate, "yanchor", Some(Value::from("auto"))));
    if xanchor != "left" {
        return fail(reason::LEGEND_LAYOUT, co.path("xanchor"));
    }
    if yanchor != "auto" {
        return fail(reason::LEGEND_LAYOUT, co.path("yanchor"));
    }
    if co.peek("maxheight").is_some() {
        return fail(reason::LEGEND_LAYOUT, co.path("maxheight"));
    }
    co.skip(gate, "maxheight");
    let valign = js_str(&co.coerce(gate, "valign", None));

    let title_text = js_str(&co.coerce(gate, "title.text", None));
    let title_font = if !title_text.is_empty() {
        check_text(gate, &title_text, || co.path("title.text"))?;
        // vertical legend: side defaults to 'top'
        let side = js_str(&co.coerce(gate, "title.side", Some(Value::from("top"))));
        if side != "top" {
            return fail(reason::LEGEND_LAYOUT, co.path("title.side"));
        }
        // Lib.bigFont(itemFont.size)
        let dflt = FontDflt::from_font(&item_font).with(Some(js_round(1.2 * item_font.size)), None);
        co.font(gate, "title.font", Some(&dflt))?
    } else {
        co.skip(gate, "title");
        Font {
            size: js_round(1.2 * item_font.size),
            ..item_font.clone()
        }
    };

    // Shown entries: names are drawn as text.
    for t in traces.iter().filter(|t| t.visible && t.showlegend) {
        if let Some(s) = &t.drawn {
            check_text(gate, s.name(), || format!("data[{}].name", t.index))?;
        }
    }

    Ok(Some(Legend {
        font: item_font,
        bgcolor,
        bordercolor,
        borderwidth,
        x,
        y,
        xanchor,
        yanchor,
        grouped: is_grouped,
        reversed,
        tracegroupgap,
        valign,
        itemwidth,
        itemsizing_constant,
        title_text,
        title_font,
    }))
}
