//! The colour scale component (src/components/colorscale): the settings
//! the defaults pass fills in, `calc` (`cmin`/`cmax`, shared colour axes,
//! `autocolorscale`) and the scale function that turns a value into a
//! colour (`makeColorScaleFunc` on d3 v3's `scale.linear().clamp(true)`).
//!
//! The defaults themselves are in `defaults/colorscale.rs` (they read the
//! user's containers); this module holds what they produce and what calc
//! and drawing do with it.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`, and
//! from d3 v3 (`@plotly/d3`, BSD-3-Clause, Copyright (c) 2010-2016 Michael
//! Bostock).

use crate::native::color;
use crate::native::components::colorbar::ColorBar;
use crate::native::deadline::{Expired, Ticker};
use crate::native::jsnum::{math_max, math_min, to_fixed};
use crate::native::model::{Bar, FullFigure, PerPoint, Trace, Visible};
use crate::native::{reason, NotEligible};

/// A colour scale as `[[fraction, colour], ...]` (a valid scale array:
/// fractions from 0 to 1, non-decreasing, colours valid).
pub type Stops = Vec<(f64, String)>;

/// Port of helpers.js `flipScale`: the scale reversed, fractions mirrored.
pub fn flip(scl: &[(f64, String)]) -> Stops {
    scl.iter()
        .rev()
        .map(|(f, c)| (1.0 - f, c.clone()))
        .collect()
}

/// The settings of one colour scale container after the defaults pass:
/// a trace's `marker` or `marker.line` with no `coloraxis`, or a
/// `layout.coloraxis*` (helpers.js `extractOpts`, before calc).
#[derive(Clone, Debug, PartialEq)]
pub struct ScaleOpts {
    /// `cauto`: calc sets `cmin` and `cmax` from the data.
    pub auto: bool,
    /// `cmin`, when coerced (`cauto` off) and set.
    pub cmin: Option<f64>,
    /// `cmax`, when coerced and set.
    pub cmax: Option<f64>,
    /// `cmid`, when coerced (`cauto` on) and set.
    pub cmid: Option<f64>,
    /// `autocolorscale`: calc picks one of `layout.colorscale`.
    pub autocolorscale: bool,
    /// `colorscale` as coerced.
    pub colorscale: Stops,
    /// `reversescale`.
    pub reversescale: bool,
    /// `showscale` (`false` on `marker.line`, which has none).
    pub showscale: bool,
    /// `colorbar`, when `showscale` is on.
    pub colorbar: Option<Box<ColorBar>>,
}

/// Where a scaled container takes its settings from.
#[derive(Clone, Debug, PartialEq)]
pub enum ScaleSource {
    /// Its own `cmin`, `colorscale`, ... .
    Own(Box<ScaleOpts>),
    /// A colour axis (`marker.coloraxis`): the id, such as `coloraxis2`.
    Axis(String),
}

/// A trace container coloured by a scale: the colour array as numbers
/// (`None` for entries that are not numbers: `null`), and its settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Scaled {
    /// `marker.color` (or `marker.line.color`), every entry.
    pub values: Vec<Option<f64>>,
    /// Own settings or a colour axis.
    pub source: ScaleSource,
}

/// A colour axis (`layout.coloraxis`, `layout.coloraxis2`, ...) that a
/// drawn trace uses, in the order plotly.js's `_colorAxes` holds them
/// (the order the traces first name them).
#[derive(Clone, Debug, PartialEq)]
pub struct ColorAxis {
    /// `coloraxis`, `coloraxis2`, ...
    pub id: String,
    /// Its settings.
    pub opts: ScaleOpts,
}

/// `layout.colorscale`: the scales `autocolorscale` picks from.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LayoutScales {
    /// `colorscale.sequential`.
    pub sequential: Stops,
    /// `colorscale.sequentialminus`.
    pub sequentialminus: Stops,
    /// `colorscale.diverging`.
    pub diverging: Stops,
}

// ---------------------------------------------------------------------------
// calc
// ---------------------------------------------------------------------------

