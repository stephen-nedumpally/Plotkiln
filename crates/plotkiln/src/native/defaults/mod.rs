//! The defaults pass, and the gate inside it.
//!
//! Fills in every attribute the native renderer reads, in plotly.js's
//! order (`plots.supplyDefaults`: layout globals, then traces, then the
//! cartesian axes, then the legend), with the user value, then the
//! template value, then the default, as `Lib.coerce` does. While it does
//! so it rejects the figure at the first thing the native renderer cannot
//! draw, with a stable reason code (`native/reason.rs`) and the attribute
//! path.
//!
//! Every user key that a coerce reads is recorded. When the pass is done,
//! [`Gate::unconsumed`] walks the user's figure: a leaf that no coerce read
//! and that is not on the audited ignore list ([`ignored`]) gives
//! `unsupported_key`. Template keys are read only when coerced, so unused
//! template sections never block a figure.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`:
//! `src/lib/coerce.js` (`coerce`, `coerce2`, `coerceFont`),
//! `src/plot_api/plot_template.js` (`newContainer`, `traceTemplater`),
//! `src/plot_api/helpers.js` (`cleanLayout`, parts) and
//! `src/plots/plots.js` (`supplyDefaults` order).

mod axis;
mod bar;
mod boxes;
mod colorscale;
mod grouping;
mod histogram;
mod layout;
mod legend;
mod scatter;
mod trace;

use std::collections::HashSet;

use serde_json::{Map, Value};

use super::coerce::{coerce_leaf, js_number_to_string, validate};
use super::model::{Font, FullFigure, Trace};
use super::reason;
use super::rich::{br_tag_count, Rich};
use super::schema::{self, Attr, Dimensions, Items, Lit, Table, ValType};
use super::tags::{Tag, TagSet};
use super::NotEligible;

/// Result type of the pass: the first reason wins.
pub(crate) type Gated<T> = Result<T, NotEligible>;

/// Shorthand for a gate failure.
pub(crate) fn fail<T>(code: &'static str, detail: impl Into<String>) -> Gated<T> {
    Err(NotEligible::new(code, detail))
}

