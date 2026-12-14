//! The native defaults against plotly.js: every figure in
//! `tests/figures/native` goes through [`supply`], and the result is
//! compared field by field with the `_fullLayout` / `_fullData` values that
//! plotly.js produced for the same figure (`tests/goldens/<name>.json`,
//! written by `tools/make_goldens.py` from the fallback route's inspect
//! dump). Figures the gate turns away are listed in `EXPECTED_INELIGIBLE`
//! with their reason, so a change in the gate shows up here too.

use std::path::PathBuf;

use serde_json::{json, Value};

use super::{Co, Gate, MAX_POINTS, MAX_TEXT_CHARS};
use crate::native::model::{
    Axis, AxisType, Bar, BarMode, BoxMean, BoxPoints, BoxTrace, CurrentBin, Font, FullFigure,
    HistFunc, HistNorm, Histogram, Legend, MarkerSize, Orientation, PerPoint, QuartileMethod,
    Scatter, TickSide, Trace,
};
use crate::native::reason;
use crate::native::schema::Table;
use crate::native::supply_defaults as supply;
use crate::native::ticks::{ExponentFormat, ShowExponent, TickMode};

/// Figures of the native set the gate rejects today, with the reason code.
/// (none since rich text landed in phase 3).
const EXPECTED_INELIGIBLE: &[(&str, &str)] = &[];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn load(p: PathBuf) -> Value {
    let s = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    serde_json::from_str(&s).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// Collects mismatches as `name: path: native != plotly.js`.
struct Diff<'a> {
    name: &'a str,
    out: &'a mut Vec<String>,
}

impl Diff<'_> {
    fn eq(&mut self, path: &str, native: Value, golden: Option<&Value>) {
        let golden = golden.cloned().unwrap_or(Value::Null);
        if !same(&native, &golden) {
            self.out.push(format!(
                "{}: {path}: native {native} != plotly.js {golden}",
                self.name
            ));
        }
    }

    fn font(&mut self, path: &str, f: &Font, g: Option<&Value>) {
        let g = g.cloned().unwrap_or(Value::Null);
        self.eq(&format!("{path}.family"), json!(f.family), g.get("family"));
        self.eq(&format!("{path}.size"), json!(f.size), g.get("size"));
        self.eq(&format!("{path}.color"), json!(f.color), g.get("color"));
        self.eq(&format!("{path}.weight"), json!(f.weight), g.get("weight"));
        self.eq(&format!("{path}.style"), json!(f.style), g.get("style"));
    }
}

/// Numbers compare as numbers (12 == 12.0); weights compare as text
/// (`"700"` == 700).
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::String(s), Value::Number(n)) | (Value::Number(n), Value::String(s)) => {
            n.as_f64().map(|v| v.to_string()) == Some(s.clone())
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q))
        }
        _ => a == b,
    }
}

fn no_placeholder(v: Option<&Value>, placeholder: &str) -> Value {
    match v {
        Some(Value::String(s)) if s == placeholder => json!(""),
        Some(v) => v.clone(),
        None => json!(""),
    }
}

fn compare(name: &str, f: &FullFigure, g: &Value, out: &mut Vec<String>) {
    let mut d = Diff { name, out };
    let gf = &g["figure"];
    d.eq("width", json!(f.width), gf.get("width"));
    d.eq("height", json!(f.height), gf.get("height"));
    d.font("font", &f.font, gf.get("font"));
    d.eq(
        "paper_bgcolor",
        json!(f.paper_bgcolor),
        gf.get("paper_bgcolor"),
    );
    d.eq(
        "plot_bgcolor",
        json!(f.plot_bgcolor),
        gf.get("plot_bgcolor"),
    );
    d.eq("separators", json!(f.separators), gf.get("separators"));
    d.eq("showlegend", json!(f.showlegend), gf.get("showlegend"));
    for (k, v) in [
        ("l", f.margin.l),
        ("r", f.margin.r),
        ("t", f.margin.t),
        ("b", f.margin.b),
    ] {
        d.eq(&format!("margin.{k}"), json!(v), gf["margin"].get(k));
    }
    let gt = &gf["title"];
    d.eq(
        "title.text",
        json!(f.title.text),
        Some(&no_placeholder(
            gt.get("text"),
            super::layout::PLACEHOLDER_PLOT,
        )),
    );
    d.font("title.font", &f.title.font, gt.get("font"));
    d.eq("title.x", json!(f.title.x), gt.get("x"));
    d.eq("title.xanchor", json!(f.title.xanchor), gt.get("xanchor"));
    d.eq("title.yanchor", json!(f.title.yanchor), gt.get("yanchor"));
    d.eq("title.xref", json!(f.title.xref), gt.get("xref"));
    d.eq("title.yref", json!(f.title.yref), gt.get("yref"));
    // `y: 'auto'` stays a string in _fullLayout.
    let gy = gt.get("y").cloned().unwrap_or(Value::Null);
    let ny = f.title.y.map_or(json!("auto"), |y| json!(y));
    d.eq("title.y", ny, Some(&gy));

    axis(&mut d, "xaxis", &f.xaxis, &g["axes"]["x"]);
    axis(&mut d, "yaxis", &f.yaxis, &g["axes"]["y"]);

    match (&f.legend, g.get("legend").filter(|v| !v.is_null())) {
        (Some(l), Some(gl)) if f.showlegend => legend(&mut d, l, gl),
        (None, _) if !f.showlegend => {}
        (Some(_), _) if !f.showlegend => {}
        (l, gl) => d.out.push(format!(
            "{name}: legend: native {} != plotly.js {}",
            l.is_some(),
            gl.is_some()
        )),
    }

    let gtraces: Vec<&Value> = g["traces"]
        .as_array()
        .map(|a| a.iter().filter(|t| t["visible"] != json!(false)).collect())
        .unwrap_or_default();
    d.eq(
        "traces.len",
        json!(f.traces.len()),
        Some(&json!(gtraces.len())),
    );
    for (t, gt) in f.traces.iter().zip(gtraces) {
        match t {
            Trace::Scatter(t) => trace(&mut d, t, gt),
            Trace::Bar(t) => bar_trace(&mut d, t, "bar", gt),
            Trace::Histogram(h) => hist_trace(&mut d, h, gt),
            Trace::Box(b) => box_trace(&mut d, b, gt),
        }
    }
    // the box module's layout attributes exist when a box trace is drawn
    match &f.boxes {
        Some(b) => {
            let mode = if b.group { "group" } else { "overlay" };
            d.eq("boxmode", json!(mode), gf.get("boxmode"));
            d.eq("boxgap", json!(b.gap), gf.get("boxgap"));
            d.eq("boxgroupgap", json!(b.groupgap), gf.get("boxgroupgap"));
        }
        None => d.eq("boxmode", Value::Null, gf.get("boxmode")),
    }
    bin_groups(&mut d, f, gf.get("histogram_bin_opts"));
    // the bar module's layout attributes exist when a bar trace is drawn
    match &f.bar {
        Some(b) => {
            let mode = match b.mode {
                BarMode::Group => "group",
                BarMode::Overlay => "overlay",
                BarMode::Stack => "stack",
                BarMode::Relative => "relative",
            };
            d.eq("barmode", json!(mode), gf.get("barmode"));
            d.eq("bargap", json!(b.gap), gf.get("bargap"));
            d.eq("bargroupgap", json!(b.groupgap), gf.get("bargroupgap"));
        }
        None => d.eq("barmode", Value::Null, gf.get("barmode")),
    }
}

