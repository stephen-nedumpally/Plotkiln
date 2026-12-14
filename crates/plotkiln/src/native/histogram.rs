//! Histogram calc on the native route (phase 4, D1): binning into bar
//! calcdata, which the bar module then groups, stacks and draws.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.
//!
//! What is ported, for the histograms the gate lets through (one
//! orientation, a linear, date or category position axis, no calendars,
//! no text, no colour scales, no error bars):
//!
//! - src/traces/histogram/calc.js `calc`, `calcAllAutoBins`,
//!   `handleSingleValueOverlays`, `getConnectedHistograms` and `cdf`;
//! - bin_functions.js (count, sum, avg, min, max), norm_functions.js (every
//!   `histnorm`) and average.js `doAvg`;
//! - src/plots/cartesian/axes.js `autoBin`, `autoShiftNumericBins` and
//!   `autoShiftMonthBins`, with clean_ticks.js `dtick` and `tick0`;
//! - src/lib/search.js `findBin` and `distinctVals`, src/lib/stats.js
//!   `aggNums`, `mean`, `variance` and `stdev`, and src/lib/dates.js
//!   `findExactDates`;
//! - bar/arrays_to_calcdata.js for `marker.color` (`mc` by calcdata
//!   index).
//!
//! Not ported: the hover fields (`pts`, `ph0`, `ph1`, the bin label
//! rounding of bin_label_vals.js), which a static image does not show.
//!
//! Values are kept linearized: numbers on a linear or category axis, ms on
//! a date axis. Where plotly.js writes a value back as a date string
//! (`c2r`, `l2r`) and reads it again, the value goes through
//! [`dates::round_trip`] (`rt` here), so the 0.1 ms rounding of
//! `ms2DateTime` is kept.
//!
//! The state plotly.js keeps between the calcs of one figure
//! (`_histogramBinOpts`, `_autoBinFinished`, `_pos0`, and the `_input`
//! bins `handleSingleValueOverlays` rewrites) is in [`Bins`], and calc runs
//! trace by trace in `data` order, so the traps that depend on that order
//! are kept: a bin group is binned at its first calc with every
//! visible-truthy member's positions; the members after the first
//! visible-truthy one in group order are marked finished (`trace.visible
//! === true` tests the calling trace); `cumulative` is read from the
//! group's last trace.

use serde_json::Value;

use crate::native::bar::{BarPoint, TraceCalc};
use crate::native::coerce::{is_numeric, js_to_number};
use crate::native::convert::make_calcdata;
use crate::native::dates::{self, date_tick0, js_mod, Fields, ONEDAY};
use crate::native::deadline::{self, Ticker};
use crate::native::jsnum::{js_round, ln, math_max, math_min, pow_js};
use crate::native::model::{
    Axis, AxisType, BinSize, Column, CurrentBin, FullFigure, HistFunc, HistNorm, Histogram,
    Orientation, PerPoint, Trace, Visible,
};
use crate::native::ticks::{
    auto_ticks, auto_ticks_date, round_up, tick_first, tick_first_date, tick_increment_date, Dtick,
};
use crate::native::{reason, Failure, NotEligible};

/// The most bins a histogram may have on the native route (phase 4, D9),
/// counted from the trace's start, end and size before binning (months
/// counted for month sizes). plotly.js stops at 1e6.
pub const MAX_HIST_BINS: usize = 5000;

/// The most bins all the histograms of a figure may have together on the
/// native route (phase 4, D9): each bin is a drawn bar, weighed as one
/// data point of the gate's point limit. Counted as [`MAX_HIST_BINS`] is,
/// before each trace is binned.
pub const MAX_HIST_BINS_TOTAL: usize = 100_000;

/// `roundingError` in src/lib/search.js.
const ROUNDING_ERROR: f64 = 1e-9;

/// A late gate refusal.
fn refuse<T>(detail: impl Into<String>) -> Result<T, Failure> {
    Err(Failure::NotEligible(NotEligible::new(
        reason::HISTOGRAM_FEATURE,
        detail,
    )))
}

fn expired(_: deadline::Expired) -> Failure {
    Failure::Deadline
}

/// A bin spec: `start` and `end` linearized, `size` as a dtick.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spec {
    start: f64,
    end: f64,
    size: Dtick,
}

/// One `fullLayout._histogramBinOpts` entry while calc runs.
#[derive(Clone, Debug)]
struct GroupState {
    members: Vec<usize>,
    start: Option<f64>,
    end: Option<f64>,
    start_found: bool,
    end_found: bool,
    /// The size the user gave (`sizeFound && size`).
    size_found: Option<BinSize>,
    /// `binOpts.size` after the group's first calc.
    size: Option<Dtick>,
    nbins: f64,
}

/// What plotly.js keeps on one trace between calcs.
#[derive(Clone, Debug, Default)]
struct TraceState {
    /// `_xautoBinFinished`.
    finished: bool,
    /// `_xpos0`.
    pos0: Option<Vec<Option<f64>>>,
    /// `pa.r2l(_input.xbins.start)`.
    start_in: Option<f64>,
    /// `pa.r2l(_input.xbins.end)`.
    end_in: Option<f64>,
    /// `_input.xbins.size` truthy.
    size_in: bool,
}

