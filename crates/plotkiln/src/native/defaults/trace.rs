//! The trace-defaults dispatcher: ports of src/plots/plots.js
//! `supplyDataDefaults` (colour counting, the trace templater, `_modules`)
//! and `supplyTraceDefaults`, which hands each trace to its module's
//! `supplyDefaults` ([`super::scatter`], [`super::bar`],
//! [`super::histogram`], [`super::boxes`]), and of the
//! crossTraceDefaults stage of `plots.supplyDefaults`, which runs each
//! visible module's `crossTraceDefaults` in `_visibleModules` order.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use serde_json::Value;

use super::bar::{bar_defaults, BarDefaults};
use super::boxes::{box_defaults, BoxDefaults};
use super::grouping::AlignmentGroups;
use super::histogram::{histogram_defaults, HistDefaults};
use super::layout::Globals;
use super::scatter::{scatter_defaults, ScatterDefaults, StackState};
use super::{fail, js_str, num, truthy, Co, Gate, Gated};
use crate::native::model::{AxisType, BarLayout, BinGroup, BoxLayout, Orientation, Trace, Visible};
use crate::native::reason;
use crate::native::schema::Table;
use crate::native::tags::Tag;

/// A trace module (`traceOut._module`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TraceModule {
    Scatter,
    Bar,
    Histogram,
    Box,
}

/// What `supplyTraceDefaults` sets on every trace with points.
pub(super) struct Common {
    pub index: usize,
    pub visible: Visible,
    pub name: String,
    pub showlegend: bool,
    pub legendgroup: String,
    pub legendrank: f64,
    pub legendwidth: f64,
    pub opacity: f64,
}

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
    /// The position axis of an `'oriented'` (bar) trace: `'y'` for
    /// `orientation: 'h'`, else `'x'` (also when the trace is invisible or
    /// `_length` is 0, where orientation was never coerced). Cartesian
    /// layout_defaults.js turns grid lines off by default there (`noGrids`).
    pub position_axis: Option<char>,
    /// `traceOut._module`.
    pub module: TraceModule,
    /// The input of a histogram, which histogram cross-trace defaults
    /// coerce bin attributes from (`None` for other traces).
    pub co: Option<Co<'a>>,
    /// The size axis of a histogram whose `orientation` was coerced
    /// (`{v: 'y', h: 'x'}[orientation]`): type_defaults.js makes it linear
    /// when the histogram is the first trace with data on it.
    pub hist_size_axis: Option<char>,
    /// A histogram with `visible` truthy and no points (plotly.js turns it
    /// invisible after coercing `orientation`).
    pub hist_empty: bool,
    /// The position letter of a box trace (`{v: 'x', h: 'y'}[orientation
    /// || 'v']`), also for a hidden one; `None` for other traces.
    pub box_pos: Option<char>,
    /// `traceOut.name` of a box trace (type_defaults.js reads it).
    pub box_name: String,
    /// The input of a box trace, which box cross-trace defaults coerce
    /// the grouping attributes from.
    pub box_co: Option<Co<'a>>,
}

/// `traceTemplater`: the template lists per trace type, each with its own
/// counter.
struct Templater<'a> {
    data: Option<&'a Value>,
    counts: std::collections::HashMap<String, usize>,
}

impl<'a> Templater<'a> {
    fn new(data_template: Option<&'a Value>) -> Templater<'a> {
        Templater {
            data: data_template,
            counts: std::collections::HashMap::new(),
        }
    }

    /// Port of plot_template.js `traceTemplater` `newTrace`: the template
    /// item for the next trace of type `ty`, cycling through
    /// `template.data[ty]`.
    fn next(&mut self, ty: &str) -> Option<&'a Value> {
        let list = self
            .data
            .and_then(|d| d.get(ty))
            .and_then(Value::as_array)
            .filter(|a| !a.is_empty())?;
        let count = self.counts.entry(ty.to_string()).or_insert(0);
        let item = &list[*count % list.len()];
        *count += 1;
        item.is_object().then_some(item)
    }
}