fn box_trace(d: &mut Diff, t: &BoxTrace, g: &Value) {
    let p = |k: &str| format!("data[{}].{k}", t.index);
    d.eq(&p("type"), json!("box"), g.get("type"));
    d.eq(&p("index"), json!(t.index), g.get("index"));
    let vis = match t.visible {
        crate::native::model::Visible::Yes => json!(true),
        crate::native::model::Visible::LegendOnly => json!("legendonly"),
    };
    d.eq(&p("visible"), vis, g.get("visible"));
    d.eq(&p("name"), json!(t.name), g.get("name"));
    d.eq(&p("showlegend"), json!(t.showlegend), g.get("showlegend"));
    d.eq(
        &p("legendgroup"),
        json!(t.legendgroup),
        g.get("legendgroup"),
    );
    d.eq(&p("legendrank"), json!(t.legendrank), g.get("legendrank"));
    d.eq(&p("opacity"), json!(t.opacity), g.get("opacity"));
    d.eq(&p("_length"), json!(t.len), g.get("_length"));
    let o = match t.orientation {
        Orientation::V => "v",
        Orientation::H => "h",
    };
    d.eq(&p("orientation"), json!(o), g.get("orientation"));
    d.eq(
        &p("line.color"),
        json!(t.line_color),
        g["line"].get("color"),
    );
    d.eq(
        &p("line.width"),
        json!(t.line_width),
        g["line"].get("width"),
    );
    d.eq(&p("fillcolor"), json!(t.fillcolor), g.get("fillcolor"));
    d.eq(
        &p("whiskerwidth"),
        json!(t.whiskerwidth),
        g.get("whiskerwidth"),
    );
    d.eq(
        &p("showwhiskers"),
        json!(t.showwhiskers),
        g.get("showwhiskers"),
    );
    let mean = match t.boxmean {
        BoxMean::No => json!(false),
        BoxMean::Yes => json!(true),
        BoxMean::Sd => json!("sd"),
    };
    d.eq(&p("boxmean"), mean, g.get("boxmean"));
    d.eq(&p("sdmultiple"), json!(t.sdmultiple), g.get("sdmultiple"));
    d.eq(&p("width"), json!(t.width), g.get("width"));
    let qm = match t.quartilemethod {
        QuartileMethod::Linear => "linear",
        QuartileMethod::Exclusive => "exclusive",
        QuartileMethod::Inclusive => "inclusive",
    };
    d.eq(&p("quartilemethod"), json!(qm), g.get("quartilemethod"));
    d.eq(&p("notched"), json!(t.notched), g.get("notched"));
    if t.notched {
        d.eq(&p("notchwidth"), json!(t.notchwidth), g.get("notchwidth"));
    }
    let points = match t.points {
        BoxPoints::No => json!(false),
        BoxPoints::All => json!("all"),
        BoxPoints::Outliers => json!("outliers"),
        BoxPoints::Suspected => json!("suspectedoutliers"),
    };
    d.eq(&p("boxpoints"), points, g.get("boxpoints"));
    if t.points != BoxPoints::No {
        d.eq(&p("jitter"), json!(t.jitter), g.get("jitter"));
        d.eq(&p("pointpos"), json!(t.pointpos), g.get("pointpos"));
        let gm = &g["marker"];
        d.eq(&p("marker.size"), json!(t.marker_size), gm.get("size"));
        d.eq(&p("marker.color"), json!(t.marker_color), gm.get("color"));
        d.eq(
            &p("marker.opacity"),
            json!(t.marker_opacity),
            gm.get("opacity"),
        );
        d.eq(
            &p("marker.outliercolor"),
            json!(t.marker_outliercolor),
            gm.get("outliercolor"),
        );
        let gl = &gm["line"];
        d.eq(
            &p("marker.line.color"),
            json!(t.marker_line_color),
            gl.get("color"),
        );
        d.eq(
            &p("marker.line.width"),
            json!(t.marker_line_width),
            gl.get("width"),
        );
        if t.points == BoxPoints::Suspected {
            d.eq(
                &p("marker.line.outliercolor"),
                json!(t.marker_line_outliercolor),
                gl.get("outliercolor"),
            );
            d.eq(
                &p("marker.line.outlierwidth"),
                json!(t.marker_line_outlierwidth),
                gl.get("outlierwidth"),
            );
        }
    }
    if let Some(v) = &t.pos0 {
        let k = if t.orientation == Orientation::H {
            "y0"
        } else {
            "x0"
        };
        d.eq(&p(k), v.clone(), g.get(k));
    }
}

fn bar_trace(d: &mut Diff, t: &Bar, kind: &str, g: &Value) {
    let p = |k: &str| format!("data[{}].{k}", t.index);
    d.eq(&p("type"), json!(kind), g.get("type"));
    d.eq(&p("index"), json!(t.index), g.get("index"));
    let vis = match t.visible {
        crate::native::model::Visible::Yes => json!(true),
        crate::native::model::Visible::LegendOnly => json!("legendonly"),
    };
    d.eq(&p("visible"), vis, g.get("visible"));
    d.eq(&p("name"), json!(t.name), g.get("name"));
    d.eq(&p("showlegend"), json!(t.showlegend), g.get("showlegend"));
    d.eq(
        &p("legendgroup"),
        json!(t.legendgroup),
        g.get("legendgroup"),
    );
    d.eq(&p("legendrank"), json!(t.legendrank), g.get("legendrank"));
    d.eq(&p("opacity"), json!(t.opacity), g.get("opacity"));
    d.eq(&p("_length"), json!(t.len), g.get("_length"));
    let o = match t.orientation {
        Orientation::V => "v",
        Orientation::H => "h",
    };
    d.eq(&p("orientation"), json!(o), g.get("orientation"));
    let gm = &g["marker"];
    // on a colour scale, the full trace keeps the numbers (the colours
    // come in calc, phase 4, D4)
    let color = match (&t.marker_scale, &t.marker_color) {
        (Some(s), _) => json!(s.values),
        (None, PerPoint::Scalar(c)) => json!(c),
        (None, PerPoint::Array(a)) => json!(a),
    };
    d.eq(&p("marker.color"), color, gm.get("color"));
    d.eq(
        &p("marker.opacity"),
        json!(t.marker_opacity),
        gm.get("opacity"),
    );
    d.eq(
        &p("marker.line.color"),
        json!(t.marker_line_color),
        gm["line"].get("color"),
    );
    d.eq(
        &p("marker.line.width"),
        json!(t.marker_line_width),
        gm["line"].get("width"),
    );
    d.eq(&p("width"), json!(t.width), g.get("width"));
    d.eq(&p("offset"), json!(t.offset), g.get("offset"));
    // crossTraceDefaults coerces the groups only when the module is
    // visible (`_modules`); a lone `legendonly` bar trace keeps none, and
    // the native default '' is then never read
    for (k, v) in [
        ("alignmentgroup", &t.alignmentgroup),
        ("offsetgroup", &t.offsetgroup),
    ] {
        let golden = g.get(k).cloned().unwrap_or_else(|| json!(""));
        d.eq(&p(k), json!(v), Some(&golden));
    }
}

