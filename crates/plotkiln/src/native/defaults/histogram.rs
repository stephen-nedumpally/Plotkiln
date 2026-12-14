//! Defaults for histogram traces (phase 4, D1): ports of
//! src/traces/histogram/defaults.js `supplyDefaults` and
//! cross_trace_defaults.js `crossTraceDefaults` (bin groups and the bin
//! attributes, grouping through [`super::grouping`]), with the gate for
//! the histogram features the native renderer does not draw
//! (`histogram_feature`). The style and text parts are bar's
//! ([`super::bar::style_defaults`], [`super::bar::text_defaults`]).
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use serde_json::Value;

use super::bar::{square_corners, style_defaults, text_defaults};
use super::grouping::AlignmentGroups;
use super::layout::Globals;
use super::scatter::{category_value_ok, error_bar_defaults, zorder_defaults, XyIn};
use super::trace::{Common, TraceModule, TraceOut};
use super::{fail, js_str, num, truthy, Co, Gate, Gated};
use crate::native::color;
use crate::native::components::colorscale::Scaled;
use crate::native::dates::{date_time_2ms, DateMs};
use crate::native::model::{
    AxisType, Bar, BarMode, BinGroup, BinSize, Column, Cumulative, CurrentBin, HistFunc, HistNorm,
    Histogram, Orientation, PerPoint, Trace, Visible,
};
use crate::native::reason;

const CODE: &str = reason::HISTOGRAM_FEATURE;

/// What [`histogram_defaults`] fills in.
pub(super) struct HistDefaults {
    /// `orientation`.
    pub(super) orientation: Orientation,
    len: usize,
    x: Column,
    y: Column,
    has_counter: bool,
    histfunc: Option<HistFunc>,
    histnorm: HistNorm,
    cumulative: Option<Cumulative>,
    marker_color: PerPoint<String>,
    marker_opacity: f64,
    marker_line_color: String,
    marker_line_width: f64,
    alignmentgroup: String,
    offsetgroup: String,
    marker_scale: Option<Scaled>,
}

impl HistDefaults {
    /// The histogram trace; grouping and bins are filled in by
    /// [`cross_trace_defaults`].
    pub(super) fn finish(self, c: Common) -> Histogram {
        Histogram {
            bar: Bar {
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
                width: None,
                offset: None,
                alignmentgroup: self.alignmentgroup,
                offsetgroup: self.offsetgroup,
                offset_index: 0,
                n_offset_groups: 0,
                marker_scale: self.marker_scale.map(Box::new),
                legend_color: None,
            },
            histfunc: self.histfunc,
            has_counter: self.has_counter,
            histnorm: self.histnorm,
            cumulative: self.cumulative,
            group: None,
            bingroup_empty: true,
            input_start: None,
            input_end: None,
            input_size: false,
        }
    }
}

/// A data array of the trace: the user's array when `coerce` kept it.
fn data_array<'a>(gate: &mut Gate, co: &Co<'a>, attr: &str) -> Gated<Option<&'a Vec<Value>>> {
    let v = co.coerce(gate, attr, None);
    let raw = co
        .peek(attr)
        .and_then(Value::as_array)
        .filter(|_| v.is_array());
    // Template data arrays are possible in principle; the gate only reads
    // user arrays.
    if v.is_array() && raw.is_none() {
        return fail(reason::UNSUPPORTED_VALUE, co.path(attr));
    }
    // 2D arrays: `minRowLength` reads rows.
    if raw.is_some_and(|a| a.first().is_some_and(Value::is_array)) {
        return fail(CODE, co.path(attr));
    }
    Ok(raw)
}