/// Fills in the full figure or says why the native renderer cannot draw it.
/// `figure` is the prepared figure (typed arrays decoded); `width` and
/// `height` are the figure size in CSS px.
///
/// `allowed` holds the feature tags the gate may admit; a figure that needs
/// any other tag is refused with [`reason::TAG_DENIED`].
pub fn supply(
    figure: &Value,
    width: f64,
    height: f64,
    allowed: TagSet,
) -> Result<FullFigure, NotEligible> {
    let empty = Value::Object(Map::new());
    let data: &[Value] = match figure.get("data") {
        Some(Value::Array(a)) => a,
        _ => &[],
    };
    // cleanLayout works on a copy: the input is not modified.
    let mut layout_in = match figure.get("layout") {
        Some(v @ Value::Object(_)) => v.clone(),
        _ => empty.clone(),
    };
    clean_layout(&mut layout_in)?;
    let mut template = match layout_in.get("template") {
        Some(Value::Object(t)) => Some(Value::Object(t.clone())),
        _ => None,
    };
    if let Some(Value::Object(t)) = template.as_mut() {
        if let Some(l @ Value::Object(_)) = t.get_mut("layout") {
            clean_layout(l)?;
        }
    }

    let mut gate = Gate::new(allowed);
    // `layout.template` is read as a whole by supplyLayoutGlobalDefaults.
    gate.consume("layout.template");

    let tmpl_layout = template
        .as_ref()
        .and_then(|t| t.get("layout"))
        .filter(|v| v.is_object());
    let tmpl_data = template
        .as_ref()
        .and_then(|t| t.get("data"))
        .filter(|v| v.is_object());

    template_items(tmpl_layout)?;

    let lay = Co::new(&layout_in, tmpl_layout, Table::Layout, "layout");
    let mut globals = layout::globals(&mut gate, &lay, width, height)?;

    // The user paths `data[i]`, kept here because the traces borrow them.
    let bases: Vec<String> = (0..data.len()).map(|i| format!("data[{i}]")).collect();
    let traces = trace::data(&mut gate, data, tmpl_data, &bases, &globals)?;

    let (mut xaxis, mut yaxis, plot_bgcolor) =
        axis::axes(&mut gate, &layout_in, tmpl_layout, &globals, &traces)?;
    globals.plot_bgcolor = plot_bgcolor;
    let kinds = (xaxis.axis.kind, yaxis.axis.kind);
    let mut traces = traces;
    // box positions without a position array depend on the axis types
    boxes::positions(
        &mut traces,
        kinds,
        (xaxis.sorted_categories(), yaxis.sorted_categories()),
    )?;
    scatter::check_columns(&traces, kinds.0, kinds.1)?;
    histogram::check_columns(&traces, kinds.0, kinds.1)?;

    // supplyLayoutModuleDefaults: the bar and box modules' layout
    // defaults, then the crossTraceDefaults stage (bar's reads `barmode`,
    // box's `boxmode`; histogram's sets up the bin groups).
    let bar = bar::layout(&mut gate, &layout_in, tmpl_layout, &traces, kinds)?;
    let box_layout = boxes::layout(&mut gate, &layout_in, tmpl_layout, &traces);
    let bin_groups = trace::cross_trace_defaults(
        &mut gate,
        &mut traces,
        bar.as_ref(),
        box_layout.as_ref(),
        kinds,
    )?;
    let stack_bars = bar.is_some_and(|b| b.mode == super::model::BarMode::Stack);

    // The category lists as calc leaves them, which needs the bin groups:
    // a histogram's calc adds the positions of its whole group.
    let members: Vec<Vec<usize>> = bin_groups.iter().map(|(_, m)| m.clone()).collect();
    let feed = histogram::category_feed(&traces, &members, 'x');
    axis::finish_categories(&mut gate, &mut xaxis, &traces, &feed, "layout.xaxis")?;
    let feed = histogram::category_feed(&traces, &members, 'y');
    axis::finish_categories(&mut gate, &mut yaxis, &traces, &feed, "layout.yaxis")?;
    let (xaxis, yaxis) = (xaxis.axis, yaxis.axis);

    let legend = legend::legend(
        &mut gate,
        &layout_in,
        tmpl_layout,
        &globals,
        &traces,
        stack_bars,
    )?;
    globals.showlegend = legend.is_some();

    // supplyLayoutModuleDefaults: the colour scale component's layout
    // defaults (`layout.colorscale`, the colour axes the traces name).
    let (color_axes, layout_scales) =
        colorscale::layout(&mut gate, &lay, &layout_in, tmpl_layout, &traces, &globals)?;
    // phase-4 review, R2: the colour bars a figure may draw
    {
        use crate::native::components::colorscale::{containers, ScaleSource};
        let own = traces
            .iter()
            .filter_map(|t| t.drawn.as_ref())
            .flat_map(|t| containers(t).into_iter().flatten())
            .filter(|c| matches!(&c.source, ScaleSource::Own(o) if o.showscale))
            .count();
        let bars = own + color_axes.iter().filter(|a| a.opts.showscale).count();
        if bars > MAX_COLORBARS {
            return fail(
                reason::WORK_LIMIT,
                format!("data: {bars} colour bars (most {MAX_COLORBARS})"),
            );
        }
    }

    gate.unconsumed(&layout_in, data)?;

    // Positions in `traces` to positions among the drawn traces.
    let mut drawn_index = Vec::with_capacity(traces.len());
    let mut n_drawn = 0;
    for t in &traces {
        drawn_index.push(t.drawn.is_some().then_some(n_drawn));
        n_drawn += usize::from(t.drawn.is_some());
    }
    let mut traces: Vec<Trace> = traces.into_iter().filter_map(|t| t.drawn).collect();
    let bin_groups: Vec<super::model::BinGroup> = bin_groups
        .into_iter()
        .enumerate()
        .map(|(g, (mut group, members))| {
            group.traces = members.iter().filter_map(|&i| drawn_index[i]).collect();
            for &i in &group.traces {
                if let Trace::Histogram(h) = &mut traces[i] {
                    h.group = Some(g);
                }
            }
            group
        })
        .collect();
    let points: usize = traces.iter().map(Trace::len).sum();
    if points > MAX_POINTS {
        return fail(
            reason::TRACE_FEATURE,
            format!("data: {points} points (most {MAX_POINTS})"),
        );
    }
    // Stack groups (positions merged by insertion) and marker sizes given
    // per point (one autorange bound per point when the pads grow with
    // the values) are quadratic in plotly.js, and the ports follow it. The
    // native route has no time limit, so it draws them up to a smaller
    // count; the fallback, which has one, draws the rest.
    let quadratic: usize = traces
        .iter()
        .filter_map(|t| match t {
            Trace::Scatter(s)
                if s.stack.is_some()
                    || matches!(s.marker_size, super::model::MarkerSize::Array(_)) =>
            {
                Some(s.len)
            }
            _ => None,
        })
        .sum();
    if quadratic > MAX_QUADRATIC_POINTS {
        return fail(
            reason::TRACE_FEATURE,
            format!(
                "data: {quadratic} points in stack groups or with per-point marker sizes (most {MAX_QUADRATIC_POINTS})"
            ),
        );
    }
    if !traces
        .iter()
        .any(|t| t.visible() == super::model::Visible::Yes)
    {
        return fail(reason::NO_VISIBLE_DATA, "data");
    }

    Ok(FullFigure {
        width,
        height,
        font: globals.font,
        title: globals.title,
        margin: globals.margin,
        paper_bgcolor: globals.paper_bgcolor,
        plot_bgcolor: globals.plot_bgcolor,
        minreducedwidth: globals.minreducedwidth,
        minreducedheight: globals.minreducedheight,
        separators: globals.separators,
        showlegend: globals.showlegend,
        legend,
        xaxis,
        yaxis,
        bar,
        boxes: box_layout,
        bin_groups,
        traces,
        features: gate.used,
        color_axes,
        layout_scales,
    })
}