/// Port of `plots.supplyDataDefaults` / `supplyTraceDefaults` for scatter
/// and bar traces.
pub(crate) fn data<'a>(
    gate: &mut Gate,
    data: &'a [Value],
    data_template: Option<&'a Value>,
    bases: &'a [String],
    globals: &Globals,
) -> Gated<Vec<TraceOut<'a>>> {
    let mut templater = Templater::new(data_template);
    let mut color_cnt = 0usize;
    let mut stacks = StackState::default();
    let mut out: Vec<TraceOut<'a>> = Vec::with_capacity(data.len());
    for (i, trace_in) in data.iter().enumerate() {
        if !trace_in.is_object() {
            return fail(reason::UNSUPPORTED_VALUE, bases[i].clone());
        }
        let ty = trace_in
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("scatter");
        let table = match ty {
            "scatter" => Table::Scatter,
            "bar" => Table::Bar,
            "histogram" => Table::Histogram,
            "box" => Table::Box,
            "histogram2d" | "histogram2dcontour" => {
                return fail(reason::HISTOGRAM_FEATURE, format!("{}.type", bases[i]))
            }
            _ => return fail(reason::TRACE_TYPE, format!("{}.type", bases[i])),
        };
        let template = templater.next(ty);
        let co = Co::new(trace_in, template, table, &bases[i]);
        co.mark_read(gate, "type");
        if ty == "bar" {
            gate.feature(Tag::Bar, &co.path("type"))?;
        }
        if ty == "box" {
            gate.feature(Tag::Box, &co.path("type"))?;
        }
        if ty == "histogram" {
            // drawn by the bar module
            gate.feature(Tag::Histogram, &co.path("type"))?;
            gate.feature(Tag::Bar, &co.path("type"))?;
        }
        let t = trace_defaults(gate, &co, ty, i, color_cnt, globals, &mut stacks)?;
        // `if(fullTrace._input.visible !== false) colorCnt++;`
        if trace_in.get("visible") != Some(&Value::Bool(false)) {
            color_cnt += 1;
        }
        // stack_defaults.js: an `orientation` found after the group's first
        // trace changes the default fill of the traces before it.
        if let Some((members, fill)) = stacks.reset.take() {
            for m in members {
                if let Some(Trace::Scatter(sc)) = &mut out[m].drawn {
                    // `if(trace2._input.fill !== trace2.fill)`
                    if data[m].get("fill") != Some(&Value::from(sc.fill.as_str())) {
                        sc.fill = fill;
                    }
                }
            }
        }
        out.push(t);
    }
    // Every trace of a group uses the group's options as the last trace
    // left them (`layout._scatterStackOpts`).
    for t in &mut out {
        if let Some(Trace::Scatter(sc)) = &mut t.drawn {
            if let Some(st) = &mut sc.stack {
                *st = stacks.opts(&st.group);
            }
        }
    }
    Ok(out)
}

