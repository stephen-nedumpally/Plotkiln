//! Defaults for colour scales and colour bars (phase 4, D4): ports of
//! src/components/colorscale/defaults.js (`colorScaleDefaults`),
//! src/components/colorscale/layout_defaults.js, src/components/colorbar
//! `defaults.js` and `has_colorbar.js`, with the gate for the parts the
//! native renderer does not draw.
//!
//! A trace container (`marker`, `marker.line`) coloured by a scale gets
//! its settings here, or names a colour axis; the colour axes the traces
//! name get theirs from `layout.coloraxis*` after the traces, as
//! `supplyLayoutModuleDefaults` does. Calc and drawing are in
//! `components/colorscale.rs` and `components/colorbar.rs`.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use serde_json::{Map, Value};

use super::axis::{number_format, separators, show_attr_dflt, show_exponent, tick_values};
use super::layout::Globals;
use super::trace::TraceOut;
use super::{check_text, enumerated, fail, js_str, num, number, truthy, Co, FontDflt, Gate, Gated};
use crate::native::coerce::{is_numeric, js_to_number};
use crate::native::components::colorbar::ColorBar;
use crate::native::components::colorscale::{
    containers, ColorAxis, LayoutScales, ScaleOpts, ScaleSource, Scaled, Stops,
};
use crate::native::jsnum::js_round;
use crate::native::model::{AxisType, TickSide, Visible};
use crate::native::reason;
use crate::native::rich::Rich;
use crate::native::schema::{Lit, Table};
use crate::native::tags::Tag;
use crate::native::ticks::TickFormat;

/// `layout._dfltTitle.colorbar`: the placeholder title, drawn only in
/// edit mode.
pub(crate) const PLACEHOLDER_COLORBAR: &str = "Click to enter Colorscale title";

/// `ticklabelposition` values of a vertical colour bar.
static TLP_V: &[Lit] = &[
    Lit::Str("outside"),
    Lit::Str("inside"),
    Lit::Str("outside top"),
    Lit::Str("inside top"),
    Lit::Str("outside bottom"),
    Lit::Str("inside bottom"),
];

/// `ticklabelposition` values of a horizontal colour bar.
static TLP_H: &[Lit] = &[
    Lit::Str("outside"),
    Lit::Str("inside"),
    Lit::Str("outside left"),
    Lit::Str("inside left"),
    Lit::Str("outside right"),
    Lit::Str("inside right"),
];

/// JavaScript's `a < b` for two values `isNumeric` accepted: numbers
/// compare as numbers unless both are strings.
fn js_less(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::String(x), Value::String(y)) => x.encode_utf16().lt(y.encode_utf16()),
        _ => js_to_number(a) < js_to_number(b),
    }
}