/// A colour scale after calc: what `extractScale` and the colour bar read.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    /// `cmin` (`_cmin`).
    pub cmin: f64,
    /// `cmax`.
    pub cmax: f64,
    /// `cmid` (`undefined` when not set).
    pub cmid: Option<f64>,
    /// `colorscale` (the one `autocolorscale` picked, if on).
    pub colorscale: Stops,
    /// `reversescale`.
    pub reversescale: bool,
}

impl Resolved {
    /// The colour bar's `_fillgradient` and `extractScale`'s scale: the
    /// colour scale, flipped with `reversescale`.
    pub fn fill_gradient(&self) -> Stops {
        if self.reversescale {
            flip(&self.colorscale)
        } else {
            self.colorscale.clone()
        }
    }

    /// helpers.js `extractScale` + `makeColorScaleFunc`.
    pub fn func(&self) -> ScaleFn {
        let scl = self.fill_gradient();
        let domain = scl
            .iter()
            .map(|(f, _)| self.cmin + f * (self.cmax - self.cmin))
            .collect();
        let range = scl.iter().map(|(_, c)| color::rgba_array(c)).collect();
        ScaleFn::new(domain, range)
    }
}

/// The calc state of one scale while traces are calculated in data order:
/// plotly.js writes `cmin` / `cmax` back into the container (`_sync`), so
/// a colour axis shared by several traces accumulates.
#[derive(Clone, Debug)]
struct Running {
    opts: ScaleOpts,
    min: Option<f64>,
    max: Option<f64>,
    colorscale: Stops,
    /// `container._colorAx`: a colour axis.
    is_axis: bool,
}

impl Running {
    fn new(opts: &ScaleOpts, is_axis: bool) -> Running {
        Running {
            min: opts.cmin,
            max: opts.cmax,
            colorscale: opts.colorscale.clone(),
            opts: opts.clone(),
            is_axis,
        }
    }

    fn resolved(&self) -> Option<Resolved> {
        Some(Resolved {
            cmin: self.min?,
            cmax: self.max?,
            cmid: self.opts.cmid,
            colorscale: self.colorscale.clone(),
            reversescale: self.opts.reversescale,
        })
    }

    /// Port of src/components/colorscale/calc.js for one container with
    /// the colour array `vals` (numbers; `None` for the rest, which
    /// `Lib.aggNums` skips). The gate admits only arrays with a number, so
    /// `minVal()` and `maxVal()` are numbers.
    fn calc(&mut self, vals: &[Option<f64>], layout: &LayoutScales) {
        let auto = self.opts.auto;
        let min_val = agg(vals, math_min);
        let max_val = agg(vals, math_max);
        let mut min = match self.min {
            None => min_val,
            // `container._colorAx && isNumeric(min)`: `Math.min(min, minVal())`
            Some(m) if auto && self.is_axis => min_val.map(|v| math_min(m, v)),
            Some(_) if auto => min_val,
            Some(m) => Some(m),
        };
        let mut max = match self.max {
            None => max_val,
            Some(m) if auto && self.is_axis => max_val.map(|v| math_max(m, v)),
            Some(_) if auto => max_val,
            Some(m) => Some(m),
        };
        if let (true, Some(mid), Some(lo), Some(hi)) = (auto, self.opts.cmid, min, max) {
            if hi - mid > mid - lo {
                min = Some(mid - (hi - mid));
            } else if hi - mid < mid - lo {
                max = Some(mid + (mid - lo));
            }
        }
        if let (Some(lo), Some(hi)) = (min, max) {
            if lo == hi {
                min = Some(lo - 0.5);
                max = Some(hi + 0.5);
            }
        }
        self.min = min;
        self.max = max;
        if self.opts.autocolorscale {
            if let (Some(lo), Some(hi)) = (min, max) {
                self.colorscale = if lo * hi < 0.0 {
                    layout.diverging.clone()
                } else if lo >= 0.0 {
                    layout.sequential.clone()
                } else {
                    layout.sequentialminus.clone()
                };
            }
        }
    }
}

