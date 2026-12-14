//! Cartesian axis defaults for the one x/y pair: ports of
//! src/plots/cartesian `layout_defaults.js`, `type_defaults.js`,
//! `axis_autotype.js`, `axis_defaults.js`, `range_defaults.js`,
//! `autorange_options_defaults.js`, `prefix_suffix_defaults.js`,
//! `show_dflt.js`, `tick_value_defaults.js`, `clean_ticks.js`,
//! `tick_label_defaults.js`, `tick_mark_defaults.js`,
//! `line_grid_defaults.js`, `position_defaults.js` and
//! `category_order_defaults.js`, with the category list that
//! `setCategoryIndex` (set_convert.js) builds during calc.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use serde_json::Value;

use super::layout::Globals;
use super::scatter::category_value_ok;
use super::trace::TraceOut;
use super::{
    check_text, check_title_text, enumerated, fail, js_str, num, truthy, Co, FontDflt, Gate, Gated,
};
use crate::native::coerce::{is_numeric, js_to_number};
use crate::native::color;
use crate::native::convert::{
    category_key, category_position, clean_number, clean_range, default_range, limit_range,
};
use crate::native::dates::{
    check_date_format, clean_date_range, date_tick0, date_time_2ms, dflt_range, is_date_time,
    DateMs, DateTest, ONEDAY, ONEWEEK,
};
use crate::native::jsnum::js_round;
use crate::native::model::{
    AutoRange, AutoRangeOptions, Axis, AxisType, Categories, RangeMode, TickSide,
};
use crate::native::reason;
use crate::native::schema::{Lit, Table};
use crate::native::tags::Tag;
use crate::native::ticks::{
    Dtick, ExponentFormat, MinorLogLabels, ShowExponent, TickFormat, TickMode,
};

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
) -> Gated<(AxisOut, AxisOut, String)> {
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

/// An axis as the defaults pass leaves it, with what the category list
/// still needs (see [`finish_categories`]).
pub(crate) struct AxisOut {
    pub axis: Axis,
    /// `_initialCategories` (category axes).
    initial: InitialCategories,
    /// `tickvals` as given (category axes map them with `d2l_noadd` once
    /// the categories are known).
    tickvals_in: Vec<Value>,
}

impl AxisOut {
    /// Whether `findCategories` reads every trace's array on this axis
    /// (`categoryorder` by category name, on a category axis).
    pub(crate) fn sorted_categories(&self) -> bool {
        self.axis.kind == AxisType::Category
            && matches!(self.initial, InitialCategories::Sorted { .. })
    }
}

/// `categoryorder` as category_order_defaults.js turns it into
/// `_initialCategories`.
enum InitialCategories {
    /// `'trace'`: none.
    Trace,
    /// `'array'`: `categoryarray`.
    Array(Vec<Value>),
    /// `'category ascending'` or `'category descending'`: the values of all
    /// traces on the axis, sorted as strings.
    Sorted { descending: bool },
}

fn axis(
    gate: &mut Gate,
    co: &Co,
    letter: char,
    globals: &Globals,
    bg: &str,
    traces: &[TraceOut],
) -> Gated<AxisOut> {
    let font = &globals.font;

    // ---- type_defaults.js ----
    let autotypenumbers = js_str(&co.coerce(
        gate,
        "autotypenumbers",
        Some(Value::from(globals.autotypenumbers.clone())),
    ));
    let ty = js_str(&co.coerce(gate, "type", None));
    let ty = if ty == "-" {
        let t = auto_type(traces, letter, autotypenumbers != "strict").map_or_else(
            || fail(reason::AXIS_TYPE, format!("{} (autotype)", co.path("type"))),
            Ok,
        )?;
        if t == "-" {
            "linear".to_string()
        } else {
            t.to_string()
        }
    } else {
        ty
    };
    let kind = match ty.as_str() {
        "linear" => AxisType::Linear,
        "category" => {
            gate.feature(Tag::CategoryAxis, &co.path("type"))?;
            AxisType::Category
        }
        "date" => {
            gate.feature(Tag::DateAxis, &co.path("type"))?;
            AxisType::Date
        }
        "log" => {
            gate.feature(Tag::LogAxis, &co.path("type"))?;
            AxisType::Log
        }
        "multicategory" => return fail(reason::CATEGORY_FEATURE, co.path("type")),
        _ => return fail(reason::AXIS_TYPE, format!("{}={ty}", co.path("type"))),
    };
    let is_cat = kind == AxisType::Category;
    let is_date = kind == AxisType::Date;
    let is_log = kind == AxisType::Log;

    // ---- axis_defaults.js ----
    let visible = co.coerce(gate, "visible", Some(Value::Bool(true)));
    if !truthy(&visible) {
        return fail(reason::AXIS_EXTRA, co.path("visible"));
    }
    // date only: the calendars component's handleDefaults (dflt
    // layout.calendar), then ticklabelmode.
    if is_date {
        let cal = js_str(&co.coerce(
            gate,
            "calendar",
            Some(Value::from(globals.calendar.clone())),
        ));
        if cal != "gregorian" {
            return fail(reason::DATE_FEATURE, co.path("calendar"));
        }
        if js_str(&co.coerce(gate, "ticklabelmode", None)) == "period" {
            return fail(reason::DATE_FEATURE, co.path("ticklabelmode"));
        }
    } else {
        co.skip(gate, "ticklabelmode");
        co.skip(gate, "calendar");
    }
    // date and linear only
    if is_cat {
        co.skip(gate, "ticklabelindex");
    } else {
        let tli = co.coerce(gate, "ticklabelindex", None);
        if !tli.is_null() {
            return fail(reason::TICK_LABEL_STYLE, co.path("ticklabelindex"));
        }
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
        Some(Value::from(if is_cat { "allow" } else { "hide past div" })),
    ));
    // 'allow' (the category default) hides nothing; 'hide past domain'
    // goes with inside labels.
    if !(tlo == "hide past div" || (is_cat && tlo == "allow")) {
        return fail(reason::TICK_LABEL_STYLE, co.path("ticklabeloverflow"));
    }

    // ---- range_defaults.js ----
    let rd = range_defaults(gate, co, letter, kind)?;
    let (autorange, range, rangemode) = (rd.autorange, rd.range, rd.rangemode);

    // ---- category_order_defaults.js ----
    let initial = if is_cat {
        category_order(gate, co, traces, letter)?
    } else {
        co.skip(gate, "categoryorder");
        co.skip(gate, "categoryarray");
        InitialCategories::Trace
    };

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
    let tv = tick_values(gate, co, "", kind)?;
    // ---- minor (Template.newContainer(containerOut, 'minor')) ----
    let minor = tick_values(gate, co, "minor.", kind)?;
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
    let mut tickformat = String::new();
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
        // `axType !== 'log'`: not coerced on log axes
        if is_log {
            co.skip(gate, "ticklabelstep");
        } else if num(&co.coerce(gate, "ticklabelstep", None)) != 1.0 {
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
        if is_date {
            tickformat = date_format(gate, co)?;
        } else if is_cat {
            // `if(axType !== 'category')`: no number formatting.
            for a in [
                "tickformat",
                "tickformatstops",
                "showexponent",
                "exponentformat",
                "minexponent",
                "separatethousands",
            ] {
                co.skip(gate, a);
            }
        } else {
            number_format(gate, co, &mut format, show_dflt.clone())?;
        }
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
    // `if(!options.noMinorloglabels && axType === 'log')`, inside
    // `if(showTickLabels)`
    let minorloglabels = if showticklabels && is_log {
        match js_str(&co.coerce(gate, "minorloglabels", None)).as_str() {
            "complete" => MinorLogLabels::Complete,
            "none" => MinorLogLabels::None,
            _ => MinorLogLabels::SmallDigits,
        }
    } else {
        co.skip(gate, "minorloglabels");
        MinorLogLabels::SmallDigits
    };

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
    let (gridcolor, gc_g) = co.coerce2(gate, "gridcolor", Some(Value::from(grid_dflt)));
    let (gridwidth, gw_g) = co.coerce2(gate, "gridwidth", None);
    let (griddash, gd_g) = co.coerce2(gate, "griddash", None);
    // `showGrid: !noGrids[axName]`: false on the position axis of a bar
    // trace (layout_defaults.js, `traceIs(trace, 'oriented')`).
    let show_grid_dflt = !traces.iter().any(|t| t.position_axis == Some(letter));
    let showgrid = truthy(&co.coerce(
        gate,
        "showgrid",
        Some(Value::Bool(
            show_grid_dflt
                || (gc_g && truthy(&gridcolor))
                || (gw_g && truthy(&gridwidth))
                || (gd_g && truthy(&griddash)),
        )),
    ));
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
    let (zerolinecolor, zlc_g) =
        co.coerce2(gate, "zerolinecolor", Some(Value::from(dflt_color.clone())));
    let (zerolinewidth, zlw_g) = co.coerce2(gate, "zerolinewidth", None);
    let zeroline = truthy(&co.coerce(
        gate,
        "zeroline",
        Some(Value::Bool(
            show_grid_dflt
                || (zlc_g && truthy(&zerolinecolor))
                || (zlw_g && truthy(&zerolinewidth)),
        )),
    ));
    // shouldShowZeroLine draws zero lines on linear axes only.
    if zeroline && kind == AxisType::Linear && js_str(&zl_layer) != "below traces" {
        return fail(reason::AXIS_EXTRA, co.path("zerolinelayer"));
    }

    if showline || ticks != TickSide::None {
        if truthy(&co.coerce(gate, "mirror", None)) {
            return fail(reason::AXIS_POSITION, co.path("mirror"));
        }
    } else {
        co.skip(gate, "mirror");
    }
    // tickson: category axes with ticks or grid lines.
    if is_cat && (ticks != TickSide::None || showgrid) {
        if js_str(&co.coerce(gate, "tickson", None)) == "boundaries" {
            return fail(reason::CATEGORY_FEATURE, co.path("tickson"));
        }
    } else {
        co.skip(gate, "tickson");
    }
    // multicategory only
    for a in ["showdividers", "dividercolor", "dividerwidth"] {
        co.skip(gate, a);
    }
    // date only: rangebreaks (any item, enabled or not, is refused).
    if is_date {
        let given = co
            .peek("rangebreaks")
            .or_else(|| co.peek_template("rangebreaks"));
        if let Some(Value::Array(a)) = given {
            if !a.is_empty() {
                return fail(reason::DATE_FEATURE, co.path("rangebreaks"));
            }
        }
    }
    co.skip(gate, "rangebreaks");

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
    // range_selector/defaults.js runs on date x axes; its `visible`
    // defaults to having buttons. Any range selector not hidden is refused.
    if letter == 'x' && is_date {
        if let Some(rs) = co.peek("rangeselector") {
            if rs.is_object() && rs.get("visible") != Some(&Value::Bool(false)) {
                return fail(reason::DATE_FEATURE, co.path("rangeselector"));
            }
        }
    }
    co.skip(gate, "rangeslider");
    co.skip(gate, "rangeselector");

    let tickvals_in = tv.tickvals_in;
    let axis = Axis {
        letter,
        kind,
        categories: Categories::default(),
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
        dtick_months: tv.dtick_months,
        dtick_log: tv.dtick_log,
        minorloglabels,
        tickformat,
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
        min_dtick: None,
    };
    Ok(AxisOut {
        axis,
        initial,
        tickvals_in,
    })
}

/// The number-label part of tick_label_defaults.js (`tickformat`,
/// `tickformatstops`, `showexponent`, `exponentformat`, `minexponent`,
/// `separatethousands`), read on axes other than category ones.
pub(super) fn number_format(
    gate: &mut Gate,
    co: &Co,
    format: &mut TickFormat,
    show_dflt: Option<Value>,
) -> Gated<()> {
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
    format.showexponent = show_exponent(&co.coerce(gate, "showexponent", show_dflt));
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
    Ok(())
}

/// The date-label part of tick_label_defaults.js: `tickformat` and
/// `tickformatstops` (date axes read no `showexponent`, `exponentformat`,
/// `minexponent` or `separatethousands`). A `tickformat` outside the
/// ported subset of d3-time-format ([`check_date_format`]) and any
/// `tickformatstops` item are refused.
fn date_format(gate: &mut Gate, co: &Co) -> Gated<String> {
    let tickformat = js_str(&co.coerce(gate, "tickformat", None));
    if let Err(why) = check_date_format(&tickformat) {
        return fail(
            reason::DATE_FEATURE,
            format!("{} ({why})", co.path("tickformat")),
        );
    }
    // the format's literal text is drawn as the label
    check_text(gate, &tickformat, || co.path("tickformat"))?;
    co.mark_read(gate, "tickformatstops");
    if let Some(Value::Array(a)) = co.peek("tickformatstops") {
        if !a.is_empty() {
            return fail(reason::DATE_FEATURE, co.path("tickformatstops"));
        }
    }
    for a in [
        "showexponent",
        "exponentformat",
        "minexponent",
        "separatethousands",
    ] {
        co.skip(gate, a);
    }
    Ok(tickformat)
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
pub(super) fn separators(s: &str) -> [char; 2] {
    let mut it = s.chars();
    let d = it.next().unwrap_or('.');
    let t = it.next().unwrap_or('\0');
    [d, t]
}

pub(super) fn show_exponent(v: &Value) -> ShowExponent {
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
pub(super) fn show_attr_dflt(co: &Co) -> Option<Value> {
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
pub(super) struct TickValues {
    pub(super) mode: TickMode,
    pub(super) nticks: Value,
    pub(super) tick0: f64,
    pub(super) dtick: f64,
    /// Date axes: `dtick` `'M<n>'` as `n`.
    dtick_months: Option<f64>,
    dtick_log: Option<Dtick>,
    /// Linear axes: the values. Category axes: filled in by
    /// [`finish_categories`] from `tickvals_in`.
    pub(super) tickvals: Vec<f64>,
    /// `tickvals` as given (strings and numbers), category axes only.
    tickvals_in: Vec<Value>,
    pub(super) ticktext: Vec<String>,
}

/// Port of src/plots/cartesian/tick_value_defaults.js for a linear,
/// date or category axis; `prefix` is `""` or `"minor."`.
pub(super) fn tick_values(
    gate: &mut Gate,
    co: &Co,
    prefix: &str,
    kind: AxisType,
) -> Gated<TickValues> {
    let is_cat = kind == AxisType::Category;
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
    } else if overlaying_in.as_ref().is_some_and(truthy) && !is_cat {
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
        dtick_months: None,
        dtick_log: None,
        tickvals: Vec::new(),
        tickvals_in: Vec::new(),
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
        "linear" if kind == AxisType::Date => {
            tv.mode = TickMode::Linear;
            match clean_dtick_date(dtick_in.as_ref()) {
                DateDtickIn::Ms(d) => tv.dtick = d,
                DateDtickIn::Months(n) => {
                    tv.dtick = f64::NAN;
                    tv.dtick_months = Some(n);
                }
            }
            // `dateTick0(calendar, dtick % ONEWEEK === 0 ? 1 : 0)`: a
            // month dtick gives NaN, so Saturday 2000-01-01.
            let sunday = tv.dtick_months.is_none() && tv.dtick % ONEWEEK == 0.0;
            let dflt = date_tick0(u32::from(sunday));
            let path = || co.path(&format!("{prefix}tick0"));
            tv.tick0 = clean_date(tick0_in.as_ref(), dflt, path)?;
            skip(gate, &["nticks", "tickvals", "ticktext"]);
        }
        "linear" if kind == AxisType::Log => {
            tv.mode = TickMode::Linear;
            let path = || co.path(&format!("{prefix}dtick"));
            match clean_dtick_log(dtick_in.as_ref(), path)? {
                Dtick::Num(d) => {
                    tv.dtick = d;
                    tv.tick0 = match &tick0_in {
                        Some(v) if is_numeric(v) => js_to_number(v),
                        _ => 0.0,
                    };
                }
                d => {
                    tv.dtick = f64::NAN;
                    tv.dtick_log = Some(d);
                    // `D1` and `D2` ignore tick0 (undefined, then 0 in
                    // prepTicks); `'L<f>'` keeps a numeric one
                    tv.tick0 = match (&tick0_in, d) {
                        (Some(v), Dtick::Log(_)) if is_numeric(v) => js_to_number(v),
                        _ => 0.0,
                    };
                }
            }
            skip(gate, &["nticks", "tickvals", "ticktext"]);
        }
        "linear" => {
            tv.mode = TickMode::Linear;
            tv.dtick = clean_dtick(dtick_in.as_ref(), kind);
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
                let path = || co.path(&format!("{prefix}tickvals"));
                // phase-4 review, R5
                if a.len() > super::MAX_TICKVALS {
                    return fail(
                        reason::WORK_LIMIT,
                        format!(
                            "{}: {} values (most {})",
                            path(),
                            a.len(),
                            super::MAX_TICKVALS
                        ),
                    );
                }
                for v in a {
                    if is_cat {
                        // d2l_noadd: a category name or a number.
                        let ok = is_numeric(v) || (v.is_string() && category_value_ok(v));
                        if !ok {
                            return fail(reason::UNSUPPORTED_VALUE, path());
                        }
                        tv.tickvals_in.push(v.clone());
                    } else if kind == AxisType::Date {
                        // d2l = dt2ms: a date string, or BADNUM (skipped)
                        // for null and other strings. Numbers are read as
                        // local ms; refused with the other date features.
                        let x = match v {
                            Value::Null => f64::NAN,
                            Value::String(_) => match date_time_2ms(v) {
                                DateMs::Ms(x) => x,
                                DateMs::Bad => f64::NAN,
                                DateMs::Unsure => return fail(reason::DATE_FEATURE, path()),
                            },
                            _ => return fail(reason::DATE_FEATURE, path()),
                        };
                        tv.tickvals.push(x);
                    } else {
                        if !is_numeric(v) {
                            return fail(reason::UNSUPPORTED_VALUE, path());
                        }
                        tv.tickvals.push(js_to_number(v));
                    }
                }
                if !is_cat && has_repeats(&tv.tickvals) {
                    return fail(reason::UNSUPPORTED_VALUE, path());
                }
                if prefix.is_empty() {
                    if let Value::Array(t) = co.coerce(gate, "ticktext", None) {
                        if t.len() > super::MAX_TICKVALS {
                            return fail(
                                reason::WORK_LIMIT,
                                format!(
                                    "{}: {} values (most {})",
                                    co.path("ticktext"),
                                    t.len(),
                                    super::MAX_TICKVALS
                                ),
                            );
                        }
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

/// plotly.js keys its tick join by label and position, so a repeated tick
/// value is drawn once; not ported (review, phase 2): repeats are refused.
fn has_repeats(vals: &[f64]) -> bool {
    let mut seen: Vec<f64> = vals.iter().copied().filter(|v| !v.is_nan()).collect();
    seen.sort_by(f64::total_cmp);
    seen.windows(2).any(|w| w[0] == w[1])
}

/// `dtick` on a date axis as clean_ticks.js leaves it.
enum DateDtickIn {
    /// A number of ms (at least 0.1).
    Ms(f64),
    /// `'M<n>'`: every `n` months (a positive integer).
    Months(f64),
}

/// Port of src/plots/cartesian/clean_ticks.js `dtick` for a date axis:
/// a positive number (at least 0.1 ms) or `'M<n>'` with `n` a positive
/// integer; anything else is one day.
fn clean_dtick_date(v: Option<&Value>) -> DateDtickIn {
    let Some(d) = v.filter(|d| truthy(d)) else {
        return DateDtickIn::Ms(ONEDAY);
    };
    if is_numeric(d) {
        let n = js_to_number(d);
        return if n <= 0.0 {
            DateDtickIn::Ms(ONEDAY)
        } else {
            DateDtickIn::Ms(n.max(0.1))
        };
    }
    if let Value::String(s) = d {
        let mut chars = s.chars();
        if chars.next() == Some('M') {
            let rest = Value::String(chars.as_str().to_string());
            let n = if is_numeric(&rest) {
                js_to_number(&rest)
            } else {
                0.0
            };
            if n > 0.0 && n == js_round(n) {
                return DateDtickIn::Months(n);
            }
        }
    }
    DateDtickIn::Ms(ONEDAY)
}

/// Port of lib/dates.js `cleanDate(v, dflt)` (gregorian) as clean_ticks.js
/// uses it for `tick0`, in ms: a date string is kept, anything else that
/// is not a date gives `dflt`. Numbers (read as local ms) and two-digit
/// years are refused.
fn clean_date(v: Option<&Value>, dflt: f64, path: impl Fn() -> String) -> Gated<f64> {
    match v {
        None => Ok(dflt),
        Some(Value::Number(_)) => fail(reason::DATE_FEATURE, path()),
        Some(v) => match date_time_2ms(v) {
            DateMs::Ms(x) => Ok(x),
            DateMs::Bad => Ok(dflt),
            DateMs::Unsure => fail(reason::DATE_FEATURE, path()),
        },
    }
}

/// Port of src/plots/cartesian/clean_ticks.js `dtick` for a linear or
/// category axis.
fn clean_dtick(v: Option<&Value>, kind: AxisType) -> f64 {
    match v {
        Some(d) if truthy(d) && is_numeric(d) => {
            let n = js_to_number(d);
            if n <= 0.0 {
                1.0
            } else if kind == AxisType::Category {
                js_round(n).max(1.0)
            } else {
                n
            }
        }
        _ => 1.0,
    }
}

/// Port of src/plots/cartesian/clean_ticks.js `dtick` for a log axis: a
/// positive number of decades, `'L<f>'` with `f > 0`, `'D1'` or `'D2'`;
/// anything else is 1. String forms that JavaScript would keep but print
/// differently from the number they hold (`'L2.50'`, `'D1.0'`) are refused:
/// plotly.js compares `dtick === 'D1'` later and keeps the string as given.
fn clean_dtick_log(v: Option<&Value>, path: impl Fn() -> String) -> Gated<Dtick> {
    let Some(d) = v.filter(|d| truthy(d)) else {
        return Ok(Dtick::Num(1.0));
    };
    if is_numeric(d) {
        let n = js_to_number(d);
        return Ok(Dtick::Num(if n <= 0.0 { 1.0 } else { n }));
    }
    let Value::String(s) = d else {
        return Ok(Dtick::Num(1.0));
    };
    let mut chars = s.chars();
    let prefix = chars.next();
    let rest = Value::String(chars.as_str().to_string());
    let n = if is_numeric(&rest) {
        js_to_number(&rest)
    } else {
        0.0
    };
    let out = match prefix {
        Some('L') if n > 0.0 => Dtick::Log(n),
        Some('D') if n == 1.0 => Dtick::D1,
        Some('D') if n == 2.0 => Dtick::D2,
        _ => return Ok(Dtick::Num(1.0)),
    };
    if out.js() != *s {
        return fail(reason::UNSUPPORTED_VALUE, path());
    }
    Ok(out)
}

/// Port of type_defaults.js `setAutoType` with axis_autotype.js `autoType`
/// for scatter traces on the one axis pair: the first trace with data on
/// this axis decides. `None` when a sampled value might or might not be a
/// date (see [`DateTest::Unsure`]).
fn auto_type(traces: &[TraceOut], letter: char, convert_numeric: bool) -> Option<&'static str> {
    // getFirstNonEmptyTrace: a box without position coordinates counts
    // as non-empty
    match traces.iter().find_map(|t| {
        if t.box_without_position(letter) {
            Some((t, Vec::new()))
        } else {
            t.autotype_sample(letter).map(|v| (t, v))
        }
    }) {
        // "first check for histograms, as the count direction should
        // always default to a linear axis"
        Some((t, _)) if t.hist_size_axis == Some(letter) => Some("linear"),
        // "check all boxes on this x axis to see if they're dates,
        // numbers, or categories": each box trace's first position, else
        // its name
        Some((t, _)) if t.box_without_position(letter) => {
            let positions: Vec<Value> = traces
                .iter()
                .filter(|b| b.box_pos.is_some())
                .map(|b| match b.coords(letter) {
                    Some(a) => a.first().cloned().unwrap_or(Value::Null),
                    None => Value::String(b.box_name.clone()),
                })
                .collect();
            auto_type_values(&positions, convert_numeric)
        }
        Some((_, values)) => auto_type_values(&values, convert_numeric),
        None => Some("-"),
    }
}

/// Port of axis_autotype.js `autoType` (gregorian calendar, scatter
/// traces: multicategory allowed).
fn auto_type_values(a: &[Value], convert_numeric: bool) -> Option<&'static str> {
    if a.is_empty() {
        return Some("-");
    }
    if a.len() > 1 && a[0].is_array() && a[1].is_array() {
        return Some("multicategory");
    }
    if more_dates(a)? {
        return Some("date");
    }
    if category(a, convert_numeric) {
        return Some("category");
    }
    let linear_ok = a.iter().any(|v| {
        if convert_numeric {
            is_numeric(v)
        } else {
            v.is_number()
        }
    });
    Some(if linear_ok { "linear" } else { "-" })
}

/// The indices `autoType` samples (`getIncrement`: at most 1000 evenly
/// spaced), each distinct `String(value)` once.
fn sampled_distinct(a: &[Value]) -> Vec<&Value> {
    let len = a.len();
    let inc = ((len as f64 - 1.0) / 1000.0).max(1.0);
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut f = 0.0;
    while f < len as f64 {
        let i = js_round(f) as usize;
        f += inc;
        let ai = &a[i.min(len - 1)];
        let stri = if ai.is_null() {
            "null".to_string()
        } else {
            js_str(ai)
        };
        if seen.insert(stri) {
            out.push(ai);
        }
    }
    out
}

/// Port of axis_autotype.js `moreDates`; `None` when a value is
/// [`DateTest::Unsure`].
fn more_dates(a: &[Value]) -> Option<bool> {
    let (mut dats, mut nums) = (0usize, 0usize);
    for ai in sampled_distinct(a) {
        match is_date_time(ai) {
            DateTest::Yes => dats += 1,
            DateTest::No => {}
            DateTest::Unsure => return None,
        }
        if is_numeric(ai) {
            nums += 1;
        }
    }
    Some(dats > nums * 2)
}

/// Port of axis_autotype.js `category`: numbers counted by `cleanNumber`
/// (`"$5"` is a number) unless `autotypenumbers` is `'strict'`.
fn category(a: &[Value], convert_numeric: bool) -> bool {
    let (mut nums, mut cats) = (0usize, 0usize);
    for ai in sampled_distinct(a) {
        match ai {
            Value::Bool(_) => cats += 1,
            v if (convert_numeric && clean_number(v).is_some())
                || (!convert_numeric && v.is_number()) =>
            {
                nums += 1
            }
            Value::String(_) => cats += 1,
            _ => {}
        }
    }
    cats > nums * 2
}

/// Port of src/plots/cartesian/category_order_defaults.js for the one axis
/// pair. Orders by value (`total ascending`, `mean descending`, ...) are
/// refused.
fn category_order(
    gate: &mut Gate,
    co: &Co,
    traces: &[TraceOut],
    letter: char,
) -> Gated<InitialCategories> {
    let array_in = co.peek("categoryarray");
    let valid_array = matches!(array_in, Some(Value::Array(a)) if !a.is_empty());
    let order_dflt = valid_array.then(|| Value::from("array"));
    let mut order = js_str(&co.coerce(gate, "categoryorder", order_dflt));
    let array = if order == "array" {
        co.coerce(gate, "categoryarray", None)
    } else {
        co.skip(gate, "categoryarray");
        Value::Null
    };
    if !valid_array && order == "array" {
        order = "trace".into();
    }
    Ok(match order.as_str() {
        "trace" => InitialCategories::Trace,
        "array" => {
            let Value::Array(a) = array else {
                unreachable!("a valid categoryarray is an array");
            };
            if let Some(i) = a.iter().position(|v| !category_value_ok(v)) {
                return fail(
                    reason::CATEGORY_FEATURE,
                    format!("{}[{i}]", co.path("categoryarray")),
                );
            }
            InitialCategories::Array(a)
        }
        "category ascending" | "category descending" => {
            // findCategories reads `trace[letter].length` of every trace
            // on the axis; one without the array makes plotly.js throw.
            // Every trace is on the axis (an invisible one too, with no
            // array at all).
            for t in traces {
                let arr = t.coords(letter);
                if arr.is_none() {
                    return fail(
                        reason::CATEGORY_FEATURE,
                        format!(
                            "{} (data[{}] has no {letter})",
                            co.path("categoryorder"),
                            t.index
                        ),
                    );
                }
            }
            InitialCategories::Sorted {
                descending: order == "category descending",
            }
        }
        _ => return fail(reason::CATEGORY_FEATURE, co.path("categoryorder")),
    })
}

/// JavaScript's default `Array.prototype.sort` order for strings: by UTF-16
/// code units.
fn js_string_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// Fills in the category list of a category axis as plotly.js has it after
/// calc, and maps its `tickvals` (`d2l_noadd`).
///
/// `clearCalc` starts the list from `_initialCategories`; calc then runs
/// `makeCalcdata` (`setCategoryIndex` per value) for the traces in `feed`
/// (positions in `traces`, see `histogram::category_feed`): each trace
/// with `visible: true` and points, in data order, and for a histogram
/// the positions of its bin group, legend-only members included. Other
/// `legendonly` traces add nothing there, but their values count for the
/// sorted orders, as do those of traces with no points (`findCategories`
/// reads every trace on the axis).
pub(crate) fn finish_categories(
    gate: &mut Gate,
    out: &mut AxisOut,
    traces: &[TraceOut],
    feed: &[usize],
    path: &str,
) -> Gated<()> {
    let ax = &mut out.axis;
    if ax.kind != AxisType::Category {
        return Ok(());
    }
    let letter = ax.letter;
    let mut cats = Categories::default();
    match &out.initial {
        InitialCategories::Trace => {}
        InitialCategories::Array(a) => {
            for v in a {
                if let Some(k) = category_key(v) {
                    cats.set(&k);
                }
            }
        }
        InitialCategories::Sorted { descending } => {
            // `lookup[v] = 1` then `Object.keys(lookup).sort()`.
            let mut keys: Vec<String> = Vec::new();
            let mut seen = std::collections::HashSet::new();
            for t in traces {
                let arr = t.coords(letter);
                for v in arr.into_iter().flatten() {
                    if let Some(k) = category_key(v) {
                        if seen.insert(k.clone()) {
                            keys.push(k);
                        }
                    }
                }
            }
            keys.sort_by(|a, b| js_string_cmp(a, b));
            if *descending {
                keys.reverse();
            }
            for k in &keys {
                cats.set(k);
            }
        }
    }
    for &i in feed {
        let Some(s) = traces[i].drawn.as_ref() else {
            continue;
        };
        let (cx, cy) = s.columns();
        let col = if letter == 'x' { cx } else { cy };
        if let crate::native::model::Column::Values(a) = col {
            for v in a.iter().take(s.len()) {
                if let Some(k) = category_key(v) {
                    cats.set(&k);
                }
            }
        }
    }
    // Category names become tick labels, which plotly.js draws as rich
    // text: the same checks as any other shown text (length, characters,
    // markup), and the `rich_text` tag when a name has markup or entities.
    for (i, name) in cats.names.iter().enumerate() {
        check_text(gate, name, || format!("{path} category {i}"))?;
    }
    ax.categories = cats;
    if ax.tickmode == TickMode::Array {
        ax.tickvals = out
            .tickvals_in
            .iter()
            .map(|v| category_position(ax, v).unwrap_or(f64::NAN))
            .collect();
        if has_repeats(&ax.tickvals) {
            return fail(reason::UNSUPPORTED_VALUE, format!("{path}.tickvals"));
        }
    }
    Ok(())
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
/// Everything beyond the phase-2 base (`autorange` `true` or `'reversed'`,
/// no `range`) is admitted under the `axis_range` tag. Refused:
/// `insiderange` (it needs inside tick labels), ranges that are not two
/// items, and range values that are not numbers. On a date axis the range
/// items are date strings (kept in ms); `minallowed`, `maxallowed`,
/// `autorangeoptions` and the partial autorange modes are refused there.
/// On a category axis `minallowed`, `maxallowed` and `autorangeoptions` are
/// refused: plotly.js reads them through `ax.d2l`, which there adds the
/// values as new categories.
fn range_defaults(gate: &mut Gate, co: &Co, letter: char, kind: AxisType) -> Gated<RangeDefaults> {
    let mut tagged = false;
    let mut tag = |gate: &mut Gate, attr: &str| -> Gated<()> {
        if !tagged {
            tagged = true;
            gate.feature(Tag::AxisRange, &co.path(attr))?;
        }
        Ok(())
    };

    let is_date = kind == AxisType::Date;
    let is_cat = kind == AxisType::Category;
    let is_log = kind == AxisType::Log;
    // A range item: a number, or on a date axis a date string (in ms).
    let item = |path: &dyn Fn() -> String, v: &Value, code: &'static str| -> Gated<Option<f64>> {
        if !is_date {
            return range_number(path, v, code);
        }
        match v {
            Value::Null => Ok(None),
            Value::String(_) => match date_time_2ms(v) {
                DateMs::Ms(x) => Ok(Some(x)),
                _ => fail(reason::DATE_FEATURE, format!("{} (not a date)", path())),
            },
            // numbers are read as local ms
            _ => fail(reason::DATE_FEATURE, path()),
        }
    };

    let mut allowed = [None, None];
    for (i, a) in ["minallowed", "maxallowed"].into_iter().enumerate() {
        let v = co.coerce(gate, a, None);
        if is_date && !v.is_null() {
            return fail(reason::DATE_FEATURE, co.path(a));
        }
        if is_cat && !v.is_null() {
            return fail(reason::CATEGORY_FEATURE, co.path(a));
        }
        // limitRange on a log axis: not ported
        if is_log && !v.is_null() {
            return fail(reason::AXIS_RANGE_EXPLICIT, co.path(a));
        }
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
                item(&|| co.path("range[0]"), &a[0], reason::AXIS_RANGE_EXPLICIT)?,
                item(&|| co.path("range[1]"), &a[1], reason::AXIS_RANGE_EXPLICIT)?,
            ])
        }
        _ => None,
    };
    // `if(!options.noInsiderange && axType !== 'log')`
    if range.is_none() && !is_log {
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
        if is_date && autorange != AutoRange::Off {
            return fail(reason::DATE_FEATURE, co.path("autorange"));
        }
        // partial autorange on a log axis: not ported
        if is_log && autorange != AutoRange::Off {
            return fail(reason::AXIS_AUTORANGE_MODE, co.path("autorange"));
        }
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
            if is_date && given {
                return fail(reason::DATE_FEATURE, co.path(&path));
            }
            if is_cat && given {
                return fail(reason::CATEGORY_FEATURE, co.path(&path));
            }
            // read through `ax.d2l` (toLog) on a log axis: not ported
            if is_log && given {
                return fail(reason::AXIS_AUTORANGE_MODE, co.path(&path));
            }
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
            if is_date {
                return fail(reason::DATE_FEATURE, co.path(path));
            }
            if is_log {
                return fail(reason::AXIS_AUTORANGE_MODE, co.path(path));
            }
            if is_cat {
                return fail(reason::CATEGORY_FEATURE, co.path(path));
            }
            tag(gate, path)?;
        }
        // `if(axType === 'linear' || axType === '-') coerce('rangemode');`
        if kind == AxisType::Linear {
            match js_str(&co.coerce(gate, "rangemode", None)).as_str() {
                "tozero" => RangeMode::ToZero,
                "nonnegative" => RangeMode::NonNegative,
                _ => RangeMode::Normal,
            }
        } else {
            co.skip(gate, "rangemode");
            RangeMode::Normal
        }
    } else {
        co.skip(gate, "autorangeoptions");
        co.skip(gate, "rangemode");
        RangeMode::Normal
    };

    // containerOut.cleanRange(): a range with a missing end takes the
    // default range (autorange fills it in later).
    let cleaned = match range {
        Some([Some(a), Some(b)]) if is_date => clean_date_range([a, b]),
        Some([Some(a), Some(b)]) => clean_range([a, b]),
        _ if is_date => dflt_range(),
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