/// Port of src/traces/histogram/defaults.js `supplyDefaults`. Returns the
/// coerced data arrays, `orientation` when it was coerced, and the trace
/// when it has points (`None` when plotly.js sets `visible: false`).
pub(super) fn histogram_defaults<'a>(
    gate: &mut Gate,
    co: &Co<'a>,
    default_color: &str,
    visible: Visible,
    globals: &Globals,
) -> Gated<(XyIn<'a>, Orientation, Option<HistDefaults>)> {
    let x = data_array(gate, co, "x")?;
    let y = data_array(gate, co, "y")?;
    let xy_in = XyIn {
        x,
        y,
        x0: None,
        y0: None,
    };

    let cumulative = if truthy(&co.coerce(gate, "cumulative.enabled", None)) {
        let decreasing = js_str(&co.coerce(gate, "cumulative.direction", None)) == "decreasing";
        let currentbin = match js_str(&co.coerce(gate, "cumulative.currentbin", None)).as_str() {
            "exclude" => CurrentBin::Exclude,
            "half" => CurrentBin::Half,
            _ => CurrentBin::Include,
        };
        Some(Cumulative {
            decreasing,
            currentbin,
        })
    } else {
        None
    };
    co.skip(gate, "cumulative");

    text_defaults(gate, co, CODE)?;

    // `coerce('orientation', y && !x ? 'h' : 'v')`
    let dflt = if y.is_some() && x.is_none() { "h" } else { "v" };
    let orientation =
        match js_str(&co.coerce(gate, "orientation", Some(Value::from(dflt)))).as_str() {
            "h" => Orientation::H,
            _ => Orientation::V,
        };
    let (sample, agg) = match orientation {
        Orientation::V => (x, y),
        Orientation::H => (y, x),
    };
    // `x && y ? Math.min(Lib.minRowLength(x) && Lib.minRowLength(y)) :
    // Lib.minRowLength(traceOut[sampleLetter] || [])`: the y length
    // whenever x has any values (the trap is kept; the position array then
    // reads undefined past its end, or is cut short).
    let len = match (x, y) {
        (Some(xa), Some(ya)) => {
            if xa.is_empty() {
                0
            } else {
                ya.len()
            }
        }
        _ => sample.map_or(0, Vec::len),
    };
    if len == 0 {
        return Ok((xy_in, orientation, None));
    }

    // calendars component: xcalendar / ycalendar.
    for cal in ["xcalendar", "ycalendar"] {
        if co.peek(cal).is_some() {
            return fail(CODE, co.path(cal));
        }
    }

    // `if(hasAggregationData) coerce('histfunc')`
    let histfunc = if agg.is_some() {
        Some(match js_str(&co.coerce(gate, "histfunc", None)).as_str() {
            "sum" => HistFunc::Sum,
            "avg" => HistFunc::Avg,
            "min" => HistFunc::Min,
            "max" => HistFunc::Max,
            _ => HistFunc::Count,
        })
    } else {
        co.skip(gate, "histfunc");
        None
    };
    let histnorm = match js_str(&co.coerce(gate, "histnorm", None)).as_str() {
        "percent" => HistNorm::Percent,
        "probability" => HistNorm::Probability,
        "density" => HistNorm::Density,
        "probability density" => HistNorm::ProbabilityDensity,
        _ => HistNorm::None,
    };
    // cleanData deletes `xbins` for a truthy `autobinx`, and calc copies
    // the bins into the input for a false one; neither is ported.
    for a in ["autobinx", "autobiny"] {
        if co.peek_raw(a).is_some() {
            return fail(CODE, co.path(a));
        }
    }

    // A colour scale (phase 4, D4) is checked against the drawn bins in
    // calc, as colour strings are, so `trace_scale` gets no length.
    let st = style_defaults(gate, co, default_color, 0, CODE, globals)?;
    let marker_scale = st.marker_scale;
    let marker_color = match &st.mcolor {
        // calc.js colours the drawn bins by calcdata index (`mergeArray` on
        // the trimmed calcdata, then `tryColorscale` in style); the
        // placeholder has one entry per value, as the colour strings do,
        // and `colorscale::resolve` fills it in (a legend-only trace is
        // refused by the colour-scale layout defaults).
        Value::Array(a) if marker_scale.is_some() => {
            PerPoint::Array(vec![color::DEFAULT_LINE.to_string(); a.len()])
        }
        Value::Array(a) => {
            // Calc gives the drawn bins their colours by calcdata index
            // (`mergeArray` on the trimmed calcdata) and checks the length
            // then. A legend-only trace has no calcdata: its swatch would
            // read the array as one colour.
            let ok = visible == Visible::Yes
                && a.iter().all(|v| v.as_str().is_some_and(color::is_valid));
            if !ok {
                return fail(CODE, co.path("marker.color"));
            }
            PerPoint::Array(a.iter().map(js_str).collect())
        }
        v => PerPoint::Scalar(js_str(v)),
    };

    error_bar_defaults(gate, co, CODE)?;
    zorder_defaults(gate, co)?;

    // crossTraceDefaults: `marker.cornerradius` (with `barcornerradius`
    // as default, which the bar layout refuses unless square) and the
    // grouping attributes.
    let r = co.coerce(gate, "marker.cornerradius", None);
    if !r.is_null() && !square_corners(&r) {
        return fail(CODE, co.path("marker.cornerradius"));
    }
    let alignmentgroup = js_str(&co.coerce(gate, "alignmentgroup", None));
    let offsetgroup = js_str(&co.coerce(gate, "offsetgroup", None));

    let col = |a: Option<&Vec<Value>>| Column::Values(a.cloned().unwrap_or_default());
    Ok((
        xy_in,
        orientation,
        Some(HistDefaults {
            orientation,
            len,
            x: col(x),
            y: col(y),
            has_counter: agg.is_some(),
            histfunc,
            histnorm,
            cumulative,
            marker_color,
            marker_opacity: num(&st.mopacity),
            marker_line_color: js_str(&st.lcolor),
            marker_line_width: num(&st.lwidth),
            alignmentgroup,
            offsetgroup,
            marker_scale,
        }),
    ))
}