fn hist_trace(d: &mut Diff, h: &Histogram, g: &Value) {
    bar_trace(d, &h.bar, "histogram", g);
    let p = |k: &str| format!("data[{}].{k}", h.bar.index);
    let func = h.histfunc.map(|f| match f {
        HistFunc::Count => "count",
        HistFunc::Sum => "sum",
        HistFunc::Avg => "avg",
        HistFunc::Min => "min",
        HistFunc::Max => "max",
    });
    d.eq(&p("histfunc"), json!(func), g.get("histfunc"));
    let norm = match h.histnorm {
        HistNorm::None => "",
        HistNorm::Percent => "percent",
        HistNorm::Probability => "probability",
        HistNorm::Density => "density",
        HistNorm::ProbabilityDensity => "probability density",
    };
    d.eq(&p("histnorm"), json!(norm), g.get("histnorm"));
    let gc = &g["cumulative"];
    d.eq(
        &p("cumulative.enabled"),
        json!(h.cumulative.is_some()),
        gc.get("enabled"),
    );
    if let Some(c) = h.cumulative {
        let dir = if c.decreasing {
            "decreasing"
        } else {
            "increasing"
        };
        d.eq(&p("cumulative.direction"), json!(dir), gc.get("direction"));
        let cur = match c.currentbin {
            CurrentBin::Include => "include",
            CurrentBin::Exclude => "exclude",
            CurrentBin::Half => "half",
        };
        d.eq(
            &p("cumulative.currentbin"),
            json!(cur),
            gc.get("currentbin"),
        );
    }
}

/// `fullLayout._histogramBinOpts`: each group's members (by `data`
/// index) and `nbins`; names are compared except the generated
/// `<uid>__<dir>` ones (the uid is random in plotly.js).
fn bin_groups(d: &mut Diff, f: &FullFigure, g: Option<&Value>) {
    let empty = serde_json::Map::new();
    let g = g.and_then(Value::as_object).unwrap_or(&empty);
    d.eq(
        "histogram_bin_opts.len",
        json!(f.bin_groups.len()),
        Some(&json!(g.len())),
    );
    for bg in &f.bin_groups {
        let members: Vec<usize> = bg.traces.iter().map(|&i| f.traces[i].index()).collect();
        let found = g.iter().find(|(_, v)| v["traces"] == json!(members));
        let Some((name, v)) = found else {
            d.out.push(format!(
                "{}: bin group {:?} with traces {members:?} not in plotly.js",
                d.name, bg.name
            ));
            continue;
        };
        let generated = name.ends_with("__x") || name.ends_with("__y");
        if !generated {
            d.eq(
                &format!("histogram_bin_opts[{name}].name"),
                json!(bg.name),
                Some(&json!(name)),
            );
        }
        // `nbins` is left undefined when a member gave a size
        if bg.size.is_none() {
            d.eq(
                &format!("histogram_bin_opts[{name}].nbins"),
                json!(bg.nbins),
                v.get("nbins"),
            );
        }
    }
}

fn axis(d: &mut Diff, p: &str, a: &Axis, g: &Value) {
    let ax = |k: &str| format!("{p}.{k}");
    let linear = a.kind == AxisType::Linear;
    d.eq(&ax("type"), json!(a.kind.as_str()), g.get("type"));
    // setCategoryIndex fills _categories from categoryarray or the sorted
    // keys, then from the drawn traces in calc; the golden is dumped after
    // calc, so the whole list must match
    if a.kind == AxisType::Category {
        d.eq(
            &ax("_categories"),
            json!(a.categories.names),
            g.get("_categories"),
        );
    }
    // getAutoRange turns 'reversed' into `true` the first time it runs
    // ("one-time setting to easily reverse the axis"); the reversed
    // range carries the direction from then on, and the golden is
    // dumped after it ran
    let autorange = match (a.autorange, g.get("autorange")) {
        (crate::native::model::AutoRange::Reversed, Some(Value::Bool(true))) => json!(true),
        (ar, _) => ar.to_json(),
    };
    d.eq(&ax("autorange"), autorange, g.get("autorange"));
    // plotly.js coerces rangemode only for an autoranged linear axis
    if linear && a.autorange != crate::native::model::AutoRange::Off {
        let rangemode = match a.rangemode {
            crate::native::model::RangeMode::Normal => "normal",
            crate::native::model::RangeMode::ToZero => "tozero",
            crate::native::model::RangeMode::NonNegative => "nonnegative",
        };
        d.eq(&ax("rangemode"), json!(rangemode), g.get("rangemode"));
    }
    let tickmode = match a.tickmode {
        TickMode::Auto => "auto",
        TickMode::Linear => "linear",
        TickMode::Array => "array",
    };
    d.eq(&ax("tickmode"), json!(tickmode), g.get("tickmode"));
    if a.tickmode == TickMode::Auto {
        d.eq(&ax("nticks"), json!(a.nticks), g.get("nticks"));
    }
    let ticks = match a.ticks {
        TickSide::None => "",
        TickSide::Outside => "outside",
        TickSide::Inside => "inside",
    };
    d.eq(&ax("ticks"), json!(ticks), g.get("ticks"));
    if a.ticks != TickSide::None {
        d.eq(&ax("ticklen"), json!(a.ticklen), g.get("ticklen"));
        d.eq(&ax("tickwidth"), json!(a.tickwidth), g.get("tickwidth"));
        d.eq(&ax("tickcolor"), json!(a.tickcolor), g.get("tickcolor"));
    }
    d.eq(
        &ax("showticklabels"),
        json!(a.showticklabels),
        g.get("showticklabels"),
    );
    if a.showticklabels {
        d.font(&ax("tickfont"), &a.tickfont, g.get("tickfont"));
        let ta = a.tickangle.map_or(json!("auto"), |v| json!(v));
        d.eq(&ax("tickangle"), ta, g.get("tickangle"));
        let ef = match a.format.exponentformat {
            ExponentFormat::None => "none",
            ExponentFormat::LowerE => "e",
            ExponentFormat::UpperE => "E",
            ExponentFormat::Power => "power",
            ExponentFormat::SI => "SI",
            ExponentFormat::B => "B",
            ExponentFormat::SIExtended => "SI extended",
        };
        // the number-format attributes are not coerced on a category axis
        if linear {
            d.eq(&ax("exponentformat"), json!(ef), g.get("exponentformat"));
            let se = match a.format.showexponent {
                ShowExponent::All => "all",
                ShowExponent::First => "first",
                ShowExponent::Last => "last",
                ShowExponent::None => "none",
            };
            d.eq(&ax("showexponent"), json!(se), g.get("showexponent"));
            d.eq(
                &ax("separatethousands"),
                json!(a.format.separatethousands),
                g.get("separatethousands"),
            );
        }
        if a.kind == AxisType::Date {
            d.eq(&ax("tickformat"), json!(a.tickformat), g.get("tickformat"));
        }
        d.eq(
            &ax("tickprefix"),
            json!(a.format.tickprefix),
            g.get("tickprefix"),
        );
        d.eq(
            &ax("ticksuffix"),
            json!(a.format.ticksuffix),
            g.get("ticksuffix"),
        );
    }
    d.eq(&ax("color"), json!(a.color), g.get("color"));
    d.eq(&ax("showline"), json!(a.showline), g.get("showline"));
    if a.showline {
        d.eq(&ax("linecolor"), json!(a.linecolor), g.get("linecolor"));
        d.eq(&ax("linewidth"), json!(a.linewidth), g.get("linewidth"));
    }
    d.eq(&ax("showgrid"), json!(a.showgrid), g.get("showgrid"));
    if a.showgrid {
        d.eq(&ax("gridcolor"), json!(a.gridcolor), g.get("gridcolor"));
        d.eq(&ax("gridwidth"), json!(a.gridwidth), g.get("gridwidth"));
    }
    d.eq(&ax("zeroline"), json!(a.zeroline), g.get("zeroline"));
    if a.zeroline {
        d.eq(
            &ax("zerolinecolor"),
            json!(a.zerolinecolor),
            g.get("zerolinecolor"),
        );
        d.eq(
            &ax("zerolinewidth"),
            json!(a.zerolinewidth),
            g.get("zerolinewidth"),
        );
    }
    let gam = g.get("automargin").cloned().unwrap_or(Value::Null);
    let gam_flags = super::axis::automargin_flags(&gam);
    d.eq(
        &ax("automargin"),
        json!(a.automargin),
        Some(&json!(gam_flags)),
    );
    let placeholder = if a.letter == 'x' {
        super::axis::PLACEHOLDER_X
    } else {
        super::axis::PLACEHOLDER_Y
    };
    let gtitle = &g["title"];
    d.eq(
        &ax("title.text"),
        json!(a.title_text),
        Some(&no_placeholder(gtitle.get("text"), placeholder)),
    );
    d.font(&ax("title.font"), &a.title_font, gtitle.get("font"));
}

