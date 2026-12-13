//! Cartesian axis defaults for the one x/y pair: ports of
//! src/plots/cartesian `layout_defaults.js`, `type_defaults.js`,
//! `axis_autotype.js`, `axis_defaults.js`, `range_defaults.js`,
//! `autorange_options_defaults.js`, `prefix_suffix_defaults.js`,
//! `show_dflt.js`, `tick_value_defaults.js`, `clean_ticks.js`,
//! `tick_label_defaults.js`, `tick_mark_defaults.js`,
//! `line_grid_defaults.js` and `position_defaults.js`.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use serde_json::Value;

use super::layout::Globals;
use super::scatter::TraceOut;
use super::{
    check_text, check_title_text, enumerated, fail, js_str, num, truthy, Co, FontDflt, Gate, Gated,
};
use crate::native::coerce::{is_numeric, js_to_number};
use crate::native::color;
use crate::native::convert::{clean_range, default_range, limit_range};
use crate::native::jsnum::js_round;
use crate::native::model::{AutoRange, AutoRangeOptions, Axis, AxisType, RangeMode, TickSide};
use crate::native::reason;
use crate::native::schema::{Lit, Table};
use crate::native::tags::Tag;
use crate::native::ticks::{ExponentFormat, ShowExponent, TickFormat, TickMode};

/// `layout._dfltTitle.x` and `.y`: placeholders drawn only in edit mode.
pub(crate) const PLACEHOLDER_X: &str = "Click to enter X axis title";
/// See [`PLACEHOLDER_X`].
pub(crate) const PLACEHOLDER_Y: &str = "Click to enter Y axis title";

static ANCHOR_X: &[Lit] = &[Lit::Str("free"), Lit::Str("y")];
static ANCHOR_Y: &[Lit] = &[Lit::Str("free"), Lit::Str("x")];
static SIDE_X: &[Lit] = &[Lit::Str("bottom"), Lit::Str("top")];
static SIDE_Y: &[Lit] = &[Lit::Str("left"), Lit::Str("right")];
static TLP_X: &[Lit] = &[
    Lit::Str("outside"),
    Lit::Str("inside"),
    Lit::Str("outside left"),
    Lit::Str("inside left"),
    Lit::Str("outside right"),
    Lit::Str("inside right"),
];
static TLP_Y: &[Lit] = &[
    Lit::Str("outside"),
    Lit::Str("inside"),
    Lit::Str("outside top"),
    Lit::Str("inside top"),
    Lit::Str("outside bottom"),
    Lit::Str("inside bottom"),
];

/// Port of cartesian `supplyLayoutDefaults` for `xaxis` and `yaxis`.
/// Returns both axes and `plot_bgcolor`.
pub(crate) fn axes(
    gate: &mut Gate,
    layout_in: &Value,
    tmpl_layout: Option<&Value>,
    globals: &Globals,
    traces: &[TraceOut],
) -> Gated<(Axis, Axis, String)> {
    let lay = Co::new(layout_in, tmpl_layout, Table::Layout, "layout");
    let plot_bgcolor = js_str(&lay.coerce(gate, "plot_bgcolor", None));
    let bg = color::combine(&plot_bgcolor, Some(&globals.paper_bgcolor));

    let mut out = Vec::with_capacity(2);
    for (letter, name, base) in [
        ('x', "xaxis", "layout.xaxis"),
        ('y', "yaxis", "layout.yaxis"),
    ] {
        let input = match layout_in.get(name) {
            Some(v @ Value::Object(_)) => v,
            Some(Value::Null) | None => &super::NULL,
            Some(_) => return fail(reason::UNSUPPORTED_VALUE, base),
        };
        let tmpl = tmpl_layout
            .and_then(|t| t.get(name))
            .filter(|v| v.is_object());
        let co = Co::new(input, tmpl, Table::CartesianAxis, base);
        out.push(axis(gate, &co, letter, globals, &bg, traces)?);
    }
    let y = out.pop().expect("two axes");
    let x = out.pop().expect("two axes");
    Ok((x, y, plot_bgcolor))
}