/// Port of the parts of `src/plot_api/helpers.js` `cleanLayout` that touch
/// what the native renderer reads. Parts that only matter to features the
/// gate rejects anyway (annotations, shapes, images, scenes) are left out.
fn clean_layout(layout: &mut Value) -> Gated<()> {
    let Value::Object(map) = layout else {
        return Ok(());
    };
    for (old, new) in [("xaxis1", "xaxis"), ("yaxis1", "yaxis")] {
        if let Some(v) = map.remove(old) {
            if !map.contains_key(new) && truthy(&v) {
                map.insert(new.into(), v);
            }
        }
    }
    for key in ["xaxis", "yaxis"] {
        let Some(Value::Object(ax)) = map.get_mut(key) else {
            continue;
        };
        if !ax.get("type").map(truthy).unwrap_or(false) {
            let isdate = ax.get("isdate").cloned().unwrap_or(Value::Null);
            let islog = ax.get("islog").cloned().unwrap_or(Value::Null);
            if truthy(&isdate) {
                ax.insert("type".into(), Value::String("date".into()));
            } else if truthy(&islog) {
                ax.insert("type".into(), Value::String("log".into()));
            } else if isdate == Value::Bool(false) && islog == Value::Bool(false) {
                ax.insert("type".into(), Value::String("linear".into()));
            }
        }
        if let Some(Value::String(a)) = ax.get("autorange") {
            if a == "withzero" || a == "tozero" {
                ax.insert("autorange".into(), Value::Bool(true));
                ax.insert("rangemode".into(), Value::String("tozero".into()));
            }
        }
        if ax.get("insiderange").map(truthy).unwrap_or(false) {
            ax.remove("range");
        }
        ax.remove("islog");
        ax.remove("isdate");
        ax.remove("categories");
        if let Some(Value::Array(d)) = ax.get("domain") {
            if d.is_empty() {
                ax.remove("domain");
            }
        }
    }
    if let Some(Value::Object(legend)) = map.get_mut("legend") {
        let num = |v: Option<&Value>| v.and_then(Value::as_f64);
        if let Some(x) = num(legend.get("x")) {
            if x > 3.0 {
                legend.insert("x".into(), Value::from(1.02));
                legend.insert("xanchor".into(), Value::from("left"));
            } else if x < -2.0 {
                legend.insert("x".into(), Value::from(-0.02));
                legend.insert("xanchor".into(), Value::from("right"));
            }
        }
        if let Some(y) = num(legend.get("y")) {
            if y > 3.0 {
                legend.insert("y".into(), Value::from(1.02));
                legend.insert("yanchor".into(), Value::from("bottom"));
            } else if y < -2.0 {
                legend.insert("y".into(), Value::from(-0.02));
                legend.insert("yanchor".into(), Value::from("top"));
            }
        }
    }
    Ok(())
}

/// The record of which user keys a coerce read, and of the feature tags
/// the figure needed.
#[derive(Default, Debug)]
pub(crate) struct Gate {
    consumed: HashSet<String>,
    /// Tags this render may admit.
    allowed: TagSet,
    /// Tags admitted so far.
    used: TagSet,
}

impl Gate {
    pub(crate) fn new(allowed: TagSet) -> Gate {
        Gate {
            allowed,
            ..Gate::default()
        }
    }

    /// Admits a feature outside the phase-2 base. Every such admission goes
    /// through here: it refuses with [`reason::TAG_DENIED`] when `tag` is
    /// not allowed, and otherwise records the tag on the figure. `path` is
    /// the user attribute that needed it (for the refusal's detail).
    pub(crate) fn feature(&mut self, tag: Tag, path: &str) -> Gated<()> {
        debug_assert!(tag.landed(), "tag {tag} recorded before it landed");
        if !self.allowed.contains(tag) {
            return fail(reason::TAG_DENIED, format!("{tag} at {path}"));
        }
        self.used.insert(tag);
        Ok(())
    }

    /// Records a user path (`layout.xaxis.title.text`, `data[0].marker`)
    /// as read. A path covers everything under it.
    pub(crate) fn consume(&mut self, path: impl Into<String>) {
        self.consumed.insert(path.into());
    }

    fn is_consumed(&self, path: &str) -> bool {
        if self.consumed.contains(path) {
            return true;
        }
        // Ancestors: cut at each '.' and '['.
        for (i, c) in path.char_indices().rev() {
            if (c == '.' || c == '[') && self.consumed.contains(&path[..i]) {
                return true;
            }
        }
        false
    }