/// A coerced colour scale as stops (fractions as numbers: plotly.js
/// multiplies them, which converts numeric strings).
fn stops(v: &Value) -> Stops {
    match v {
        Value::Array(a) => a
            .iter()
            .filter_map(|e| match e {
                Value::Array(p) if p.len() == 2 => Some((js_to_number(&p[0]), js_str(&p[1]))),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Refuses a colour scale with more than [`super::MAX_SCALE_STOPS`] stops
/// (phase-4 review, R4).
fn check_stops(scl: &Stops, path: impl Fn() -> String) -> Gated<()> {
    if scl.len() > super::MAX_SCALE_STOPS {
        return fail(
            reason::WORK_LIMIT,
            format!(
                "{}: {} stops (most {})",
                path(),
                scl.len(),
                super::MAX_SCALE_STOPS
            ),
        );
    }
    Ok(())
}

/// A trace container coloured by a scale: `marker` (`prefix`
/// `"marker."`) or `marker.line` (`"marker.line."`), whose colour `color`
/// was just coerced. Port of the `colorScaleDefaults` call that
/// marker_defaults.js and bar/style_defaults.js make when
/// `hasColorscale(traceIn, container)`.
///
/// The native renderer draws a scale over an array of numbers (`null`
/// entries are drawn `Color.defaultLine`) at least as long as the trace,
/// on a trace with `visible: true`; anything else is refused with `code`.
pub(super) fn trace_scale(
    gate: &mut Gate,
    co: &Co,
    prefix: &str,
    color: &Value,
    len: usize,
    code: &'static str,
    globals: &Globals,
) -> Gated<Scaled> {
    let color_path = co.path(&format!("{prefix}color"));
    let values: Vec<Option<f64>> = match color {
        Value::Array(a)
            if a.len() >= len.max(1)
                && a.iter().all(|v| v.is_number() || v.is_null())
                && a.iter().any(Value::is_number) =>
        {
            a.iter().map(Value::as_f64).collect()
        }
        _ => return fail(code, format!("{color_path} (colour scale on other values)")),
    };
    gate.feature(Tag::Colorscale, &color_path)?;

    // `inTrace`: a colour axis takes the place of every other setting.
    let colorax = co.coerce(gate, &format!("{prefix}coloraxis"), None);
    if let Value::String(id) = &colorax {
        if !id.is_empty() {
            for a in [
                "cauto",
                "cmin",
                "cmax",
                "cmid",
                "autocolorscale",
                "colorscale",
                "reversescale",
                "showscale",
                "colorbar",
            ] {
                if co.peek_raw(&format!("{prefix}{a}")).is_some() {
                    co.skip(gate, &format!("{prefix}{a}"));
                }
            }
            return Ok(Scaled {
                values,
                source: ScaleSource::Axis(id.clone()),
            });
        }
    }
    let opts = scale_opts(gate, co, prefix, true, globals)?;
    Ok(Scaled {
        values,
        source: ScaleSource::Own(Box::new(opts)),
    })
}

/// Port of colorscale/defaults.js after the colour axis check: `cauto`,
/// `cmin`/`cmax` or `cmid`, `autocolorscale`, `colorscale`,
/// `reversescale`, `showscale` and the colour bar, under `prefix` (`""`
/// for a colour axis).
fn scale_opts(
    gate: &mut Gate,
    co: &Co,
    prefix: &str,
    in_trace: bool,
    globals: &Globals,
) -> Gated<ScaleOpts> {
    let p = |a: &str| format!("{prefix}{a}");
    let min_in = co.peek_raw(&p("cmin"));
    let max_in = co.peek_raw(&p("cmax"));
    let valid_min_max = match (min_in, max_in) {
        (Some(a), Some(b)) => is_numeric(a) && is_numeric(b) && js_less(a, b),
        _ => false,
    };
    let auto = truthy(&co.coerce(gate, &p("cauto"), Some(Value::Bool(!valid_min_max))));
    let number_or_none = |v: Value| v.as_f64();
    let (mut cmin, mut cmax, mut cmid) = (None, None, None);
    if auto {
        // nestedProperty deletes a null, so an unset cmid is undefined
        cmid = number_or_none(co.coerce(gate, &p("cmid"), None));
        co.skip(gate, &p("cmin"));
        co.skip(gate, &p("cmax"));
    } else {
        cmin = number_or_none(co.coerce(gate, &p("cmin"), None));
        cmax = number_or_none(co.coerce(gate, &p("cmax"), None));
        co.skip(gate, &p("cmid"));
    }

    let scl_in = co.peek_raw(&p("colorscale"));
    let scl_tmpl = co.peek_template(&p("colorscale"));
    let mut auto_dflt = None;
    if let Some(s) = scl_in {
        auto_dflt = Some(!crate::native::coerce::is_valid_scale(s));
    }
    if let Some(s) = scl_tmpl {
        auto_dflt = Some(!crate::native::coerce::is_valid_scale(s));
    }
    let autocolorscale = truthy(&co.coerce(gate, &p("autocolorscale"), auto_dflt.map(Value::Bool)));
    let colorscale = stops(&co.coerce(gate, &p("colorscale"), None));
    check_stops(&colorscale, || co.path(&p("colorscale")))?;
    let reversescale = truthy(&co.coerce(gate, &p("reversescale"), None));

    let mut showscale = false;
    let mut colorbar = None;
    if prefix != "marker.line." {
        // has_colorbar.js: `Lib.isPlainObject(container.colorbar)`
        let dflt = (!prefix.is_empty() && in_trace)
            .then(|| Value::Bool(co.peek_raw(&p("colorbar")).is_some_and(Value::is_object)));
        showscale = truthy(&co.coerce(gate, &p("showscale"), dflt));
        if showscale {
            let key = p("colorbar");
            let base = co.path(&key);
            let table_prefix = if prefix.is_empty() {
                "colorbar."
            } else {
                "marker.colorbar."
            };
            let cb = co.sub(&key, &base, table_prefix);
            colorbar = Some(Box::new(colorbar_defaults(gate, &cb, globals)?));
        } else {
            co.skip(gate, &p("colorbar"));
        }
    }
    Ok(ScaleOpts {
        auto,
        cmin,
        cmax,
        cmid,
        autocolorscale,
        colorscale,
        reversescale,
        showscale,
        colorbar,
    })
}

/// Port of src/components/colorbar/defaults.js on the colour bar
/// container `cb` (a [`Co::sub`]), with the gate: colour bars placed in
/// `'container'` units, labels other than `ticklabelposition: 'outside'`,
/// a title with markup, and the horizontal bars whose title moves the
/// figure's other titles (`_hColorbarMoveTitle`) are refused with
/// [`reason::COLORBAR`]; `tickformat` with [`reason::TICKFORMAT`].
pub(super) fn colorbar_defaults(gate: &mut Gate, cb: &Co, globals: &Globals) -> Gated<ColorBar> {
    let margin = &globals.margin;
    let w = globals.width - margin.l - margin.r;
    let h = globals.height - margin.t - margin.b;

    let vertical = js_str(&cb.coerce(gate, "orientation", None)) == "v";
    let thickness_fraction = js_str(&cb.coerce(gate, "thicknessmode", None)) == "fraction";
    let thickness_dflt = if thickness_fraction {
        30.0 / if vertical { w } else { h }
    } else {
        30.0
    };
    let thickness = num(&cb.coerce(gate, "thickness", Some(super::num_value(thickness_dflt))));
    let len_fraction = js_str(&cb.coerce(gate, "lenmode", None)) == "fraction";
    let len_dflt = if len_fraction {
        1.0
    } else if vertical {
        h
    } else {
        w
    };
    let len = num(&cb.coerce(gate, "len", Some(super::num_value(len_dflt))));
    // phase-4 review, R3: a bar longer than the figure size limit (its
    // fraction of the plot area taken of the whole figure, an upper bound)
    let len_px = if len_fraction {
        len * if vertical {
            globals.height
        } else {
            globals.width
        }
    } else {
        len
    };
    if len_px > super::MAX_COLORBAR_PX {
        return fail(
            reason::WORK_LIMIT,
            format!(
                "{}: a colour bar up to {} px long (most {})",
                cb.path("len"),
                reason::count(len_px.ceil()),
                super::MAX_COLORBAR_PX
            ),
        );
    }

    let yref = js_str(&cb.coerce(gate, "yref", None));
    let xref = js_str(&cb.coerce(gate, "xref", None));
    if yref != "paper" {
        return fail(reason::COLORBAR, cb.path("yref"));
    }
    if xref != "paper" {
        return fail(reason::COLORBAR, cb.path("xref"));
    }
    // paper units: x and y in [-2, 3]
    let (dflt_x, dflt_y, dflt_xanchor, dflt_yanchor) = if vertical {
        (1.02, 0.5, "left", "middle")
    } else {
        (0.5, 1.02, "center", "bottom")
    };
    let x = num(&cb.coerce_with(
        gate,
        &number("x", -2.0, 3.0),
        "x",
        Some(super::num_value(dflt_x)),
    ));
    let y = num(&cb.coerce_with(
        gate,
        &number("y", -2.0, 3.0),
        "y",
        Some(super::num_value(dflt_y)),
    ));
    let xanchor = js_str(&cb.coerce(gate, "xanchor", Some(Value::from(dflt_xanchor))));
    let xpad = num(&cb.coerce(gate, "xpad", None));
    let yanchor = js_str(&cb.coerce(gate, "yanchor", Some(Value::from(dflt_yanchor))));
    let ypad = num(&cb.coerce(gate, "ypad", None));
    // Lib.noneOrAll(colorbarIn, colorbarOut, ['x', 'y']) only copies the
    // defaults back into the input.

    let outlinecolor = js_str(&cb.coerce(gate, "outlinecolor", None));
    let outlinewidth = num(&cb.coerce(gate, "outlinewidth", None));
    let bordercolor = js_str(&cb.coerce(gate, "bordercolor", None));
    let borderwidth = num(&cb.coerce(gate, "borderwidth", None));
    let bgcolor = js_str(&cb.coerce(gate, "bgcolor", None));

    let tlp_attr = super::Attr {
        dflt: Some("\"outside\""),
        ..enumerated("ticklabelposition", if vertical { TLP_V } else { TLP_H })
    };
    let ticklabelposition = js_str(&cb.coerce_with(gate, &tlp_attr, "ticklabelposition", None));
    if ticklabelposition != "outside" {
        return fail(reason::COLORBAR, cb.path("ticklabelposition"));
    }
    let ticklabeloverflow = js_str(&cb.coerce(
        gate,
        "ticklabeloverflow",
        Some(Value::from("hide past div")),
    ));

    // tick_value_defaults.js
    let tv = tick_values(gate, cb, "", AxisType::Linear)?;

    // prefix_suffix_defaults.js
    let show_dflt = show_attr_dflt(cb);
    let tickprefix = js_str(&cb.coerce(gate, "tickprefix", None));
    let showtickprefix = if !tickprefix.is_empty() {
        show_exponent(&cb.coerce(gate, "showtickprefix", show_dflt.clone()))
    } else {
        cb.skip(gate, "showtickprefix");
        crate::native::ticks::ShowExponent::All
    };
    let ticksuffix = js_str(&cb.coerce(gate, "ticksuffix", None));
    let showticksuffix = if !ticksuffix.is_empty() {
        show_exponent(&cb.coerce(gate, "showticksuffix", show_dflt.clone()))
    } else {
        cb.skip(gate, "showticksuffix");
        crate::native::ticks::ShowExponent::All
    };
    check_text(gate, &format!("{tickprefix}0{ticksuffix}"), || {
        cb.path("tickprefix")
    })?;

    // tick_label_defaults.js (noAutotickangles, noTicklabelshift,
    // noTicklabelstandoff)
    let labelalias = cb.coerce(gate, "labelalias", None);
    if labelalias.is_object() {
        return fail(reason::TICK_LABEL_STYLE, cb.path("labelalias"));
    }
    let showticklabels = truthy(&cb.coerce(gate, "showticklabels", None));
    let mut format = TickFormat {
        separators: separators(&globals.separators),
        tickprefix,
        showtickprefix,
        ticksuffix,
        showticksuffix,
        ..TickFormat::default()
    };
    let font = &globals.font;
    let font_dflt = FontDflt::from_font(font);
    let mut tickfont = font.clone();
    let mut tickangle = None;
    if showticklabels {
        // ticklabelposition is 'outside': no contrast colour, and the
        // colour bar has no `color` of its own.
        tickfont = cb.font(
            gate,
            "tickfont",
            Some(&font_dflt.clone().with(None, Some(font.color.clone()))),
        )?;
        if num(&cb.coerce(gate, "ticklabelstep", None)) != 1.0 {
            return fail(reason::TICK_LABEL_STYLE, cb.path("ticklabelstep"));
        }
        let ta = cb.coerce(gate, "tickangle", None);
        if ta != "auto" {
            tickangle = Some(num(&ta));
        }
        number_format(gate, cb, &mut format, show_dflt)?;
    } else {
        for a in [
            "tickfont",
            "ticklabelstep",
            "tickangle",
            "tickformat",
            "tickformatstops",
            "showexponent",
            "exponentformat",
            "minexponent",
            "separatethousands",
        ] {
            cb.skip(gate, a);
        }
    }

    // tick_mark_defaults.js, called with 'linear' in place of its options:
    // no outerTicks and no container colour.
    let (ticklen, len_given) = cb.coerce2(gate, "ticklen", None);
    let (tickwidth, width_given) = cb.coerce2(gate, "tickwidth", None);
    let (tickcolor, color_given) = cb.coerce2(gate, "tickcolor", None);
    let ticks_dflt = (len_given && truthy(&ticklen))
        || (width_given && truthy(&tickwidth))
        || (color_given && truthy(&tickcolor));
    let ticks = match js_str(&cb.coerce(
        gate,
        "ticks",
        Some(Value::from(if ticks_dflt { "outside" } else { "" })),
    ))
    .as_str()
    {
        "outside" => TickSide::Outside,
        "inside" => TickSide::Inside,
        _ => TickSide::None,
    };

    let title_raw = cb.coerce(gate, "title.text", Some(Value::from(PLACEHOLDER_COLORBAR)));
    let title_full = js_str(&title_raw);
    // Titles.draw: the text is trimmed, and the placeholder is not drawn.
    let trimmed = crate::native::axes::js_trim(&title_full);
    let title_text = if trimmed == PLACEHOLDER_COLORBAR {
        String::new()
    } else {
        trimmed.to_string()
    };
    let plain =
        matches!(Rich::parse(&title_text), Ok(r) if r.as_plain() == Some(title_text.as_str()));
    if !plain {
        return fail(
            reason::COLORBAR,
            format!("{} (markup)", cb.path("title.text")),
        );
    }
    check_text(gate, &title_text, || cb.path("title.text"))?;
    let tick_font_for_title = if showticklabels { &tickfont } else { font };
    let title_dflt = FontDflt {
        family: tick_font_for_title.family.clone(),
        size: js_round(1.2 * tick_font_for_title.size),
        ..font_dflt
    };
    let title_font = cb.font(gate, "title.font", Some(&title_dflt))?;
    let title_side = js_str(&cb.coerce(
        gate,
        "title.side",
        Some(Value::from(if vertical { "top" } else { "right" })),
    ));
    // `_hColorbarMoveTitle`: a horizontal bar above the plot with a title
    // (the placeholder counts) moves the figure's other titles; not ported.
    if !vertical && truthy(&title_raw) && yanchor == "bottom" && 1.0 - y <= 0.0 {
        return fail(
            reason::COLORBAR,
            format!("{} (horizontal bar moves the titles)", cb.path("y")),
        );
    }
    // Horizontal bars with a border or their own background hide the end
    // labels that cross it; not ported.
    if !vertical
        && (borderwidth != 0.0
            || (crate::native::color::opacity(&bgcolor) != 0.0
                && crate::native::color::rgba_string(&globals.paper_bgcolor)
                    != crate::native::color::rgba_string(&bgcolor)))
    {
        return fail(
            reason::COLORBAR,
            format!(
                "{} (horizontal bar with a border or background)",
                cb.path("bgcolor")
            ),
        );
    }

    gate.feature(Tag::Colorbar, &cb.path("orientation"))?;
    let autotickangles = if !vertical && showticklabels && tickangle.is_none() {
        vec![0.0, 30.0, 90.0]
    } else {
        Vec::new()
    };
    Ok(ColorBar {
        vertical,
        thickness,
        thickness_fraction,
        len,
        len_fraction,
        x,
        y,
        xanchor,
        yanchor,
        xpad,
        ypad,
        outlinecolor,
        outlinewidth,
        bordercolor,
        borderwidth,
        bgcolor,
        tickmode: tv.mode,
        nticks: num(&tv.nticks).max(0.0) as u32,
        tick0: tv.tick0,
        dtick: tv.dtick,
        tickvals: tv.tickvals,
        ticktext: tv.ticktext,
        format,
        ticks,
        ticklen: num(&ticklen),
        tickwidth: num(&tickwidth),
        tickcolor: js_str(&tickcolor),
        showticklabels,
        tickfont,
        tickangle,
        autotickangles,
        ticklabeloverflow,
        title_text,
        title_font,
        title_side,
    })
}

/// Port of src/components/colorscale/layout_defaults.js, run after the
/// traces: `layout.colorscale` and the colour axes the drawn traces name
/// (`layout._colorAxes`, in the order the traces first name them). When
/// no trace is coloured by a scale nothing is read, and a
/// `layout.colorscale` or `layout.coloraxis` stays refused.
///
/// A legend-only trace coloured by a scale is refused: it has no calc, and
/// its legend item and a colour bar would read colours plotly.js never
/// computed.
pub(super) fn layout(
    gate: &mut Gate,
    lay: &Co,
    layout_in: &Value,
    tmpl_layout: Option<&Value>,
    traces: &[TraceOut],
    globals: &Globals,
) -> Gated<(Vec<ColorAxis>, LayoutScales)> {
    let mut ids: Vec<String> = Vec::new();
    let mut any = false;
    for t in traces {
        let Some(tr) = &t.drawn else { continue };
        for c in containers(tr).into_iter().flatten() {
            any = true;
            if tr.visible() != Visible::Yes {
                return fail(
                    reason::TRACE_FEATURE,
                    format!(
                        "data[{}].marker (colour scale on a legend-only trace)",
                        tr.index()
                    ),
                );
            }
            if let ScaleSource::Axis(id) = &c.source {
                if !ids.contains(id) {
                    ids.push(id.clone());
                }
            }
        }
    }
    if !any {
        return Ok((Vec::new(), LayoutScales::default()));
    }
    let scales = LayoutScales {
        sequential: stops(&lay.coerce(gate, "colorscale.sequential", None)),
        sequentialminus: stops(&lay.coerce(gate, "colorscale.sequentialminus", None)),
        diverging: stops(&lay.coerce(gate, "colorscale.diverging", None)),
    };
    for (k, scl) in [
        ("sequential", &scales.sequential),
        ("sequentialminus", &scales.sequentialminus),
        ("diverging", &scales.diverging),
    ] {
        check_stops(scl, || format!("layout.colorscale.{k}"))?;
    }
    let empty = Value::Object(Map::new());
    let mut axes = Vec::with_capacity(ids.len());
    for id in ids {
        let input = match layout_in.get(&id) {
            Some(v @ Value::Object(_)) => v,
            _ => &empty,
        };
        // Template.newContainer(layoutOut, k, 'coloraxis')
        let tmpl = tmpl_layout.and_then(|t| {
            t.get(&id)
                .filter(|v| v.is_object())
                .or_else(|| t.get("coloraxis").filter(|v| v.is_object()))
        });
        let base = format!("layout.{id}");
        let co = Co::new(input, tmpl, Table::ColorAxis, &base);
        let opts = scale_opts(gate, &co, "", false, globals)?;
        axes.push(ColorAxis { id, opts });
    }
    Ok((axes, scales))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_less_compares_strings_as_strings() {
        assert!(js_less(&Value::from(1), &Value::from(2)));
        assert!(!js_less(&Value::from("5"), &Value::from("10")));
        assert!(js_less(&Value::from("5"), &Value::from(10)));
    }

    #[test]
    fn stops_convert_numeric_strings() {
        let s = stops(&serde_json::json!([["0", "red"], [1, "blue"]]));
        assert_eq!(s, vec![(0.0, "red".to_string()), (1.0, "blue".to_string())]);
    }
}