/// `Lib.aggNums(f, null, vals)` over an array whose entries are numbers or
/// not numbers: `f` over the numbers, `None` when there is none.
fn agg(vals: &[Option<f64>], f: fn(f64, f64) -> f64) -> Option<f64> {
    let mut v: Option<f64> = None;
    for x in vals.iter().flatten() {
        v = Some(match v {
            None => *x,
            Some(a) => f(a, *x),
        });
    }
    v
}

/// The colour scales of a figure after calc.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FigureScales {
    /// Per trace (in `fig.traces` order): `marker` and `marker.line`,
    /// when coloured by a scale and calculated.
    pub traces: Vec<[Option<Resolved>; 2]>,
    /// The colour axes, in `fig.color_axes` order (`None` when no trace
    /// with points used it).
    pub axes: Vec<Option<Resolved>>,
}

/// The scaled containers of a trace: `marker`, `marker.line`.
pub fn containers(t: &Trace) -> [Option<&Scaled>; 2] {
    match t {
        Trace::Scatter(s) => [s.marker_scale.as_deref(), s.marker_line_scale.as_deref()],
        Trace::Bar(b) => [b.marker_scale.as_deref(), None],
        Trace::Histogram(h) => [h.bar.marker_scale.as_deref(), None],
        // box points have no colour scale in plotly.js
        Trace::Box(_) => [None, None],
    }
}

/// Whether `Plots.doCalcdata` runs the trace's calc: `visible: true` and
/// points.
fn calculated(t: &Trace) -> bool {
    t.visible() == Visible::Yes && !t.is_empty()
}

/// The colour-scale part of each trace's calc (scatter/calc.js
/// `calcMarkerColorscale`, bar/calc.js), in data order, as
/// `Plots.doCalcdata` runs it. Nothing else in calc reads or writes the
/// colour scales, so running them in a pass of their own gives the same
/// values.
pub fn calc_figure(fig: &FullFigure) -> FigureScales {
    let mut axes: Vec<Running> = fig
        .color_axes
        .iter()
        .map(|a| Running::new(&a.opts, true))
        .collect();
    let mut touched = vec![false; fig.color_axes.len()];
    let axis_index = |id: &str| fig.color_axes.iter().position(|a| a.id == id);
    let mut traces = Vec::with_capacity(fig.traces.len());
    for t in &fig.traces {
        let mut out: [Option<Resolved>; 2] = [None, None];
        if calculated(t) {
            for (k, c) in containers(t).into_iter().enumerate() {
                let Some(c) = c else { continue };
                match &c.source {
                    ScaleSource::Own(o) => {
                        let mut r = Running::new(o, false);
                        r.calc(&c.values, &fig.layout_scales);
                        out[k] = r.resolved();
                    }
                    ScaleSource::Axis(id) => {
                        if let Some(i) = axis_index(id) {
                            axes[i].calc(&c.values, &fig.layout_scales);
                            touched[i] = true;
                        }
                    }
                }
            }
        }
        traces.push(out);
    }
    // A trace on a colour axis reads the axis as it stands after every
    // trace's calc (drawing comes after calc).
    let axes: Vec<Option<Resolved>> = axes
        .iter()
        .zip(&touched)
        .map(|(r, t)| if *t { r.resolved() } else { None })
        .collect();
    for (t, out) in fig.traces.iter().zip(traces.iter_mut()) {
        if !calculated(t) {
            continue;
        }
        for (k, c) in containers(t).into_iter().enumerate() {
            if let Some(Scaled {
                source: ScaleSource::Axis(id),
                ..
            }) = c
            {
                if let Some(i) = axis_index(id) {
                    out[k] = axes[i].clone();
                }
            }
        }
    }
    FigureScales { traces, axes }
}