    /// Walks the user's layout and traces; the first leaf that no coerce
    /// read and that is not ignored gives a reason.
    fn unconsumed(&self, layout: &Value, data: &[Value]) -> Gated<()> {
        // An extra cartesian axis is drawn even when it is empty and no
        // trace uses it: cartesian supplyLayoutDefaults also takes the axis
        // names it finds among the layout keys.
        if let Value::Object(m) = layout {
            for k in m.keys() {
                let extra_axis = (k.starts_with("xaxis") || k.starts_with("yaxis"))
                    && k.len() > 5
                    && k[5..].bytes().all(|b| b.is_ascii_digit());
                if extra_axis && !m[k].is_null() {
                    return fail(reason::SUBPLOT, format!("layout.{k}"));
                }
            }
        }
        let mut leaves = Vec::new();
        collect_leaves(layout, "layout".to_string(), &mut leaves);
        for (i, t) in data.iter().enumerate() {
            collect_leaves(t, format!("data[{i}]"), &mut leaves);
        }
        for path in leaves {
            if self.is_consumed(&path) || ignored(&path) {
                continue;
            }
            return fail(unconsumed_reason(&path), path);
        }
        Ok(())
    }
}

/// Every leaf under `v`: non-object values (arrays included). Empty
/// objects have no leaves. JSON `null` is plotly.js's "unset" and is
/// skipped.
fn collect_leaves(v: &Value, path: String, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            for (k, child) in m {
                collect_leaves(child, format!("{path}.{k}"), out);
            }
        }
        Value::Null => {}
        _ => out.push(path),
    }
}

/// Top-level layout keys of components the native renderer does not draw.
const LAYOUT_COMPONENTS: &[&str] = &[
    "annotations",
    "shapes",
    "images",
    "sliders",
    "updatemenus",
    "selections",
    "grid",
    "coloraxis",
    "colorscale",
];

/// Subplot containers other than the one xy pair.
const SUBPLOT_PREFIXES: &[&str] = &[
    "xaxis", "yaxis", "polar", "geo", "scene", "ternary", "mapbox", "map", "smith",
];

fn unconsumed_reason(path: &str) -> &'static str {
    if let Some(rest) = path.strip_prefix("layout.") {
        let top = rest.split(['.', '[']).next().unwrap_or("");
        if LAYOUT_COMPONENTS
            .iter()
            .any(|c| top == *c || top.starts_with("coloraxis"))
        {
            return reason::LAYOUT_COMPONENT;
        }
        for p in SUBPLOT_PREFIXES {
            if let Some(n) = top.strip_prefix(p) {
                if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) {
                    return reason::SUBPLOT;
                }
                if n.is_empty() && *p != "xaxis" && *p != "yaxis" {
                    return reason::SUBPLOT;
                }
            }
        }
    }
    reason::UNSUPPORTED_KEY
}

/// Keys that cannot change a static image, audited against plotly.js:
/// interaction and hover settings, ids, revision counters, and layout
/// settings that only other trace types read. Matched on any path
/// component (array indices stripped).
const IGNORED_KEYS: &[&str] = &[
    // interaction and hover
    "hoverinfo",
    "hoverlabel",
    "hovertemplate",
    "hovertemplatefallback",
    "hovertext",
    "hoveron",
    "hovermode",
    "hoverdistance",
    "hoversubplots",
    "hoversort",
    "hoveranywhere",
    "hoverformat",
    "xhoverformat",
    "yhoverformat",
    "unifiedhovertitle",
    "clickmode",
    "clickanywhere",
    "dragmode",
    "selectdirection",
    "spikedistance",
    "showspikes",
    "spikecolor",
    "spikethickness",
    "spikedash",
    "spikemode",
    "spikesnap",
    "modebar",
    "modebardisable",
    "fixedrange",
    "newshape",
    "activeshape",
    "newselection",
    "activeselection",
    "selected",
    "unselected",
    "itemclick",
    "itemdoubleclick",
    "groupclick",
    "groupdoubleclick",
    "titleclick",
    "titledoubleclick",
    "transition",
    // ids and revisions
    "uid",
    "ids",
    "customdata",
    "meta",
    "uirevision",
    "datarevision",
    "editrevision",
    "selectionrevision",
    "computed",
    "legendrank",
    // trace modules' layout settings, read only when such traces exist:
    // bar::layout coerces the bar ones when a bar trace is drawn
    "barmode",
    "bargap",
    "bargroupgap",
    "barnorm",
    "barcornerradius",
    "boxmode",
    "boxgap",
    "boxgroupgap",
    "violinmode",
    "violingap",
    "violingroupgap",
    "waterfallmode",
    "waterfallgap",
    "waterfallgroupgap",
    "funnelmode",
    "funnelgap",
    "funnelgroupgap",
    "piecolorway",
    "extendpiecolors",
    "sunburstcolorway",
    "extendsunburstcolors",
    "treemapcolorway",
    "extendtreemapcolors",
    "iciclecolorway",
    "extendiciclecolors",
    "funnelareacolorway",
    "extendfunnelareacolors",
    "hiddenlabels",
    // text settings when used only for hover
    "uniformtext",
];