/// The histogram calc state of one figure.
pub struct Bins<'a> {
    fig: &'a FullFigure,
    pa: &'a Axis,
    overlay: bool,
    groups: Vec<GroupState>,
    /// Per entry of `fig.traces`.
    ts: Vec<TraceState>,
    ticker: Ticker,
    /// Bins counted so far, for [`MAX_HIST_BINS_TOTAL`].
    total_bins: f64,
}

/// JavaScript `Number(v)` of a JS `null` in arithmetic: 0.
fn jn(v: Option<f64>) -> f64 {
    v.unwrap_or(0.0)
}

/// JavaScript truthiness of a number.
fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

/// `Lib.aggNums(Math.min, null, a)` (`None` when no value is numeric).
fn agg_min(a: &[Option<f64>]) -> Option<f64> {
    a.iter().flatten().copied().reduce(math_min)
}

/// `Lib.aggNums(Math.max, null, a)`.
fn agg_max(a: &[Option<f64>]) -> Option<f64> {
    a.iter().flatten().copied().reduce(math_max)
}

/// Port of src/lib/stats.js `stdev(data)`: `len` and `mean` over the
/// numeric values.
fn stdev(data: &[Option<f64>]) -> f64 {
    let len = data.iter().flatten().count() as f64;
    let sum = data.iter().flatten().fold(0.0, |a, &b| a + b);
    let mean = sum / len;
    let var = data
        .iter()
        .flatten()
        .fold(0.0, |a, &b| a + pow_js(b - mean, 2.0))
        / len;
    var.sqrt()
}

/// Port of src/lib/search.js `distinctVals` for calc values (`None` is
/// BADNUM, sorted last): the minimum difference.
fn distinct_min_diff(vals_in: &[Option<f64>]) -> f64 {
    let mut vals: Vec<f64> = vals_in.iter().flatten().copied().collect();
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let Some(&last_v) = vals.last() else {
        // `(undefined - undefined) || 1`
        return 1.0;
    };
    let last = vals.len() - 1;
    let span = last_v - vals[0];
    let mut min_diff = if truthy(span) { span } else { 1.0 };
    let err_diff = min_diff / (if last == 0 { 1 } else { last }) as f64 / 10000.0;
    let mut pre: Option<f64> = None;
    for &v in &vals {
        match pre {
            None => pre = Some(v),
            Some(p) => {
                let diff = v - p;
                if diff > err_diff {
                    min_diff = math_min(min_diff, diff);
                    pre = Some(v);
                }
            }
        }
    }
    min_diff
}

/// `binSize >= 0 ? lessOrEqual : greaterThan` binary search of
/// src/lib/search.js `findBin` for nonuniform bins.
fn find_bin_edges(val: f64, edges: &[f64]) -> i64 {
    let n2_init = edges.len();
    let bin_size = if n2_init > 1 {
        (edges[n2_init - 1] - edges[0]) / (n2_init - 1) as f64
    } else {
        1.0
    };
    let up = bin_size >= 0.0;
    let val = val + bin_size * ROUNDING_ERROR * if up { 1.0 } else { -1.0 };
    let (mut n1, mut n2) = (0usize, n2_init);
    let mut c = 0;
    while n1 < n2 {
        if c >= 100 {
            break;
        }
        c += 1;
        let n = (n1 + n2) / 2;
        let pass = if up { edges[n] <= val } else { edges[n] > val };
        if pass {
            n1 = n + 1;
        } else {
            n2 = n;
        }
    }
    n1 as i64 - 1
}

/// Port of src/traces/histogram/calc.js `cdf`, with JavaScript's `null`
/// arithmetic.
fn cdf(size: &mut Vec<Option<f64>>, decreasing: bool, current: CurrentBin) {
    let n = size.len();
    if n == 0 {
        return;
    }
    match current {
        CurrentBin::Half => {
            let order: Vec<usize> = if decreasing {
                (0..n).rev().collect()
            } else {
                (0..n).collect()
            };
            // firstHalfPoint
            let f = order[0];
            let mut prev_sum = size[f];
            size[f] = Some(jn(size[f]) / 2.0);
            // nextHalfPoint
            for &i in &order[1..] {
                let vi = size[i];
                size[i] = Some(jn(prev_sum) + jn(vi) / 2.0);
                prev_sum = Some(jn(prev_sum) + jn(vi));
            }
        }
        _ if !decreasing => {
            for i in 1..n {
                size[i] = Some(jn(size[i]) + jn(size[i - 1]));
            }
            if current == CurrentBin::Exclude {
                size.insert(0, Some(0.0));
                size.pop();
            }
        }
        _ => {
            for i in (0..n - 1).rev() {
                size[i] = Some(jn(size[i]) + jn(size[i + 1]));
            }
            if current == CurrentBin::Exclude {
                size.push(Some(0.0));
                size.remove(0);
            }
        }
    }
}