fn axis(
    gate: &mut Gate,
    co: &Co,
    letter: char,
    globals: &Globals,
    bg: &str,
    traces: &[TraceOut],
) -> Gated<Axis> {
    let font = &globals.font;

    // ---- type_defaults.js ----
    let autotypenumbers = js_str(&co.coerce(
        gate,
        "autotypenumbers",
        Some(Value::from(globals.autotypenumbers.clone())),
    ));
    let ty = js_str(&co.coerce(gate, "type", None));
    let ty = if ty == "-" {
        let t = auto_type(traces, letter, autotypenumbers != "strict");
        if t == "-" {
            "linear".to_string()
        } else {
            t.to_string()
        }
    } else {
        ty
    };
    if ty != "linear" {
        return fail(reason::AXIS_TYPE, co.path("type"));
    }

    // ---- axis_defaults.js ----
    let visible = co.coerce(gate, "visible", Some(Value::Bool(true)));
    if !truthy(&visible) {
        return fail(reason::AXIS_EXTRA, co.path("visible"));
    }
    // date only
    co.skip(gate, "ticklabelmode");
    co.skip(gate, "calendar");
    let tli = co.coerce(gate, "ticklabelindex", None);
    if !tli.is_null() {
        return fail(reason::TICK_LABEL_STYLE, co.path("ticklabelindex"));
    }
    let tlp_attr = enumerated(
        "ticklabelposition",
        if letter == 'x' { TLP_X } else { TLP_Y },
    );
    let tlp = js_str(&co.coerce_with(
        gate,
        &tlp_attr,
        "ticklabelposition",
        Some(Value::from("outside")),
    ));
    if tlp != "outside" {
        return fail(reason::TICK_LABEL_STYLE, co.path("ticklabelposition"));
    }
    let tlo = js_str(&co.coerce(
        gate,
        "ticklabeloverflow",
        Some(Value::from("hide past div")),
    ));
    if tlo != "hide past div" {
        return fail(reason::TICK_LABEL_STYLE, co.path("ticklabeloverflow"));
    }

    // ---- range_defaults.js ----
    let rd = range_defaults(gate, co, letter)?;
    let (autorange, range, rangemode) = (rd.autorange, rd.range, rd.rangemode);

    // category_order_defaults.js: category axes only.
    co.skip(gate, "categoryorder");
    co.skip(gate, "categoryarray");

    let dflt_color = js_str(&co.coerce(gate, "color", None));
    let dflt_font_color = if dflt_color != color::DEFAULT_LINE {
        dflt_color.clone()
    } else {
        font.color.clone()
    };

    // ---- prefix_suffix_defaults.js ----
    let show_dflt = show_attr_dflt(co);
    let tickprefix = js_str(&co.coerce(gate, "tickprefix", None));
    let showtickprefix = if !tickprefix.is_empty() {
        show_exponent(&co.coerce(gate, "showtickprefix", show_dflt.clone()))
    } else {
        co.skip(gate, "showtickprefix");
        ShowExponent::All
    };
    let ticksuffix = js_str(&co.coerce(gate, "ticksuffix", None));
    let showticksuffix = if !ticksuffix.is_empty() {
        show_exponent(&co.coerce(gate, "showticksuffix", show_dflt.clone()))
    } else {
        co.skip(gate, "showticksuffix");
        ShowExponent::All
    };
    // a label is drawn as prefix + number + suffix, parsed as one text
    check_text(gate, &format!("{tickprefix}0{ticksuffix}"), || {
        co.path("tickprefix")
    })?;

    let placeholder = if letter == 'x' {
        PLACEHOLDER_X
    } else {
        PLACEHOLDER_Y
    };
    let title_text = js_str(&co.coerce(gate, "title.text", Some(Value::from(placeholder))));
    let title_given = title_text != placeholder;
    let title_text = if !title_given {
        String::new()
    } else {
        title_text
    };
    check_title_text(gate, &title_text, || co.path("title.text"))?;
    let font_dflt = FontDflt::from_font(font);
    let title_font = co.font(
        gate,
        "title.font",
        Some(&font_dflt.clone().with(
            Some(js_round(1.2 * font.size)),
            Some(dflt_font_color.clone()),
        )),
    )?;

    // ---- tick_value_defaults.js (major) ----
    let tv = tick_values(gate, co, "")?;
    // ---- minor (Template.newContainer(containerOut, 'minor')) ----
    let minor = tick_values(gate, co, "minor.")?;
    let _ = minor;

    // ---- tick_label_defaults.js ----
    let labelalias = co.coerce(gate, "labelalias", None);
    if labelalias.is_object() {
        return fail(reason::AXIS_EXTRA, co.path("labelalias"));
    }
    let showticklabels = truthy(&co.coerce(gate, "showticklabels", None));
    let mut format = TickFormat {
        separators: separators(&globals.separators),
        tickprefix,
        showtickprefix,
        ticksuffix,
        showticksuffix,
        ..TickFormat::default()
    };
    let mut tickfont = font.clone();
    let mut tickangle = None;
    let mut autotickangles = vec![0.0, 30.0, 90.0];
    if showticklabels {
        if num(&co.coerce(gate, "ticklabelshift", None)) != 0.0 {
            return fail(reason::TICK_LABEL_STYLE, co.path("ticklabelshift"));
        }
        if num(&co.coerce(gate, "ticklabelstandoff", None)) != 0.0 {
            return fail(reason::TICK_LABEL_STYLE, co.path("ticklabelstandoff"));
        }
        // ticklabelposition is 'outside' here, so no contrast colour.
        let tf_color = if dflt_color != color::DEFAULT_LINE {
            dflt_color.clone()
        } else {
            font.color.clone()
        };
        tickfont = co.font(
            gate,
            "tickfont",
            Some(&font_dflt.clone().with(None, Some(tf_color))),
        )?;
        if num(&co.coerce(gate, "ticklabelstep", None)) != 1.0 {
            return fail(reason::TICK_LABEL_STYLE, co.path("ticklabelstep"));
        }
        let ta = co.coerce(gate, "tickangle", None);
        if ta == "auto" {
            if letter == 'x' {
                let ata = co.coerce(gate, "autotickangles", None);
                if let Value::Array(a) = ata {
                    autotickangles = a.iter().map(num).collect();
                }
            } else {
                co.skip(gate, "autotickangles");
            }
        } else {
            tickangle = Some(num(&ta));
            co.skip(gate, "autotickangles");
        }
        let tickformat = js_str(&co.coerce(gate, "tickformat", None));
        if !tickformat.is_empty() {
            return fail(reason::TICKFORMAT, co.path("tickformat"));
        }
        co.mark_read(gate, "tickformatstops");
        if let Some(Value::Array(a)) = co.peek("tickformatstops") {
            if !a.is_empty() {
                return fail(reason::TICKFORMAT, co.path("tickformatstops"));
            }
        }
        format.showexponent = show_exponent(&co.coerce(gate, "showexponent", show_dflt.clone()));
        format.exponentformat = match js_str(&co.coerce(gate, "exponentformat", None)).as_str() {
            "none" => ExponentFormat::None,
            "e" => ExponentFormat::LowerE,
            "E" => ExponentFormat::UpperE,
            "power" => {
                // Labels such as 1×10<sup>6</sup> are rich text. Tagged even
                // when the range ends up needing no exponent: the labels are
                // only known after calcTicks.
                gate.feature(Tag::RichText, &co.path("exponentformat"))?;
                ExponentFormat::Power
            }
            "SI" => ExponentFormat::SI,
            "SI extended" => ExponentFormat::SIExtended,
            _ => ExponentFormat::B,
        };
        format.minexponent = num(&co.coerce(gate, "minexponent", None));
        format.separatethousands = truthy(&co.coerce(gate, "separatethousands", None));
    } else {
        for a in [
            "ticklabelshift",
            "ticklabelstandoff",
            "tickfont",
            "ticklabelstep",
            "tickangle",
            "autotickangles",
            "tickformat",
            "tickformatstops",
            "showexponent",
            "exponentformat",
            "minexponent",
            "separatethousands",
        ] {
            co.skip(gate, a);
        }
    }
    co.skip(gate, "minorloglabels");

    // ---- tick_mark_defaults.js (major) ----
    let (ticklen, len_given) = co.coerce2(gate, "ticklen", None);
    let (tickwidth, width_given) = co.coerce2(gate, "tickwidth", None);
    let (tickcolor, color_given) =
        co.coerce2(gate, "tickcolor", Some(Value::from(dflt_color.clone())));
    let ticks_dflt = (len_given && truthy(&ticklen))
        || (width_given && truthy(&tickwidth))
        || (color_given && truthy(&tickcolor));
    let ticks = match js_str(&co.coerce(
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
    // ---- tick_mark_defaults.js (minor) ----
    let minor_len_dflt = if truthy(&ticklen) { num(&ticklen) } else { 5.0 } * 0.6;
    let (mtl, mtl_g) = co.coerce2(gate, "minor.ticklen", Some(Value::from(minor_len_dflt)));
    let mw_dflt = if truthy(&tickwidth) {
        num(&tickwidth)
    } else {
        1.0
    };
    let (mtw, mtw_g) = co.coerce2(gate, "minor.tickwidth", Some(Value::from(mw_dflt)));
    let mc_dflt = if truthy(&tickcolor) {
        tickcolor.clone()
    } else {
        Value::Null
    };
    let (mtc, mtc_g) = co.coerce2(gate, "minor.tickcolor", Some(mc_dflt));
    let minor_ticks_dflt =
        (mtl_g && truthy(&mtl)) || (mtw_g && truthy(&mtw)) || (mtc_g && truthy(&mtc));
    let minor_ticks = co.coerce(
        gate,
        "minor.ticks",
        Some(Value::from(if minor_ticks_dflt { "outside" } else { "" })),
    );
    if truthy(&minor_ticks) {
        return fail(reason::AXIS_EXTRA, co.path("minor.ticks"));
    }

    // ---- line_grid_defaults.js ----
    let (linecolor, lc_g) = co.coerce2(gate, "linecolor", Some(Value::from(dflt_color.clone())));
    let (linewidth, lw_g) = co.coerce2(gate, "linewidth", None);
    let showline = truthy(&co.coerce(
        gate,
        "showline",
        Some(Value::Bool(
            (lc_g && truthy(&linecolor)) || (lw_g && truthy(&linewidth)),
        )),
    ));
    let grid_dflt = color::mix(&dflt_color, bg, color::LIGHT_FRACTION);
    let (gridcolor, _) = co.coerce2(gate, "gridcolor", Some(Value::from(grid_dflt)));
    let (gridwidth, _) = co.coerce2(gate, "gridwidth", None);
    let (griddash, _) = co.coerce2(gate, "griddash", None);
    // showGrid is true for scatter (no 'oriented' traces).
    let showgrid = truthy(&co.coerce(gate, "showgrid", Some(Value::Bool(true))));
    if showgrid && js_str(&griddash) != "solid" {
        return fail(reason::AXIS_EXTRA, co.path("griddash"));
    }
    // minor grid
    let mg_dflt = color::mix(&js_str(&gridcolor), bg, 67.0);
    let (mgc, mgc_g) = co.coerce2(gate, "minor.gridcolor", Some(Value::from(mg_dflt)));
    let mgw_dflt = if truthy(&gridwidth) {
        gridwidth.clone()
    } else {
        Value::from(1)
    };
    let (mgw, mgw_g) = co.coerce2(gate, "minor.gridwidth", Some(mgw_dflt));
    let mgd_dflt = if truthy(&griddash) {
        griddash.clone()
    } else {
        Value::from("solid")
    };
    let (mgd, mgd_g) = co.coerce2(gate, "minor.griddash", Some(mgd_dflt));
    let minor_grid = co.coerce(
        gate,
        "minor.showgrid",
        Some(Value::Bool(
            (mgc_g && truthy(&mgc)) || (mgw_g && truthy(&mgw)) || (mgd_g && truthy(&mgd)),
        )),
    );
    if truthy(&minor_grid) {
        return fail(reason::AXIS_EXTRA, co.path("minor.showgrid"));
    }
    let (zl_layer, _) = co.coerce2(gate, "zerolinelayer", None);
    let (zerolinecolor, _) =
        co.coerce2(gate, "zerolinecolor", Some(Value::from(dflt_color.clone())));
    let (zerolinewidth, _) = co.coerce2(gate, "zerolinewidth", None);
    let zeroline = truthy(&co.coerce(gate, "zeroline", Some(Value::Bool(true))));
    if zeroline && js_str(&zl_layer) != "below traces" {
        return fail(reason::AXIS_EXTRA, co.path("zerolinelayer"));
    }

    if showline || ticks != TickSide::None {
        if truthy(&co.coerce(gate, "mirror", None)) {
            return fail(reason::AXIS_POSITION, co.path("mirror"));
        }
    } else {
        co.skip(gate, "mirror");
    }
    // category / multicategory / date only
    for a in [
        "tickson",
        "showdividers",
        "dividercolor",
        "dividerwidth",
        "rangebreaks",
    ] {
        co.skip(gate, a);
    }

    // ---- position_defaults.js ----
    let position_numeric = co.peek("position").is_some_and(is_numeric);
    let counter = if letter == 'x' { "y" } else { "x" };
    let anchor_attr = enumerated("anchor", if letter == 'x' { ANCHOR_X } else { ANCHOR_Y });
    let anchor = js_str(&co.coerce_with(
        gate,
        &anchor_attr,
        "anchor",
        Some(Value::from(if position_numeric { "free" } else { counter })),
    ));
    if anchor != counter {
        return fail(reason::AXIS_POSITION, co.path("anchor"));
    }
    let side_attr = enumerated("side", if letter == 'x' { SIDE_X } else { SIDE_Y });
    let side_dflt = if letter == 'x' { "bottom" } else { "left" };
    let side = js_str(&co.coerce_with(gate, &side_attr, "side", Some(Value::from(side_dflt))));
    if side != side_dflt {
        return fail(reason::AXIS_POSITION, co.path("side"));
    }
    // read only for free axes
    for a in ["autoshift", "shift", "position"] {
        co.skip(gate, a);
    }
    let automargin = automargin_flags(&co.coerce(gate, "automargin", Some(Value::Bool(false))));
    // No other axis of this letter, so `overlaying` is not coerced.
    if co.peek("overlaying").is_some_and(truthy) {
        return fail(reason::AXIS_POSITION, co.path("overlaying"));
    }
    co.skip(gate, "overlaying");
    let domain = co.coerce(gate, "domain", Some(serde_json::json!([0, 1])));
    let d = domain
        .as_array()
        .map(|a| a.iter().map(num).collect::<Vec<_>>());
    if d.as_deref() != Some(&[0.0, 1.0][..]) {
        return fail(reason::AXIS_DOMAIN, co.path("domain"));
    }
    let pads: [&str; 2] = if letter == 'x' {
        ["domainpad.left", "domainpad.right"]
    } else {
        ["domainpad.top", "domainpad.bottom"]
    };
    for a in pads {
        if num(&co.coerce(gate, a, None)) != 0.0 {
            return fail(reason::AXIS_DOMAIN, co.path(a));
        }
    }
    co.skip(gate, "domainpad");
    let tickmode = tv.mode;
    let layer = js_str(&co.coerce(gate, "layer", None));
    if layer != "above traces" {
        return fail(reason::AXIS_EXTRA, co.path("layer"));
    }

    let standoff = co.coerce(gate, "title.standoff", None);

    // ---- constraints.handleDefaults ----
    for a in [
        "constrain",
        "constraintoward",
        "scaleanchor",
        "scaleratio",
        "matches",
    ] {
        if co.peek(a).is_some() {
            return fail(reason::AXIS_CONSTRAINT, co.path(a));
        }
        co.skip(gate, a);
    }
    // rangeslider (x) and rangeselector (date only).
    if letter == 'x' {
        if let Some(rs) = co.peek("rangeslider") {
            if rs.is_object() && rs.get("visible") != Some(&Value::Bool(false)) {
                return fail(reason::AXIS_EXTRA, co.path("rangeslider"));
            }
        }
    }
    co.skip(gate, "rangeslider");
    co.skip(gate, "rangeselector");

    Ok(Axis {
        letter,
        kind: AxisType::Linear,
        autorange,
        range,
        minallowed: rd.minallowed,
        maxallowed: rd.maxallowed,
        autorangeoptions: rd.options,
        rangemode,
        tickmode,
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
        ticklabeloverflow: tlo,
        title_text,
        title_given,
        title_font,
        title_standoff: standoff.as_f64(),
        color: dflt_color,
        showline,
        linecolor: js_str(&linecolor),
        linewidth: num(&linewidth),
        showgrid,
        gridcolor: js_str(&gridcolor),
        gridwidth: num(&gridwidth),
        zeroline,
        zerolinecolor: js_str(&zerolinecolor),
        zerolinewidth: num(&zerolinewidth),
        automargin,
    })
}

/// `automargin` as a list of flags.
pub(crate) fn automargin_flags(v: &Value) -> Vec<String> {
    match v {
        Value::Bool(true) => ["height", "width", "left", "right", "top", "bottom"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        Value::String(s) => s.split('+').map(str::to_string).collect(),
        _ => Vec::new(),
    }
}

/// `layout.separators` as `[decimal, thousands]`.
fn separators(s: &str) -> [char; 2] {
    let mut it = s.chars();
    let d = it.next().unwrap_or('.');
    let t = it.next().unwrap_or('\0');
    [d, t]
}

fn show_exponent(v: &Value) -> ShowExponent {
    match js_str(v).as_str() {
        "first" => ShowExponent::First,
        "last" => ShowExponent::Last,
        "none" => ShowExponent::None,
        _ => ShowExponent::All,
    }
}

/// Port of src/plots/cartesian/show_dflt.js `getShowAttrDflt` on the input
/// axis: the common value of `showexponent`, `showtickprefix` and
/// `showticksuffix` when the user set them alike (or set one).
fn show_attr_dflt(co: &Co) -> Option<Value> {
    let attrs = ["showexponent", "showtickprefix", "showticksuffix"];
    let set: Vec<&Value> = attrs.iter().filter_map(|a| co.peek(a)).collect();
    // `containerIn[a] !== undefined` also counts a JSON null; plotly.js
    // never sees one there (nestedProperty strips nulls on the way in).
    let first = set.first().copied().cloned();
    if set.len() == 1 || set.iter().all(|v| Some(*v) == first.as_ref()) {
        first
    } else {
        None
    }
}

/// What `tick_value_defaults.js` fills in.
struct TickValues {
    mode: TickMode,
    nticks: Value,
    tick0: f64,
    dtick: f64,
    tickvals: Vec<f64>,
    ticktext: Vec<String>,
}

/// Port of src/plots/cartesian/tick_value_defaults.js for a linear axis;
/// `prefix` is `""` or `"minor."`.
fn tick_values(gate: &mut Gate, co: &Co, prefix: &str) -> Gated<TickValues> {
    // readInput: user value, else the template's.
    let read = |gate: &mut Gate, a: &str| -> Option<Value> {
        let p = format!("{prefix}{a}");
        co.mark_read(gate, &p);
        co.peek(&p).or_else(|| co.peek_template(&p)).cloned()
    };
    let tick0_in = read(gate, "tick0");
    let dtick_in = read(gate, "dtick");
    let tickvals_in = read(gate, "tickvals");
    let overlaying_in = if prefix.is_empty() {
        co.peek("overlaying")
            .or_else(|| co.peek_template("overlaying"))
            .cloned()
    } else {
        co.peek("minor.overlaying").cloned()
    };
    let mode_dflt = if tickvals_in.as_ref().is_some_and(Value::is_array) {
        "array"
    } else if dtick_in.as_ref().is_some_and(truthy) {
        "linear"
    } else if overlaying_in.as_ref().is_some_and(truthy) {
        "sync"
    } else {
        "auto"
    };
    let mode = js_str(&co.coerce(
        gate,
        &format!("{prefix}tickmode"),
        Some(Value::from(mode_dflt)),
    ));
    let mut tv = TickValues {
        mode: TickMode::Auto,
        nticks: Value::from(0),
        tick0: 0.0,
        dtick: 1.0,
        tickvals: Vec::new(),
        ticktext: Vec::new(),
    };
    let skip = |gate: &mut Gate, names: &[&str]| {
        for a in names {
            co.skip(gate, &format!("{prefix}{a}"));
        }
    };
    match mode.as_str() {
        "auto" | "sync" => {
            tv.nticks = co.coerce(gate, &format!("{prefix}nticks"), None);
            skip(gate, &["tick0", "dtick", "tickvals", "ticktext"]);
        }
        "linear" => {
            tv.mode = TickMode::Linear;
            tv.dtick = clean_dtick(dtick_in.as_ref());
            tv.tick0 = match &tick0_in {
                Some(v) if is_numeric(v) => js_to_number(v),
                _ => 0.0,
            };
            skip(gate, &["nticks", "tickvals", "ticktext"]);
        }
        _ => {
            let tickvals = co.coerce(gate, &format!("{prefix}tickvals"), None);
            if let Value::Array(a) = &tickvals {
                tv.mode = TickMode::Array;
                for v in a {
                    if !is_numeric(v) {
                        return fail(
                            reason::UNSUPPORTED_VALUE,
                            co.path(&format!("{prefix}tickvals")),
                        );
                    }
                    tv.tickvals.push(js_to_number(v));
                }
                // plotly.js keys its tick join by label and position, so a
                // repeated tick value is drawn once; not ported (review,
                // week 2).
                let mut seen = tv.tickvals.clone();
                seen.sort_by(f64::total_cmp);
                if seen.windows(2).any(|w| w[0] == w[1]) {
                    return fail(
                        reason::UNSUPPORTED_VALUE,
                        co.path(&format!("{prefix}tickvals")),
                    );
                }
                if prefix.is_empty() {
                    if let Value::Array(t) = co.coerce(gate, "ticktext", None) {
                        // `String(ax.ticktext[i])`: null is "null".
                        tv.ticktext = t
                            .iter()
                            .map(|v| {
                                if v.is_null() {
                                    "null".into()
                                } else {
                                    js_str(v)
                                }
                            })
                            .collect();
                    }
                    for t in &tv.ticktext {
                        check_text(gate, t, || co.path("ticktext"))?;
                    }
                } else {
                    skip(gate, &["ticktext"]);
                }
            } else {
                // `if(tickvals === undefined) cOut.tickmode = 'auto';`
                // (nticks stays unset: 0).
                skip(gate, &["ticktext"]);
            }
            skip(gate, &["nticks", "tick0", "dtick"]);
        }
    }
    Ok(tv)
}

/// Port of src/plots/cartesian/clean_ticks.js `dtick` for a linear axis.
fn clean_dtick(v: Option<&Value>) -> f64 {
    match v {
        Some(d) if truthy(d) && is_numeric(d) => {
            let n = js_to_number(d);
            if n <= 0.0 {
                1.0
            } else {
                n
            }
        }
        _ => 1.0,
    }
}

/// Port of type_defaults.js `setAutoType` with axis_autotype.js `autoType`
/// for scatter traces on the one axis pair: the first trace with data on
/// this axis decides.
fn auto_type(traces: &[TraceOut], letter: char, convert_numeric: bool) -> &'static str {
    for t in traces {
        let (arr, start) = if letter == 'x' {
            (t.x, &t.x0)
        } else {
            (t.y, &t.y0)
        };
        let nonempty = arr.is_some_and(|a| !a.is_empty()) || start.as_ref().is_some_and(truthy);
        if !nonempty {
            continue;
        }
        let values: Vec<Value> = match arr {
            Some(a) => a.clone(),
            None => vec![start.clone().unwrap_or(Value::Null)],
        };
        return auto_type_values(&values, convert_numeric);
    }
    "-"
}

/// Port of axis_autotype.js `autoType` for the values the gate lets
/// through (numbers, numeric strings and nulls), so `moreDates` is always
/// false: each sampled value that is a date is also numeric.
fn auto_type_values(a: &[Value], convert_numeric: bool) -> &'static str {
    if a.is_empty() {
        return "-";
    }
    if category(a, convert_numeric) {
        return "category";
    }
    let linear_ok = a.iter().any(|v| {
        if convert_numeric {
            is_numeric(v)
        } else {
            v.is_number()
        }
    });
    if linear_ok {
        "linear"
    } else {
        "-"
    }
}

/// Port of axis_autotype.js `category` (with `getIncrement`).
fn category(a: &[Value], convert_numeric: bool) -> bool {
    let len = a.len();
    let inc = ((len as f64 - 1.0) / 1000.0).max(1.0);
    let mut nums = 0usize;
    let mut cats = 0usize;
    let mut seen = std::collections::HashSet::new();
    let mut f = 0.0;
    while f < len as f64 {
        let i = js_round(f) as usize;
        let ai = &a[i.min(len - 1)];
        f += inc;
        if !seen.insert(js_str(ai)) {
            continue;
        }
        match ai {
            Value::Bool(_) => cats += 1,
            v if (convert_numeric && is_numeric(v)) || (!convert_numeric && v.is_number()) => {
                nums += 1
            }
            Value::String(_) => cats += 1,
            _ => {}
        }
    }
    cats > nums * 2
}

/// What range_defaults.js leaves on a linear axis.
struct RangeDefaults {
    autorange: AutoRange,
    /// `ax.range` after `cleanRange` (with `limitRange`).
    range: [f64; 2],
    minallowed: Option<f64>,
    maxallowed: Option<f64>,
    options: AutoRangeOptions,
    /// `rangemode`; only coerced when autorange is on (`undefined`, read as
    /// `normal`, otherwise).
    rangemode: RangeMode,
}

/// A range-like value the native route takes: a finite JSON number. `null`
/// and missing are `Ok(None)`; anything else (strings, which plotly.js
/// compares as strings in places, booleans, objects) is refused.
fn range_number(
    gate_path: impl Fn() -> String,
    v: &Value,
    code: &'static str,
) -> Gated<Option<f64>> {
    match v {
        Value::Null => Ok(None),
        Value::Number(n) => match n.as_f64().filter(|x| x.is_finite()) {
            Some(x) => Ok(Some(x)),
            None => fail(code, gate_path()),
        },
        _ => fail(code, format!("{} (not a number)", gate_path())),
    }
}

/// Port of src/plots/cartesian/range_defaults.js (with
/// autorange_options_defaults.js, `getAutorangeDflt` and `cleanRange` from
/// set_convert.js) for a linear axis. `reverseDflt` is false: no trace the
/// native route draws asks for a reversed y axis.
///
/// Everything beyond the week-2 base (`autorange` `true` or `'reversed'`,
/// no `range`) is admitted under the `axis_range` tag. Refused:
/// `insiderange` (it needs inside tick labels), ranges that are not two
/// items, and range values that are not numbers.
fn range_defaults(gate: &mut Gate, co: &Co, letter: char) -> Gated<RangeDefaults> {
    let mut tagged = false;
    let mut tag = |gate: &mut Gate, attr: &str| -> Gated<()> {
        if !tagged {
            tagged = true;
            gate.feature(Tag::AxisRange, &co.path(attr))?;
        }
        Ok(())
    };

    let mut allowed = [None, None];
    for (i, a) in ["minallowed", "maxallowed"].into_iter().enumerate() {
        let v = co.coerce(gate, a, None);
        allowed[i] = range_number(|| co.path(a), &v, reason::AXIS_RANGE_EXPLICIT)?;
        if allowed[i].is_some() {
            tag(gate, a)?;
        }
    }
    let [minallowed, maxallowed] = allowed;

    // `coerce('range')`: an info_array of two `any` items, or undefined.
    let range_v = co.coerce(gate, "range", None);
    let range: Option<[Option<f64>; 2]> = match &range_v {
        Value::Array(a) => {
            tag(gate, "range")?;
            if a.len() != 2 {
                return fail(
                    reason::AXIS_RANGE_EXPLICIT,
                    format!("{} ({} items)", co.path("range"), a.len()),
                );
            }
            Some([
                range_number(|| co.path("range[0]"), &a[0], reason::AXIS_RANGE_EXPLICIT)?,
                range_number(|| co.path("range[1]"), &a[1], reason::AXIS_RANGE_EXPLICIT)?,
            ])
        }
        _ => None,
    };
    if range.is_none() {
        let insiderange = co.coerce(gate, "insiderange", None);
        if truthy(&insiderange) {
            return fail(reason::AXIS_RANGE_EXPLICIT, co.path("insiderange"));
        }
    } else {
        co.skip(gate, "insiderange");
    }

    // getAutorangeDflt: every item is null or a number here, so the range
    // is valid ('nullOk') whenever it is given.
    let autorange_dflt = |r: &Option<[Option<f64>; 2]>| -> Value {
        match r {
            None => Value::Bool(true),
            Some([None, None]) => Value::Bool(true),
            Some([None, Some(_)]) => Value::from("min"),
            Some([Some(_), None]) => Value::from("max"),
            Some([Some(_), Some(_)]) => Value::Bool(false),
        }
    };
    let parse = |v: &Value| -> AutoRange {
        match v {
            Value::Bool(false) => AutoRange::Off,
            Value::String(s) => match s.as_str() {
                "reversed" => AutoRange::Reversed,
                "min" => AutoRange::Min,
                "max" => AutoRange::Max,
                "min reversed" => AutoRange::MinReversed,
                "max reversed" => AutoRange::MaxReversed,
                _ => AutoRange::On,
            },
            _ => AutoRange::On,
        }
    };
    let mut range = range;
    let mut autorange = parse(&co.coerce(gate, "autorange", Some(autorange_dflt(&range))));

    // validate range and set autorange true for invalid partial ranges
    if let Some([r0, r1]) = range {
        let reset = (r0.is_none() && r1.is_none())
            || ((r0.is_none() || r1.is_none())
                && matches!(autorange, AutoRange::Reversed | AutoRange::On))
            || (r0.is_some() && matches!(autorange, AutoRange::Min | AutoRange::MaxReversed))
            || (r1.is_some() && matches!(autorange, AutoRange::Max | AutoRange::MinReversed));
        if reset {
            range = None;
            autorange = AutoRange::On;
        } else {
            // the second coerce reads the same input with the same default
            autorange = parse(&co.coerce(gate, "autorange", Some(autorange_dflt(&range))));
        }
    }
    if !matches!(autorange, AutoRange::On | AutoRange::Reversed) {
        tag(gate, "autorange")?;
    }

    let mut options = AutoRangeOptions::default();
    let rangemode = if autorange != AutoRange::Off {
        // ---- autorange_options_defaults.js ----
        let (min_range, max_range) = match range {
            Some([a, b]) if autorange.is_reversed() => (Some(b), Some(a)),
            Some([a, b]) => (Some(a), Some(b)),
            None => (None, None),
        };
        // `maxRange === null ? minRange : undefined`: null is an item
        // given as null, not a missing range.
        let as_json = |x: Option<f64>| x.map_or(Value::Null, Value::from);
        let min_dflt = (max_range == Some(None)).then(|| as_json(min_range.flatten()));
        let max_dflt = (min_range == Some(None)).then(|| as_json(max_range.flatten()));
        let mut opt = |gate: &mut Gate, attr: &str, dflt: Option<Value>| -> Gated<Option<f64>> {
            let path = format!("autorangeoptions.{attr}");
            if co.peek(&path).is_some_and(Value::is_null) {
                return fail(reason::AXIS_AUTORANGE_MODE, co.path(&path));
            }
            let given = co.peek(&path).is_some() || co.peek_template(&path).is_some();
            let v = co.coerce(gate, &path, dflt);
            let x = range_number(|| co.path(&path), &v, reason::AXIS_AUTORANGE_MODE)?;
            if given {
                tag(gate, &path)?;
            }
            Ok(x)
        };
        options.minallowed = opt(gate, "minallowed", min_dflt)?;
        options.maxallowed = opt(gate, "maxallowed", max_dflt)?;
        if options.minallowed.is_none() {
            options.clipmin = opt(gate, "clipmin", None)?;
        } else {
            co.skip(gate, "autorangeoptions.clipmin");
        }
        if options.maxallowed.is_none() {
            options.clipmax = opt(gate, "clipmax", None)?;
        } else {
            co.skip(gate, "autorangeoptions.clipmax");
        }
        let path = "autorangeoptions.include";
        let include = co.coerce(gate, path, None);
        options.include = match &include {
            Value::Null => Vec::new(),
            Value::Array(a) => a
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    range_number(
                        || format!("{}[{i}]", co.path(path)),
                        v,
                        reason::AXIS_AUTORANGE_MODE,
                    )?
                    .map_or_else(|| fail(reason::AXIS_AUTORANGE_MODE, co.path(path)), Ok)
                })
                .collect::<Gated<Vec<f64>>>()?,
            v => vec![
                range_number(|| co.path(path), v, reason::AXIS_AUTORANGE_MODE)?
                    .map_or_else(|| fail(reason::AXIS_AUTORANGE_MODE, co.path(path)), Ok)?,
            ],
        };
        if !options.include.is_empty() {
            tag(gate, path)?;
        }
        match js_str(&co.coerce(gate, "rangemode", None)).as_str() {
            "tozero" => RangeMode::ToZero,
            "nonnegative" => RangeMode::NonNegative,
            _ => RangeMode::Normal,
        }
    } else {
        co.skip(gate, "autorangeoptions");
        co.skip(gate, "rangemode");
        RangeMode::Normal
    };

    // containerOut.cleanRange(): a range with a missing end takes the
    // default range (autorange fills it in later).
    let cleaned = match range {
        Some([Some(a), Some(b)]) => clean_range([a, b]),
        _ => default_range(letter, rangemode),
    };
    Ok(RangeDefaults {
        autorange,
        range: limit_range(cleaned, minallowed, maxallowed),
        minallowed,
        maxallowed,
        options,
        rangemode,
    })
}