/// Whether a user path is on the audited ignore list.
pub(crate) fn ignored(path: &str) -> bool {
    path.split('.').any(|comp| {
        let name = comp.split('[').next().unwrap_or(comp);
        IGNORED_KEYS.contains(&name)
    })
}

// ---------------------------------------------------------------------
// Containers and coerce
// ---------------------------------------------------------------------

/// One input container with its template part: the `containerIn` and
/// `containerOut._template` of a plotly.js coerce call.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Co<'a> {
    input: &'a Value,
    template: Option<&'a Value>,
    table: Table,
    base: &'a str,
    /// Prepended to every attribute name looked up in `table`: a nested
    /// container read on its own ([`Co::sub`]), such as a colour bar.
    table_prefix: &'static str,
}

impl<'a> Co<'a> {
    pub(crate) fn new(
        input: &'a Value,
        template: Option<&'a Value>,
        table: Table,
        base: &'a str,
    ) -> Co<'a> {
        Co {
            input,
            template: template.filter(|t| t.is_object()),
            table,
            base,
            table_prefix: "",
        }
    }

    /// The nested container `key` (an object, else nothing) with its
    /// template part, read as a container of its own: plotly.js's
    /// `coerce` on `containerIn.colorbar` with `Template.newContainer`.
    /// `base` is its user path; `table_prefix` is `key` and a dot, the
    /// prefix of its attributes in this container's table.
    pub(crate) fn sub<'b>(&self, key: &str, base: &'b str, table_prefix: &'static str) -> Co<'b>
    where
        'a: 'b,
    {
        Co {
            input: nested_get(self.input, key)
                .filter(|v| v.is_object())
                .unwrap_or(&NULL),
            template: self.peek_template(key).filter(|t| t.is_object()),
            table: self.table,
            base,
            table_prefix,
        }
    }

    /// The user path of an attribute (for the consumed set and reasons).
    pub(crate) fn path(&self, attr: &str) -> String {
        format!("{}.{}", self.base, attr)
    }

    /// The raw user value at `attr` (dotted), without recording it.
    pub(crate) fn peek(&self, attr: &str) -> Option<&'a Value> {
        nested_get(self.input, attr)
    }

    /// The raw user value at `attr`, a JSON `null` included
    /// (`nestedProperty(container, attr).get() !== undefined`, plotly.js's
    /// `containerIn[attr] !== undefined`).
    pub(crate) fn peek_raw(&self, attr: &str) -> Option<&'a Value> {
        let mut cur = self.input;
        for part in attr.split('.') {
            cur = cur.as_object()?.get(part)?;
        }
        Some(cur)
    }

    /// The raw template value at `attr`.
    pub(crate) fn peek_template(&self, attr: &str) -> Option<&'a Value> {
        self.template.and_then(|t| nested_get(t, attr))
    }

    /// Records `attr` as read, also when an object was expected on its path
    /// and the user gave something else (plotly.js's `nestedProperty` then
    /// returns `undefined`, so the value is ignored by plotly.js too).
    pub(crate) fn mark_read(&self, gate: &mut Gate, attr: &str) {
        let parts: Vec<&str> = attr.split('.').collect();
        let mut cur = self.input;
        for (i, part) in parts.iter().enumerate() {
            match cur {
                Value::Object(m) => match m.get(*part) {
                    Some(v) => cur = v,
                    None => return,
                },
                Value::Null => return,
                _ => {
                    // A non-object on the way: plotly.js ignores it.
                    gate.consume(self.path(&parts[..i].join(".")));
                    return;
                }
            }
        }
        if !cur.is_null() {
            gate.consume(self.path(attr));
        }
    }

    /// Marks everything under `attr` as read without reading it: plotly.js
    /// skips it under the same condition (for example `marker.*` when the
    /// mode has no markers).
    pub(crate) fn skip(&self, gate: &mut Gate, attr: &str) {
        gate.consume(self.path(attr));
    }

    /// The schema entry for `attr`.
    pub(crate) fn attr(&self, attr: &str) -> &'static Attr {
        let found = if self.table_prefix.is_empty() {
            schema::lookup(self.table, attr)
        } else {
            schema::lookup(self.table, &format!("{}{attr}", self.table_prefix))
        };
        found.unwrap_or_else(|| {
            panic!(
                "no schema entry for {:?}.{}{attr}",
                self.table, self.table_prefix
            )
        })
    }

    /// Port of `Lib.coerce` with the schema entry of `attr`.
    pub(crate) fn coerce(&self, gate: &mut Gate, attr: &str, dflt: Option<Value>) -> Value {
        let a = self.attr(attr);
        self.coerce_with(gate, a, attr, dflt)
    }

    /// Port of `Lib.coerce` (src/lib/coerce.js `exports.coerce`) with an
    /// explicit attribute definition. `None` as `dflt` means plotly.js's
    /// `undefined`: the schema default is used.
    pub(crate) fn coerce_with(
        &self,
        gate: &mut Gate,
        a: &Attr,
        attr: &str,
        dflt: Option<Value>,
    ) -> Value {
        let dflt = dflt.unwrap_or_else(|| a.dflt_value());
        self.mark_read(gate, attr);
        let user = nested_get(self.input, attr);
        let mut template_live = self.template.is_some();
        let v = match user {
            Some(v) => v.clone(),
            None => {
                // "already used the template value, so short-circuit the
                // second check"
                template_live = false;
                self.peek_template(attr).cloned().unwrap_or(Value::Null)
            }
        };
        let out = coerce_leaf(a, &v, &dflt);
        // "in case v was provided but invalid, try the template again so
        // it still overrides the regular default"
        // plotly.js retries only when `out === dflt`. Other types give the
        // default for every value `validate` rejects; a subplot id does
        // not: its validate tests `counterRegex(dflt)`, its coerce the
        // attribute's own regex, so `marker.coloraxis: 'coloraxis'` stays.
        let kept_subplot_id = a.val_type == ValType::SubplotId && !out.is_null() && out != dflt;
        if template_live && !kept_subplot_id && !validate(a, &v) {
            let t = self.peek_template(attr).cloned().unwrap_or(Value::Null);
            return coerce_leaf(a, &t, &dflt);
        }
        out
    }

    /// Port of `Lib.coerce2`: the coerced value, and whether the user gave
    /// one (not `null`). plotly.js returns `false` in place of the value
    /// when the user gave none; callers use the flag for that.
    pub(crate) fn coerce2(
        &self,
        gate: &mut Gate,
        attr: &str,
        dflt: Option<Value>,
    ) -> (Value, bool) {
        let given = self.peek(attr).is_some();
        let out = self.coerce(gate, attr, dflt);
        (out, given)
    }

    /// Records the whole container as read (plotly.js ignores the rest of
    /// it, for example an invisible trace).
    pub(crate) fn consume_all(&self, gate: &mut Gate) {
        gate.consume(self.base.to_string());
    }

    /// Port of `Lib.coerceFont` with every option on: coerces
    /// `family size color weight style variant lineposition textcase
    /// shadow` under `prefix`, with `dflt` as the default object.
    /// Features the native renderer cannot draw are gate reasons.
    pub(crate) fn font(
        &self,
        gate: &mut Gate,
        prefix: &str,
        dflt: Option<&FontDflt>,
    ) -> Gated<Font> {
        let d = |v: Option<Value>| v;
        let fam = self.coerce(
            gate,
            &format!("{prefix}.family"),
            d(dflt.map(|f| Value::from(f.family.clone()))),
        );
        let size = self.coerce(
            gate,
            &format!("{prefix}.size"),
            d(dflt.map(|f| num_value(f.size))),
        );
        let color = self.coerce(
            gate,
            &format!("{prefix}.color"),
            d(dflt.map(|f| Value::from(f.color.clone()))),
        );
        let weight = self.coerce(
            gate,
            &format!("{prefix}.weight"),
            d(dflt.map(|f| f.weight.clone())),
        );
        let style = self.coerce(
            gate,
            &format!("{prefix}.style"),
            d(dflt.map(|f| Value::from(f.style.clone()))),
        );
        let variant = self.coerce(
            gate,
            &format!("{prefix}.variant"),
            d(dflt.map(|f| Value::from(f.variant.clone()))),
        );
        let linepos = self.coerce(
            gate,
            &format!("{prefix}.lineposition"),
            d(dflt.map(|f| Value::from(f.lineposition.clone()))),
        );
        let textcase = self.coerce(
            gate,
            &format!("{prefix}.textcase"),
            d(dflt.map(|f| Value::from(f.textcase.clone()))),
        );
        let shadow = self.coerce(
            gate,
            &format!("{prefix}.shadow"),
            d(dflt.map(|f| Value::from(f.shadow.clone()))),
        );

        let checks: [(&str, &Value, &[&str]); 4] = [
            ("variant", &variant, &["normal"]),
            ("lineposition", &linepos, &["none"]),
            ("textcase", &textcase, &["normal"]),
            ("shadow", &shadow, &["none"]),
        ];
        for (name, v, ok) in checks {
            if !ok.contains(&js_str(v).as_str()) {
                return fail(reason::FONT_FEATURE, self.path(&format!("{prefix}.{name}")));
            }
        }
        let weight_s = js_str(&weight);
        if !matches!(weight_s.as_str(), "normal" | "bold" | "400" | "700") {
            return fail(reason::FONT_FEATURE, self.path(&format!("{prefix}.weight")));
        }
        let style_s = js_str(&style);
        if style_s != "normal" {
            return fail(reason::FONT_FEATURE, self.path(&format!("{prefix}.style")));
        }
        let family = js_str(&fam);
        // A backslash, semicolon or control character in a family name is written
        // into the CSS of the text's style attribute, where it can end a
        // quoted name early (review, phase 2). No real font needs either.
        if family
            .chars()
            .any(|c| c == '\\' || c == ';' || c.is_control())
        {
            return fail(reason::FONT_FEATURE, self.path(&format!("{prefix}.family")));
        }
        Ok(Font {
            family,
            size: num(&size),
            color: js_str(&color),
            weight: weight_s,
            style: style_s,
        })
    }
}