fn trace_defaults<'a>(
    gate: &mut Gate,
    co: &Co<'a>,
    ty: &str,
    index: usize,
    color_index: usize,
    globals: &Globals,
    stacks: &mut StackState,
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
        position_axis: None,
        module: match ty {
            "bar" => TraceModule::Bar,
            "histogram" => TraceModule::Histogram,
            "box" => TraceModule::Box,
            _ => TraceModule::Scatter,
        },
        co: (ty == "histogram").then_some(*co),
        hist_size_axis: None,
        hist_empty: false,
        box_pos: (ty == "box").then_some('x'),
        box_name: if ty == "box" {
            name.clone()
        } else {
            String::new()
        },
        box_co: (ty == "box").then_some(*co),
    };

    if !truthy(&visible_v) {
        // plotly.js reads nothing else of an invisible trace, but it still
        // coerces `xaxis`/`yaxis` ("even invisible traces make their
        // would-be subplots visible"), so cartesian layout_defaults puts an
        // invisible bar's position axis on `noGrids`. `orientation` is never
        // coerced for it, so that axis is always x.
        if ty == "bar" || ty == "histogram" || ty == "box" {
            t.position_axis = Some('x');
        }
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
    // `trace.legendwidth || legend.entrywidth` (undefined when unset).
    if co.peek("legendwidth").is_some() {
        gate.feature(Tag::LegendPosition, &co.path("legendwidth"))?;
    }
    let legendwidth = num(&co.coerce(gate, "legendwidth", None));
    let legendwidth = if legendwidth.is_nan() {
        0.0
    } else {
        legendwidth
    };
    let legendgroup = js_str(&co.coerce(gate, "legendgroup", None));
    let group_title = js_str(&co.coerce(gate, "legendgrouptitle.text", None));
    if !group_title.is_empty() {
        return fail(reason::LEGEND_LAYOUT, co.path("legendgrouptitle.text"));
    }
    // Group title fonts are coerced by the legend only for shown traces,
    // and drawn only with a group title.
    co.skip(gate, "legendgrouptitle");
    let legendrank = num(&co.coerce(gate, "legendrank", None));

    // ---- the module's supplyDefaults ----
    let (xy, drawn) = match ty {
        "bar" => {
            let (xy, b) = bar_defaults(gate, co, &default_color, visible, globals)?;
            (xy, b.map(Filled::Bar))
        }
        "histogram" => {
            let (xy, o, h) = histogram_defaults(gate, co, &default_color, visible, globals)?;
            // the position axis and the size axis: orientation is coerced
            // before the length check
            let (pos, size) = match o {
                Orientation::V => ('x', 'y'),
                Orientation::H => ('y', 'x'),
            };
            t.position_axis = Some(pos);
            t.hist_size_axis = Some(size);
            t.hist_empty = h.is_none();
            (xy, h.map(Filled::Histogram))
        }
        "box" => {
            let (sample, b) = box_defaults(gate, co, &default_color)?;
            // box is 'oriented': its position axis gets no grid by default
            let pos = match sample.orientation {
                Some(Orientation::H) => 'y',
                _ => 'x',
            };
            t.position_axis = Some(pos);
            t.box_pos = Some(pos);
            let xy = super::scatter::XyIn {
                x: sample.x,
                y: sample.y,
                x0: sample.x0,
                y0: sample.y0,
            };
            (xy, b.map(Filled::Box))
        }
        _ => {
            let (xy, sd) = scatter_defaults(gate, co, &default_color, index, stacks, globals)?;
            (xy, sd.map(Filled::Scatter))
        }
    };
    t.x = xy.x;
    t.y = xy.y;
    t.x0 = xy.x0;
    t.y0 = xy.y0;
    if ty == "bar" {
        t.position_axis = Some(match &drawn {
            Some(Filled::Bar(b)) if b.orientation == Orientation::H => 'y',
            _ => 'x',
        });
    }

    let Some(md) = drawn else {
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
    let common = Common {
        index,
        visible,
        name,
        showlegend,
        legendgroup,
        legendrank,
        legendwidth,
        opacity,
    };
    t.drawn = Some(match md {
        Filled::Bar(b) => Trace::Bar(b.finish(common)),
        Filled::Histogram(h) => Trace::Histogram(h.finish(common)),
        Filled::Scatter(sd) => Trace::Scatter(sd.finish(common)),
        Filled::Box(b) => Trace::Box(b.finish(common)),
    });
    Ok(t)
}

/// What a module's `supplyDefaults` filled in.
enum Filled {
    Scatter(ScatterDefaults),
    Bar(BarDefaults),
    Histogram(HistDefaults),
    Box(BoxDefaults),
}

impl<'a> TraceOut<'a> {
    /// `trace[letter]`, the coerced coordinate array that
    /// axis_autotype.js and `findCategories` read. A module whose
    /// positions come from elsewhere (box names, `x0`/`y0`) adds its
    /// case here.
    pub(crate) fn coords(&self, letter: char) -> Option<&'a Vec<Value>> {
        if letter == 'x' {
            self.x
        } else {
            self.y
        }
    }

    /// type_defaults.js `isBoxWithoutPositionCoords(trace, letter)`: a box
    /// trace whose position letter is `letter` and that has neither a
    /// position array nor `x0`/`y0` (a hidden box included).
    pub(crate) fn box_without_position(&self, letter: char) -> bool {
        let start = if letter == 'x' { &self.x0 } else { &self.y0 };
        self.box_pos == Some(letter) && self.coords(letter).is_none() && start.is_none()
    }

    /// What type_defaults.js `getFirstNonEmptyTrace` and `setAutoType`
    /// sample on axis `letter`: the coordinate array, else the truthy
    /// start value (`x0`/`y0`) as a one-value array. `None` when the trace
    /// has neither (it is skipped).
    pub(crate) fn autotype_sample(&self, letter: char) -> Option<Vec<Value>> {
        let start = if letter == 'x' { &self.x0 } else { &self.y0 };
        match self.coords(letter) {
            Some(a) if !a.is_empty() => Some(a.clone()),
            arr => {
                let start = start.as_ref().filter(|v| truthy(v))?;
                Some(match arr {
                    Some(a) => a.clone(),
                    None => vec![start.clone()],
                })
            }
        }
    }
}