impl<'a> Bins<'a> {
    /// The calc state for `fig`; `None` without histograms.
    pub fn new(fig: &'a FullFigure) -> Option<Bins<'a>> {
        let first = fig.traces.iter().find_map(|t| match t {
            Trace::Histogram(h) => Some(h),
            _ => None,
        })?;
        let pa = match first.bar.orientation {
            Orientation::V => &fig.xaxis,
            Orientation::H => &fig.yaxis,
        };
        let groups = fig
            .bin_groups
            .iter()
            .map(|g| GroupState {
                members: g.traces.clone(),
                start: g.start,
                end: g.end,
                start_found: g.start.is_some(),
                end_found: g.end.is_some(),
                size_found: g.size,
                size: None,
                nbins: g.nbins,
            })
            .collect();
        let ts = fig
            .traces
            .iter()
            .map(|t| match t {
                Trace::Histogram(h) => TraceState {
                    start_in: h.input_start,
                    end_in: h.input_end,
                    size_in: h.input_size,
                    ..TraceState::default()
                },
                _ => TraceState::default(),
            })
            .collect();
        Some(Bins {
            fig,
            pa,
            overlay: fig
                .bar
                .is_some_and(|b| b.mode == crate::native::model::BarMode::Overlay),
            groups,
            ts,
            ticker: Ticker::default(),
            total_bins: 0.0,
        })
    }

    fn date(&self) -> bool {
        self.pa.kind == AxisType::Date
    }

    fn hist(&self, i: usize) -> &'a Histogram {
        match &self.fig.traces[i] {
            Trace::Histogram(h) => h,
            _ => unreachable!("a histogram"),
        }
    }

    fn group(&self, i: usize) -> Result<usize, Failure> {
        match self.hist(i).group {
            Some(g) => Ok(g),
            None => Err(Failure::Error(crate::Error::Native(format!(
                "histogram data[{}] has no bin group",
                self.hist(i).bar.index
            )))),
        }
    }

    /// `c2r` then `r2c` (or `l2r` then `r2l`): a date goes through its
    /// string form.
    fn rt(&self, v: f64) -> f64 {
        if self.date() {
            dates::round_trip(v).unwrap_or(f64::NAN)
        } else {
            v
        }
    }

    /// `pa.r2l` of a number: on a date axis `dt2ms` reads it as ms,
    /// keeping tenths of a ms.
    fn r2l_num(&self, v: f64) -> f64 {
        if self.date() {
            let tenths = (js_mod(v + 0.05, 1.0) * 10.0).floor();
            js_round(v - tenths / 10.0) + tenths / 10.0
        } else {
            v
        }
    }

    /// `Axes.tickIncrement(x, dtick, reverse)`.
    fn inc(&self, x: f64, dtick: Dtick, reverse: bool) -> f64 {
        tick_increment_date(x, dtick, reverse)
    }

    /// `Axes.tickFirst` of a dummy axis with `range` (linearized), `tick0`
    /// and `dtick`.
    fn first(&self, range: [f64; 2], tick0: f64, dtick: Dtick) -> f64 {
        match dtick {
            Dtick::Num(d) => tick_first(range, tick0, d),
            _ => tick_first_date(range, tick0, dtick),
        }
    }

    /// `pa.makeCalcdata(trace, mainData)`: `_length` values, undefined (BADNUM)
    /// past the end of the array.
    fn pos0(&self, i: usize) -> Vec<Option<f64>> {
        let h = self.hist(i);
        let col = match h.bar.orientation {
            Orientation::V => &h.bar.x,
            Orientation::H => &h.bar.y,
        };
        let mut out = make_calcdata(self.pa, col, h.bar.len);
        out.resize(h.bar.len, None);
        out
    }

    /// Port of src/plots/cartesian/axes.js `autoBin` (no 2D histograms);
    /// also returns `_dataSpan`.
    fn auto_bin(
        &mut self,
        data: &[Option<f64>],
        nbins: f64,
        size: Option<BinSize>,
        g: usize,
    ) -> Result<(Spec, f64), Failure> {
        let (Some(data_min), Some(data_max)) = (agg_min(data), agg_max(data)) else {
            return refuse(format!(
                "bin group {:?}: no numeric positions",
                self.fig.bin_groups[g].name
            ));
        };
        let span = data_max - data_min;
        if self.pa.kind == AxisType::Category {
            // `Math.max(1, Math.round(size) || 1)`
            let s = match size {
                Some(BinSize::Num(s)) => js_round(s),
                _ => 0.0,
            };
            let s = math_max(1.0, if truthy(s) { s } else { 1.0 });
            return Ok((
                Spec {
                    start: data_min - 0.5,
                    end: data_max + 0.5,
                    size: Dtick::Num(s),
                },
                span,
            ));
        }
        let date = self.date();
        // `dummyAx.range = [dataMin, dataMax].map(ax.c2r)`, read by
        // tickFirst with `r2l`
        let range = [self.rt(data_min), self.rt(data_max)];
        let (tick0, dtick) = match size {
            // `cleanTicks.dtick` and `cleanTicks.tick0(undefined)`
            Some(s) => {
                let d = match s {
                    BinSize::Num(x) => Dtick::Num(if date { math_max(0.1, x) } else { x }),
                    BinSize::Months(n) => Dtick::Months(n),
                };
                (if date { date_tick0(0) } else { 0.0 }, d)
            }
            None => {
                let size0 = if truthy(nbins) {
                    (data_max - data_min) / nbins
                } else {
                    // "totally auto: scale off std deviation so the
                    // highest bin is somewhat taller than the total number
                    // of bins, but don't let the size get smaller than the
                    // 'nice' rounded down minimum difference between
                    // values"
                    let min_diff = distinct_min_diff(data);
                    let msexp = pow_js(10.0, (ln(min_diff) / std::f64::consts::LN_10).floor());
                    let min_size = msexp * round_up(min_diff / msexp, &[0.9, 1.9, 4.9, 9.9], true);
                    let size0 =
                        math_max(min_size, 2.0 * stdev(data) / pow_js(data.len() as f64, 0.4));
                    if size0.is_finite() {
                        size0
                    } else {
                        1.0
                    }
                };
                if date {
                    auto_ticks_date(size0, "")
                } else {
                    let (t0, d) = auto_ticks(size0);
                    (t0, Dtick::Num(d))
                }
            }
        };
        // autoTicks throws on a dtick that is not a number.
        match dtick {
            Dtick::Num(d) if d.is_finite() => {}
            Dtick::Months(n) if n.is_finite() => {}
            _ => {
                return refuse(format!(
                    "bin group {:?}: no bin size (plotly.js throws)",
                    self.fig.bin_groups[g].name
                ))
            }
        }
        let mut bin_start = self.inc(self.first(range, tick0, dtick), dtick, true);
        let bin_end = match dtick {
            Dtick::Num(d) => {
                bin_start = auto_shift_numeric_bins(bin_start, data, d, data_min, data_max, date);
                let bincount = 1.0 + ((data_max - bin_start) / d).floor();
                bin_start + bincount * d
            }
            _ => {
                if let Dtick::Months(n) = dtick {
                    bin_start = self.auto_shift_month_bins(bin_start, data, n, data_min);
                }
                // "calculate the endpoint for nonlinear ticks - you have
                // to just increment until you're done"
                let mut e = bin_start;
                let mut count = 0usize;
                while e <= data_max {
                    e = self.inc(e, dtick, false);
                    count += 1;
                    if count > MAX_HIST_BINS {
                        return refuse(format!(
                            "bin group {:?}: more than {MAX_HIST_BINS} automatic bins",
                            self.fig.bin_groups[g].name
                        ));
                    }
                    self.ticker.tick().map_err(expired)?;
                }
                e
            }
        };
        Ok((
            Spec {
                start: self.rt(bin_start),
                end: self.rt(bin_end),
                size: dtick,
            },
            span,
        ))
    }