/// A font as a default object for [`Co::font`] (`dfltObj` in
/// `coerceFont`), with the fields the model drops.
#[derive(Clone, Debug)]
pub(crate) struct FontDflt {
    pub family: String,
    pub size: f64,
    pub color: String,
    pub weight: Value,
    pub style: String,
    pub variant: String,
    pub lineposition: String,
    pub textcase: String,
    pub shadow: String,
}

impl FontDflt {
    /// The default object from a coerced font (all features at their
    /// plain values, since [`Co::font`] rejected anything else).
    pub(crate) fn from_font(f: &Font) -> FontDflt {
        FontDflt {
            family: f.family.clone(),
            size: f.size,
            color: f.color.clone(),
            weight: weight_value(&f.weight),
            style: f.style.clone(),
            variant: "normal".into(),
            lineposition: "none".into(),
            textcase: "normal".into(),
            shadow: "none".into(),
        }
    }

    /// `extendFlat(dfltObj, overrideDflt)` for size and colour.
    pub(crate) fn with(mut self, size: Option<f64>, color: Option<String>) -> FontDflt {
        if let Some(s) = size {
            self.size = s;
        }
        if let Some(c) = color {
            self.color = c;
        }
        self
    }
}

fn weight_value(w: &str) -> Value {
    match w.parse::<f64>() {
        Ok(n) => num_value(n),
        Err(_) => Value::from(w),
    }
}