/// The grouping part of histogram crossTraceDefaults: every histogram, in
/// `data` order, through grouping_defaults.js.
pub(super) fn grouping_defaults(
    traces: &mut [TraceOut],
    mode: BarMode,
    groups: &mut AlignmentGroups,
) {
    for t in traces.iter_mut() {
        let Some(Trace::Histogram(h)) = t.drawn.as_mut() else {
            continue;
        };
        let b = &mut h.bar;
        b.offset_index = groups.handle(
            t.index,
            b.orientation,
            &b.alignmentgroup,
            &b.offsetgroup,
            mode == BarMode::Group,
        );
    }
}

/// A key of `fullLayout._histogramBinOpts`: a group name, or the name
/// made from a trace's `uid` (`uid + '__' + binDir`; the uid is random in
/// plotly.js, so it is kept apart from every user name here).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Key {
    Named(String),
    Fallback(usize),
}

/// Checks a bin bound the user gave (`xbins.start` or `xbins.end`) and
/// returns it linearized (`pa.r2l`): a number on a linear or category axis
/// (where `getRangePosition` takes a number as it is), a date string on a
/// date axis (ms). Everything else is refused.
fn bound(v: &Value, kind: AxisType, path: impl Fn() -> String) -> Gated<f64> {
    match (kind, v) {
        (AxisType::Linear | AxisType::Category, Value::Number(n)) => match n.as_f64() {
            Some(x) if x.is_finite() => Ok(x),
            _ => fail(CODE, path()),
        },
        (AxisType::Date, Value::String(_)) => match date_time_2ms(v) {
            DateMs::Ms(ms) => Ok(ms),
            _ => fail(CODE, path()),
        },
        _ => fail(CODE, path()),
    }
}

/// Checks a bin size the user gave: a positive number, or `'M<n>'` with a
/// positive integer `n` on a date axis (what `cleanTicks.dtick` keeps).
fn size(v: &Value, kind: AxisType, path: impl Fn() -> String) -> Gated<BinSize> {
    match v {
        Value::Number(n) => match n.as_f64() {
            Some(x) if x.is_finite() && x > 0.0 => Ok(BinSize::Num(x)),
            _ => fail(CODE, path()),
        },
        Value::String(s) if kind == AxisType::Date => {
            let n = s
                .strip_prefix('M')
                .filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|d| d.parse::<u32>().ok())
                .filter(|&n| n > 0 && format!("M{n}") == *s);
            match n {
                Some(n) => Ok(BinSize::Months(f64::from(n))),
                None => fail(CODE, path()),
            }
        }
        _ => fail(CODE, path()),
    }
}