    /// Port of src/plots/cartesian/axes.js `autoShiftMonthBins` with
    /// src/lib/dates.js `findExactDates` (gregorian).
    fn auto_shift_month_bins(
        &self,
        mut bin_start: f64,
        data: &[Option<f64>],
        n_months: f64,
        data_min: f64,
    ) -> f64 {
        let (mut years, mut months, mut days, mut blank) = (0usize, 0usize, 0usize, 0usize);
        for v in data {
            let Some(di) = *v else {
                blank += 1;
                continue;
            };
            // not an exact date
            if truthy(di % ONEDAY) {
                continue;
            }
            let d = Fields::of(di as i64);
            if d.date == 1 {
                if d.month == 0 {
                    years += 1;
                } else {
                    months += 1;
                }
            } else {
                days += 1;
            }
        }
        months += years;
        days += months;
        let count = (data.len() - blank) as f64;
        let threshold = 0.8;
        if days as f64 / count > threshold {
            if years as f64 / count > threshold && n_months % 12.0 == 0.0 {
                bin_start = self.inc(bin_start, Dtick::Months(6.0), true) + ONEDAY * 1.5;
            } else if months as f64 / count > threshold {
                bin_start = self.inc(bin_start, Dtick::Months(1.0), true) + ONEDAY * 15.5;
            } else {
                bin_start -= ONEDAY / 2.0;
            }
            let next = self.inc(bin_start, Dtick::Months(n_months), false);
            if next <= data_min {
                return next;
            }
        }
        bin_start
    }