pub(crate) static NULL: Value = Value::Null;

/// `nestedProperty(container, path).get()` for a dotted path of object
/// keys: `None` for a missing key, a JSON `null`, or a non-object on the
/// way.
pub(crate) fn nested_get<'v>(v: &'v Value, path: &str) -> Option<&'v Value> {
    let mut cur = v;
    for part in path.split('.') {
        cur = cur.as_object()?.get(part)?;
    }
    (!cur.is_null()).then_some(cur)
}

/// A number from a coerced value (NaN when not a number).
pub(crate) fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

/// A JSON number for `x` (integers stay integers, as `coerce.rs` does).
pub(crate) fn num_value(x: f64) -> Value {
    super::coerce::num_value(x)
}

/// `String(v)` for a coerced scalar; `''` for undefined.
pub(crate) fn js_str(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::Array(a) => a.iter().map(js_str).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// JavaScript truthiness of a JSON value (`Null` is `undefined`).
pub(crate) fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|x| x != 0.0 && !x.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// An ad-hoc enumerated attribute, for the definitions plotly.js builds
/// inline (`anchor`, `side`, `ticklabelposition`, `scattermode`, ...).
pub(crate) fn enumerated(path: &'static str, values: &'static [Lit]) -> Attr {
    Attr {
        path,
        val_type: ValType::Enumerated,
        dflt: None,
        values,
        min: None,
        max: None,
        array_ok: false,
        no_blank: false,
        strict: false,
        coerce_number: false,
        flags: &[],
        extras: &[],
        items: Items::None,
        free_length: false,
        dimensions: Dimensions::One,
        regex: None,
    }
}

/// An ad-hoc number attribute with bounds (legend `x` and `y`).
pub(crate) fn number(path: &'static str, min: f64, max: f64) -> Attr {
    Attr {
        val_type: ValType::Number,
        min: Some(min),
        max: Some(max),
        ..enumerated(path, &[])
    }
}

/// Shown text the native renderer can draw: plain text, or the rich text
/// [`Rich::parse`] admits (phase 3, D3), which records the `rich_text` tag
/// when the markup changes what is drawn (tags, entities, newlines).
pub(crate) fn check_text(gate: &mut Gate, text: &str, path: impl Fn() -> String) -> Gated<()> {
    // Characters XML 1.0 does not allow: the fallback's serialiser drops
    // them after plotly.js has measured the text with them, which the
    // native route does not reproduce (review, phase 2).
    if text.chars().any(|c| {
        (c.is_control() && !matches!(c, '\t' | '\n' | '\r')) || c == '\u{FFFE}' || c == '\u{FFFF}'
    }) {
        return fail(reason::UNSUPPORTED_VALUE, path());
    }
    // Text layout in usvg grows faster than linearly with length (a 50k
    // character title takes 1.5 s); no plot label needs this much.
    if text.chars().count() > MAX_TEXT_CHARS {
        return fail(reason::UNSUPPORTED_VALUE, path());
    }
    match Rich::parse(text) {
        Err(why) => fail(reason::RICH_TEXT, format!("{} ({why})", path())),
        Ok(r) if r.as_plain() == Some(text) => Ok(()),
        Ok(_) => gate.feature(Tag::RichText, &path()),
    }
}

/// [`check_text`] for an axis title: axes.js counts a title's extra lines
/// with `BR_TAG_ALL` on the raw text, which differs from the drawn lines
/// for odd `<br ...>` forms; those are refused.
pub(crate) fn check_title_text(
    gate: &mut Gate,
    text: &str,
    path: impl Fn() -> String,
) -> Gated<()> {
    check_text(gate, text, &path)?;
    if let Ok(r) = Rich::parse(text) {
        if br_tag_count(text) + 1 != r.line_count() {
            return fail(reason::RICH_TEXT, format!("{} (br_count)", path()));
        }
    }
    Ok(())
}

/// Longest shown text (title, trace name, tick label) the native route
/// draws.
pub(crate) const MAX_TEXT_CHARS: usize = 1000;

/// Most points the native route draws in one figure. The SVG text and its
/// parse grow with the point count (20k markers take about 150 ms warm), and
/// usvg stops at a fixed node limit near a million.
pub(crate) const MAX_POINTS: usize = 100_000;

/// Most colour bars in one figure (phase-4 review, R2). Every `_doPlot`
/// round draws every colour bar, and each bar is a margin pusher that can
/// add rounds, so the cost grows with the square of the count; see
/// [`crate::native::reason::WORK_LIMIT`].
pub const MAX_COLORBARS: usize = 20;

/// Most stops in one colour scale (phase-4 review, R4): every stop is a
/// gradient stop in the SVG.
pub const MAX_SCALE_STOPS: usize = 256;

/// Most `tickvals` or `ticktext` entries on an axis or a colour bar
/// (phase-4 review, R5).
pub const MAX_TICKVALS: usize = 1000;

/// Most ticks the native route lays out on one axis (phase-4 review, R3,
/// R5): plotly.js's own cap for an axis up to 1,000 px long. calcTicks
/// stops once it holds more than `Math.max(1000, ax._length)` values, so it
/// never gives more than 1,001 there; only an axis longer than 1,000 px
/// with a tiny `dtick` gets more, and every tick label is measured. Found
/// after `calcTicks`, so it is a late refusal.
pub const MAX_TICKS: usize = 1001;

/// Most ticks on one colour bar: the same 1,001 as [`MAX_TICKS`] (a bar
/// longer than 1,000 px could get more).
pub const MAX_COLORBAR_TICKS: usize = 1001;

/// Most ticks on all the colour bars of a figure together (phase-4 review,
/// R2, R3): with [`MAX_COLORBARS`] bars this bounds the colour-bar labels
/// measured and drawn. Three bars at plotly.js's own cap fit. A late
/// refusal, as [`MAX_TICKS`] is.
pub const MAX_COLORBAR_TICKS_TOTAL: usize = 3003;

/// Longest colour bar in px (phase-4 review, R3): the figure size limit.
/// A longer bar (`len` in pixels, or a fraction of the figure height or
/// width) is refused before layout.
pub const MAX_COLORBAR_PX: f64 = 20_000.0;

/// Most points in stack groups and in traces with per-point marker sizes,
/// whose autorange and stacking passes are quadratic (review, phase 3:
/// 100k sized markers took 14 s, two 50k stacks 5 s). At this count the
/// worst case measured is under 1 s.
pub(crate) const MAX_QUADRATIC_POINTS: usize = 20_000;

/// plotly.js `plot_template.js` `arrayTemplater` adds every item with a
/// non-empty string `name` in a template's layout array (annotations,
/// shapes, ...) to the figure even when the user gave none
/// (`array_container_defaults.js`). The native route draws none of those
/// components, so such a template is refused (review, phase 2).
fn template_items(tmpl_layout: Option<&Value>) -> Gated<()> {
    let Some(Value::Object(t)) = tmpl_layout else {
        return Ok(());
    };
    for (key, v) in t {
        if !LAYOUT_COMPONENTS.contains(&key.as_str()) {
            continue;
        }
        let named = |item: &Value| {
            item.get("name")
                .and_then(Value::as_str)
                .is_some_and(|n| !n.is_empty())
        };
        if let Value::Array(items) = v {
            if items.iter().any(named) {
                return fail(
                    reason::LAYOUT_COMPONENT,
                    format!("layout.template.layout.{key}"),
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
