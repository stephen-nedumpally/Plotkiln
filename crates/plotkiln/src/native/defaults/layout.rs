//! Layout globals: port of src/plots/plots.js `supplyLayoutGlobalDefaults`
//! and `sanitizeMargins`, plus the `scattermode` coerce at its end.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use serde_json::Value;

use super::{check_text, enumerated, fail, js_str, num, truthy, Co, FontDflt, Gate, Gated};
use crate::native::jsnum::js_round;
use crate::native::model::{Font, Margin, Title};
use crate::native::reason;
use crate::native::schema::Lit;

/// `layout._dfltTitle.plot`: plotly.js's placeholder for an empty title,
/// drawn only in edit mode.
pub(crate) const PLACEHOLDER_PLOT: &str = "Click to enter Plot title";
/// `layout._dfltTitle.subtitle`.
pub(crate) const PLACEHOLDER_SUBTITLE: &str = "Click to enter Plot subtitle";

/// What later steps read from the layout globals.
#[derive(Clone, Debug)]
pub(crate) struct Globals {
    pub font: Font,
    pub title: Title,
    pub margin: Margin,
    pub paper_bgcolor: String,
    pub plot_bgcolor: String,
    pub separators: String,
    pub colorway: Vec<String>,
    pub autotypenumbers: String,
    /// `calendar` (the calendars component), the default of a date axis's
    /// own `calendar`.
    pub calendar: String,
    pub showlegend: bool,
    pub minreducedwidth: f64,
    pub minreducedheight: f64,
    /// The figure width in CSS px (`layout.width`), read by the colour
    /// bar defaults (phase 4, D4).
    pub width: f64,
    /// The figure height in CSS px.
    pub height: f64,
}

static SCATTERMODE: &[Lit] = &[Lit::Str("group"), Lit::Str("overlay")];

/// Port of `plots.supplyLayoutGlobalDefaults` for what a static image of
/// scatter traces reads. `width` and `height` are the image size, which
/// `Plotly.toImage` writes into `layout.width` and `layout.height`.
pub(crate) fn globals(gate: &mut Gate, co: &Co, width: f64, height: f64) -> Gated<Globals> {
    let autotypenumbers = js_str(&co.coerce(gate, "autotypenumbers", None));
    let calendar = js_str(&co.coerce(gate, "calendar", None));

    let font = co.font(gate, "font", None)?;
    let font_dflt = FontDflt::from_font(&font);
    let font_size = font.size;

    let title_font = co.font(
        gate,
        "title.font",
        Some(
            &font_dflt
                .clone()
                .with(Some(js_round(font_size * 1.4)), None),
        ),
    )?;

    let title_text = js_str(&co.coerce(gate, "title.text", Some(Value::from(PLACEHOLDER_PLOT))));
    let xref = js_str(&co.coerce(gate, "title.xref", None));
    let yref = js_str(&co.coerce(gate, "title.yref", None));
    let pad = [
        num(&co.coerce(gate, "title.pad.t", None)),
        num(&co.coerce(gate, "title.pad.r", None)),
        num(&co.coerce(gate, "title.pad.b", None)),
        num(&co.coerce(gate, "title.pad.l", None)),
    ];
    let automargin = co.coerce(gate, "title.automargin", None);
    let x = num(&co.coerce(gate, "title.x", None));
    let xanchor = js_str(&co.coerce(gate, "title.xanchor", None));
    let y = co.coerce(gate, "title.y", None);
    let yanchor = js_str(&co.coerce(gate, "title.yanchor", None));

    let subtitle = js_str(&co.coerce(
        gate,
        "title.subtitle.text",
        Some(Value::from(PLACEHOLDER_SUBTITLE)),
    ));
    if !subtitle.is_empty() && subtitle != PLACEHOLDER_SUBTITLE {
        return fail(reason::LAYOUT_COMPONENT, co.path("title.subtitle.text"));
    }
    // The subtitle font is coerced but never drawn without a subtitle.
    co.skip(gate, "title.subtitle.font");

    let title_shown = !title_text.is_empty() && title_text != PLACEHOLDER_PLOT;
    if title_shown {
        check_text(gate, &title_text, || co.path("title.text"))?;
        if truthy(&automargin) {
            return fail(reason::AUTOMARGIN_WOULD_PUSH, co.path("title.automargin"));
        }
    }

    // `coerce('autosize', !(layoutIn.width && layoutIn.height))`, then
    // width and height: toImage sets both, so the image size wins.
    co.mark_read(gate, "autosize");
    co.mark_read(gate, "width");
    co.mark_read(gate, "height");
    let minreducedwidth = num(&co.coerce(gate, "minreducedwidth", None));
    let minreducedheight = num(&co.coerce(gate, "minreducedheight", None));

    let mut margin = Margin {
        l: num(&co.coerce(gate, "margin.l", None)),
        r: num(&co.coerce(gate, "margin.r", None)),
        t: num(&co.coerce(gate, "margin.t", None)),
        b: num(&co.coerce(gate, "margin.b", None)),
    };
    let pad_m = num(&co.coerce(gate, "margin.pad", None));
    if pad_m != 0.0 {
        return fail(reason::MARGIN_OPTION, co.path("margin.pad"));
    }
    let autoexpand = co.coerce(gate, "margin.autoexpand", None);
    if autoexpand == Value::Bool(false) {
        return fail(reason::MARGIN_OPTION, co.path("margin.autoexpand"));
    }
    sanitize_margins(&mut margin, width, height);

    let paper_bgcolor = js_str(&co.coerce(gate, "paper_bgcolor", None));
    let separators = js_str(&co.coerce(gate, "separators", Some(Value::from(".,"))));
    let colorway = match co.coerce(gate, "colorway", None) {
        Value::Array(a) => a.iter().map(js_str).collect(),
        _ => crate::native::color::DEFAULTS
            .iter()
            .map(|s| s.to_string())
            .collect(),
    };

    // plots.js: `Lib.coerce(layoutIn, layoutOut, scatterAttrs, 'scattermode')`.
    let sm_attr = enumerated("scattermode", SCATTERMODE);
    let scattermode = co.coerce_with(gate, &sm_attr, "scattermode", Some(Value::from("overlay")));
    if js_str(&scattermode) == "group" {
        return fail(reason::SCATTERMODE, co.path("scattermode"));
    }
    // scattergap is coerced only in group mode.
    co.skip(gate, "scattergap");

    Ok(Globals {
        width,
        height,
        font,
        title: Title {
            text: if title_shown {
                title_text
            } else {
                String::new()
            },
            font: title_font,
            x,
            y: y.as_f64(),
            xanchor,
            yanchor,
            xref,
            yref,
            pad,
        },
        margin,
        paper_bgcolor,
        plot_bgcolor: crate::native::color::BACKGROUND.to_string(),
        separators,
        colorway,
        autotypenumbers,
        calendar,
        showlegend: false,
        minreducedwidth,
        minreducedheight,
    })
}

/// Port of src/plots/plots.js `sanitizeMargins`.
pub(crate) fn sanitize_margins(m: &mut Margin, width: f64, height: f64) {
    let plot_width = width - (m.l + m.r);
    let plot_height = height - (m.t + m.b);
    if plot_width < 0.0 {
        let c = (width - 1.0) / (m.l + m.r);
        m.l = (c * m.l).floor();
        m.r = (c * m.r).floor();
    }
    if plot_height < 0.0 {
        let c = (height - 1.0) / (m.t + m.b);
        m.t = (c * m.t).floor();
        m.b = (c * m.b).floor();
    }
}