/// Refuses a colour scale whose range after calc is not finite: `cmin`,
/// `cmax`, `cmax - cmin` or `cmid` an infinity (values near the largest
/// double, or a `cmid` far outside the data). The domain, the colours and
/// the colour bar's axis then hold infinities and NaN (phase-4 review,
/// R8). Reason `unsupported_value`.
pub fn check_finite(fig: &FullFigure, scales: &FigureScales) -> Result<(), NotEligible> {
    let bad = |r: &Resolved| {
        !r.cmin.is_finite()
            || !r.cmax.is_finite()
            || !(r.cmax - r.cmin).is_finite()
            || r.cmid.is_some_and(|m| !m.is_finite())
    };
    for (t, res) in fig.traces.iter().zip(&scales.traces) {
        for (k, r) in res.iter().enumerate() {
            if r.as_ref().is_some_and(bad) {
                let what = if k == 0 { "marker" } else { "marker.line" };
                return Err(NotEligible::new(
                    reason::UNSUPPORTED_VALUE,
                    format!("data[{}].{what}: colour range not finite", t.index()),
                ));
            }
        }
    }
    for (a, r) in fig.color_axes.iter().zip(&scales.axes) {
        if r.as_ref().is_some_and(bad) {
            return Err(NotEligible::new(
                reason::UNSUPPORTED_VALUE,
                format!("layout.{}: colour range not finite", a.id),
            ));
        }
    }
    Ok(())
}

/// The figure with its points coloured: [`calc_figure`], then
/// [`resolve`]. For the tests that draw traces without the layout loop.
#[cfg(test)]
pub fn with_colors(fig: FullFigure) -> FullFigure {
    let scales = calc_figure(&fig);
    resolve(&fig, &scales).unwrap().unwrap_or(fig)
}

/// The figure with every scaled colour array turned into the colours
/// plotly.js draws (`d.mcc`, `d.mlcc` from `Drawing.singlePointStyle`'s
/// `tryColorscale`), and a bar trace's legend colour (legend/style.js
/// `styleBarLike`: the colour in the middle of the scale). `None` when no
/// trace has a colour scale.
///
/// Points past the end of the colour array get `Color.defaultLine`, as
/// `singlePointStyle` gives them.
///
/// A histogram (phase 4, D1) resolves as a bar trace does, over every
/// value of its colour array: its bars take the colours by calcdata index
/// (`mergeArray` on the trimmed calcdata), and histogram calc refuses a
/// colour array shorter than the drawn bins.
///
/// Checks the native deadline as it colours the points (phase-4 review,
/// R1).
pub fn resolve(fig: &FullFigure, scales: &FigureScales) -> Result<Option<FullFigure>, Expired> {
    if !fig
        .traces
        .iter()
        .any(|t| containers(t).iter().any(Option::is_some))
    {
        return Ok(None);
    }
    let mut ticker = Ticker::default();
    let mut f = fig.clone();
    for (t, res) in f.traces.iter_mut().zip(&scales.traces) {
        match t {
            Trace::Scatter(s) => {
                if let (Some(c), Some(r)) = (&s.marker_scale, &res[0]) {
                    s.marker_color = PerPoint::Array(colors(c, r, s.len, &mut ticker)?);
                    if matches!(c.source, ScaleSource::Axis(_)) {
                        s.legend_marker_color = Some(LEGEND_ON_AXIS.into());
                    }
                }
                if let (Some(c), Some(r)) = (&s.marker_line_scale, &res[1]) {
                    s.marker_line_color = PerPoint::Array(colors(c, r, s.len, &mut ticker)?);
                    if matches!(c.source, ScaleSource::Axis(_)) {
                        s.legend_marker_line_color = Some(LEGEND_ON_AXIS.into());
                    }
                }
            }
            Trace::Bar(b) => resolve_bar(b, &res[0], b.len, &mut ticker)?,
            Trace::Histogram(h) => {
                // only as many colours as the trace can have bins (phase-4
                // review, R11): histogram calc refuses more than
                // MAX_HIST_BINS bins per trace, so the colours past twice
                // that are never drawn
                let n = h.bar.marker_scale.as_ref().map_or(0, |c| c.values.len());
                let n = n.min(2 * crate::native::histogram::MAX_HIST_BINS);
                resolve_bar(&mut h.bar, &res[0], n, &mut ticker)?;
            }
            Trace::Box(_) => {}
        }
    }
    Ok(Some(f))
}