fn legend(d: &mut Diff, l: &Legend, g: &Value) {
    d.font("legend.font", &l.font, g.get("font"));
    d.eq("legend.bgcolor", json!(l.bgcolor), g.get("bgcolor"));
    d.eq(
        "legend.bordercolor",
        json!(l.bordercolor),
        g.get("bordercolor"),
    );
    d.eq(
        "legend.borderwidth",
        json!(l.borderwidth),
        g.get("borderwidth"),
    );
    d.eq("legend.x", json!(l.x), g.get("x"));
    d.eq("legend.y", json!(l.y), g.get("y"));
    d.eq("legend.xanchor", json!(l.xanchor), g.get("xanchor"));
    d.eq("legend.yanchor", json!(l.yanchor), g.get("yanchor"));
    let order = match (l.grouped, l.reversed) {
        (false, false) => "normal",
        (true, false) => "grouped",
        (false, true) => "reversed",
        (true, true) => "reversed+grouped",
    };
    d.eq("legend.traceorder", json!(order), g.get("traceorder"));
    if l.grouped {
        d.eq(
            "legend.tracegroupgap",
            json!(l.tracegroupgap),
            g.get("tracegroupgap"),
        );
    }
    d.eq("legend.valign", json!(l.valign), g.get("valign"));
    d.eq("legend.itemwidth", json!(l.itemwidth), g.get("itemwidth"));
    d.eq(
        "legend.orientation",
        json!(if l.horizontal { "h" } else { "v" }),
        g.get("orientation"),
    );
    // entrywidth has no default: undefined in _fullLayout, 0 here
    let gew = g.get("entrywidth").cloned().unwrap_or(json!(0));
    d.eq("legend.entrywidth", json!(l.entrywidth), Some(&gew));
    d.eq(
        "legend.entrywidthmode",
        json!(if l.entrywidth_fraction {
            "fraction"
        } else {
            "pixels"
        }),
        g.get("entrywidthmode"),
    );
    if !l.title_text.is_empty() {
        d.eq(
            "legend.title.side",
            json!(l.title_side),
            g["title"].get("side"),
        );
    }
}

fn trace(d: &mut Diff, t: &Scatter, g: &Value) {
    let p = |k: &str| format!("data[{}].{k}", t.index);
    d.eq(&p("index"), json!(t.index), g.get("index"));
    let vis = match t.visible {
        crate::native::model::Visible::Yes => json!(true),
        crate::native::model::Visible::LegendOnly => json!("legendonly"),
    };
    d.eq(&p("visible"), vis, g.get("visible"));
    d.eq(&p("name"), json!(t.name), g.get("name"));
    d.eq(&p("showlegend"), json!(t.showlegend), g.get("showlegend"));
    d.eq(
        &p("legendgroup"),
        json!(t.legendgroup),
        g.get("legendgroup"),
    );
    d.eq(&p("legendrank"), json!(t.legendrank), g.get("legendrank"));
    d.eq(&p("opacity"), json!(t.opacity), g.get("opacity"));
    // Cross-trace calc gives every stacked trace but its group's first the
    // length of the group's merged positions, and the goldens are read
    // after plotting; the defaults' own length is the shorter one.
    let stacked_len = t.stack.is_some()
        && g.get("_length")
            .and_then(Value::as_u64)
            .is_some_and(|n| n as usize > t.len);
    if !stacked_len {
        d.eq(&p("_length"), json!(t.len), g.get("_length"));
    }
    let mode = match (t.mode.lines, t.mode.markers) {
        (true, true) => "lines+markers",
        (true, false) => "lines",
        (false, true) => "markers",
        (false, false) => "none",
    };
    d.eq(&p("mode"), json!(mode), g.get("mode"));
    if t.mode.lines {
        let gl = &g["line"];
        d.eq(&p("line.color"), json!(t.line_color), gl.get("color"));
        d.eq(&p("line.width"), json!(t.line_width), gl.get("width"));
        d.eq(&p("line.dash"), json!(t.line_dash), gl.get("dash"));
        d.eq(
            &p("line.shape"),
            json!(t.line_shape.as_str()),
            gl.get("shape"),
        );
        // `line.smoothing` is not in the inspect dump; the spline paths in
        // scatter.rs's tests check it.
        d.eq(
            &p("line.simplify"),
            json!(t.line_simplify),
            gl.get("simplify"),
        );
        d.eq(
            &p("connectgaps"),
            json!(t.connectgaps),
            g.get("connectgaps"),
        );
    }
    if t.mode.markers {
        let gm = &g["marker"];
        d.eq(
            &p("marker.symbol"),
            t.marker_symbol.clone(),
            gm.get("symbol"),
        );
        // on a colour scale, the full trace keeps the numbers (the colours
        // come in calc, phase 4, D4)
        let color = match &t.marker_scale {
            Some(s) => json!(s.values),
            None => pp(&t.marker_color),
        };
        d.eq(&p("marker.color"), color, gm.get("color"));
        d.eq(
            &p("marker.opacity"),
            pp(&t.marker_opacity),
            gm.get("opacity"),
        );
        let size = match &t.marker_size {
            MarkerSize::Scalar(s) => json!(s),
            MarkerSize::Array(a) => json!(a),
        };
        d.eq(&p("marker.size"), size, gm.get("size"));
        if matches!(t.marker_size, MarkerSize::Array(_)) {
            d.eq(
                &p("marker.sizeref"),
                json!(t.marker_sizeref),
                gm.get("sizeref"),
            );
            d.eq(
                &p("marker.sizemin"),
                json!(t.marker_sizemin),
                gm.get("sizemin"),
            );
            let mode = if t.marker_sizemode_area {
                "area"
            } else {
                "diameter"
            };
            d.eq(&p("marker.sizemode"), json!(mode), gm.get("sizemode"));
        }
        let gml = &gm["line"];
        d.eq(
            &p("marker.line.width"),
            pp(&t.marker_line_width),
            gml.get("width"),
        );
        if *t.marker_line_width.first() > 0.0 || matches!(t.marker_line_width, PerPoint::Array(_)) {
            let color = match &t.marker_line_scale {
                Some(s) => json!(s.values),
                None => pp(&t.marker_line_color),
            };
            d.eq(&p("marker.line.color"), color, gml.get("color"));
        }
    }
}

/// A per-point attribute as plotly.js's full trace holds it.
fn pp<T: serde::Serialize>(v: &PerPoint<T>) -> Value {
    match v {
        PerPoint::Scalar(x) => json!(x),
        PerPoint::Array(a) => json!(a),
    }
}