/// `fullLayout._visibleModules`: the module of each trace with `visible:
/// true`, in order of first appearance.
pub(crate) fn visible_modules(traces: &[TraceOut]) -> Vec<TraceModule> {
    let mut out = Vec::new();
    for t in traces {
        let shown = t
            .drawn
            .as_ref()
            .is_some_and(|d| d.visible() == Visible::Yes);
        if shown && !out.contains(&t.module) {
            out.push(t.module);
        }
    }
    out
}

/// The crossTraceDefaults stage of `plots.supplyDefaults`: each module of
/// `_visibleModules`, in order, after the layout module defaults (bar's
/// reads `barmode`). Grouping goes through one alignment-group registry
/// (`fullLayout._alignmentOpts`) shared by every module that groups;
/// crossTraceCalc reads each group's number of offset groups once all
/// modules are done. Histogram's also sets up the bin groups, which it
/// returns (with their members as positions in `traces`); `kinds` are the
/// x and y axis types.
pub(crate) fn cross_trace_defaults(
    gate: &mut Gate,
    traces: &mut [TraceOut],
    bar: Option<&BarLayout>,
    boxes: Option<&BoxLayout>,
    kinds: (AxisType, AxisType),
) -> Gated<Vec<(BinGroup, Vec<usize>)>> {
    let mut groups = AlignmentGroups::default();
    let mut bins = Vec::new();
    for m in visible_modules(traces) {
        match m {
            TraceModule::Scatter => super::scatter::cross_trace_defaults(traces),
            TraceModule::Bar => {
                if let Some(b) = bar {
                    super::bar::cross_trace_defaults(traces, b.mode, &mut groups);
                }
            }
            TraceModule::Histogram => {
                // a visible histogram means a bar layout
                if let Some(b) = bar {
                    super::histogram::grouping_defaults(traces, b.mode, &mut groups);
                    bins = super::histogram::bin_defaults(gate, traces, b.mode, kinds)?;
                }
            }
            TraceModule::Box => {
                // a box trace means a box layout
                if let Some(l) = boxes {
                    super::boxes::cross_trace_defaults(gate, traces, l, &mut groups);
                }
            }
        }
    }
    for t in traces.iter_mut() {
        let b = match t.drawn.as_mut() {
            Some(Trace::Bar(b)) => b,
            Some(Trace::Histogram(h)) => &mut h.bar,
            _ => continue,
        };
        b.n_offset_groups = groups.n_offset_groups(b.orientation, &b.alignmentgroup);
    }
    for t in traces.iter_mut() {
        if let Some(Trace::Box(b)) = t.drawn.as_mut() {
            b.n_offset_groups = groups.n_offset_groups(b.orientation, &b.alignmentgroup);
        }
        // Without a box trace that has `visible: true`, box cross-trace
        // defaults never run and the grouping attributes are not read.
        if let Some(c) = t.box_co {
            c.skip(gate, "alignmentgroup");
            c.skip(gate, "offsetgroup");
        }
    }
    // Without a histogram that has `visible: true`, histogram
    // cross-trace defaults never run and the bin attributes are not read.
    for t in traces.iter() {
        if let Some(c) = t.co {
            for a in ["xbins", "ybins", "nbinsx", "nbinsy", "bingroup"] {
                c.skip(gate, a);
            }
        }
    }
    Ok(bins)
}