    /// Port of calc.js `calcAllAutoBins` for trace `ti`: the trace's bin
    /// spec, its positions, and (in the single-value overlay case, with
    /// `edge`) that the trace is single-valued.
    fn calc_all_auto_bins(
        &mut self,
        ti: usize,
        edge: bool,
    ) -> Result<(Spec, Vec<Option<f64>>, bool), Failure> {
        let g = self.group(ti)?;
        if self.ts[ti].finished {
            self.ts[ti].finished = false;
        } else {
            let members = self.groups[g].members.clone();
            let mut all_pos: Vec<Option<f64>> = Vec::new();
            let mut first_visible = true;
            let mut last_pos0 = Vec::new();
            // every member is visible (true or legend-only)
            for &m in &members {
                let p = self.pos0(m);
                all_pos.extend_from_slice(&p);
                self.ts[m].pos0 = Some(p.clone());
                self.ts[m].finished = false;
                // `trace.visible === true` reads the calling trace, which
                // always is
                if first_visible {
                    first_visible = false;
                } else {
                    self.ts[m].finished = true;
                }
                last_pos0 = p;
            }
            let gs = &self.groups[g];
            let (nbins, size_found) = (gs.nbins, gs.size_found);
            let (mut spec, span) = self.auto_bin(&all_pos, nbins, size_found, g)?;

            // "Edge case: single-valued histogram overlaying others"
            let h = self.hist(ti);
            let mut aliased = false;
            if self.overlay
                && span == 0.0
                && self.pa.kind != AxisType::Category
                && h.bingroup_empty
                && !self.ts[ti].size_in
            {
                if edge {
                    return Ok((spec, last_pos0, true));
                }
                spec = self.handle_single_value_overlays(ti)?;
                // the returned spec is the trace's `_input` bins object
                aliased = true;
            }

            // "adjust for CDF edge cases": `tracei` is the group's last
            // trace
            let last = *members.last().expect("a group has a trace");
            if let Some(c) = self.hist(last).cumulative {
                if c.currentbin != CurrentBin::Include {
                    if c.decreasing {
                        spec.start = self.rt(self.inc(spec.start, spec.size, true));
                    } else {
                        spec.end = self.rt(self.inc(spec.end, spec.size, false));
                    }
                }
            }
            if aliased {
                self.ts[ti].start_in = Some(spec.start);
                self.ts[ti].end_in = Some(spec.end);
            }

            let gs = &mut self.groups[g];
            gs.size = Some(spec.size);
            // setBound: a found bound stays (`cleanBound` keeps the
            // values the gate admits)
            if !gs.start_found {
                gs.start = Some(spec.start);
            }
            if !gs.end_found {
                gs.end = Some(spec.end);
            }
        }

        let pos0 = self.ts[ti].pos0.take().unwrap_or_default();
        let gs = &self.groups[g];
        let size = gs.size.expect("the group was binned");
        let main_start = gs.start.unwrap_or(f64::NAN);
        let main_end = gs.end.unwrap_or(f64::NAN);
        let (start_found, end_found) = (gs.start_found, gs.end_found);
        let mut spec = Spec {
            start: main_start,
            end: main_end,
            size,
        };
        // `startIn !== pa.r2l(mainStart)` (undefined, or NaN, always
        // differs)
        let differs = |inp: Option<f64>, main: f64| inp != Some(main);
        let st = &self.ts[ti];
        let (start_in, end_in) = (st.start_in, st.end_in);
        if (start_found || start_in.is_some()) && differs(start_in, main_start) {
            // "if this trace has an explicit start, shift it down to a bin
            // edge; if another trace had an explicit start, shift it down
            // to a bin edge past our data"
            let trace_start = start_in.or_else(|| agg_min(&pos0)).unwrap_or(f64::NAN);
            let range = [
                self.rt(trace_start),
                self.rt(self.inc(trace_start, size, false)),
            ];
            let mut new_start = self.first(range, main_start, size);
            if new_start > self.r2l_num(trace_start) {
                new_start = self.inc(new_start, size, true);
            }
            spec.start = self.rt(new_start);
            // (`trace.xbins.start` is set too, which nothing reads)
        }
        if (end_found || end_in.is_some()) && differs(end_in, main_end) {
            let trace_end = end_in.or_else(|| agg_max(&pos0)).unwrap_or(f64::NAN);
            spec.end = self.rt(trace_end);
            // (plotly.js writes this into `trace.xbins.start`, which
            // nothing reads)
        }
        Ok((spec, pos0, false))
    }

    /// Port of calc.js `handleSingleValueOverlays`: returns the new bins of
    /// trace `ti`.
    fn handle_single_value_overlays(&mut self, ti: usize) -> Result<Spec, Failure> {
        // getConnectedHistograms: histograms with `visible: true` (one
        // orientation and subplot here), in `data` order
        let connected: Vec<usize> = (0..self.fig.traces.len())
            .filter(|&i| {
                matches!(&self.fig.traces[i], Trace::Histogram(h) if h.bar.visible == Visible::Yes)
            })
            .collect();
        let mut past = false;
        let mut min_size = f64::INFINITY;
        let mut singles = vec![ti];
        for &c in &connected {
            if c == ti {
                past = true;
            } else if !past {
                // already binned: `binOpts.size || tracei.xbins.size`
                let g = self.group(c)?;
                let s = self.groups[g].size.map_or(f64::NAN, Dtick::num);
                min_size = math_min(min_size, s);
            } else {
                let (spec, pos0, single) = self.calc_all_auto_bins(c, true)?;
                self.ts[c].finished = true;
                self.ts[c].pos0 = Some(pos0);
                if single {
                    singles.push(c);
                } else {
                    min_size = math_min(min_size, spec.size.num());
                }
            }
        }
        // "find the real data values for each single-valued trace"
        let data_vals: Vec<Option<f64>> = singles
            .iter()
            .map(|&s| {
                self.ts[s]
                    .pos0
                    .as_ref()
                    .and_then(|p| p.iter().flatten().next().copied())
            })
            .collect();
        if !min_size.is_finite() {
            min_size = distinct_min_diff(&data_vals);
        }
        let mut out = None;
        for (k, &s) in singles.iter().enumerate() {
            let v = data_vals[k].unwrap_or(f64::NAN);
            let new = Spec {
                start: self.rt(v - min_size / 2.0),
                end: self.rt(v + min_size / 2.0),
                size: Dtick::Num(min_size),
            };
            // `tracei._input[binAttr] = tracei[binAttr] = newBins`
            let st = &mut self.ts[s];
            st.start_in = Some(new.start);
            st.end_in = Some(new.end);
            st.size_in = truthy(min_size);
            // `Lib.extendFlat(binOpts, newBins)`
            let g = self.group(s)?;
            let gs = &mut self.groups[g];
            gs.start = Some(new.start);
            gs.end = Some(new.end);
            gs.size = Some(new.size);
            if s == ti {
                out = Some(new);
            }
        }
        Ok(out.expect("the trace is single-valued"))
    }

