//! Types shared by the layout steps: plot-area size, axis scaling, autorange
//! extremes and margin pushes. Field names follow plotly.js
//! (`fullLayout._size`, `ax._m`, `ax._b`, `ax._extremes`, `Plots.autoMargin`
//! options) so ported code reads like its source.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`:
//! `setScale`, `c2l`, `l2c`, `l2p`, `c2p`, `toLog` and `fromLog` of
//! src/plots/cartesian/set_convert.js.

use crate::native::autorange::{ExtremeOpts, FP_SAFE};
use crate::native::jsnum::{js_round, log10_js, pow_js};
use crate::native::model::AxisType;

/// `fullLayout._size`: margins and the plot area, in px.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// Left margin.
    pub l: f64,
    /// Right margin.
    pub r: f64,
    /// Top margin.
    pub t: f64,
    /// Bottom margin.
    pub b: f64,
    /// Plot-area width (`width - l - r`).
    pub w: f64,
    /// Plot-area height (`height - t - b`).
    pub h: f64,
    /// `Math.round(margin.pad)` (0 on the native route until phase 4, D10).
    pub p: f64,
}

/// One entry of `ax._extremes.min` / `.max` (`findExtremes` in
/// src/plots/cartesian/autorange.js): a data value and the pixels it needs
/// beyond it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bound {
    /// Data value (linearised).
    pub val: f64,
    /// Padding in px.
    pub pad: f64,
    /// `extrapad`: the 5% padding applies (`padded` option).
    pub extrapad: bool,
}

/// `ax._extremes` for one trace and one axis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extremes {
    /// `min` list.
    pub min: Vec<Bound>,
    /// `max` list.
    pub max: Vec<Bound>,
    /// The options `findExtremes` was called with (`opts`).
    pub opts: ExtremeOpts,
}

/// `LOG_CLIP` (src/constants/numerical.ts): how many axis lengths past the
/// negative edge a non-positive value is clipped to on a log axis.
pub const LOG_CLIP: f64 = 10.0;
/// `LOG_CLIP_PLUS` of src/traces/scatter/line_points.js (`LOG_CLIP +
/// 0.5`): scales a line point clipped on both log axes.
pub const LOG_CLIP_PLUS: f64 = LOG_CLIP + 0.5;
/// `LOG_CLIP_MINUS` of src/traces/scatter/line_points.js (`LOG_CLIP - 0.5`).
pub const LOG_CLIP_MINUS: f64 = LOG_CLIP - 0.5;

/// The error `setScale` throws on a bad scale (set_convert.js).
pub const AXIS_SCALING_ERROR: &str = "Something went wrong with axis scaling";

/// An axis after `setScale`: its type, range and pixel scale. `l2p(v) =
/// m * v + b` gives px inside the plot area (from its left or top edge);
/// [`c2l`](AxisGeom::c2l), [`l2c`](AxisGeom::l2c) and
/// [`c2p`](AxisGeom::c2p) are the conversions of set_convert.js for the
/// axis type (phase 4, D0 (a)).
///
/// Built from a domain (a fraction of the plot area) and, for an axis not
/// tied to a subplot such as a colour bar's, a free position
/// ([`AxisGeom::build`]; D0 (e)).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisGeom {
    /// `'x'` or `'y'`.
    pub letter: char,
    /// `ax.type`: decides `c2l` and `l2c`.
    pub kind: AxisType,
    /// `ax.range` after autorange (`[start, end]`; reversed when start > end).
    /// Linearised: log axes hold powers of ten.
    pub range: [f64; 2],
    /// `ax._length`: plot-area width (x) or height (y) times the domain.
    pub length: f64,
    /// `ax._offset`: left (x) or top (y) edge in the figure.
    pub offset: f64,
    /// `ax._m`.
    pub m: f64,
    /// `ax._b`.
    pub b: f64,
    /// `ax.domain`: the fraction of the plot area the axis spans.
    pub domain: [f64; 2],
    /// `ax.position` of a free axis (`anchor: 'free'`): where it sits across
    /// the plot area, as a fraction. `None` for an axis anchored to its
    /// subplot.
    pub position: Option<f64>,
}

impl AxisGeom {
    /// Port of `setScale` in src/plots/cartesian/set_convert.js for a
    /// linear axis spanning the plot area of `size`.
    pub fn new(letter: char, range: [f64; 2], size: &Size) -> AxisGeom {
        AxisGeom::build(letter, AxisType::Linear, range, size, [0.0, 1.0], None)
    }

    /// Port of `setScale` (src/plots/cartesian/set_convert.js): an axis of
    /// type `kind` over `domain` of the plot area of `size`, anchored to
    /// its subplot (`position` `None`) or free at `position`.
    pub fn build(
        letter: char,
        kind: AxisType,
        range: [f64; 2],
        size: &Size,
        domain: [f64; 2],
        position: Option<f64>,
    ) -> AxisGeom {
        // `rl0 = ax.r2l(ax.range[0])`: the range is linearised already.
        let [rl0, rl1] = range;
        let (length, offset, m, b) = if letter == 'y' {
            let offset = size.t + (1.0 - domain[1]) * size.h;
            let length = size.h * (domain[1] - domain[0]);
            let m = length / (rl0 - rl1);
            (length, offset, m, -m * rl1)
        } else {
            let offset = size.l + domain[0] * size.w;
            let length = size.w * (domain[1] - domain[0]);
            let m = length / (rl1 - rl0);
            (length, offset, m, -m * rl0)
        };
        AxisGeom {
            letter,
            kind,
            range,
            length,
            offset,
            m,
            b,
            domain,
            position,
        }
    }