/// A bar-like trace's `marker` scale: the colours of `len` bars and the
/// legend colour.
fn resolve_bar(
    b: &mut Bar,
    res: &Option<Resolved>,
    len: usize,
    ticker: &mut Ticker,
) -> Result<(), Expired> {
    if let (Some(c), Some(r)) = (&b.marker_scale, res) {
        b.marker_color = PerPoint::Array(colors(c, r, len, ticker)?);
        // `mid = cOpts.mid`, else `(cOpts.max + cOpts.min) / 2`
        let mid = r.cmid.unwrap_or((r.cmax + r.cmin) / 2.0);
        b.legend_color = Some(r.func().color(mid));
    }
    Ok(())
}

/// The legend marker colour of a scatter trace on a colour axis: legend
/// style.js draws the marker of a `Lib.minExtend` copy of the trace, which
/// drops `marker._colorAx`, so `tryColorscale` finds no scale and
/// `Color.fill` gets the first value, a number, which tinycolor reads as
/// black.
const LEGEND_ON_AXIS: &str = "rgb(0, 0, 0)";

/// The colour of each of `len` points.
fn colors(
    c: &Scaled,
    r: &Resolved,
    len: usize,
    ticker: &mut Ticker,
) -> Result<Vec<String>, Expired> {
    let f = r.func();
    (0..len)
        .map(|i| {
            ticker.tick()?;
            Ok(match c.values.get(i) {
                Some(Some(v)) => f.color(*v),
                // `makeColorScaleFunc`: not numeric and not a colour
                Some(None) | None => color::DEFAULT_LINE.to_string(),
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The scale function
// ---------------------------------------------------------------------------

/// `d3.scale.linear().domain(domain).range(range).clamp(true)` with
/// `rgbaArray` colours as the range, then `Color.rgbaArrayToString`.
///
/// Port of d3 v3 `d3_scale_linear` (`d3_scale_bilinear`,
/// `d3_scale_polylinear`, `d3_uninterpolateClamp`, `d3_interpolateArray`
/// of `d3_interpolateNumber`) and helpers.js `makeColorScaleFunc`.
#[derive(Clone, Debug, PartialEq)]
pub struct ScaleFn {
    domain: Vec<f64>,
    range: Vec<[f64; 4]>,
}

/// `d3_uninterpolateClamp(a, b)(x)`.
fn uninterpolate_clamp(a: f64, b: f64, x: f64) -> f64 {
    // `b = (b -= a = +a) || 1 / b`: a zero-width segment divides by
    // infinity
    let mut d = b - a;
    if d == 0.0 || d.is_nan() {
        d = 1.0 / d;
    }
    math_max(0.0, math_min(1.0, (x - a) / d))
}

/// `d3_interpolateArray(a, b)(t)` of numbers (`d3_interpolateNumber`).
fn interpolate(a: &[f64; 4], b: &[f64; 4], t: f64) -> [f64; 4] {
    let mut c = [0.0; 4];
    for (i, v) in c.iter_mut().enumerate() {
        *v = a[i] * (1.0 - t) + b[i] * t;
    }
    c
}

impl ScaleFn {
    /// The scale of `domain` onto `range`. d3 v3 `d3_scale_polylinear`
    /// reverses both once, when the scale is built, if the domain falls
    /// (phase-4 review, R4: built once, not per point).
    fn new(mut domain: Vec<f64>, mut range: Vec<[f64; 4]>) -> ScaleFn {
        let n = domain.len().min(range.len());
        domain.truncate(n);
        range.truncate(n);
        if n > 2 && domain[n - 1] < domain[0] {
            domain.reverse();
            range.reverse();
        }
        ScaleFn { domain, range }
    }

    /// The scale at `x`, as an `[r, g, b, a]` array.
    pub fn array(&self, x: f64) -> [f64; 4] {
        let n = self.domain.len();
        if n > 2 {
            // d3_scale_polylinear
            let k = n - 1;
            let (domain, range) = (&self.domain, &self.range);
            // `d3.bisect(domain, x, 1, k) - 1` (bisectRight)
            let (mut lo, mut hi) = (1, k);
            while lo < hi {
                let mid = (lo + hi) / 2;
                if domain[mid] > x {
                    hi = mid;
                } else {
                    lo = mid + 1;
                }
            }
            let j = lo - 1;
            let t = uninterpolate_clamp(domain[j], domain[j + 1], x);
            interpolate(&range[j], &range[j + 1], t)
        } else {
            // d3_scale_bilinear
            let t = uninterpolate_clamp(self.domain[0], self.domain[1], x);
            interpolate(&self.range[0], &self.range[1], t)
        }
    }

    /// `sclFunc(v)` for a number `v`: `Color.rgbaArrayToString`.
    pub fn color(&self, x: f64) -> String {
        color::rgba_array_to_string(self.array(x))
    }
}

/// `Lib.numberFormat('~f')`, the gradient stop formatter of
/// src/components/drawing/index.js: six decimals with trailing zeros
/// trimmed (d3-format's `~` type), no minus sign on a value that rounds
/// to zero.
pub fn stop_offset(x: f64) -> String {
    let s = to_fixed(x, 6);
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    };
    match s.strip_prefix('-') {
        Some(rest) if rest.chars().all(|c| c == '0') => rest.to_string(),
        _ => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stops(v: &[(f64, &str)]) -> Stops {
        v.iter().map(|(f, c)| (*f, c.to_string())).collect()
    }

    fn resolved(cmin: f64, cmax: f64, colorscale: Stops) -> Resolved {
        Resolved {
            cmin,
            cmax,
            cmid: None,
            colorscale,
            reversescale: false,
        }
    }

    #[test]
    fn two_stop_scale_is_bilinear() {
        let r = resolved(
            0.0,
            10.0,
            stops(&[(0.0, "rgb(0,0,0)"), (1.0, "rgb(255,255,255)")]),
        );
        let f = r.func();
        assert_eq!(f.color(5.0), "rgb(128, 128, 128)");
        assert_eq!(f.color(-3.0), "rgb(0, 0, 0)");
        assert_eq!(f.color(30.0), "rgb(255, 255, 255)");
    }

    #[test]
    fn duplicate_stops_make_a_step() {
        let r = resolved(
            0.0,
            1.0,
            stops(&[(0.0, "red"), (0.5, "red"), (0.5, "blue"), (1.0, "blue")]),
        );
        let f = r.func();
        assert_eq!(f.color(0.49), "rgb(255, 0, 0)");
        assert_eq!(f.color(0.5), "rgb(0, 0, 255)");
    }

    #[test]
    fn stop_offsets() {
        assert_eq!(stop_offset(0.0), "0");
        assert_eq!(stop_offset(100.0), "100");
        assert_eq!(stop_offset(100.0 / 9.0), "11.111111");
        assert_eq!(stop_offset((1.0 - 1.0 / 9.0) * 100.0), "88.888889");
        assert_eq!(stop_offset(-1e-9), "0");
    }

    #[test]
    fn calc_mid_and_equal_bounds() {
        let o = ScaleOpts {
            auto: true,
            cmin: None,
            cmax: None,
            cmid: Some(0.0),
            autocolorscale: false,
            colorscale: Vec::new(),
            reversescale: false,
            showscale: false,
            colorbar: None,
        };
        let mut r = Running::new(&o, false);
        r.calc(&[Some(1.0), None, Some(4.0)], &LayoutScales::default());
        assert_eq!((r.min, r.max), (Some(-4.0), Some(4.0)));
        let o = ScaleOpts { cmid: None, ..o };
        let mut r = Running::new(&o, false);
        r.calc(&[Some(3.0)], &LayoutScales::default());
        assert_eq!((r.min, r.max), (Some(2.5), Some(3.5)));
    }
}