    /// Port of src/traces/histogram/calc.js `calc` for trace `ti` (which
    /// has `visible: true`).
    pub fn calc(&mut self, ti: usize) -> Result<TraceCalc, Failure> {
        let (spec, pos0, _) = self.calc_all_auto_bins(ti, false)?;
        let h = self.hist(ti);
        let size = spec.size;
        let nonuniform = !matches!(size, Dtick::Num(_));

        let mut norm = h.histnorm;
        let mut density = matches!(norm, HistNorm::Density | HistNorm::ProbabilityDensity);
        if h.cumulative.is_some() && density {
            // "we treat 'cumulative' like it means 'integral' if you use a
            // density norm, which in the end means it's the same as
            // without 'density'"
            norm = if norm == HistNorm::Density {
                HistNorm::None
            } else {
                HistNorm::Probability
            };
            density = false;
        }
        let func = h.histfunc;
        let extreme = matches!(func, Some(HistFunc::Min | HistFunc::Max));
        let size_init = if extreme { None } else { Some(0.0) };
        // `isArrayOrTypedArray(trace[counterData]) && func !== 'count'`
        let counter: Option<&Vec<Value>> = match (func, h.has_counter) {
            (Some(f), true) if f != HistFunc::Count => match h.bar.orientation {
                Orientation::V => match &h.bar.y {
                    Column::Values(a) => Some(a),
                    Column::Steps { .. } => None,
                },
                Orientation::H => match &h.bar.x {
                    Column::Values(a) => Some(a),
                    Column::Steps { .. } => None,
                },
            },
            _ => None,
        };
        let bin_func = if counter.is_some() {
            func.unwrap_or(HistFunc::Count)
        } else {
            HistFunc::Count
        };
        let is_avg = bin_func == HistFunc::Avg;

        // D9: the bin count before any work (for month sizes an upper
        // bound: every month the span touches)
        let start = spec.start;
        let end = spec.end;
        let estimate = match size {
            // the loop below stops a millionth of a bin short of `end`
            Dtick::Num(d) => ((end - start) / d - 1e-6).ceil(),
            Dtick::Months(n) if start.is_finite() && end.is_finite() => {
                let (a, b) = (Fields::of(start as i64), Fields::of(end as i64));
                let months =
                    (b.year - a.year) as f64 * 12.0 + f64::from(b.month) - f64::from(a.month) + 1.0;
                (months / n).ceil()
            }
            _ => 0.0,
        };
        if estimate > MAX_HIST_BINS as f64 {
            return refuse(format!(
                "data[{}]: {} bins (most {MAX_HIST_BINS})",
                h.bar.index,
                reason::count(estimate)
            ));
        }
        self.total_bins += estimate.max(0.0);
        if self.total_bins > MAX_HIST_BINS_TOTAL as f64 {
            return refuse(format!(
                "data[{}]: {} bins in all histograms (most {MAX_HIST_BINS_TOTAL})",
                h.bar.index,
                reason::count(self.total_bins)
            ));
        }

        // "create the bins (and any extra arrays needed)"
        let mut pos: Vec<f64> = Vec::new();
        let mut sizes: Vec<Option<f64>> = Vec::new();
        let mut edges: Vec<f64> = Vec::new();
        let mut inc: Vec<f64> = Vec::new();
        let mut counts: Vec<f64> = Vec::new();
        let mut i = start;
        // "decrease end a little in case of rounding errors"
        let bin_end = end + (i - self.inc(i, size, false)) / 1e6;
        while i < bin_end && pos.len() < 1_000_000 {
            self.ticker.tick().map_err(expired)?;
            let i2 = self.inc(i, size, false);
            pos.push((i + i2) / 2.0);
            sizes.push(size_init);
            edges.push(i);
            if density {
                inc.push(1.0 / (i2 - i));
            }
            if is_avg {
                counts.push(0.0);
            }
            // "break to avoid infinite loops"
            if i2 <= i {
                break;
            }
            i = i2;
        }
        edges.push(i);

        // "bin the data"
        let n_max = sizes.len() as i64;
        let mut total = 0.0;
        for (k, posi) in pos0.iter().enumerate() {
            self.ticker.tick().map_err(expired)?;
            let n = match (*posi, size) {
                (None, _) => continue,
                (Some(v), Dtick::Num(d)) if !nonuniform => {
                    if !start.is_finite() {
                        // `bins` has no `length`: the search finds nothing
                        -1
                    } else {
                        let f = ((v - start) / d + ROUNDING_ERROR).floor();
                        if !(f >= 0.0 && f < n_max as f64) {
                            continue;
                        }
                        f as i64
                    }
                }
                (Some(v), _) => find_bin_edges(v, &edges),
            };
            if !(n >= 0 && n < n_max) {
                continue;
            }
            let n = n as usize;
            let v = counter.map(|c| c.get(k).unwrap_or(&Value::Null));
            let numeric = v.filter(|v| is_numeric(v)).map(js_to_number);
            total += match bin_func {
                HistFunc::Count => {
                    sizes[n] = Some(jn(sizes[n]) + 1.0);
                    1.0
                }
                HistFunc::Sum => match numeric {
                    Some(x) => {
                        sizes[n] = Some(jn(sizes[n]) + x);
                        x
                    }
                    None => 0.0,
                },
                HistFunc::Avg => {
                    if let Some(x) = numeric {
                        sizes[n] = Some(jn(sizes[n]) + x);
                        counts[n] += 1.0;
                    }
                    0.0
                }
                HistFunc::Min | HistFunc::Max => match numeric {
                    Some(x) => match sizes[n].filter(|s| s.is_finite()) {
                        None => {
                            sizes[n] = Some(x);
                            x
                        }
                        Some(s)
                            if (bin_func == HistFunc::Min && s > x)
                                || (bin_func == HistFunc::Max && s < x) =>
                        {
                            sizes[n] = Some(x);
                            x - s
                        }
                        Some(_) => 0.0,
                    },
                    None => 0.0,
                },
            };
        }

        // "average and/or normalize the data, if needed"
        if is_avg {
            // average.js doAvg
            total = 0.0;
            for (s, &c) in sizes.iter_mut().zip(&counts) {
                if truthy(c) {
                    let v = jn(*s) / c;
                    *s = Some(v);
                    total += v;
                } else {
                    *s = None;
                }
            }
        }
        match norm {
            HistNorm::None => {}
            HistNorm::Percent => {
                let f = 100.0 / total;
                for s in sizes.iter_mut() {
                    *s = Some(jn(*s) * f);
                }
            }
            HistNorm::Probability => {
                for s in sizes.iter_mut() {
                    *s = Some(jn(*s) / total);
                }
            }
            HistNorm::Density => {
                for (s, &f) in sizes.iter_mut().zip(&inc) {
                    *s = Some(jn(*s) * f);
                }
            }
            HistNorm::ProbabilityDensity => {
                for (s, &f) in sizes.iter_mut().zip(&inc) {
                    *s = Some(jn(*s) * (f / total));
                }
            }
        }
        // "after all normalization etc, now we can accumulate if desired"
        if let Some(c) = h.cumulative {
            cdf(&mut sizes, c.decreasing, c.currentbin);
        }

        // "look for empty bins at the ends to remove, so autoscale omits
        // them"
        let series_len = pos.len().min(sizes.len());
        let nz = |s: Option<f64>| s.is_some_and(truthy);
        let first_nonzero = (0..series_len).find(|&k| nz(sizes[k])).unwrap_or(0);
        let last_nonzero = (first_nonzero..series_len)
            .rev()
            .find(|&k| nz(sizes[k]))
            .unwrap_or(series_len.saturating_sub(1));
        let mut bars = Vec::new();
        if series_len > 0 {
            for k in first_nonzero..=last_nonzero {
                if let (p, Some(s)) = (pos[k], sizes[k]) {
                    if p.is_finite() && s.is_finite() {
                        bars.push(BarPoint {
                            p: Some(p),
                            s: Some(s),
                            b: 0.0,
                        });
                    }
                }
            }
        }
        if bars.is_empty() {
            // plotly.js draws its one-point placeholder
            return refuse(format!("data[{}]: no bins", h.bar.index));
        }
        let width1 = (bars.len() == 1).then(|| {
            let p = bars[0].p.unwrap_or(f64::NAN);
            self.inc(p, size, false) - p
        });
        // arrays_to_calcdata.js: `mergeArray(marker.color, cd, 'mc')`
        if let PerPoint::Array(a) = &h.bar.marker_color {
            if a.len() < bars.len() {
                return refuse(format!(
                    "data[{}].marker.color: {} colours for {} bins",
                    h.bar.index,
                    a.len(),
                    bars.len()
                ));
            }
        }
        Ok(TraceCalc {
            bars,
            width1,
            ..TraceCalc::default()
        })
    }
}