    /// The check at the end of `setScale` (set_convert.js): plotly.js
    /// throws [`AXIS_SCALING_ERROR`] when `!isFinite(ax._m) ||
    /// !isFinite(ax._b) || ax._length < 0` (phase-4 review, R7).
    pub fn check_scale(&self) -> Result<(), crate::native::Failure> {
        if !self.m.is_finite() || !self.b.is_finite() || self.length < 0.0 {
            Err(crate::native::Failure::PlotlyError(
                AXIS_SCALING_ERROR.to_string(),
            ))
        } else {
            Ok(())
        }
    }

    /// Port of `ax.c2l` (set_convert.js): `toLog(v, clip)` on a log axis,
    /// `ensureNumber` otherwise. `None` is BADNUM. On a log axis a
    /// non-positive `v` with `clip` lands `LOG_CLIP` axis lengths past the
    /// negative edge of the range.
    pub fn c2l(&self, v: f64, clip: bool) -> Option<f64> {
        if self.kind == AxisType::Log {
            to_log(v, clip, self.range)
        } else {
            ensure_number(v)
        }
    }

    /// Port of `ax.l2c`: `fromLog` (`Math.pow(10, v)`) on a log axis,
    /// `ensureNumber` otherwise.
    pub fn l2c(&self, v: f64) -> Option<f64> {
        if self.kind == AxisType::Log {
            Some(pow_js(10.0, v))
        } else {
            ensure_number(v)
        }
    }

    /// Port of `l2p`: `d3.round(ax._b + ax._m * v, 2)`, px inside the plot
    /// area. `None` is BADNUM (a value that is not a finite number).
    pub fn l2p(&self, v: f64) -> Option<f64> {
        if !v.is_finite() {
            return None;
        }
        Some(self.l2p_unrounded(v))
    }

    /// `l2p` without the BADNUM check, as plotly.js's callers that pass
    /// numbers only see it.
    pub fn l2p_unrounded(&self, v: f64) -> f64 {
        js_round((self.b + self.m * v) * 100.0) / 100.0
    }

    /// Port of `ax.c2p`: `l2p(toLog(v, clip))` on a log axis, `l2p`
    /// otherwise (no `ensureNumber` on the way).
    pub fn c2p(&self, v: f64, clip: bool) -> Option<f64> {
        if self.kind == AxisType::Log {
            to_log(v, clip, self.range).and_then(|l| self.l2p(l))
        } else {
            self.l2p(v)
        }
    }

    /// `ax.p2l`.
    pub fn p2l(&self, px: f64) -> f64 {
        (px - self.b) / self.m
    }
}

/// Port of `toLog` in set_convert.js: `Math.log(v) / Math.LN10` for a
/// positive `v`; with `clip`, a non-positive `v` goes `LOG_CLIP` range
/// lengths past the negative edge; BADNUM otherwise.
pub(crate) fn to_log(v: f64, clip: bool, range: [f64; 2]) -> Option<f64> {
    if v > 0.0 {
        Some(log10_js(v))
    } else if v <= 0.0 && clip {
        let [r0, r1] = range;
        Some(0.5 * (r0 + r1 - 2.0 * LOG_CLIP * (r0 - r1).abs()))
    } else {
        None
    }
}

/// Port of src/lib/index.js `ensureNumber` for a number: BADNUM when not
/// finite or beyond `FP_SAFE`.
pub fn ensure_number(v: f64) -> Option<f64> {
    if !v.is_finite() || !(-FP_SAFE..=FP_SAFE).contains(&v) {
        None
    } else {
        Some(v)
    }
}

/// The reserved margins of `fullLayout._reservedMargin`, the largest value
/// per side over every component (phase 4, D10: only a figure title with
/// `yref: 'container'` and `automargin` reserves margin on the native
/// route).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reserved {
    /// `t`.
    pub t: f64,
    /// `b`.
    pub b: f64,
    /// `l`.
    pub l: f64,
    /// `r`.
    pub r: f64,
}

/// The options of one `Plots.autoMargin(gd, id, o)` call: a component that
/// needs room at fraction `x` / `y` of the plot area, `l`/`r`/`t`/`b` px
/// beyond that point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Push {
    /// Fraction of the plot width the push is anchored at.
    pub x: f64,
    /// Fraction of the plot height.
    pub y: f64,
    /// px needed to the left of `x`.
    pub l: f64,
    /// px needed to the right of `x`.
    pub r: f64,
    /// px needed above `y`.
    pub t: f64,
    /// px needed below `y`.
    pub b: f64,
}