/// Port of src/traces/histogram/cross_trace_defaults.js
/// `crossTraceDefaults` for 1D histograms on the one subplot, run when a
/// histogram has `visible: true` (`_visibleModules`): the bin groups
/// (`_histogramBinOpts`) and the bin attributes found on them, written into
/// the traces' [`Histogram`] fields. `kinds` are the x and y axis types.
/// Returns the groups with their members as positions in `traces`.
pub(super) fn bin_defaults<'a>(
    gate: &mut Gate,
    traces: &mut [TraceOut<'a>],
    mode: BarMode,
    kinds: (AxisType, AxisType),
) -> Gated<Vec<(BinGroup, Vec<usize>)>> {
    let hist: Vec<usize> = (0..traces.len())
        .filter(|&i| matches!(traces[i].drawn, Some(Trace::Histogram(_))))
        .collect();
    let orient = |traces: &[TraceOut], i: usize| match &traces[i].drawn {
        Some(Trace::Histogram(h)) => h.bar.orientation,
        _ => unreachable!("a histogram"),
    };
    let Some(&first) = hist.first() else {
        return Ok(Vec::new());
    };
    // Histograms of both orientations make two families of groups; not
    // ported.
    let o0 = orient(traces, first);
    if let Some(&j) = hist.iter().find(|&&i| orient(traces, i) != o0) {
        return fail(
            CODE,
            format!("data[{}].orientation (mixed)", traces[j].index),
        );
    }
    let bin_dir = match o0 {
        Orientation::V => 'x',
        Orientation::H => 'y',
    };
    // Histograms that plotly.js turned invisible still take part: one
    // with an empty array keeps its `orientation` and joins groups like
    // any other; one with `visible: false` has none (`binDir` 'y'), so it
    // joins the horizontal histograms' group outside overlay mode, and a
    // group by its `bingroup`. Those cases are not ported.
    for t in traces.iter() {
        if t.module != TraceModule::Histogram || t.drawn.is_some() {
            continue;
        }
        let Some(c) = t.co else { continue };
        let joins = if t.hist_empty {
            true
        } else {
            (mode != BarMode::Overlay && bin_dir == 'y') || c.peek("bingroup").is_some_and(truthy)
        };
        if joins {
            return fail(
                CODE,
                format!("data[{}].visible (invisible histogram)", t.index),
            );
        }
    }
    let kind = if bin_dir == 'x' { kinds.0 } else { kinds.1 };
    let size_kind = if bin_dir == 'x' { kinds.1 } else { kinds.0 };
    if !matches!(kind, AxisType::Linear | AxisType::Date | AxisType::Category) {
        return fail(
            CODE,
            format!(
                "data[{}].{bin_dir} (position axis type)",
                traces[first].index
            ),
        );
    }
    if !matches!(size_kind, AxisType::Linear | AxisType::Log) {
        let l = if bin_dir == 'x' { 'y' } else { 'x' };
        return fail(
            CODE,
            format!("data[{}].{l} (size axis type)", traces[first].index),
        );
    }
    fn co<'a>(traces: &[TraceOut<'a>], i: usize) -> Co<'a> {
        traces[i].co.expect("histograms keep their input")
    }

    // "Look for traces that 'have to match'".
    let mut must_match: Vec<(String, Vec<usize>)> = Vec::new();
    let mut others: Vec<usize> = Vec::new();
    let o = if bin_dir == 'x' { 'v' } else { 'h' };
    for &i in &hist {
        let alignmentgroup = match &traces[i].drawn {
            Some(Trace::Histogram(h)) => h.bar.alignmentgroup.clone(),
            _ => unreachable!("a histogram"),
        };
        let mut name = String::new();
        // `(alignmentOpts[aGroupId] || {})[traceOut.alignmentgroup]`: every
        // histogram registered its alignment group already.
        if mode == BarMode::Group && !alignmentgroup.is_empty() {
            name = format!("{bin_dir}{o}");
        }
        if name.is_empty() && mode != BarMode::Overlay {
            name = format!("xy{bin_dir}");
        }
        if name.is_empty() {
            others.push(i);
        } else if let Some(g) = must_match.iter_mut().find(|(n, _)| *n == name) {
            g.1.push(i);
        } else {
            must_match.push((name, vec![i]));
        }
    }

    // `fillBinOpts`: one axis type and one calendar here, so a named
    // group always takes the trace. A trace without a `bingroup` gets
    // `uid + '__' + binDir`; uids are unique, so that is its own group
    // unless another trace's `bingroup` spells it (refused).
    let mut groups: Vec<(Key, Vec<usize>)> = Vec::new();
    let mut bingroup: Vec<(usize, String)> = Vec::new();
    let fill = |groups: &mut Vec<(Key, Vec<usize>)>, key: Key, i: usize| match groups
        .iter_mut()
        .find(|g| g.0 == key)
    {
        Some(g) => g.1.push(i),
        None => groups.push((key, vec![i])),
    };
    for (name, members) in &must_match {
        if members.len() == 1 {
            others.push(members[0]);
            continue;
        }
        let found = js_str(&co(traces, members[0]).coerce(gate, "bingroup", None));
        let group_name = if found.is_empty() {
            name.clone()
        } else {
            found
        };
        for &i in members {
            bingroup.push((i, group_name.clone()));
            fill(&mut groups, Key::Named(group_name.clone()), i);
        }
    }
    for &i in &others {
        let bg = js_str(&co(traces, i).coerce(gate, "bingroup", None));
        let key = if bg.is_empty() {
            Key::Fallback(i)
        } else {
            Key::Named(bg.clone())
        };
        bingroup.push((i, bg));
        fill(&mut groups, key, i);
    }
    for (key, _) in &groups {
        let Key::Named(n) = key else { continue };
        if let Some(stem) = n.strip_suffix(&format!("__{bin_dir}")) {
            if traces.iter().any(|t| {
                t.co.and_then(|c| c.peek("uid"))
                    .is_some_and(|u| js_str(u) == stem)
            }) {
                return fail(CODE, format!("bingroup {n:?} (a generated group name)"));
            }
        }
    }

    let bins = format!("{bin_dir}bins");
    let nbins_attr = format!("nbins{bin_dir}");
    let mut out = Vec::with_capacity(groups.len());
    for (key, members) in &groups {
        let mut bg = BinGroup {
            name: match key {
                Key::Named(n) => n.clone(),
                Key::Fallback(i) => format!("data[{}]__{bin_dir}", traces[*i].index),
            },
            traces: Vec::new(),
            start: None,
            end: None,
            size: None,
            nbins: 0.0,
        };
        // BINATTRS: start, end, size, nbins. The first trace whose input
        // has the attribute (`!== undefined`, so `null` too) gives it.
        for attr in ["start", "end", "size", "nbins"] {
            // "nbins(x|y) is moot if we have a size"
            if attr == "nbins" && bg.size.is_some() {
                continue;
            }
            let a_str = if attr == "nbins" {
                nbins_attr.clone()
            } else {
                format!("{bins}.{attr}")
            };
            let found = members.iter().find_map(|&i| {
                let c = co(traces, i);
                c.peek_raw(&a_str).map(|v| (c, v))
            });
            match (attr, found) {
                (_, Some((c, Value::Null))) => return fail(CODE, c.path(&a_str)),
                ("start" | "end", Some((c, v))) => {
                    c.coerce(gate, &a_str, None);
                    let x = bound(v, kind, || c.path(&a_str))?;
                    if attr == "start" {
                        bg.start = Some(x);
                    } else {
                        bg.end = Some(x);
                    }
                }
                ("size", Some((c, v))) => {
                    c.coerce(gate, &a_str, None);
                    bg.size = Some(size(v, kind, || c.path(&a_str))?);
                }
                ("nbins", found) => {
                    let c = found.map_or_else(|| co(traces, members[0]), |(c, _)| c);
                    bg.nbins = num(&c.coerce(gate, &a_str, None));
                }
                _ => {}
            }
        }
        out.push((bg, members.clone()));
    }

    // Calc reads each trace's own `_input` bins again; the other bin
    // attributes change nothing.
    for &i in &hist {
        let c = co(traces, i);
        let mut input = [None, None];
        for (k, attr) in ["start", "end"].iter().enumerate() {
            let a_str = format!("{bins}.{attr}");
            match c.peek_raw(&a_str) {
                None => {}
                Some(Value::Null) => return fail(CODE, c.path(&a_str)),
                Some(v) => input[k] = Some(bound(v, kind, || c.path(&a_str))?),
            }
        }
        let a_str = format!("{bins}.size");
        let input_size = match c.peek_raw(&a_str) {
            None => false,
            Some(Value::Null) => return fail(CODE, c.path(&a_str)),
            Some(v) => {
                size(v, kind, || c.path(&a_str))?;
                true
            }
        };
        if let Some(Value::Null) = c.peek_raw(&nbins_attr) {
            return fail(CODE, c.path(&nbins_attr));
        }
        for a in ["xbins", "ybins", "nbinsx", "nbinsy", "bingroup"] {
            c.skip(gate, a);
        }
        let empty = bingroup
            .iter()
            .find(|(j, _)| *j == i)
            .map_or(true, |(_, b)| b.is_empty());
        if let Some(Trace::Histogram(h)) = traces[i].drawn.as_mut() {
            h.input_start = input[0];
            h.input_end = input[1];
            h.input_size = input_size;
            h.bingroup_empty = empty;
        }
    }
    Ok(out)
}