/// Port of src/plots/cartesian/axes.js `autoShiftNumericBins`: "check for
/// too many data points right at the edges of bins (>50% within 1% of bin
/// edges) or all data points integral and offset the bins accordingly".
fn auto_shift_numeric_bins(
    mut bin_start: f64,
    data: &[Option<f64>],
    dtick: f64,
    data_min: f64,
    data_max: f64,
    date: bool,
) -> f64 {
    // "is a value within 1% of a bin edge?"
    let near_edge = |bin_start: f64, v: f64| (1.0 + (v - bin_start) * 100.0 / dtick) % 100.0 < 2.0;
    let (mut edge, mut mid, mut int, mut blank) = (0usize, 0usize, 0usize, 0usize);
    for v in data {
        match *v {
            Some(x) => {
                if x % 1.0 == 0.0 {
                    int += 1;
                }
                if near_edge(bin_start, x) {
                    edge += 1;
                }
                if near_edge(bin_start, x + dtick / 2.0) {
                    mid += 1;
                }
            }
            None => blank += 1,
        }
    }
    let data_count = data.len() - blank;
    if int == data_count && !date {
        if dtick < 1.0 {
            bin_start = data_min - 0.5 * dtick;
        } else {
            bin_start -= 0.5;
            if bin_start + dtick < data_min {
                bin_start += dtick;
            }
        }
    } else if (mid as f64) < data_count as f64 * 0.1
        && ((edge as f64) > data_count as f64 * 0.3
            || near_edge(bin_start, data_min)
            || near_edge(bin_start, data_max))
    {
        let binshift = dtick / 2.0;
        bin_start += if bin_start + binshift < data_min {
            binshift
        } else {
            -binshift
        };
    }
    bin_start
}