#[test]
fn native_figures_match_plotly_defaults() {
    let dir = root().join("figures/native");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("tests/figures/native")
        .filter_map(|e| {
            let p = e.ok()?.path();
            if p.extension()? != "json" {
                return None;
            }
            Some(p.file_stem()?.to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    assert!(names.len() >= 40, "only {} native figures", names.len());

    let mut mismatches = Vec::new();
    let mut checked = 0;
    for name in &names {
        let fig = load(dir.join(format!("{name}.json")));
        let golden = load(root().join(format!("goldens/{name}.json")));
        let w = golden["figure"]["width"].as_f64().unwrap();
        let h = golden["figure"]["height"].as_f64().unwrap();
        let expected = EXPECTED_INELIGIBLE.iter().find(|(n, _)| n == name);
        match (supply(&fig, w, h), expected) {
            (Ok(f), None) => {
                compare(name, &f, &golden, &mut mismatches);
                checked += 1;
            }
            (Err(e), Some((_, code))) => {
                assert_eq!(e.reason, *code, "{name}: {e:?}");
            }
            (Ok(_), Some(_)) => mismatches.push(format!("{name}: expected not eligible")),
            (Err(e), None) => mismatches.push(format!("{name}: not eligible: {e:?}")),
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches over {checked} figures:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

fn gate_reason(fig: Value) -> Option<&'static str> {
    supply(&fig, 700.0, 500.0).err().map(|e| e.reason)
}

#[test]
fn gate_rejects_what_is_not_drawn() {
    let base = |layout: Value| json!({"data": [{"y": [1, 2, 3]}], "layout": layout});
    assert_eq!(gate_reason(base(json!({}))), None);
    assert_eq!(
        gate_reason(json!({"data": [{"type": "pie", "values": [1]}]})),
        Some(reason::TRACE_TYPE)
    );
    assert_eq!(
        gate_reason(json!({"data": [{"type": "histogram2d", "x": [1], "y": [1]}]})),
        Some(reason::HISTOGRAM_FEATURE)
    );
    assert_eq!(
        gate_reason(base(json!({"annotations": [{"text": "a"}]}))),
        Some(reason::LAYOUT_COMPONENT)
    );
    assert_eq!(
        gate_reason(base(json!({"xaxis2": {}}))),
        Some(reason::SUBPLOT)
    );
    // an explicit range is drawn under the axis_range tag, and refused
    // without it; the forms range_defaults.js would not read stay refused
    assert_eq!(gate_reason(base(json!({"xaxis": {"range": [0, 1]}}))), None);
    assert_eq!(
        crate::native::supply_defaults_with(
            &base(json!({"xaxis": {"range": [0, 1]}})),
            700.0,
            500.0,
            crate::native::tags::TagSet::empty()
        )
        .err()
        .map(|e| e.reason),
        Some(reason::TAG_DENIED)
    );
    // the info_array coerce keeps the first two items of a longer range;
    // a shorter one would hold `undefined`, which is refused
    assert_eq!(
        gate_reason(base(json!({"xaxis": {"range": [0, 1, 2]}}))),
        None
    );
    assert_eq!(
        gate_reason(base(json!({"xaxis": {"range": [0]}}))),
        Some(reason::AXIS_RANGE_EXPLICIT)
    );
    assert_eq!(
        gate_reason(base(json!({"xaxis": {"range": ["a", 1]}}))),
        Some(reason::AXIS_RANGE_EXPLICIT)
    );
    // log axes are drawn under the log_axis tag (phase 4, D3)
    assert_eq!(gate_reason(base(json!({"xaxis": {"type": "log"}}))), None);
    assert_eq!(
        gate_reason(base(json!({"title": {"text": "<a href='x'>x</a>"}}))),
        Some(reason::RICH_TEXT)
    );
    // margin.pad and the figure title's automargin are drawn (phase 4,
    // D10); margin.autoexpand false and a subtitle are not
    assert_eq!(gate_reason(base(json!({"margin": {"pad": 4}}))), None);
    assert_eq!(
        gate_reason(base(json!({"margin": {"autoexpand": false}}))),
        Some(reason::MARGIN_OPTION)
    );
    for yref in ["paper", "container"] {
        assert_eq!(
            gate_reason(base(
                json!({"title": {"text": "T", "automargin": true, "yref": yref}})
            )),
            None
        );
    }
    assert_eq!(
        gate_reason(base(json!({"title": {"text": "T", "automargin": true,
            "subtitle": {"text": "S"}}}))),
        Some(reason::LAYOUT_COMPONENT)
    );
    assert_eq!(
        gate_reason(base(
            json!({"legend": {"orientation": "h"}, "showlegend": true})
        )),
        None,
        "horizontal legends are drawn"
    );
    for legend in [
        json!({"yref": "container"}),
        json!({"xref": "container"}),
        json!({"indentation": 4}),
        json!({"itemheight": 20}),
        json!({"maxheight": 0.3}),
    ] {
        assert_eq!(
            gate_reason(base(json!({"legend": legend, "showlegend": true}))),
            Some(reason::LEGEND_LAYOUT),
            "{legend}"
        );
    }
    assert_eq!(
        gate_reason(base(json!({"foo": 1}))),
        Some(reason::UNSUPPORTED_KEY)
    );
    // Keys plotly.js ignores for a hidden legend are not held against it.
    assert_eq!(
        gate_reason(base(json!({"legend": {"orientation": "h"}}))),
        None
    );
    // Hover and interaction keys never change the image.
    assert_eq!(
        gate_reason(base(json!({"hovermode": "x", "dragmode": "pan"}))),
        None,
        "hovermode is a hover key"
    );
    assert_eq!(
        gate_reason(json!({"data": [{"y": [1, 2], "fill": "tozeroy"}]})),
        None,
        "plain fills are drawn"
    );
    assert_eq!(
        gate_reason(json!({"data": [{"y": [1, 2], "fill": "tozeroy",
            "fillgradient": {"type": "vertical"}}]})),
        Some(reason::TRACE_FEATURE)
    );
    assert_eq!(
        gate_reason(json!({"data": [{"y": [1, 2], "fill": "tozeroy",
            "fillpattern": {"shape": "/"}}]})),
        Some(reason::TRACE_FEATURE)
    );
    // A pattern or gradient on a trace with no fill is never read.
    assert_eq!(
        gate_reason(json!({"data": [{"y": [1, 2], "fillpattern": {"shape": "/"}}]})),
        None
    );
    assert_eq!(
        gate_reason(json!({"data": [{"y": [1, 2], "visible": false}]})),
        Some(reason::NO_VISIBLE_DATA)
    );
    // An invisible trace's other keys are not read, so not held against it.
    assert_eq!(
        gate_reason(json!({"data": [{"y": [1, 2]}, {"y": [1], "visible": false, "fill": "x"}]})),
        None
    );
}

#[test]
fn gate_draws_category_axes_and_refuses_their_odd_corners() {
    let cat = |x: Value, xaxis: Value| json!({"data": [{"x": x, "y": [1, 2, 3]}], "layout": {"xaxis": xaxis}});
    let abc = json!(["a", "b", "c"]);
    assert_eq!(gate_reason(cat(abc.clone(), json!({}))), None);
    assert_eq!(
        gate_reason(cat(abc.clone(), json!({"type": "category"}))),
        None
    );
    // the category_axis tag is needed to draw one
    let mut no_cat = crate::native::tags::TagSet::landed();
    no_cat.remove(crate::native::tags::Tag::CategoryAxis);
    assert_eq!(
        crate::native::supply_defaults_with(&cat(abc.clone(), json!({})), 700.0, 500.0, no_cat)
            .err()
            .map(|e| e.reason),
        Some(reason::TAG_DENIED)
    );
    // orders by value need the trace values summed per category
    for order in ["total ascending", "mean descending", "median ascending"] {
        assert_eq!(
            gate_reason(cat(abc.clone(), json!({"categoryorder": order}))),
            Some(reason::CATEGORY_FEATURE),
            "{order}"
        );
    }
    assert_eq!(
        gate_reason(cat(abc.clone(), json!({"type": "multicategory"}))),
        Some(reason::CATEGORY_FEATURE)
    );
    // a 2D column autotypes multicategory
    assert_eq!(
        gate_reason(cat(json!([["a", "a", "b"], ["q", "r", "q"]]), json!({}))),
        Some(reason::CATEGORY_FEATURE)
    );
    assert_eq!(
        gate_reason(cat(
            abc.clone(),
            json!({"ticks": "outside", "tickson": "boundaries"})
        )),
        Some(reason::CATEGORY_FEATURE)
    );
    // booleans, objects and Object.prototype names behave oddly in the
    // category map
    assert_eq!(
        gate_reason(cat(json!([true, false, "x"]), json!({}))),
        Some(reason::CATEGORY_FEATURE)
    );
    assert_eq!(
        gate_reason(cat(json!(["a", "toString", "b"]), json!({}))),
        Some(reason::CATEGORY_FEATURE)
    );
    // x0/dx would put x0 into the category map
    assert_eq!(
        gate_reason(json!({"data": [{"y": [1, 2, 3], "x0": 1}],
            "layout": {"xaxis": {"type": "category"}}})),
        Some(reason::CATEGORY_FEATURE)
    );
    // plotly.js throws when a trace on a sorted category axis has no x
    assert_eq!(
        gate_reason(json!({"data": [{"x": ["b", "a"], "y": [1, 2]},
            {"y": [1, 2], "visible": false}],
            "layout": {"xaxis": {"type": "category", "categoryorder": "category ascending"}}})),
        Some(reason::CATEGORY_FEATURE)
    );
    // a mostly numeric column autotypes linear and keeps refusing strings
    assert_eq!(
        gate_reason(cat(json!([1, 2, "c"]), json!({}))),
        Some(reason::AXIS_TYPE)
    );
    // two tickvals naming one category repeat a position
    assert_eq!(
        gate_reason(cat(abc, json!({"tickmode": "array", "tickvals": ["a", 0]}))),
        Some(reason::UNSUPPORTED_VALUE)
    );
}

#[test]
fn gate_closes_what_the_phase_2_review_found() {
    let base = |layout: Value| json!({"data": [{"y": [1, 2, 3]}], "layout": layout});
    let trace = |t: Value| {
        let mut t = t;
        t["y"] = json!([1, 2, 3]);
        json!({"data": [t]})
    };
    // characters XML 1.0 does not allow, and very long text
    assert_eq!(
        gate_reason(base(json!({"title": {"text": "a\u{0}b"}}))),
        Some(reason::UNSUPPORTED_VALUE)
    );
    assert_eq!(
        gate_reason(
            json!({"data": [{"y": [1], "name": "n\u{b}"}], "layout": {"showlegend": true}})
        ),
        Some(reason::UNSUPPORTED_VALUE)
    );
    assert_eq!(
        gate_reason(base(json!({"title": {"text": "tab\tok"}}))),
        None
    );
    let long = "x".repeat(MAX_TEXT_CHARS + 1);
    assert_eq!(
        gate_reason(base(json!({"title": {"text": long}}))),
        Some(reason::UNSUPPORTED_VALUE)
    );
    // font names that could end a CSS declaration
    for fam in ["x\\, a", "a;b", "a\u{1}"] {
        assert_eq!(
            gate_reason(base(json!({"font": {"family": fam}}))),
            Some(reason::FONT_FEATURE),
            "{fam:?}"
        );
    }
    // named items in a template's layout arrays are added by plotly.js
    assert_eq!(
        gate_reason(base(
            json!({"template": {"layout": {"annotations": [{"name": "wm", "text": "draft"}]}}})
        )),
        Some(reason::LAYOUT_COMPONENT)
    );
    assert_eq!(
        gate_reason(base(
            json!({"template": {"layout": {"shapes": [{"type": "line"}]}}})
        )),
        None,
        "an unnamed template item is not applied"
    );
    // repeated tick values
    assert_eq!(
        gate_reason(base(json!({"xaxis": {"tickvals": [5, 5, 2]}}))),
        Some(reason::UNSUPPORTED_VALUE)
    );
    // marker sizes plotly.js reads two ways
    for size in [
        json!([true, 2, 3]),
        json!([[25], 2, 3]),
        json!(["$60", 2, 3]),
        json!(["1,000", 2, 3]),
    ] {
        assert_eq!(
            gate_reason(trace(json!({"mode": "markers", "marker": {"size": size}}))),
            Some(reason::TRACE_FEATURE),
            "{size}"
        );
    }
    assert_eq!(
        gate_reason(trace(
            json!({"mode": "markers", "marker": {"size": ["x", "12", 3]}})
        )),
        None
    );
    // too many points
    let n = MAX_POINTS + 1;
    assert_eq!(
        gate_reason(
            json!({"data": [{"x": (0..n).collect::<Vec<_>>(), "y": (0..n).collect::<Vec<_>>()}]})
        ),
        Some(reason::TRACE_FEATURE)
    );
}

#[test]
fn template_values_fill_in_and_cycle() {
    let fig = json!({
        "data": [{"y": [1, 2]}, {"y": [2, 1]}, {"y": [3, 3]}],
        "layout": {"template": {
            "layout": {"paper_bgcolor": "#eee", "xaxis": {"showgrid": false}},
            "data": {"scatter": [{"line": {"width": 5}}, {"line": {"width": 1}}]}
        }}
    });
    let f = supply(&fig, 700.0, 500.0).expect("eligible");
    assert_eq!(f.paper_bgcolor, "#eee");
    assert!(!f.xaxis.showgrid);
    assert!(f.yaxis.showgrid);
    let widths: Vec<f64> = f
        .traces
        .iter()
        .map(|t| t.as_scatter().unwrap().line_width)
        .collect();
    assert_eq!(widths, [5.0, 1.0, 5.0]);
}

#[test]
fn coerce_records_what_it_reads() {
    let input = json!({"font": {"size": 20}, "junk": 1});
    let co = Co::new(&input, None, Table::Layout, "layout");
    let mut gate = Gate::default();
    let v = co.coerce(&mut gate, "font.size", None);
    assert_eq!(v, json!(20));
    assert!(gate.is_consumed("layout.font.size"));
    assert!(!gate.is_consumed("layout.junk"));
}

#[test]
fn gate_draws_date_axes_and_refuses_their_odd_corners() {
    let days = json!(["2024-03-01", "2024-03-02", "2024-03-03"]);
    let date = |x: Value, xaxis: Value| -> Value {
        json!({"data": [{"x": x, "y": [1, 2, 3]}], "layout": {"xaxis": xaxis}})
    };
    let date_layout = |layout: Value| -> Value {
        json!({"data": [{"x": ["2024-03-01", "2024-03-02"], "y": [1, 2]}], "layout": layout})
    };
    // admitted: autotyped, typed, with a range, tickvals and dtick forms
    for xaxis in [
        json!({}),
        json!({"type": "date"}),
        json!({"range": ["2024-03-01", "2024-03-03 12:00"]}),
        json!({"autorange": "reversed"}),
        json!({"tickvals": ["2024-03-02", null, "not a date"]}),
        json!({"dtick": "M2", "tick0": "2024-01-15"}),
        json!({"dtick": 86400000, "tick0": "not a date"}),
        json!({"tickformat": "%-d %b %Y"}),
        json!({"calendar": "gregorian", "ticklabelmode": "instant"}),
        json!({"rangeselector": {"visible": false}}),
    ] {
        assert_eq!(
            gate_reason(date(days.clone(), xaxis.clone())),
            None,
            "{xaxis}"
        );
    }
    assert_eq!(
        gate_reason(date(json!(["2024-03-01", null, "2024-03-03"]), json!({}))),
        None
    );
    // refused on the axis
    for xaxis in [
        json!({"calendar": "chinese"}),
        json!({"ticklabelmode": "period"}),
        json!({"rangebreaks": [{"bounds": ["sat", "mon"]}]}),
        json!({"rangeselector": {"buttons": [{"step": "month"}]}}),
        json!({"range": [1709251200000_i64, 1709424000000_i64]}),
        json!({"range": ["2024-03-01", "soon"]}),
        json!({"range": ["24-03-01", "2024-03-03"]}),
        json!({"minallowed": "2024-01-01"}),
        json!({"autorange": "min"}),
        json!({"autorangeoptions": {"clipmin": "2024-03-02"}}),
        json!({"tick0": 1709251200000_i64, "dtick": "M1"}),
        json!({"tickvals": [1709251200000_i64]}),
        json!({"tickformat": "%c"}),
        json!({"tickformat": "%Q"}),
        json!({"tickformatstops": [{"dtickrange": [null, 1000], "value": "%S"}]}),
    ] {
        assert_eq!(
            gate_reason(date(days.clone(), xaxis.clone())),
            Some(reason::DATE_FEATURE),
            "{xaxis}"
        );
    }
    assert_eq!(
        gate_reason(date_layout(json!({"calendar": "jalali"}))),
        Some(reason::DATE_FEATURE)
    );
    // refused in the data: numbers and numeric strings (local ms), strings
    // that are not dates, two-digit years, x0/dx steps
    for x in [
        json!(["2024-03-01", 1709337600000_i64, "2024-03-03"]),
        json!(["2024-03-01", "nope", "2024-03-03"]),
        json!(["2024-03-01", "24-03-02", "2024-03-03"]),
    ] {
        assert_eq!(
            gate_reason(date(x.clone(), json!({"type": "date"}))),
            Some(reason::DATE_FEATURE),
            "{x}"
        );
    }
    assert_eq!(
        gate_reason(json!({"data": [{"y": [1, 2, 3], "dx": 86400000}],
            "layout": {"xaxis": {"type": "date"}}})),
        Some(reason::DATE_FEATURE)
    );
}

#[test]
fn gate_draws_plain_bars_and_refuses_the_rest() {
    let bar = |trace: Value, layout: Value| {
        let mut t = json!({"type": "bar", "x": ["a", "b"], "y": [1, 2]});
        t.as_object_mut()
            .unwrap()
            .extend(trace.as_object().unwrap().clone());
        gate_reason(json!({"data": [t], "layout": layout}))
    };
    let none = json!({});
    assert_eq!(bar(none.clone(), none.clone()), None);
    assert_eq!(bar(none.clone(), json!({"barmode": "stack"})), None);
    assert_eq!(bar(json!({"orientation": "h"}), none.clone()), None);
    assert_eq!(
        bar(json!({"marker": {"color": ["red", "blue"]}}), none.clone()),
        None
    );
    assert_eq!(
        bar(json!({"textposition": "none", "text": "a"}), none.clone()),
        None
    );
    // text drawn inside or outside the bar is not ported yet
    assert_eq!(
        bar(json!({"text": ["a", "b"]}), none.clone()),
        Some(reason::BAR_FEATURE)
    );
    assert_eq!(
        bar(json!({"base": 1}), none.clone()),
        Some(reason::BAR_FEATURE)
    );
    assert_eq!(
        bar(json!({"width": [1, 2]}), none.clone()),
        Some(reason::BAR_FEATURE)
    );
    assert_eq!(
        bar(json!({"marker": {"cornerradius": 4}}), none.clone()),
        Some(reason::BAR_FEATURE)
    );
    assert_eq!(
        bar(json!({"marker": {"pattern": {"shape": "/"}}}), none.clone()),
        Some(reason::BAR_FEATURE)
    );
    assert_eq!(
        bar(json!({"error_y": {"array": [1, 1]}}), none.clone()),
        Some(reason::BAR_FEATURE)
    );
    assert_eq!(
        bar(
            none.clone(),
            json!({"barmode": "group", "barnorm": "percent"})
        ),
        Some(reason::BAR_FEATURE)
    );
    assert_eq!(
        bar(none.clone(), json!({"barcornerradius": "20%"})),
        Some(reason::BAR_FEATURE)
    );
    // square corners pass
    assert_eq!(
        bar(json!({"marker": {"cornerradius": 0}}), none.clone()),
        None
    );
}

#[test]
fn gate_draws_marker_styles_and_refuses_the_rest() {
    let sc = |trace: Value| {
        let mut t = json!({"mode": "markers", "y": [1, 2, 3]});
        t.as_object_mut()
            .unwrap()
            .extend(trace.as_object().unwrap().clone());
        gate_reason(json!({"data": [t]}))
    };
    let ok = [
        json!({"marker": {"symbol": "square-open-dot"}}),
        json!({"marker": {"symbol": 225}}),
        json!({"marker": {"symbol": ["x", 3, null, "101"]}}),
        json!({"marker": {"symbol": ["x"]}}),
        json!({"marker": {"color": ["red", "#00f", "rgba(0,0,0,0.5)"]}}),
        json!({"marker": {"opacity": [0.2, 0.5, 1, 7]}}),
        json!({"marker": {"line": {"width": [0, 1, 2], "color": ["red", "blue", "green"]}}}),
        // arrows have no backoff without lines
        json!({"marker": {"symbol": "arrow-up"}}),
        json!({"mode": "lines+markers", "marker": {"symbol": "arrow-down"}}),
        json!({"mode": "lines+markers", "marker": {"symbol": "arrow"}, "line": {"backoff": 0}}),
    ];
    for t in ok {
        assert_eq!(sc(t.clone()), None, "{t}");
    }
    let refused = [
        json!({"marker": {"symbol": [true, "x", "y"]}}),
        json!({"marker": {"color": ["red", "blue"]}}),
        json!({"marker": {"color": ["red", "blue", "nope"]}}),
        // (numbers on a colour scale are drawn since phase 4, D4: see
        // gate_admits_colour_scales_and_refuses_what_is_not_ported)
        json!({"marker": {"opacity": [0.5, "0.5", 1]}}),
        json!({"marker": {"opacity": [0.5, 1]}}),
        json!({"marker": {"line": {"width": [1, null, 2]}}}),
        json!({"marker": {"line": {"color": ["red", "blue"]}}}),
        json!({"marker": {"line": {"dash": "dot"}}}),
        json!({"marker": {"angle": 45}}),
        json!({"mode": "lines+markers", "marker": {"symbol": "arrow-up"}}),
        json!({"mode": "lines+markers", "marker": {"symbol": ["x", "arrow-bar-up"]}}),
        json!({"mode": "lines+markers", "marker": {"symbol": "arrow-wide-open"}}),
    ];
    for t in refused {
        assert_eq!(sc(t.clone()), Some(reason::TRACE_FEATURE), "{t}");
    }
}

#[test]
fn gate_admits_log_axes_and_refuses_what_is_not_ported() {
    use crate::native::tags::{Tag, TagSet};
    let fig =
        |layout: Value| json!({"data": [{"x": [1, 10, 100], "y": [1, 2, 3]}], "layout": layout});
    let log = |ax: Value| {
        let mut a = json!({"type": "log"});
        for (k, v) in ax.as_object().unwrap() {
            a[k] = v.clone();
        }
        fig(json!({ "xaxis": a }))
    };
    // admitted, and recorded with the log_axis tag
    let full = supply(&log(json!({})), 700.0, 500.0).unwrap();
    assert!(full.features.contains(Tag::LogAxis));
    assert_eq!(
        crate::native::supply_defaults_with(
            &log(json!({})),
            700.0,
            500.0,
            TagSet::landed().difference(TagSet::from_tags(&[Tag::LogAxis]))
        )
        .err()
        .map(|e| e.reason),
        Some(reason::TAG_DENIED)
    );
    // canonical string dticks and numbers pass; other spellings are refused
    for d in [
        json!("D1"),
        json!("D2"),
        json!("L0.5"),
        json!(2),
        json!(0.5),
    ] {
        assert_eq!(gate_reason(log(json!({"dtick": d.clone()}))), None, "{d}");
    }
    for d in [json!("D01"), json!("L.5"), json!("L 2")] {
        assert_eq!(
            gate_reason(log(json!({"dtick": d.clone()}))),
            Some(reason::UNSUPPORTED_VALUE),
            "{d}"
        );
    }
    assert_eq!(
        gate_reason(log(json!({"minorloglabels": "complete"}))),
        None
    );
    assert_eq!(gate_reason(log(json!({"range": [0, 3]}))), None);
    assert_eq!(gate_reason(log(json!({"autorange": "reversed"}))), None);
    // range limits and partial autorange are not ported for log axes
    assert_eq!(
        gate_reason(log(json!({"minallowed": 1}))),
        Some(reason::AXIS_RANGE_EXPLICIT)
    );
    assert_eq!(
        gate_reason(log(json!({"autorange": "max"}))),
        Some(reason::AXIS_AUTORANGE_MODE)
    );
    assert_eq!(
        gate_reason(log(json!({"autorangeoptions": {"minallowed": 1}}))),
        Some(reason::AXIS_AUTORANGE_MODE)
    );
    // stacked scatter on a log size axis, and bars whose position axis is
    // log, are refused
    assert_eq!(
        gate_reason(json!({"data": [{"y": [1, 2], "stackgroup": "a"}],
            "layout": {"yaxis": {"type": "log"}}})),
        Some(reason::TRACE_FEATURE)
    );
    assert_eq!(
        gate_reason(json!({"data": [{"type": "bar", "x": [1, 10], "y": [1, 2]}],
            "layout": {"xaxis": {"type": "log"}}})),
        Some(reason::BAR_FEATURE)
    );
    // bars on a log size axis are drawn
    assert_eq!(
        gate_reason(json!({"data": [{"type": "bar", "x": [1, 10], "y": [1, 2]}],
            "layout": {"yaxis": {"type": "log"}}})),
        None
    );
}

#[test]
fn gate_admits_colour_scales_and_refuses_what_is_not_ported() {
    use crate::native::tags::{Tag, TagSet};
    let sc = |marker: Value| json!({"data": [{"y": [1, 2, 3], "marker": marker}]});
    let scaled = |cb: Value| sc(json!({"color": [1, 2, 3], "showscale": true, "colorbar": cb}));
    // admitted, with the colorscale and colorbar tags
    let full = supply(&scaled(json!({})), 700.0, 500.0).unwrap();
    assert!(full.features.contains(Tag::Colorscale));
    assert!(full.features.contains(Tag::Colorbar));
    // a scale with no bar records colorscale only
    let full = supply(&sc(json!({"color": [1, 2, 3]})), 700.0, 500.0).unwrap();
    assert!(full.features.contains(Tag::Colorscale));
    assert!(!full.features.contains(Tag::Colorbar));
    for denied in [Tag::Colorscale, Tag::Colorbar] {
        assert_eq!(
            crate::native::supply_defaults_with(
                &scaled(json!({})),
                700.0,
                500.0,
                TagSet::landed().difference(TagSet::from_tags(&[denied]))
            )
            .err()
            .map(|e| e.reason),
            Some(reason::TAG_DENIED),
            "{denied}"
        );
    }
    // a shared colour axis, and bar colours on a scale
    let axis = json!({
        "data": [
            {"y": [1, 2], "marker": {"color": [1, 2], "coloraxis": "coloraxis"}},
            {"type": "bar", "y": [1, 2], "marker": {"color": [3, 4], "coloraxis": "coloraxis"}}
        ],
        "layout": {"coloraxis": {"colorscale": "Viridis"}}
    });
    assert_eq!(gate_reason(axis), None);
    // colour bar options that are not ported
    for cb in [
        json!({"xref": "container"}),
        json!({"yref": "container"}),
        json!({"ticklabelposition": "inside"}),
        json!({"title": {"text": "two<br>lines"}}),
        // a horizontal bar at its default place moves its title
        json!({"orientation": "h", "title": {"text": "t"}}),
        json!({"orientation": "h", "y": -0.3, "borderwidth": 1}),
    ] {
        assert_eq!(
            gate_reason(scaled(cb.clone())),
            Some(reason::COLORBAR),
            "{cb}"
        );
    }
    for cb in [
        json!({"labelalias": {"1": "one"}}),
        json!({"ticklabelstep": 2}),
    ] {
        assert_eq!(
            gate_reason(scaled(cb.clone())),
            Some(reason::TICK_LABEL_STYLE),
            "{cb}"
        );
    }
    // scales the draw code does not apply
    assert_eq!(
        gate_reason(json!({"data": [{"type": "bar", "y": [1, 2],
            "marker": {"line": {"color": [1, 2]}}}]})),
        Some(reason::BAR_FEATURE)
    );
    assert_eq!(
        gate_reason(json!({"data": [{"y": [1, 2], "visible": "legendonly",
            "marker": {"color": [1, 2]}}]})),
        Some(reason::TRACE_FEATURE)
    );
    assert_eq!(
        gate_reason(sc(json!({"color": [1, "red", 3]}))),
        Some(reason::TRACE_FEATURE)
    );
    // histograms colour their bins through the bar style defaults; the
    // array is checked against the drawn bins in calc, not the values
    let hist = |marker: Value| {
        json!({"data": [{"type": "histogram", "x": [1, 2, 2, 3],
        "marker": marker}]})
    };
    let full = supply(
        &hist(json!({"color": [1, 2], "showscale": true})),
        700.0,
        500.0,
    )
    .unwrap();
    assert!(full.features.contains(Tag::Histogram));
    assert!(full.features.contains(Tag::Colorscale));
    assert!(full.features.contains(Tag::Colorbar));
    assert_eq!(
        gate_reason(hist(json!({"color": [1, "red"], "colorscale": "Viridis"}))),
        Some(reason::HISTOGRAM_FEATURE)
    );
    assert_eq!(
        gate_reason(hist(json!({"line": {"color": [1, 2]}}))),
        Some(reason::HISTOGRAM_FEATURE)
    );
}