/// The order in which calc adds category names on axis `letter`
/// (`setCategoryIndex` in `makeCalcdata`): every trace with `visible:
/// true` and points in `data` order, where a histogram's first calc adds
/// the positions of its whole bin group (`calcAllAutoBins`, legend-only
/// members included) and a later member adds nothing. Histograms add
/// nothing on their size axis. Returns positions in `traces`.
pub(crate) fn category_feed(
    traces: &[TraceOut],
    groups: &[Vec<usize>],
    letter: char,
) -> Vec<usize> {
    let mut out = Vec::new();
    let mut done = vec![false; groups.len()];
    for (i, t) in traces.iter().enumerate() {
        let Some(d) = t.drawn.as_ref() else { continue };
        if d.visible() != Visible::Yes || d.is_empty() {
            continue;
        }
        if let Trace::Histogram(h) = d {
            let dir = match h.bar.orientation {
                Orientation::V => 'x',
                Orientation::H => 'y',
            };
            if dir != letter {
                continue;
            }
            if let Some(g) = groups.iter().position(|m| m.contains(&i)) {
                if !done[g] {
                    done[g] = true;
                    out.extend(groups[g].iter().copied());
                }
            }
            continue;
        }
        out.push(i);
    }
    out
}

/// Checks the position column of every histogram against its axis type
/// (the counter column is read with `isNumeric`, so any value is fine): a
/// linear axis reads anything with `cleanNumber`; a date axis takes date
/// strings and nulls (as [`super::scatter::check_columns`]); a category
/// axis the values it keeps. On a category axis, `findCategories` reads
/// the other column too.
pub(crate) fn check_columns(traces: &[TraceOut], x: AxisType, y: AxisType) -> Gated<()> {
    for t in traces {
        let Some(Trace::Histogram(h)) = &t.drawn else {
            continue;
        };
        for (letter, kind, raw) in [('x', x, t.x), ('y', y, t.y)] {
            let Some(a) = raw else { continue };
            let pos = matches!(
                (letter, h.bar.orientation),
                ('x', Orientation::V) | ('y', Orientation::H)
            );
            let path = |i: usize| format!("data[{}].{letter}[{i}]", t.index);
            match kind {
                AxisType::Linear | AxisType::Log if pos => {
                    if let Some(i) = a.iter().position(|v| v.is_array() || v.is_object()) {
                        return fail(CODE, path(i));
                    }
                }
                AxisType::Date if pos => {
                    for (i, v) in a.iter().enumerate() {
                        let ok = match v {
                            Value::Null => true,
                            Value::String(_) => matches!(date_time_2ms(v), DateMs::Ms(_)),
                            _ => false,
                        };
                        if !ok {
                            return fail(reason::DATE_FEATURE, path(i));
                        }
                    }
                }
                AxisType::Category => {
                    if let Some(i) = a.iter().position(|v| !category_value_ok(v)) {
                        return fail(reason::CATEGORY_FEATURE, path(i));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}