/// Histogram calc for every histogram with `visible: true` of `fig`, by
/// position in `fig.traces`, in `data` order.
pub fn calc_all(fig: &FullFigure) -> Result<Vec<Option<TraceCalc>>, Failure> {
    let mut out: Vec<Option<TraceCalc>> = vec![None; fig.traces.len()];
    let Some(mut bins) = Bins::new(fig) else {
        return Ok(out);
    };
    for (i, t) in fig.traces.iter().enumerate() {
        if let Trace::Histogram(h) = t {
            if h.bar.visible == Visible::Yes && h.bar.len > 0 {
                out[i] = Some(bins.calc(i)?);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full(fig: serde_json::Value) -> FullFigure {
        crate::native::supply_defaults(&fig, 700.0, 500.0).expect("eligible")
    }

    fn reason_of(r: Result<Vec<Option<TraceCalc>>, Failure>) -> &'static str {
        match r {
            Err(Failure::NotEligible(ne)) => ne.reason,
            Err(Failure::Deadline) => "deadline",
            Err(Failure::Error(e)) => panic!("{e}"),
            Err(Failure::PlotlyError(e)) => panic!("{e}"),
            Ok(_) => "ok",
        }
    }

    #[test]
    fn bin_caps_are_checked_before_binning() {
        let x: Vec<f64> = (0..100).map(f64::from).collect();
        let one = |end: f64| {
            serde_json::json!({"data": [{"type": "histogram", "x": x,
                "xbins": {"start": 0, "end": end, "size": 0.01}}]})
        };
        assert_eq!(reason_of(calc_all(&full(one(50.0)))), "ok");
        assert_eq!(
            reason_of(calc_all(&full(one(50.01)))),
            reason::HISTOGRAM_FEATURE
        );
        // months: 1990-01 to 2406-08 is 5000 months
        let months = |end: &str| {
            serde_json::json!({"data": [{"type": "histogram",
                "x": ["2000-01-15", "2001-03-01"],
                "xbins": {"start": "1990-01-01", "end": end, "size": "M1"}}]})
        };
        assert_eq!(reason_of(calc_all(&full(months("2406-08-01")))), "ok");
        assert_eq!(
            reason_of(calc_all(&full(months("2406-09-01")))),
            reason::HISTOGRAM_FEATURE
        );
        // all histograms together
        let traces: Vec<_> = (0..21)
            .map(|_| {
                serde_json::json!({"type": "histogram", "x": [0, 49.9],
                    "xbins": {"start": 0, "end": 50, "size": 0.01}})
            })
            .collect();
        let fig = full(serde_json::json!({"data": traces[..20], "layout": {"showlegend": false}}));
        assert_eq!(reason_of(calc_all(&fig)), "ok");
        let fig = full(serde_json::json!({"data": traces, "layout": {"showlegend": false}}));
        assert_eq!(reason_of(calc_all(&fig)), reason::HISTOGRAM_FEATURE);
    }

    #[test]
    fn binning_stops_at_the_deadline() {
        let fig = full(
            serde_json::json!({"data": [{"type": "histogram", "x": [0, 49.9],
            "xbins": {"start": 0, "end": 50, "size": 0.01}}]}),
        );
        let _g = deadline::set(Some(std::time::Instant::now()));
        assert_eq!(reason_of(calc_all(&fig)), "deadline");
    }

    #[test]
    fn find_bin_searches_edges() {
        let edges = [0.0, 31.0, 59.0, 90.0];
        assert_eq!(find_bin_edges(0.0, &edges), 0);
        assert_eq!(find_bin_edges(30.9, &edges), 0);
        assert_eq!(find_bin_edges(31.0, &edges), 1);
        assert_eq!(find_bin_edges(89.0, &edges), 2);
        assert_eq!(find_bin_edges(90.0, &edges), 3);
        assert_eq!(find_bin_edges(-1.0, &edges), -1);
    }

    #[test]
    fn cdf_follows_plotly() {
        let mut s = vec![Some(1.0), None, Some(2.0), Some(3.0)];
        cdf(&mut s, false, CurrentBin::Include);
        assert_eq!(s, vec![Some(1.0), Some(1.0), Some(3.0), Some(6.0)]);
        let mut s = vec![Some(1.0), Some(2.0), Some(3.0)];
        cdf(&mut s, false, CurrentBin::Exclude);
        assert_eq!(s, vec![Some(0.0), Some(1.0), Some(3.0)]);
        let mut s = vec![Some(1.0), Some(2.0), Some(3.0)];
        cdf(&mut s, true, CurrentBin::Exclude);
        assert_eq!(s, vec![Some(5.0), Some(3.0), Some(0.0)]);
        let mut s = vec![Some(2.0), Some(4.0)];
        cdf(&mut s, false, CurrentBin::Half);
        assert_eq!(s, vec![Some(1.0), Some(4.0)]);
        let mut s = vec![Some(2.0), Some(4.0)];
        cdf(&mut s, true, CurrentBin::Half);
        assert_eq!(s, vec![Some(5.0), Some(2.0)]);
    }

    #[test]
    fn stats_skip_badnum() {
        let d = [Some(1.0), None, Some(3.0)];
        assert_eq!(agg_min(&d), Some(1.0));
        assert_eq!(agg_max(&d), Some(3.0));
        assert_eq!(stdev(&d), 1.0);
        assert_eq!(distinct_min_diff(&d), 2.0);
        assert_eq!(distinct_min_diff(&[Some(5.0)]), 1.0);
        assert_eq!(distinct_min_diff(&[None]), 1.0);
    }
}
