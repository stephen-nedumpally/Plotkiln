//! Cartesian axes on the native route: autorange, ticks and labels, axis
//! automargin pushes and the axis drawing (grid, zero line, ticks, labels,
//! lines, titles), plus the figure title.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.
//!
//! Ported functions, by file:
//!
//! - `src/plots/cartesian/autorange.js`: `getAutoRange`, `makePadFn`,
//!   `concatExtremes`, `collapseArray` (with `collapseMinArray` /
//!   `collapseMaxArray`).
//! - `src/plots/cartesian/set_convert.js`: `_cleanRange` (default range),
//!   `l2p` (`setScale` itself is [`AxisGeom::new`]).
//! - `src/plots/cartesian/axes.js`: `drawOne` (the parts a single linear
//!   x/y pair uses), `calcLabelLevelBbox`, `getTickSigns`,
//!   `makeTransTickFn`, `makeTransTickLabelFn`, `makeTickPath`,
//!   `makeLabelFns`, `drawTicks`, `drawGrid`, `drawZeroLine`, `drawLabels`
//!   (`positionLabels`, `fixLabelOverlaps`, `_adjustTickLabelsOverflow`),
//!   `getPxPosition`, `approxTitleDepth`, `drawTitle`,
//!   `shouldShowZeroLine`, `clipEnds`, `anyCounterAxLineAtZero`,
//!   `filterPush`.
//! - `src/plot_api/subroutines.js`: `lsInner` (`getLinePosition`, the axis
//!   line paths, `shouldShowLinesOrTicks`, `shouldShowLineThisSide`,
//!   `findCounterAxisLineWidth`), `drawMainTitle` (`getMainTitleX`,
//!   `getMainTitleY`, `getMainTitleTextAnchor`, `getMainTitleDy`).
//! - `src/components/titles/index.js`: `draw` (`drawTitle`, `scootTitle`).
//! - `src/components/drawing/index.js`: `bBox` (the two paths a tick label
//!   or title takes), `crispRound` (static plot).
//! - `src/lib/anchor_utils.js`: `isLeftAnchor`, `isRightAnchor`,
//!   `isTopAnchor`, `isMiddleAnchor`; `src/lib/index.js`: `bBoxIntersect`.
//!
//! Text boxes reproduce what the fallback's DOM shim (`js/src/dom.js`,
//! `layoutText`, `textBox`, `parseTransform`, `addBox`) computes, with the
//! same floating-point operations in the same order, so label boxes and
//! everything derived from them (auto angle, overflow, depth, pushes, title
//! scoot) match plotly.js on the fallback route exactly.
//!
//! The native gate guarantees what this module assumes: one x axis at the
//! bottom and one y axis at the left, anchored to each other with domain
//! `[0, 1]`; linear type; `ticklabelposition: 'outside'` with
//! `ticklabeloverflow: 'hide past div'`; no mirror, shift, minor ticks,
//! rangebreaks, `tickson`, `autorangeoptions`, rich text or multi-line
//! labels; `margin.pad` 0.

use std::f64::consts::PI;

use crate::fonts::TextMetrics;
use crate::native::draw::{num, Group, Node, Path, Style, Text};
use crate::native::geom::{AxisGeom, Bound, Extremes, Push, Size};
use crate::native::jsnum::js_round;
use crate::native::model::{Axis, Font, FullFigure, RangeMode, TickSide};
use crate::native::reason;
use crate::native::text::{Measurer, CAP_SHIFT, MID_SHIFT};
use crate::native::ticks::{calc_ticks, TickSpec, Ticks};
use crate::native::NotEligible;

/// `FP_SAFE` (src/constants/numerical.ts): `Number.MAX_VALUE * 1e-4`.
pub const FP_SAFE: f64 = f64::MAX * 1e-4;

/// `DFLTRANGEX` (src/plots/cartesian/constants.ts).
const DFLTRANGEX: [f64; 2] = [-1.0, 6.0];
/// `DFLTRANGEY`.
const DFLTRANGEY: [f64; 2] = [-1.0, 4.0];

// ---------------------------------------------------------------------------
// JavaScript helpers
// ---------------------------------------------------------------------------

/// `Math.min(a, b)` (NaN wins).
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// `Math.max(a, b)` (NaN wins).
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b || (a == b && a.is_sign_positive()) {
        a
    } else {
        b
    }
}

/// JavaScript truthiness of a number.
fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

/// `x || d` for an attribute that may be missing (`None`).
fn or(x: Option<f64>, d: f64) -> f64 {
    match x {
        Some(v) if truthy(v) => v,
        _ => d,
    }
}

/// d3 v3 `d3.round(x, n)`: `Math.round(x * 10^n) / 10^n`.
fn d3_round(x: f64, n: i32) -> f64 {
    let p = 10f64.powi(n);
    js_round(x * p) / p
}

/// `String.prototype.trim` (WhiteSpace and LineTerminator).
fn js_trim(s: &str) -> &str {
    let ws = |c: char| {
        matches!(
            c,
            '\u{9}'
                | '\u{a}'
                | '\u{b}'
                | '\u{c}'
                | '\u{d}'
                | ' '
                | '\u{a0}'
                | '\u{1680}'
                | '\u{2000}'
                ..='\u{200a}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202f}'
                    | '\u{205f}'
                    | '\u{3000}'
                    | '\u{feff}'
        )
    };
    s.trim_matches(ws)
}

/// `Lib.strTranslate(x, y)`: `''` when both are 0.
fn str_translate(x: f64, y: f64) -> String {
    if truthy(x) || truthy(y) {
        format!("translate({},{})", num(x), num(y))
    } else {
        String::new()
    }
}

/// `strTranslate` for a node attribute: `None` where plotly.js writes no
/// transform.
fn translate_attr(x: f64, y: f64) -> Option<(f64, f64)> {
    (truthy(x) || truthy(y)).then_some((x, y))
}

/// Port of src/components/drawing/index.js `crispRound` for a static plot
/// (`toImage` sets `staticPlot`): the width itself, or `dflt` when it is
/// missing or 0.
fn crisp_round(w: Option<f64>, dflt: f64) -> f64 {
    match w {
        Some(v) if truthy(v) => v,
        _ => {
            if truthy(dflt) {
                dflt
            } else {
                0.0
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Attributes plotly.js deletes when they are switched off
// ---------------------------------------------------------------------------

/// `ax.linewidth`: `line_grid_defaults.js` deletes it when `showline` is off.
fn linewidth(ax: &Axis) -> Option<f64> {
    ax.showline.then_some(ax.linewidth)
}

/// `ax.ticklen`: `tick_mark_defaults.js` deletes it without ticks.
fn ticklen(ax: &Axis) -> Option<f64> {
    (ax.ticks != TickSide::None).then_some(ax.ticklen)
}

/// `ax.tickwidth`: deleted without ticks.
fn tickwidth(ax: &Axis) -> Option<f64> {
    (ax.ticks != TickSide::None).then_some(ax.tickwidth)
}

/// `ax.gridwidth`: deleted when `showgrid` is off.
fn gridwidth(ax: &Axis) -> Option<f64> {
    ax.showgrid.then_some(ax.gridwidth)
}

/// `ax.zerolinewidth`: deleted when `zeroline` is off.
fn zerolinewidth(ax: &Axis) -> Option<f64> {
    ax.zeroline.then_some(ax.zerolinewidth)
}

/// `ax.side` on the native route.
fn side(ax: &Axis) -> &'static str {
    if ax.letter == 'x' {
        "bottom"
    } else {
        "left"
    }
}

/// `ax.title.text !== fullLayout._dfltTitle[axLetter]`: the user gave a
/// title (it may still be blank).
fn has_title(ax: &Axis) -> bool {
    !ax.title_text.is_empty()
}

/// `ax._lw` (`lsInner`): the crisp-rounded line width.
fn lw(ax: &Axis) -> f64 {
    crisp_round(linewidth(ax), 1.0)
}

// ---------------------------------------------------------------------------
// autorange.js
// ---------------------------------------------------------------------------

/// Port of src/plots/cartesian/autorange.js `collapseArray`
/// (`collapseMinArray` when `min`, else `collapseMaxArray`).
fn collapse_array(
    array: &mut Vec<Bound>,
    new_val: f64,
    new_pad: f64,
    tozero: bool,
    extrapad: bool,
    min: bool,
) {
    let at_least_as_extreme = |v0: f64, v1: f64| if min { v0 <= v1 } else { v0 >= v1 };
    let mut include_this = true;
    let mut j = 0;
    while j < array.len() && include_this {
        let v = array[j];
        if at_least_as_extreme(v.val, new_val) && v.pad >= new_pad && (v.extrapad || !extrapad) {
            include_this = false;
            break;
        } else if at_least_as_extreme(new_val, v.val)
            && v.pad <= new_pad
            && (extrapad || !v.extrapad)
        {
            array.remove(j);
            continue;
        }
        j += 1;
    }
    if include_this {
        let clip_at_zero = tozero && new_val == 0.0;
        array.push(Bound {
            val: new_val,
            pad: if clip_at_zero { 0.0 } else { new_pad },
            extrapad: if clip_at_zero { false } else { extrapad },
        });
    }
}

/// Port of src/plots/cartesian/autorange.js `concatExtremes`: the
/// `_extremes` of the traces on an axis, merged with `collapseArray`.
pub fn concat_extremes(extremes: &[&Extremes]) -> Extremes {
    let mut out = Extremes::default();
    for e in extremes {
        for d in &e.min {
            collapse_array(&mut out.min, d.val, d.pad, false, d.extrapad, true);
        }
        for d in &e.max {
            collapse_array(&mut out.max, d.val, d.pad, false, d.extrapad, false);
        }
    }
    out
}

/// Port of `_cleanRange` (src/plots/cartesian/set_convert.js) for a linear
/// axis without a range: the default range.
pub fn default_range(axis: &Axis) -> [f64; 2] {
    let mut d = if axis.letter == 'y' {
        DFLTRANGEY
    } else {
        DFLTRANGEX
    };
    if axis.rangemode != RangeMode::Normal {
        d[0] = 0.0;
    }
    d
}

/// A point of `getAutoRange`: an extreme, or a replacement with `nopad`.
#[derive(Clone, Copy, Debug)]
struct Pt {
    val: f64,
    pad: f64,
    extrapad: bool,
    nopad: bool,
}

impl From<Bound> for Pt {
    fn from(b: Bound) -> Pt {
        Pt {
            val: b.val,
            pad: b.pad,
            extrapad: b.extrapad,
            nopad: false,
        }
    }
}

impl Pt {
    fn nopad(val: f64) -> Pt {
        Pt {
            val,
            pad: 0.0,
            extrapad: false,
            nopad: true,
        }
    }
}

/// Port of src/plots/cartesian/autorange.js `getAutoRange` for a linear
/// axis of `length` px (`ax._length` after `setScale`), over the extremes
/// of the traces drawn on it (one entry per trace with `visible: true`, as
/// `findExtremes` returned it; merged as `concatExtremes` does).
///
/// `makePadFn` reduces to `pt.pad + (pt.extrapad ? 5% of length : 0)` on
/// the native route (no inside tick labels, no `constrain`).
pub fn autorange(axis: &Axis, extremes: &[&Extremes], length: f64) -> [f64; 2] {
    let ext = concat_extremes(extremes);
    let min_array: Vec<Pt> = ext.min.iter().map(|&b| b.into()).collect();
    let max_array: Vec<Pt> = ext.max.iter().map(|&b| b.into()).collect();

    if min_array.is_empty() || max_array.is_empty() {
        // `Lib.simpleMap(ax.range, ax.r2l)`: the default range, or the
        // previous pass's (which is the same, as nothing changed it).
        return default_range(axis);
    }

    // makePadFn
    let extrappad = js_max(0.0, 0.05 * length);
    let get_pad = |pt: &Pt| -> f64 {
        if pt.nopad {
            0.0
        } else {
            pt.pad + if pt.extrapad { extrappad } else { 0.0 }
        }
    };

    let mut minmin = min_array[0].val;
    let mut maxmax = max_array[0].val;
    for p in &min_array[1..] {
        if minmin != maxmax {
            break;
        }
        minmin = js_min(minmin, p.val);
    }
    for p in &max_array[1..] {
        if minmin != maxmax {
            break;
        }
        maxmax = js_max(maxmax, p.val);
    }

    // `ax.range` before this call is never reversed unless the axis is
    // (autorange 'reversed' turns into true after the first call, and the
    // range it left is reversed), so this is `isReversed()`.
    let ax_reverse = axis.reversed;

    let to_zero = axis.rangemode == RangeMode::ToZero;
    let non_negative = axis.rangemode == RangeMode::NonNegative;
    let ax_len = length;
    // don't allow padding to reduce the data to < 10% of the length
    let min_span = ax_len / 10.0;

    let mut mbest = 0.0;
    let mut minbest: Option<Pt> = None;
    let mut maxbest: Option<Pt> = None;

    for minpt in &min_array {
        for maxpt in &max_array {
            let dv = maxpt.val - minpt.val;
            if dv > 0.0 {
                let dp = ax_len - get_pad(minpt) - get_pad(maxpt);
                if dp > min_span {
                    if dv / dp > mbest {
                        minbest = Some(*minpt);
                        maxbest = Some(*maxpt);
                        mbest = dv / dp;
                    }
                } else if dv / ax_len > mbest {
                    // in case of padding longer than the axis
                    // at least include the unpadded data values.
                    minbest = Some(Pt::nopad(minpt.val));
                    maxbest = Some(Pt::nopad(maxpt.val));
                    mbest = dv / ax_len;
                }
            }
        }
    }

    let mut new_range = if minmin == maxmax {
        let lower = minmin - 1.0;
        let upper = minmin + 1.0;
        if to_zero {
            if minmin == 0.0 {
                [0.0, 1.0]
            } else {
                let arr = if minmin > 0.0 { &max_array } else { &min_array };
                let max_pad = arr.iter().fold(0.0, |prev, pt| js_max(prev, get_pad(pt)));
                let range_end = minmin / (1.0 - js_min(0.5, max_pad / ax_len));
                if minmin > 0.0 {
                    [0.0, range_end]
                } else {
                    [range_end, 0.0]
                }
            }
        } else if non_negative {
            [js_max(0.0, lower), js_max(1.0, upper)]
        } else {
            [lower, upper]
        }
    } else {
        let (Some(mut minb), Some(mut maxb)) = (minbest, maxbest) else {
            // plotly.js would throw here; it cannot happen with finite
            // extremes (the global min and max are always kept).
            return default_range(axis);
        };
        if to_zero {
            if minb.val >= 0.0 {
                minb = Pt::nopad(0.0);
            }
            if maxb.val <= 0.0 {
                maxb = Pt::nopad(0.0);
            }
        } else if non_negative {
            if minb.val - mbest * get_pad(&minb) < 0.0 {
                minb = Pt::nopad(0.0);
            }
            if maxb.val <= 0.0 {
                maxb = Pt::nopad(1.0);
            }
        }
        // in case it changed again...
        mbest = (maxb.val - minb.val) / (ax_len - get_pad(&minb) - get_pad(&maxb));
        [
            minb.val - mbest * get_pad(&minb),
            maxb.val + mbest * get_pad(&maxb),
        ]
    };

    // maintain reversal
    if ax_reverse {
        new_range.reverse();
    }
    new_range
}

// ---------------------------------------------------------------------------
// Text boxes as the fallback's DOM shim computes them
// ---------------------------------------------------------------------------

/// A 2D affine matrix `[a, b, c, d, e, f]` as `js/src/dom.js` keeps it.
type Matrix = [f64; 6];

const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// `mul` in js/src/dom.js.
fn mul(m: &Matrix, n: &Matrix) -> Matrix {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}

/// One function of an SVG `transform` list.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Translate(f64, f64),
    Rotate(f64, f64, f64),
}

/// `parseTransform` in js/src/dom.js for a transform built from `ops`
/// (numbers survive `String(x)` and `Number(s)` unchanged).
fn transform_matrix(ops: &[Op]) -> Matrix {
    if ops.is_empty() {
        return IDENTITY;
    }
    let mut m = IDENTITY;
    for op in ops {
        let mut n = match *op {
            Op::Translate(x, y) => [1.0, 0.0, 0.0, 1.0, or(Some(x), 0.0), or(Some(y), 0.0)],
            Op::Rotate(a, cx, cy) => {
                let r = or(Some(a), 0.0) * PI / 180.0;
                let (cs, sn) = (r.cos(), r.sin());
                let n = [cs, sn, -sn, cs, 0.0, 0.0];
                mul(
                    &mul(&[1.0, 0.0, 0.0, 1.0, cx, cy], &n),
                    &[1.0, 0.0, 0.0, 1.0, -cx, -cy],
                )
            }
        };
        if n.iter().any(|x| x.is_nan()) {
            n = IDENTITY;
        }
        m = mul(&m, &n);
    }
    m
}

/// A box as `emptyBox` / `addPoint` in js/src/dom.js build it.
#[derive(Clone, Copy, Debug)]
struct RawBox {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

impl RawBox {
    fn empty() -> RawBox {
        RawBox {
            x1: f64::INFINITY,
            y1: f64::INFINITY,
            x2: f64::NEG_INFINITY,
            y2: f64::NEG_INFINITY,
        }
    }

    fn is_empty(&self) -> bool {
        !(self.x1 <= self.x2 && self.y1 <= self.y2)
    }

    fn add_point(&mut self, x: f64, y: f64) {
        if x < self.x1 {
            self.x1 = x;
        }
        if x > self.x2 {
            self.x2 = x;
        }
        if y < self.y1 {
            self.y1 = y;
        }
        if y > self.y2 {
            self.y2 = y;
        }
    }

    /// `addBox(b, o, m)`.
    fn add_box(&mut self, o: &RawBox, m: &Matrix) {
        if o.is_empty() {
            return;
        }
        let xs = [o.x1, o.x2];
        let ys = [o.y1, o.y2];
        for x in xs {
            for y in ys {
                self.add_point(m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
            }
        }
    }

    /// `toRect`, then `Drawing.bBox`'s offsets from the reference point at
    /// (0, 0).
    fn to_box(self) -> LabelBox {
        if self.is_empty() {
            return LabelBox::ZERO;
        }
        LabelBox {
            left: self.x1,
            top: self.y1,
            right: self.x2,
            bottom: self.y2,
            width: self.x2 - self.x1,
            height: self.y2 - self.y1,
        }
    }
}

/// `layoutText` + `textBox` in js/src/dom.js for a one-line `<text>` with
/// `x`, `y` and `text-anchor` attributes.
fn text_box(tm: &TextMetrics, x: f64, y: f64, anchor: &str) -> RawBox {
    let mut b = RawBox::empty();
    // one run at pos.x = x, then the chunk is shifted by its anchor
    let mut rx = x;
    let w = (x + tm.width) - x;
    let off = match anchor {
        "middle" => -w / 2.0,
        "end" => -w,
        _ => 0.0,
    };
    if truthy(off) {
        rx += off;
    }
    b.add_point(rx, y - tm.ascent);
    b.add_point(rx + tm.width, y + tm.descent);
    b
}

/// A box in figure px, as `Drawing.bBox` returns it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelBox {
    /// `left`.
    pub left: f64,
    /// `top`.
    pub top: f64,
    /// `right`.
    pub right: f64,
    /// `bottom`.
    pub bottom: f64,
    /// `width`.
    pub width: f64,
    /// `height`.
    pub height: f64,
}

impl LabelBox {
    /// The box of an element with nothing visible.
    pub const ZERO: LabelBox = LabelBox {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        width: 0.0,
        height: 0.0,
    };

    fn side(&self, side: &str) -> f64 {
        match side {
            "left" => self.left,
            "right" => self.right,
            "top" => self.top,
            _ => self.bottom,
        }
    }
}

/// Port of src/lib/index.js `bBoxIntersect`.
fn bbox_intersect(a: &LabelBox, b: &LabelBox, pad: f64) -> bool {
    a.left <= b.right + pad
        && b.left <= a.right + pad
        && a.top <= b.bottom + pad
        && b.top <= a.bottom + pad
}

/// `Drawing.bBox(g)` for a `<g>` whose one child is a one-line `<text>`
/// drawn at `x`, `y` with `anchor` and the transform `ops` (src/components/
/// drawing/index.js `bBox`, the single-child path; through the shim's
/// `getBoundingClientRect` when there is a transform).
fn group_bbox(tm: &TextMetrics, x: f64, y: f64, anchor: &str, ops: &[Op]) -> LabelBox {
    if ops.is_empty() {
        // no transform: the text measured at (0, 0), then moved by x, y
        let mut bb = text_box(tm, 0.0, 0.0, anchor).to_box();
        if truthy(x) {
            bb.left += x;
            bb.right += x;
        }
        if truthy(y) {
            bb.top += y;
            bb.bottom += y;
        }
        return bb;
    }
    let inner = text_box(tm, x, y, anchor);
    let mut g = RawBox::empty();
    g.add_box(&inner, &transform_matrix(ops));
    // the <g> itself (transform removed in the tester) under identity
    // ancestors
    let mut out = RawBox::empty();
    out.add_box(&g, &IDENTITY);
    out.to_box()
}

// ---------------------------------------------------------------------------
// Scale
// ---------------------------------------------------------------------------

/// Port of `l2p` (src/plots/cartesian/set_convert.js): px inside the plot
/// area, rounded to 2 decimals with `d3.round` (`AxisGeom::l2p` does not
/// round).
pub fn l2p(geom: &AxisGeom, v: f64) -> f64 {
    d3_round(geom.b + geom.m * v, 2)
}

/// Port of axes.js `clipEnds`: whether `l` lies more than 1 px inside both
/// ends of the axis.
fn clip_end(geom: &AxisGeom, l: f64) -> bool {
    let p = l2p(geom, l);
    p > 1.0 && p < geom.length - 1.0
}

/// The counter axis's `_offset` and `_length` (domain `[0, 1]`).
fn counter_extent(letter: char, size: &Size) -> (f64, f64) {
    if letter == 'x' {
        (size.t, size.h)
    } else {
        (size.l, size.w)
    }
}

/// Port of `getLinePosition` in src/plot_api/subroutines.js `lsInner`
/// for an anchored axis: where the axis line of `ax` is drawn on `side`.
fn line_position(ax: &Axis, size: &Size, side: &str) -> f64 {
    let lw_half = lw(ax) / 2.0;
    let pad = size.p;
    let (off, len) = counter_extent(ax.letter, size);
    if ax.letter == 'x' {
        if side == "top" {
            return off - pad - lw_half;
        }
        return off + len + pad + lw_half;
    }
    if side == "right" {
        return off + len + pad + lw_half;
    }
    off - pad - lw_half
}

/// Port of axes.js `getPxPosition` for an anchored axis.
fn px_position(ax: &Axis, size: &Size) -> f64 {
    let (off, len) = counter_extent(ax.letter, size);
    match side(ax) {
        "top" | "left" => off,
        _ => off + len,
    }
}

/// Port of axes.js `getTickSigns` (major ticks): `[top/right, bottom/left,
/// ax.side, mirror side, toward the margin]`.
fn tick_signs(ax: &Axis) -> [f64; 5] {
    let side = side(ax);
    let side_opposite = if ax.letter == 'x' { "top" } else { "right" };
    let main = if side == side_opposite { 1.0 } else { -1.0 };
    let mut out = [-1.0, 1.0, main, -main];
    if (ax.ticks != TickSide::Inside) == (ax.letter == 'x') {
        for v in &mut out {
            *v = -*v;
        }
    }
    let s4 = match &side[..1] {
        "l" | "t" => -1.0,
        _ => 1.0,
    };
    [out[0], out[1], out[2], out[3], s4]
}

/// Port of axes.js `makeTickPath` (major ticks).
fn tick_path(ax: &Axis, shift: f64, sgn: f64) -> String {
    let len = ticklen(ax).unwrap_or(f64::NAN);
    let pad = or(linewidth(ax), 1.0) / 2.0;
    if ax.letter == 'x' {
        format!("M0,{}v{}", num(shift + pad * sgn), num(len * sgn))
    } else {
        format!("M{},0h{}", num(shift + pad * sgn), num(len * sgn))
    }
}

// ---------------------------------------------------------------------------
// Tick labels
// ---------------------------------------------------------------------------

/// Port of axes.js `makeLabelFns` for `ticklabelposition: 'outside'`
/// (no `angle` argument, as `drawOne` calls it).
#[derive(Clone, Copy, Debug)]
struct LabelFns {
    letter: char,
    shift: f64,
    x0: f64,
    y0: f64,
    ff: f64,
    x_q: f64,
    flip_it: f64,
    end_side: bool,
}

impl LabelFns {
    fn new(ax: &Axis, shift: f64) -> LabelFns {
        let labels_over_ticks = ax.ticks == TickSide::Outside;
        let tick_len = if labels_over_ticks {
            ticklen(ax).unwrap_or(f64::NAN)
        } else {
            0.0
        };
        let mut label_standoff = 0.0;
        let label_shift = 0.0;
        if labels_over_ticks {
            label_standoff += tick_len;
        }
        if ax.showticklabels && (labels_over_ticks || ax.showline) {
            label_standoff += 0.2 * ax.tickfont.size;
        }
        label_standoff += or(linewidth(ax), 1.0) / 2.0 * 1.0;

        let side = side(ax);
        let tickangle = ax.tickangle.unwrap_or(f64::NAN);
        let mut x_q = 0.0;
        if ax.letter == 'x' {
            let end_side = side == "bottom";
            let flip_it = if end_side { 1.0 } else { -1.0 };
            let x0 = label_shift * flip_it;
            let y0 = shift + label_standoff * flip_it;
            let mut ff = if end_side { 1.0 } else { -0.2 };
            if tickangle.abs() == 90.0 {
                if tickangle == -90.0 && side == "bottom" {
                    ff = CAP_SHIFT;
                } else if tickangle == 90.0 && side == "top" {
                    ff = MID_SHIFT;
                } else {
                    ff = 0.5;
                }
                x_q = (MID_SHIFT / 2.0) * (tickangle / 90.0);
            }
            LabelFns {
                letter: 'x',
                shift,
                x0,
                y0,
                ff,
                x_q,
                flip_it,
                end_side,
            }
        } else {
            let end_side = side == "left";
            let flip_it = if end_side { 1.0 } else { -1.0 };
            let x0 = label_standoff;
            let y0 = label_shift * flip_it;
            let mut ff = 0.0;
            if tickangle.abs() == 90.0 {
                if (tickangle == -90.0 && side == "left") || (tickangle == 90.0 && side == "right")
                {
                    ff = CAP_SHIFT;
                } else {
                    ff = 0.5;
                }
            }
            LabelFns {
                letter: 'y',
                shift,
                x0,
                y0,
                ff,
                x_q,
                flip_it,
                end_side,
            }
        }
    }

    /// `xFn(d)` with `d.dx = 0`.
    fn x(&self, font_size: f64) -> f64 {
        let dx = 0.0;
        if self.letter == 'x' {
            dx + self.x0 + self.x_q * font_size
        } else {
            dx + self.shift - (self.x0 + font_size * self.ff) * self.flip_it + self.x_q * font_size
        }
    }

    /// `yFn(d)` with `d.dy = 0`.
    fn y(&self, font_size: f64) -> f64 {
        let dy = 0.0;
        if self.letter == 'x' {
            dy + self.y0 + font_size * self.ff
        } else {
            dy + self.y0 + font_size * MID_SHIFT
        }
    }

    /// `anchorFn(d, a)`; `None` is a non-numeric angle (`'auto'`).
    fn anchor(&self, a: Option<f64>) -> &'static str {
        if self.letter == 'x' {
            match a {
                Some(a) if !(a == 0.0 || a == 180.0 || a.is_nan()) => {
                    if a * self.flip_it < 0.0 {
                        "end"
                    } else {
                        "start"
                    }
                }
                _ => "middle",
            }
        } else {
            match a {
                Some(a) if a.abs() == 90.0 => "middle",
                _ => {
                    if self.end_side {
                        "end"
                    } else {
                        "start"
                    }
                }
            }
        }
    }
}

/// One drawn tick label (`<g class="xtick"><text/></g>`).
#[derive(Clone, Debug, PartialEq)]
pub struct TickLabel {
    /// The tick value (`d.x`).
    pub value: f64,
    /// The label text.
    pub text: String,
    /// The `<text>`'s `x` attribute (`labelFns.xFn`).
    pub x: f64,
    /// The `<text>`'s `y` attribute (`labelFns.yFn`).
    pub y: f64,
    /// `text-anchor`.
    pub anchor: &'static str,
    /// The `<text>`'s `transform`, as plotly.js writes it
    /// (`translate(109.25,0)`, `translate(90.75,0) rotate(90,0,227)`).
    pub transform: String,
    /// Hidden by `ticklabeloverflow: 'hide past div'` (`display: none`).
    pub hidden: bool,
    /// `Drawing.bBox` of the label's `<g>` in figure px, as if visible.
    pub bbox: LabelBox,
    ops: Vec<Op>,
}

/// One axis laid out on a plot area: scale, ticks and their labels (with
/// the settled tick angle and label boxes), the axis title and what the
/// margin push and the drawing need.
#[derive(Clone, Debug)]
pub struct AxisLayout {
    /// Scale and position (`setScale`).
    pub geom: AxisGeom,
    /// `calcTicks`: `ax._vals`, `dtick`, `tick0`.
    pub ticks: Ticks,
    /// The drawn tick labels (empty without `showticklabels`), in the order
    /// of `ax._vals`.
    pub labels: Vec<TickLabel>,
    /// `ax._tickAngles[axId + 'tick']`: the angle the labels settled on
    /// (`'auto'` resolved). Pass it to the next margin iteration through
    /// [`Redraw::prev_tick_angle`].
    pub tick_angle: f64,
    /// `ax._lw`.
    pub lw: f64,
    /// `ax._mainLinePosition` (+ `ax._shift`, 0): where the axis line is.
    pub main_line_position: f64,
    /// `Axes.getPxPosition`: the plot-area edge the axis is on.
    pub pos: f64,
    /// `calcLabelLevelBbox(ax, axId + 'tick', mainLinePositionShift)`.
    pub label_level_bbox: LabelBox,
    /// `ax._depth` as `drawOne` sets it before the title when
    /// `title.standoff` is set (`None` otherwise).
    pub standoff_depth: Option<f64>,
    /// The axis title, when the user gave a non-blank one.
    pub title: Option<AxisTitle>,
}

/// An axis title (`Titles.draw(gd, axId + 'title', ...)` from axes.js
/// `drawTitle`).
#[derive(Clone, Debug, PartialEq)]
pub struct AxisTitle {
    /// The text (trimmed).
    pub text: String,
    /// `title.font`, size rounded with `d3.round(size, 2)`.
    pub font: Font,
    /// `x` attribute.
    pub x: f64,
    /// `y` attribute.
    pub y: f64,
    /// `transform` (`rotate(-90,x,y)` for y titles).
    pub transform: Option<String>,
    /// `ax._titleStandoff`.
    pub standoff: f64,
    /// The `<g class="g-xtitle">` translate from `scootTitle`, if any.
    pub group_translate: Option<(f64, f64)>,
    /// `ax._titleScoot` (`None` when `scootTitle` did not set it).
    pub scoot: Option<f64>,
}

/// What `drawLabels` carries from the previous draw of the same axis in
/// one render (the auto-margin redraws of `_doPlot`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Redraw {
    /// `ax._prevTickAngles[axId + 'tick']`: [`AxisLayout::tick_angle`] of
    /// the previous pass, `None` on the first.
    pub prev_tick_angle: Option<f64>,
    /// `fullLayout._redrawFromAutoMarginCount` is set (truthy): this pass
    /// is a redraw because the margins changed.
    pub from_automargin: bool,
}

/// The settings of the label being positioned.
struct LabelCtx<'a> {
    ax: &'a Axis,
    geom: &'a AxisGeom,
    fns: LabelFns,
    fig_w: f64,
    fig_h: f64,
}

impl LabelCtx<'_> {
    /// `transFn(d)` (axes.js `makeTransTickLabelFn`): the translate. For
    /// outside labels `getTickLabelUV` is `[0, 0]`, and `ticklabelshift`
    /// and `ticklabelstandoff` are 0 on the native route.
    fn trans(&self, v: f64) -> (f64, f64) {
        let p = self.geom.offset + l2p(self.geom, v);
        if self.ax.letter == 'x' {
            (p, 0.0)
        } else {
            (0.0, p)
        }
    }

    /// `positionLabels(tickLabels, angle)` for one label, then the overflow
    /// check of `_adjustTickLabelsOverflow` ('hide past div').
    fn position(&self, l: &mut TickLabel, angle: Option<f64>, m: &Measurer) {
        let fs = self.ax.tickfont.size;
        l.anchor = self.fns.anchor(angle);
        let (tx, ty) = self.trans(l.value);
        let mut transform = str_translate(tx, ty);
        let mut ops = Vec::new();
        if !transform.is_empty() {
            ops.push(Op::Translate(tx, ty));
        }
        if let Some(a) = angle.filter(|a| *a != 0.0 && !a.is_nan()) {
            let cy = self.fns.y(fs) - fs / 2.0;
            let cx = self.fns.x(fs);
            transform.push_str(&format!(" rotate({},{},{})", num(a), num(cx), num(cy)));
            ops.push(Op::Rotate(a, cx, cy));
        }
        // heightFn is 0 for one-line labels: no extra translate.
        l.transform = transform;
        l.ops = ops;
        let tm = m.metrics(&l.text, &self.ax.tickfont);
        l.bbox = group_bbox(&tm, l.x, l.y, l.anchor, &l.ops);
        // _adjustTickLabelsOverflow, 'hide past div'
        let bb = &l.bbox;
        l.hidden = if self.ax.letter == 'x' {
            let (min, max) = (0.0, self.fig_w);
            bb.right > max || bb.left < min
        } else {
            let (min, max) = (0.0, self.fig_h);
            let tickangle_truthy = match self.ax.tickangle {
                None => true, // 'auto'
                Some(a) => truthy(a),
            };
            bb.bottom > max || bb.top + (if tickangle_truthy { 0.0 } else { fs / 4.0 }) < min
        };
    }
}

/// The tick spec `calcTicks` reads.
fn tick_spec(ax: &Axis, geom: &AxisGeom) -> TickSpec {
    TickSpec {
        axis_letter: ax.letter,
        range: geom.range,
        length: geom.length,
        tickmode: ax.tickmode,
        nticks: ax.nticks,
        tick0: ax.tick0,
        dtick: ax.dtick,
        tickvals: ax.tickvals.clone(),
        ticktext: ax.ticktext.clone(),
        format: ax.format.clone(),
    }
}

/// Lays out an axis with `range` on a plot area of `size`: `setScale`,
/// `calcTicks`, label text and boxes, `fixLabelOverlaps` (auto angle), the
/// label-level box and the axis title. First draw of a render; see
/// [`layout_redraw`] for the margin redraws.
pub fn layout(
    axis: &Axis,
    range: [f64; 2],
    size: &Size,
    fig: &FullFigure,
    m: &Measurer,
) -> Result<AxisLayout, NotEligible> {
    layout_redraw(axis, range, size, fig, m, Redraw::default())
}

/// [`layout`] with the state `drawLabels` carries between the draws of one
/// render.
///
/// Port of the label part of src/plots/cartesian/axes.js `drawOne`:
/// `setScale`, `calcTicks`, `drawLabels` (`positionLabels`,
/// `fixLabelOverlaps`, `_adjustTickLabelsOverflow`), `calcLabelLevelBbox`,
/// the `title.standoff` depth and `drawTitle` with `Titles.draw`'s
/// `scootTitle`.
pub fn layout_redraw(
    axis: &Axis,
    range: [f64; 2],
    size: &Size,
    fig: &FullFigure,
    m: &Measurer,
    redraw: Redraw,
) -> Result<AxisLayout, NotEligible> {
    let geom = AxisGeom::new(axis.letter, range, size);
    let ticks = calc_ticks(&tick_spec(axis, &geom));
    let lw = lw(axis);
    let main_line_position = line_position(axis, size, side(axis)) + 0.0;
    let shift = main_line_position;
    let fns = LabelFns::new(axis, shift);
    let fs = axis.tickfont.size;

    // drawLabels: `vals = opts.vals.filter(function(d) { return d.text; })`
    let vals: Vec<(f64, &str)> = ticks
        .ticks
        .iter()
        .filter(|t| !t.text.is_empty())
        .map(|t| (t.value, t.text.as_str()))
        .collect();
    for (_, t) in &vals {
        if t.contains('<') {
            // exponentformat 'power' (or 'B' past 1e15 / 'SI' past 1e24)
            return Err(NotEligible::new(
                reason::TICK_LABEL_STYLE,
                format!("{}axis tick label {t:?} needs <sup>", axis.letter),
            ));
        }
    }

    let mut labels: Vec<TickLabel> = if axis.showticklabels {
        vals.iter()
            .map(|&(value, text)| TickLabel {
                value,
                text: text.to_string(),
                x: fns.x(fs),
                y: fns.y(fs),
                anchor: "middle",
                transform: String::new(),
                hidden: false,
                bbox: LabelBox::ZERO,
                ops: Vec::new(),
            })
            .collect()
    } else {
        Vec::new()
    };

    let ctx = LabelCtx {
        ax: axis,
        geom: &geom,
        fns,
        fig_w: fig.width,
        fig_h: fig.height,
    };
    let position_all = |labels: &mut Vec<TickLabel>, angle: Option<f64>| {
        for l in labels.iter_mut() {
            ctx.position(l, angle, m);
        }
    };
    let tick_angle_attr = axis.tickangle;
    // `ax.autotickangles` exists only where tick_label_defaults.js coerces
    // it: x axes showing labels with `tickangle: 'auto'`.
    let autotickangles: &[f64] =
        if axis.letter == 'x' && axis.showticklabels && tick_angle_attr.is_none() {
            &axis.autotickangles
        } else {
            &[]
        };

    let mut autoangle: Option<f64> = None;
    if !axis.automargin.is_empty() && redraw.from_automargin && redraw.prev_tick_angle == Some(90.0)
    {
        // "if the axis fixed its label overlaps by rotating 90 degrees, do
        // not attempt to re-fix its label overlaps"
        autoangle = Some(90.0);
        position_all(&mut labels, Some(90.0));
    } else {
        // fixLabelOverlaps
        position_all(&mut labels, tick_angle_attr);
        if !vals.is_empty() && !autotickangles.is_empty() {
            autoangle = Some(autotickangles[0]);
            let mut max_font_size: f64 = 0.0;
            let max_lines = 1.0;
            let mut lbb: Vec<LabelBox> = Vec::with_capacity(labels.len());
            for l in &labels {
                max_font_size = js_max(max_font_size, fs);
                let x = l2p(&geom, l.value);
                // Drawing.bBox of the <text>: hidden text measures 0
                let w = if l.hidden {
                    0.0
                } else {
                    m.metrics(&l.text, &axis.tickfont).width
                };
                lbb.push(LabelBox {
                    top: 0.0,
                    bottom: 10.0,
                    height: 10.0,
                    left: x - w / 2.0,
                    right: x + w / 2.0 + 2.0,
                    width: w + 2.0,
                });
            }
            let v_len = vals.len();
            let tick_spacing =
                ((vals[v_len - 1].0 - vals[0].0) * geom.m).abs() / (v_len as f64 - 1.0);
            let adjacent = tick_spacing;
            let opposite = max_font_size * 1.25 * max_lines;
            let hypotenuse = (adjacent.powf(2.0) + opposite.powf(2.0)).sqrt();
            let max_cos = adjacent / hypotenuse;
            let rads: Vec<f64> = autotickangles.iter().map(|d| d * PI / 180.0).collect();
            let angle_radians = rads
                .iter()
                .copied()
                .find(|a| a.cos().abs() <= max_cos)
                .unwrap_or_else(|| {
                    rads.iter().fold(rads[0], |cur, &next| {
                        if cur.cos().abs() < next.cos().abs() {
                            cur
                        } else {
                            next
                        }
                    })
                });
            let new_angle = angle_radians * (180.0 / PI);
            // not aligned: pad 0
            for i in 0..lbb.len().saturating_sub(1) {
                if bbox_intersect(&lbb[i], &lbb[i + 1], 0.0) {
                    autoangle = Some(new_angle);
                    break;
                }
            }
            if let Some(a) = autoangle.filter(|a| truthy(*a)) {
                position_all(&mut labels, Some(a));
            }
        }
    }
    let tick_angle = match autoangle {
        None => tick_angle_attr.unwrap_or(0.0),
        Some(a) => a,
    };

    // calcLabelLevelBbox
    let label_level_bbox = if !labels.is_empty() {
        let (mut top, mut bottom, mut left, mut right) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for l in labels.iter().filter(|l| !l.hidden) {
            top = js_min(top, l.bbox.top);
            bottom = js_max(bottom, l.bbox.bottom);
            left = js_min(left, l.bbox.left);
            right = js_max(right, l.bbox.right);
        }
        LabelBox {
            top,
            bottom,
            left,
            right,
            height: bottom - top,
            width: right - left,
        }
    } else {
        let (top, left) = (fns.y(0.0), fns.x(0.0));
        let (bottom, right) = (top, left);
        LabelBox {
            top,
            bottom,
            left,
            right,
            height: bottom - top,
            width: right - left,
        }
    };

    let signs = tick_signs(axis);
    let standoff_depth = axis
        .title_standoff
        .map(|_| signs[4] * (label_level_bbox.side(side(axis)) - shift));

    let pos = px_position(axis, size);
    let title = draw_title(axis, &geom, &labels, standoff_depth, pos, fig, m);

    Ok(AxisLayout {
        geom,
        ticks,
        labels,
        tick_angle,
        lw,
        main_line_position,
        pos,
        label_level_bbox,
        standoff_depth,
        title,
    })
}

/// Port of axes.js `drawTitle` and the parts of
/// src/components/titles/index.js `draw` an axis title uses (`drawTitle`,
/// `scootTitle` with `avoid`).
fn draw_title(
    ax: &Axis,
    geom: &AxisGeom,
    labels: &[TickLabel],
    depth: Option<f64>,
    pos: f64,
    fig: &FullFigure,
    m: &Measurer,
) -> Option<AxisTitle> {
    let font_size = ax.title_font.size;
    let side = side(ax);
    let title_standoff = if let Some(standoff) = ax.title_standoff {
        let depth = depth.unwrap_or(f64::NAN);
        if side == "bottom" || side == "right" {
            depth + standoff + font_size * CAP_SHIFT
        } else {
            // `(MID_SHIFT + (nLines - 1) * LINE_SPACING)`, one line
            depth + standoff + font_size * MID_SHIFT
        }
    } else {
        let offset_base = 1.5 * font_size;
        let lwv = linewidth(ax);
        let mut ts = 10.0
            + offset_base
            + if lwv.is_some_and(truthy) {
                lwv.unwrap_or(0.0) - 1.0
            } else {
                0.0
            };
        if ax.letter == 'x' {
            ts += if side == "top" {
                font_size * (if ax.showticklabels { 1.0 } else { 0.0 })
            } else {
                font_size * (if ax.showticklabels { 1.5 } else { 0.5 })
            };
        } else {
            ts += if side == "right" {
                font_size * (if ax.showticklabels { 1.0 } else { 0.5 })
            } else {
                font_size * (if ax.showticklabels { 0.5 } else { 0.0 })
            };
        }
        ts
    };

    let (x, y, rotate) = if ax.letter == 'x' {
        let x = geom.offset + geom.length / 2.0;
        let y = if side == "top" {
            pos - title_standoff
        } else {
            pos + title_standoff
        };
        (x, y, false)
    } else {
        let y = geom.offset + geom.length / 2.0;
        let x = if side == "right" {
            pos + title_standoff
        } else {
            pos - title_standoff
        };
        (x, y, true)
    };

    // Titles.draw
    let txt = js_trim(&ax.title_text);
    if txt.is_empty() {
        return None;
    }
    let mut font = ax.title_font.clone();
    font.size = d3_round(font.size, 2);
    let transform = rotate.then(|| format!("rotate(-90,{},{})", num(x), num(y)));
    let ops: Vec<Op> = if rotate {
        vec![Op::Rotate(-90.0, x, y)]
    } else {
        Vec::new()
    };

    // scootTitle (avoid: the tick labels, side ax.side)
    let tm = m.metrics(txt, &font);
    let mut titlebb = group_bbox(&tm, x, y, "middle", &ops);
    let backside = match side {
        "left" => "right",
        "right" => "left",
        "top" => "bottom",
        _ => "top",
    };
    let shift_sign = if side == "left" || side == "top" {
        -1.0
    } else {
        1.0
    };
    let pad = if ax.title_standoff.is_some() {
        0.0
    } else {
        2.0
    };
    let paperbb = LabelBox {
        left: 0.0,
        top: 0.0,
        right: fig.width,
        bottom: fig.height,
        width: fig.width,
        height: fig.height,
    };
    let maxshift = shift_sign * (paperbb.side(side) - titlebb.side(side));
    let mut shift = 0.0;
    let mut scoot = None;
    if maxshift < 0.0 {
        shift = maxshift;
    } else {
        // offsetLeft / offsetTop: the axis layer has no transform
        let (offset_left, offset_top) = (0.0, 0.0);
        titlebb.left -= offset_left;
        titlebb.right -= offset_left;
        titlebb.top -= offset_top;
        titlebb.bottom -= offset_top;
        for l in labels {
            // Drawing.bBox of a hidden label's <g> is empty
            let avoidbb = if l.hidden { LabelBox::ZERO } else { l.bbox };
            if bbox_intersect(&titlebb, &avoidbb, pad) {
                shift = js_max(
                    shift,
                    shift_sign * (avoidbb.side(side) - titlebb.side(backside)) + pad,
                );
            }
        }
        shift = js_min(maxshift, shift);
        scoot = Some(shift.abs());
    }
    let group_translate = if shift > 0.0 || maxshift < 0.0 {
        let (tx, ty) = match side {
            "left" => (-shift, 0.0),
            "right" => (shift, 0.0),
            "top" => (0.0, -shift),
            _ => (0.0, shift),
        };
        translate_attr(tx, ty)
    } else {
        None
    };

    Some(AxisTitle {
        text: txt.to_string(),
        font,
        x,
        y,
        transform,
        standoff: title_standoff,
        group_translate,
        scoot,
    })
}

// ---------------------------------------------------------------------------
// Automargin push
// ---------------------------------------------------------------------------

/// Port of axes.js `approxTitleDepth` for a one-line title.
fn approx_title_depth(ax: &Axis) -> f64 {
    let font_size = ax.title_font.size;
    if ax.title_standoff.is_some() {
        // `(CAP_SHIFT + (nLines - 1) * LINE_SPACING)`, one line
        font_size * CAP_SHIFT
    } else {
        font_size
    }
}

/// The axis automargin push with the per-side anchors plotly.js gives it
/// (`xl`, `xr`, `yt`, `yb` override `x` / `y` for one side, as
/// `Plots.autoMargin` reads them). [`Push`] has no room for those yet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AxisPush {
    /// `x`, `y`, `l`, `r`, `t`, `b`.
    pub push: Push,
    /// `xl`: anchor of `l` (`x` when `None`).
    pub xl: Option<f64>,
    /// `xr`: anchor of `r`.
    pub xr: Option<f64>,
    /// `yt`: anchor of `t`.
    pub yt: Option<f64>,
    /// `yb`: anchor of `b`.
    pub yb: Option<f64>,
    /// `ax._depth` after the push was computed.
    pub depth: f64,
}

/// Port of axes.js `filterPush` for an `automargin` flaglist.
fn filter_push(p: &mut AxisPush, automargin: &[String]) {
    let has = |f: &str| automargin.iter().any(|a| a == f);
    let keep = |k: &str| -> bool {
        match k {
            "x" | "y" => true,
            "r" | "xr" => has("width") || has("right"),
            "l" | "xl" => has("width") || has("left"),
            "t" | "yt" => has("height") || has("top"),
            "b" | "yb" => has("height") || has("bottom"),
            _ => false,
        }
    };
    if !keep("l") {
        p.push.l = 0.0;
    }
    if !keep("r") {
        p.push.r = 0.0;
    }
    if !keep("t") {
        p.push.t = 0.0;
    }
    if !keep("b") {
        p.push.b = 0.0;
    }
    if !keep("xl") {
        p.xl = None;
    }
    if !keep("xr") {
        p.xr = None;
    }
    if !keep("yt") {
        p.yt = None;
    }
    if !keep("yb") {
        p.yb = None;
    }
}

/// The axis automargin push (end of `Axes.drawOne`), with its per-side
/// anchors, or `None` when `automargin` is off.
///
/// Port of the last step of src/plots/cartesian/axes.js `drawOne` (the
/// `ax.automargin` branch and `filterPush`) for an anchored axis without
/// mirror, shift or rangeslider.
pub fn push_full(axis: &Axis, al: &AxisLayout, fig: &FullFigure, size: &Size) -> Option<AxisPush> {
    let _ = (fig, size);
    if axis.automargin.is_empty() {
        return None;
    }
    let s = &side(axis)[..1];
    let pos = al.pos;
    let outside_tick_len = if axis.ticks == TickSide::Outside {
        ticklen(axis).unwrap_or(f64::NAN)
    } else {
        0.0
    };
    let llbbox = &al.label_level_bbox;
    let mut p = AxisPush::default();
    let geom = &al.geom;
    if axis.letter == 'x' {
        // s === 'b'
        let depth = js_max(
            if llbbox.width > 0.0 {
                llbbox.bottom - pos
            } else {
                0.0
            },
            outside_tick_len,
        );
        p.depth = depth;
        p.push.b = depth;
        if llbbox.width > 0.0 {
            let r_extra = llbbox.right - (geom.offset + geom.length);
            if r_extra > 0.0 {
                p.xr = Some(1.0);
                p.push.r = r_extra;
            }
            let l_extra = geom.offset - llbbox.left;
            if l_extra > 0.0 {
                p.xl = Some(0.0);
                p.push.l = l_extra;
            }
        }
        // push.y = anchorAxis.domain[0]
        p.push.y = 0.0;
    } else {
        // s === 'l'
        let depth = js_max(
            if llbbox.height > 0.0 {
                pos - llbbox.left
            } else {
                0.0
            },
            outside_tick_len,
        );
        p.depth = depth;
        p.push.l = depth - 0.0;
        if llbbox.height > 0.0 {
            let b_extra = llbbox.bottom - (geom.offset + geom.length);
            if b_extra > 0.0 {
                p.yb = Some(0.0);
                p.push.b = b_extra;
            }
            let t_extra = geom.offset - llbbox.top;
            if t_extra > 0.0 {
                p.yt = Some(1.0);
                p.push.t = t_extra;
            }
        }
        // push.x = anchorAxis.domain[0]
        p.push.x = 0.0;
    }
    if has_title(axis) {
        let add = approx_title_depth(axis) + or(axis.title_standoff, 0.0);
        if s == "b" {
            p.push.b += add;
        } else {
            p.push.l += add;
        }
    }
    filter_push(&mut p, &axis.automargin);
    Some(p)
}

/// The axis automargin push (end of `Axes.drawOne`), or `None` when
/// `automargin` is off.
///
/// [`Push`] has one anchor per direction, so this drops the per-side
/// anchors of [`push_full`]: when tick labels overhang the right end of an
/// x axis (`xr = 1`) or the top of a y axis (`yt = 1`), use [`push_full`].
pub fn push(axis: &Axis, al: &AxisLayout, fig: &FullFigure, size: &Size) -> Option<Push> {
    push_full(axis, al, fig, size).map(|p| p.push)
}

/// `ax._depth` at the end of `drawOne`: the automargin depth, else the
/// `title.standoff` depth, else `None` (plotly.js's `null`).
pub fn depth(axis: &Axis, al: &AxisLayout, fig: &FullFigure, size: &Size) -> Option<f64> {
    match push_full(axis, al, fig, size) {
        Some(p) => Some(p.depth),
        None => al.standoff_depth,
    }
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// The drawn parts of one axis, each placed in its plotly.js layer by the
/// caller.
#[derive(Clone, Debug, Default)]
pub struct AxisNodes {
    /// Grid lines (`path.xgrid`), for `gridlayer > g.x` (or `g.y`).
    pub grid: Vec<Node>,
    /// Zero line (`path.xzl`), for `zerolinelayer` (x before y).
    pub zeroline: Vec<Node>,
    /// Axis line (`path.xlines-above`), always present as plotly.js draws
    /// it (`d="M0,0"` when there is no line).
    pub line: Vec<Node>,
    /// Tick marks (`path.xtick`) then tick labels (`g.xtick`), for
    /// `xaxislayer-above` (or `yaxislayer-above`).
    pub ticks: Vec<Node>,
    /// Axis title group (`g.g-xtitle`), for `infolayer`.
    pub title: Vec<Node>,
}

/// Port of axes.js `shouldShowZeroLine` (with `clipEnds`,
/// `anyCounterAxLineAtZero` and `hasBarsOrFill`, which is false for the
/// scatter traces the gate lets through).
fn should_show_zero_line(ax: &Axis, geom: &AxisGeom, counter: &Axis, size: &Size) -> bool {
    let rng = geom.range;
    rng[0] * rng[1] <= 0.0
        && ax.zeroline
        && (clip_end(geom, 0.0) || !any_counter_ax_line_at_zero(ax, geom, counter, size))
}

/// Port of axes.js `anyCounterAxLineAtZero` for a subplot without
/// overlays.
fn any_counter_ax_line_at_zero(ax: &Axis, geom: &AxisGeom, counter: &Axis, size: &Size) -> bool {
    let rng = geom.range;
    let zero_position = geom.offset
        + if (rng[0].abs() < rng[1].abs()) == (ax.letter == 'x') {
            0.0
        } else {
            geom.length
        };
    // lineNearZero(counterAxis)
    let Some(clw) = linewidth(counter).filter(|w| truthy(*w)) else {
        return false;
    };
    if !counter.showline {
        return false;
    }
    let tolerance = js_max((clw + zerolinewidth(ax).unwrap_or(f64::NAN)) / 2.0, 1.0);
    let main = line_position(counter, size, side(counter));
    // _mainMirrorPosition is null and _linepositions empty without mirror
    (main - zero_position).abs() < tolerance
}

/// Draws one laid-out axis: port of the drawing parts of axes.js `drawOne`
/// (`drawGrid`, `drawZeroLine`, `drawTicks`, `drawLabels`, the title from
/// `drawTitle`) and of the axis line paths of subroutines.js `lsInner`.
pub fn draw(
    axis: &Axis,
    al: &AxisLayout,
    fig: &FullFigure,
    size: &Size,
    m: &Measurer,
) -> AxisNodes {
    let _ = m;
    let letter = axis.letter;
    let geom = &al.geom;
    let counter = if letter == 'x' {
        &fig.yaxis
    } else {
        &fig.xaxis
    };
    let (cnt_off, cnt_len) = counter_extent(letter, size);
    let trans_tick = |v: f64| -> Option<(f64, f64)> {
        let p = geom.offset + l2p(geom, v);
        if letter == 'x' {
            translate_attr(p, 0.0)
        } else {
            translate_attr(0.0, p)
        }
    };
    let grid_path = if letter == 'x' {
        format!("M0,{}v{}", num(cnt_off), num(cnt_len))
    } else {
        format!("M{},0h{}", num(cnt_off), num(cnt_len))
    };
    let mut out = AxisNodes::default();
    let vals = &al.ticks.ticks;
    let show_zl = should_show_zero_line(axis, geom, counter, size);

    // drawGrid
    let gw = crisp_round(gridwidth(axis), 1.0);
    if axis.showgrid {
        let mut major: Vec<f64> = vals
            .iter()
            .map(|t| t.value)
            .filter(|&v| clip_end(geom, v))
            .collect();
        if show_zl {
            let array_mode = axis.tickmode == crate::native::ticks::TickMode::Array;
            let mut i = 0;
            while i < major.len() {
                let xi = major[i];
                let is_zero = if array_mode {
                    !truthy(xi)
                } else {
                    xi.abs() < al.ticks.dtick / 100.0
                };
                if is_zero {
                    major.remove(i);
                    if !array_mode {
                        break;
                    }
                    continue;
                }
                i += 1;
            }
        }
        let style = Style::new()
            .stroke(if axis.gridcolor.is_empty() {
                "#ddd"
            } else {
                &axis.gridcolor
            })
            .stroke_width(gw)
            .build();
        for v in major {
            out.grid.push(Node::Path(Path {
                class: format!("{letter}grid crisp"),
                d: grid_path.clone(),
                translate: trans_tick(v),
                style: style.clone(),
            }));
        }
    }

    // drawZeroLine
    if show_zl {
        let zlc = if axis.zerolinecolor.is_empty() {
            "#444"
        } else {
            axis.zerolinecolor.as_str()
        };
        out.zeroline.push(Node::Path(Path {
            class: format!("{letter}zl zl crisp"),
            d: grid_path.clone(),
            translate: trans_tick(0.0),
            style: Style::new()
                .stroke(zlc)
                .stroke_width(crisp_round(zerolinewidth(axis), or(Some(gw), 1.0)))
                .build(),
        }));
    }

    // axis line (lsInner)
    out.line.push(Node::Path(axis_line(axis, counter, size)));

    // drawTicks
    if axis.ticks != TickSide::None {
        let signs = tick_signs(axis);
        let d = tick_path(axis, al.main_line_position, signs[2]);
        let style = Style::new()
            .stroke(&axis.tickcolor)
            .stroke_width(crisp_round(tickwidth(axis), 1.0))
            .build();
        for t in vals {
            if axis.ticks == TickSide::Inside && !clip_end(geom, t.value) {
                continue;
            }
            out.ticks.push(Node::Path(Path {
                class: format!("{letter}tick ticks crisp"),
                d: d.clone(),
                translate: trans_tick(t.value),
                style: style.clone(),
            }));
        }
    }

    // drawLabels
    for l in &al.labels {
        let children = if l.hidden {
            // plotly.js keeps the <text> with `display: none`
            Vec::new()
        } else {
            vec![Node::Text(Text {
                class: String::new(),
                x: l.x,
                y: l.y,
                anchor: l.anchor,
                transform: (!l.transform.is_empty()).then(|| l.transform.clone()),
                font: axis.tickfont.clone(),
                fill: axis.tickfont.color.clone(),
                text: l.text.clone(),
            })]
        };
        out.ticks
            .push(Node::Group(Group::new(format!("{letter}tick"), children)));
    }

    // title
    let mut g = Group::new(format!("g-{letter}title"), Vec::new());
    if let Some(t) = &al.title {
        g.translate = t.group_translate;
        g.children.push(Node::Text(Text {
            class: format!("{letter}title"),
            x: t.x,
            y: t.y,
            anchor: "middle",
            transform: t.transform.clone(),
            font: t.font.clone(),
            fill: t.font.color.clone(),
            text: t.text.clone(),
        }));
    }
    out.title.push(Node::Group(g));
    out
}

/// Port of subroutines.js `shouldShowLineThisSide` for the two anchored
/// axes of one subplot (no mirror): whether `counter` draws a line on
/// `side` of `ax`.
fn should_show_line_this_side(side_: &str, counter: &Axis) -> bool {
    if !counter.showline || !truthy(lw(counter)) {
        return false;
    }
    // both domains are [0, 1]: the domain check holds when the sides match
    side(counter) == side_
}

/// Port of the axis line part of subroutines.js `lsInner` (`xlines-above`
/// / `ylines-above`; `xLinePath`, `yLinePath`, `mainPath`).
fn axis_line(ax: &Axis, counter: &Axis, size: &Size) -> Path {
    let letter = ax.letter;
    let class = format!("{letter}lines-above crisp");
    let pad = size.p;
    let mut style = Style::new().fill_none();
    let mut d = "M0,0".to_string();
    // shouldShowLinesOrTicks
    if ax.ticks != TickSide::None || ax.showline {
        let (off, len) = if letter == 'x' {
            (size.l, size.w)
        } else {
            (size.t, size.h)
        };
        let main = line_position(ax, size, side(ax));
        d = if !ax.showline {
            String::new()
        } else if letter == 'x' {
            let left_w = if should_show_line_this_side("left", counter) {
                lw(counter)
            } else {
                0.0
            };
            let right_w = if should_show_line_this_side("right", counter) {
                lw(counter)
            } else {
                0.0
            };
            let x_left = off - if truthy(left_w) { pad + left_w } else { 0.0 };
            let x_right = off + len + if truthy(right_w) { pad + right_w } else { 0.0 };
            format!("M{},{}H{}", num(x_left), num(main), num(x_right))
        } else {
            let connect_bottom = should_show_line_this_side("bottom", counter);
            let connect_top = should_show_line_this_side("top", counter);
            let y_bottom = off + len + if connect_bottom { pad } else { 0.0 };
            let y_top = off - if connect_top { pad } else { 0.0 };
            format!("M{},{}V{}", num(main), num(y_top), num(y_bottom))
        };
        style = style.stroke_width(lw(ax)).stroke(if ax.showline {
            &ax.linecolor
        } else {
            "rgba(0,0,0,0)"
        });
    }
    Path {
        class,
        d,
        translate: None,
        style: style.build(),
    }
}

// ---------------------------------------------------------------------------
// Figure title
// ---------------------------------------------------------------------------

/// The figure title as `drawMainTitle` places it.
#[derive(Clone, Debug, PartialEq)]
pub struct FigureTitle {
    /// The text (trimmed).
    pub text: String,
    /// `title.font`, size rounded with `d3.round(size, 2)`.
    pub font: Font,
    /// `x` attribute.
    pub x: f64,
    /// `y` attribute.
    pub y: f64,
    /// `text-anchor`.
    pub anchor: &'static str,
    /// `dy` attribute (`0em`, `0.35em` or `0.7em`).
    pub dy: &'static str,
    /// `dy` in em (0, `MID_SHIFT` or `CAP_SHIFT`).
    pub dy_em: f64,
}

/// Port of src/lib/anchor_utils.js `isTopAnchor` (`y: 'auto'` is `None`
/// and compares false).
fn is_top_anchor(yanchor: &str, y: Option<f64>) -> bool {
    yanchor == "top" || (yanchor == "auto" && y.is_some_and(|y| y >= 2.0 / 3.0))
}

/// Port of `isMiddleAnchor`.
fn is_middle_anchor(yanchor: &str, y: Option<f64>) -> bool {
    yanchor == "middle" || (yanchor == "auto" && y.is_some_and(|y| y > 1.0 / 3.0 && y < 2.0 / 3.0))
}

/// Port of src/plot_api/subroutines.js `drawMainTitle` (without
/// `title.automargin`, which the gate rejects): where `Titles.draw` puts
/// the `gtitle` text, or `None` without a title.
pub fn figure_title_layout(fig: &FullFigure, size: &Size) -> Option<FigureTitle> {
    let title = &fig.title;
    let txt = js_trim(&title.text);
    if txt.is_empty() {
        return None;
    }
    let [pad_t, pad_r, pad_b, pad_l] = title.pad;
    // getMainTitleTextAnchor
    let anchor = if title.xanchor == "right" || (title.xanchor == "auto" && title.x >= 2.0 / 3.0) {
        "end"
    } else if title.xanchor == "left" || (title.xanchor == "auto" && title.x <= 1.0 / 3.0) {
        "start"
    } else {
        "middle"
    };
    // getMainTitleDy
    let (dy, dy_em) = if is_top_anchor(&title.yanchor, title.y) {
        ("0.7em", CAP_SHIFT)
    } else if is_middle_anchor(&title.yanchor, title.y) {
        ("0.35em", MID_SHIFT)
    } else {
        ("0em", 0.0)
    };
    // getMainTitleY
    let v_pad_shift = match dy {
        "0em" => -pad_b,
        "0.7em" => pad_t,
        _ => 0.0,
    };
    let y = match title.y {
        None => size.t / 2.0,
        Some(ty) => {
            if title.yref == "paper" {
                size.t + size.h - size.h * ty + v_pad_shift
            } else {
                fig.height - fig.height * ty + v_pad_shift
            }
        }
    };
    // getMainTitleX
    let h_pad_shift = match anchor {
        "start" => pad_l,
        "end" => -pad_r,
        _ => 0.0,
    };
    let x = if title.xref == "paper" {
        size.l + size.w * title.x + h_pad_shift
    } else {
        fig.width * title.x + h_pad_shift
    };
    let mut font = title.font.clone();
    font.size = d3_round(font.size, 2);
    Some(FigureTitle {
        text: txt.to_string(),
        font,
        x,
        y,
        anchor,
        dy,
        dy_em,
    })
}

/// The figure title (`Titles.draw` for `gtitle`), or `None` without one:
/// `<g class="g-gtitle"><text class="gtitle">`.
///
/// [`Text`] has no `dy`, so the `dy` plotly.js writes (`0em` for
/// `y: 'auto'`) is added to `y` (`dy_em * font.size`), which draws the same.
pub fn figure_title(fig: &FullFigure, size: &Size, m: &Measurer) -> Option<Node> {
    let _ = m;
    let t = figure_title_layout(fig, size)?;
    let y = if t.dy_em != 0.0 {
        t.y + t.dy_em * t.font.size
    } else {
        t.y
    };
    Some(Node::Group(Group::new(
        "g-gtitle",
        vec![Node::Text(Text {
            class: "gtitle".into(),
            x: t.x,
            y,
            anchor: t.anchor,
            transform: None,
            fill: t.font.color.clone(),
            font: t.font,
            text: t.text,
        })],
    )))
}

#[cfg(test)]
mod tests {
    //! The axes against plotly.js.
    //!
    //! Every eligible figure of `tests/figures/native` (golden in
    //! `tests/goldens`) and every figure of `tests/data/axes` (golden next to
    //! it as `<name>.golden.json`, the `plotkiln inspect` dump, and the
    //! fallback route's SVG as `<name>.svg`) goes through the defaults pass,
    //! then through the `_doPlot` sequence this module serves: autorange,
    //! layout, push, `doAutoMargin`, and again while the margins move. The
    //! results are compared with what plotly.js drew. Every mismatch is
    //! printed before the test fails.

    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::Arc;

    use serde_json::Value;

    use super::*;
    use crate::fonts::{FontConfig, Fonts};
    use crate::native::defaults::supply;
    use crate::native::draw::Document;
    use crate::native::jsnum::js_string;
    use crate::native::model::{MarkerSize, Scatter, Visible};
    use crate::native::svg;

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
    }

    fn measurer() -> Measurer {
        Measurer::new(Arc::new(Fonts::new(FontConfig::default())))
    }

    /// Marks a number kept as its JSON text.
    const NUM: char = '\u{1}';

    /// The JSON text with every number turned into a string holding its
    /// text, so numbers compare as plotly.js wrote them.
    fn quote_numbers(s: &str) -> String {
        let mut out = String::with_capacity(s.len() * 2);
        let mut in_str = false;
        let mut esc = false;
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if in_str {
                out.push(c);
                if esc {
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == '"' {
                    in_str = false;
                }
                continue;
            }
            if c == '"' {
                in_str = true;
                out.push(c);
            } else if c == '-' || c.is_ascii_digit() {
                let mut tok = String::from(c);
                while let Some(&d) = chars.peek() {
                    if d.is_ascii_digit() || matches!(d, '.' | 'e' | 'E' | '+' | '-') {
                        tok.push(d);
                        chars.next();
                    } else {
                        break;
                    }
                }
                out.push_str("\"\\u0001");
                out.push_str(&tok);
                out.push('"');
            } else {
                out.push(c);
            }
        }
        out
    }

    fn read(p: &PathBuf) -> String {
        std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }

    fn load(p: &PathBuf) -> Value {
        serde_json::from_str(&read(p)).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }

    fn load_quoted(p: &PathBuf) -> Value {
        serde_json::from_str(&quote_numbers(&read(p)))
            .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }

    /// A golden value as text: a number as plotly.js wrote it.
    fn text(v: Option<&Value>) -> String {
        match v {
            None | Some(Value::Null) => "null".into(),
            Some(Value::String(s)) => match s.strip_prefix(NUM) {
                Some(n) => n.to_string(),
                None => s.clone(),
            },
            Some(v) => v.to_string(),
        }
    }

    fn number(v: Option<&Value>) -> Option<f64> {
        match v {
            Some(Value::String(s)) => s.strip_prefix(NUM).map(|n| n.parse().unwrap()),
            _ => None,
        }
    }

    /// A number as the inspect dump holds it: written by `JSON.stringify`
    /// in plotly.js, then read and written again by serde_json on its way
    /// out of the engine (which can move the last digit).
    fn n(x: f64) -> String {
        let s = js_string(x);
        match serde_json::from_str::<Value>(&s) {
            Ok(v) => v.to_string(),
            Err(_) => s,
        }
    }

    fn on(x: Option<f64>) -> String {
        x.map(n).unwrap_or_else(|| "null".into())
    }

    /// Counts checks and keeps every mismatch.
    #[derive(Default)]
    struct Report {
        counts: BTreeMap<&'static str, (usize, usize)>,
        bad: Vec<String>,
    }

    impl Report {
        /// One check made of several fields, counted once.
        fn check(&mut self, what: &'static str, ctx: &str, fields: &[(&str, String, String)]) {
            let e = self.counts.entry(what).or_default();
            e.1 += 1;
            let wrong: Vec<String> = fields
                .iter()
                .filter(|(_, a, b)| a != b)
                .map(|(f, a, b)| format!("{f}: native {a} != plotly.js {b}"))
                .collect();
            if wrong.is_empty() {
                e.0 += 1;
            } else {
                self.bad
                    .push(format!("{ctx}: {what}: {}", wrong.join("; ")));
            }
        }

        /// Moves the mismatches listed in `known` out of the failures.
        fn known(&mut self, known: &[(&str, &str)]) -> Vec<String> {
            let (k, bad): (Vec<String>, Vec<String>) =
                std::mem::take(&mut self.bad).into_iter().partition(|b| {
                    known
                        .iter()
                        .any(|(ctx, what)| b.starts_with(&format!("{ctx}: {what}:")))
                });
            self.bad = bad;
            k
        }

        fn summary(&self) -> String {
            self.counts
                .iter()
                .map(|(k, (ok, all))| format!("  {k}: {ok}/{all}"))
                .collect::<Vec<_>>()
                .join("\n")
        }
    }

    // -- scatter findExtremes, for the autorange checks --------------------

    enum Ppad {
        Scalar(f64),
        Array(Vec<f64>),
    }

    /// Port of src/traces/scatter/calc.js `calcMarkerSize`.
    fn calc_marker_size(t: &Scatter, serieslen: usize) -> Option<Ppad> {
        if !t.mode.markers {
            return None;
        }
        let sizeref = 1.6 * or(Some(t.marker_sizeref), 1.0);
        let area = t.marker_sizemode_area;
        let trans = |v: f64| -> f64 {
            let v = or(Some(v), 0.0);
            if area {
                js_max((v / sizeref).sqrt(), 3.0)
            } else {
                js_max(v / sizeref, 3.0)
            }
        };
        Some(match &t.marker_size {
            MarkerSize::Scalar(s) => Ppad::Scalar(trans(*s)),
            MarkerSize::Array(a) => Ppad::Array(
                (0..serieslen)
                    .map(|i| trans(a.get(i).copied().flatten().unwrap_or(0.0)))
                    .collect(),
            ),
        })
    }

    /// Port of src/plots/cartesian/autorange.js `findExtremes` for a linear
    /// axis (no `vpad`, no `tozero`).
    fn find_extremes(data: &[Option<f64>], padded: bool, ppad: Option<&Ppad>) -> Extremes {
        let pad_at = |i: usize| -> f64 {
            match ppad {
                None => 0.0,
                Some(Ppad::Scalar(v)) => js_max(or(Some(*v), 0.0), 0.0),
                Some(Ppad::Array(a)) => js_max(or(a.get(i).copied(), 0.0), 0.0),
            }
        };
        let has_array = matches!(ppad, Some(Ppad::Array(_)));
        let mut pts: Vec<f64> = data.iter().map(|v| v.unwrap_or(f64::NAN)).collect();
        if !has_array {
            let (mut vmin, mut vmax) = (f64::INFINITY, f64::NEG_INFINITY);
            for &v in &pts {
                if v < vmin && v > -FP_SAFE {
                    vmin = v;
                }
                if v > vmax && v < FP_SAFE {
                    vmax = v;
                }
            }
            pts = vec![vmin, vmax];
        }
        let mut out = Extremes::default();
        let mut add_item = |i: usize| {
            let di = pts[i];
            if !di.is_finite() {
                return;
            }
            let p = if has_array { pad_at(i) } else { pad_at(0) };
            if di.abs() < FP_SAFE {
                collapse_array(&mut out.min, di, p, false, padded, true);
                collapse_array(&mut out.max, di, p, false, padded, false);
            }
        };
        let len = pts.len();
        let i_max = len.min(6);
        for i in 0..i_max {
            add_item(i);
        }
        for i in (i_max..len).rev() {
            add_item(i);
        }
        out
    }

    /// Port of src/traces/scatter/calc.js `calcAxisExpansion` (no fill,
    /// text or error bars): `trace._extremes[axId]`.
    fn trace_extremes(t: &Scatter, letter: char) -> Extremes {
        let serieslen = t.x.len().min(t.y.len());
        let ppad = calc_marker_size(t, serieslen);
        if letter == 'x' {
            if !t.mode.markers {
                find_extremes(&t.x[..serieslen], false, None)
            } else {
                find_extremes(&t.x[..serieslen], true, ppad.as_ref())
            }
        } else {
            find_extremes(&t.y[..serieslen], true, ppad.as_ref())
        }
    }

    fn axis_extremes(fig: &FullFigure, letter: char) -> Vec<Extremes> {
        fig.traces
            .iter()
            .filter(|t| t.visible == Visible::Yes)
            .map(|t| trace_extremes(t, letter))
            .collect()
    }

    // -- Plots.autoMargin / doAutoMargin -----------------------------------

    /// One `fullLayout._pushmargin` entry: `[val, size]` for l, r, b, t.
    #[derive(Clone, Copy, Debug)]
    struct PushMargin {
        l: [f64; 2],
        r: [f64; 2],
        b: [f64; 2],
        t: [f64; 2],
    }

    fn constrain(v: f64, v0: f64, v1: f64) -> f64 {
        if v0 > v1 {
            js_max(v1, js_min(v0, v))
        } else {
            js_max(v0, js_min(v1, v))
        }
    }

    fn max_space(fig: &FullFigure) -> (f64, f64) {
        let m = &fig.margin;
        let min_w = constrain(fig.width - m.l - m.r, 2.0, fig.minreducedwidth);
        let min_h = constrain(fig.height - m.t - m.b, 2.0, fig.minreducedheight);
        (
            js_max(0.0, fig.width - min_w),
            js_max(0.0, fig.height - min_h),
        )
    }

    /// Port of src/plots/plots.js `autoMargin` (the stored entry).
    fn push_margin(fig: &FullFigure, p: &AxisPush) -> PushMargin {
        let m = &fig.margin;
        let pad = js_min(js_min(js_min(12.0, m.l), m.r), js_min(m.t, m.b));
        let (msw, msh) = max_space(fig);
        let mut o = p.push;
        if truthy(msw) {
            let rw = (o.l + o.r) / msw;
            if rw > 1.0 {
                o.l /= rw;
                o.r /= rw;
            }
        }
        if truthy(msh) {
            let rh = (o.t + o.b) / msh;
            if rh > 1.0 {
                o.t /= rh;
                o.b /= rh;
            }
        }
        PushMargin {
            l: [p.xl.unwrap_or(o.x), o.l + pad],
            r: [p.xr.unwrap_or(o.x), o.r + pad],
            b: [p.yb.unwrap_or(o.y), o.b + pad],
            t: [p.yt.unwrap_or(o.y), o.t + pad],
        }
    }

    /// Port of src/plots/plots.js `doAutoMargin` (no reserved margins).
    fn do_auto_margin(fig: &FullFigure, pushes: &[PushMargin]) -> Size {
        let m = &fig.margin;
        let (mut ml, mut mr, mut mt, mut mb) = (m.l, m.r, m.t, m.b);
        let mut all = vec![PushMargin {
            l: [0.0, ml],
            r: [1.0, mr],
            t: [1.0, mt],
            b: [0.0, mb],
        }];
        all.extend_from_slice(pushes);
        let (aw, ah) = (fig.width, fig.height);
        for k1 in &all {
            let [fl, pl] = k1.l;
            let [fb, pb] = k1.b;
            for k2 in &all {
                let [fr, pr] = k2.r;
                if fr > fl {
                    let new_l = (pl * fr + (pr - aw) * fl) / (fr - fl);
                    let new_r = (pr * (1.0 - fl) + (pl - aw) * (1.0 - fr)) / (fr - fl);
                    if new_l + new_r > ml + mr {
                        ml = new_l;
                        mr = new_r;
                    }
                }
                let [ft, pt] = k2.t;
                if ft > fb {
                    let new_b = (pb * ft + (pt - ah) * fb) / (ft - fb);
                    let new_t = (pt * (1.0 - fb) + (pb - ah) * (1.0 - ft)) / (ft - fb);
                    if new_b + new_t > mb + mt {
                        mb = new_b;
                        mt = new_t;
                    }
                }
            }
        }
        let (msw, msh) = max_space(fig);
        if truthy(msw) {
            let rw = (ml + mr) / msw;
            if rw > 1.0 {
                ml /= rw;
                mr /= rw;
            }
        }
        if truthy(msh) {
            let rh = (mb + mt) / msh;
            if rh > 1.0 {
                mb /= rh;
                mt /= rh;
            }
        }
        let (l, r, t, b) = (js_round(ml), js_round(mr), js_round(mt), js_round(mb));
        Size {
            l,
            r,
            t,
            b,
            p: 0.0,
            w: js_round(fig.width) - l - r,
            h: js_round(fig.height) - t - b,
        }
    }

    /// Port of src/plots/plots.js `didMarginChange`.
    fn did_margin_change(a: &Size, b: &Size) -> bool {
        [
            (a.l, b.l),
            (a.r, b.r),
            (a.t, b.t),
            (a.b, b.b),
            (a.p, b.p),
            (a.w, b.w),
            (a.h, b.h),
        ]
        .iter()
        .any(|(m0, m1)| (m1 - m0).abs() > 1.0)
    }

    /// The axes as the last draw of `_doPlot` left them.
    struct Drawn {
        /// `_size` the axes were drawn with.
        draw_size: Size,
        /// `fullLayout._size` at the end.
        final_size: Size,
        x: AxisLayout,
        y: AxisLayout,
    }

    /// The `_doPlot` sequence for the axes: `marginPushers` (with the
    /// pushes kept from the previous draw), `doAutoRangeAndConstraints`,
    /// `Axes.draw`, `Plots.doAutoMargin`, and a redraw while the margins
    /// move by more than 1 px (at most `3 * (1 + pushers)` draws).
    ///
    /// `fixed` is the `_size` to draw with (plotly.js's) for figures whose
    /// margins the axes do not move, or where something else (a legend)
    /// moves them too: then there is no loop.
    fn plot(fig: &FullFigure, m: &Measurer, fixed: Option<Size>) -> Result<Drawn, NotEligible> {
        let ex = axis_extremes(fig, 'x');
        let ey = axis_extremes(fig, 'y');
        let ex: Vec<&Extremes> = ex.iter().collect();
        let ey: Vec<&Extremes> = ey.iter().collect();
        let ids = [&fig.xaxis, &fig.yaxis]
            .iter()
            .filter(|a| !a.automargin.is_empty())
            .count();
        let mut pushes: [Option<PushMargin>; 2] = [None, None];
        let mut prev: [Option<f64>; 2] = [None, None];
        let mut count = 0;
        loop {
            let size = fixed.unwrap_or_else(|| {
                let p: Vec<PushMargin> = pushes.iter().flatten().copied().collect();
                do_auto_margin(fig, &p)
            });
            let redraw = |i: usize| Redraw {
                prev_tick_angle: prev[i],
                from_automargin: count > 0,
            };
            let xr = autorange(&fig.xaxis, &ex, size.w);
            let yr = autorange(&fig.yaxis, &ey, size.h);
            let x = layout_redraw(&fig.xaxis, xr, &size, fig, m, redraw(0))?;
            let y = layout_redraw(&fig.yaxis, yr, &size, fig, m, redraw(1))?;
            pushes[0] = push_full(&fig.xaxis, &x, fig, &size).map(|p| push_margin(fig, &p));
            pushes[1] = push_full(&fig.yaxis, &y, fig, &size).map(|p| push_margin(fig, &p));
            prev = [Some(x.tick_angle), Some(y.tick_angle)];
            let p: Vec<PushMargin> = pushes.iter().flatten().copied().collect();
            let new = fixed.unwrap_or_else(|| do_auto_margin(fig, &p));
            let mut done = Drawn {
                draw_size: size,
                final_size: new,
                x,
                y,
            };
            if did_margin_change(&size, &new) {
                count += 1;
                if count < 3 * (1 + ids) {
                    continue;
                }
                done.final_size = size;
            }
            return Ok(done);
        }
    }

    fn golden_size(g: &Value) -> Size {
        let s = &g["figure"]["_size"];
        Size {
            l: number(s.get("l")).unwrap(),
            r: number(s.get("r")).unwrap(),
            t: number(s.get("t")).unwrap(),
            b: number(s.get("b")).unwrap(),
            w: number(s.get("w")).unwrap(),
            h: number(s.get("h")).unwrap(),
            p: number(s.get("p")).unwrap(),
        }
    }

    fn size_text(s: &Size) -> String {
        format!(
            "l {} r {} t {} b {} w {} h {}",
            n(s.l),
            n(s.r),
            n(s.t),
            n(s.b),
            n(s.w),
            n(s.h)
        )
    }

    // -- the figures ---------------------------------------------------------

    struct Case {
        name: String,
        figure: Value,
        golden: Value,
        svg: Option<String>,
    }

    fn json_names(dir: &PathBuf, skip: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .filter_map(|e| {
                let p = e.ok()?.path();
                let f = p.file_name()?.to_str()?.to_string();
                let stem = f.strip_suffix(".json")?;
                (!stem.ends_with(skip)).then(|| stem.to_string())
            })
            .collect();
        names.sort();
        names
    }

    /// The figures checked: the native set (but `exponent_power`, which the
    /// gate turns away) and `tests/data/axes`. Fallback SVGs of the native
    /// set are read from `PLOTKILN_AXES_SVG_DIR` when it is set.
    fn cases() -> Vec<Case> {
        let mut out = Vec::new();
        let native = root().join("figures/native");
        let svg_dir = std::env::var_os("PLOTKILN_AXES_SVG_DIR").map(PathBuf::from);
        for name in json_names(&native, "\u{0}") {
            if name == "exponent_power" {
                continue;
            }
            let svg = svg_dir
                .as_ref()
                .map(|d| d.join(format!("{name}.svg")))
                .filter(|p| p.is_file())
                .map(|p| read(&p));
            out.push(Case {
                figure: load(&native.join(format!("{name}.json"))),
                golden: load_quoted(&root().join(format!("goldens/{name}.json"))),
                svg,
                name,
            });
        }
        let data = root().join("data/axes");
        for name in json_names(&data, ".golden") {
            let svg = data.join(format!("{name}.svg"));
            out.push(Case {
                figure: load(&data.join(format!("{name}.json"))),
                golden: load_quoted(&data.join(format!("{name}.golden.json"))),
                svg: svg.is_file().then(|| read(&svg)),
                name: format!("axes/{name}"),
            });
        }
        out
    }

    fn compare_axis(
        r: &mut Report,
        ctx: &str,
        ax: &Axis,
        al: &AxisLayout,
        d: Option<f64>,
        g: &Value,
    ) {
        r.check(
            "setScale",
            ctx,
            &[
                ("_length", n(al.geom.length), text(g.get("_length"))),
                ("_offset", n(al.geom.offset), text(g.get("_offset"))),
                ("_m", n(al.geom.m), text(g.get("_m"))),
                ("_b", n(al.geom.b), text(g.get("_b"))),
            ],
        );
        r.check(
            "dtick, tick0",
            ctx,
            &[
                ("dtick", n(al.ticks.dtick), text(g.get("dtick"))),
                ("tick0", n(al.ticks.tick0), text(g.get("tick0"))),
            ],
        );
        let gv = g["vals"].as_array().cloned().unwrap_or_default();
        let ours: Vec<String> = al
            .ticks
            .ticks
            .iter()
            .map(|t| format!("{}:{}", n(t.value), t.text))
            .collect();
        let theirs: Vec<String> = gv
            .iter()
            .map(|v| format!("{}:{}", text(v.get("x")), text(v.get("text"))))
            .collect();
        r.check(
            "tick values and texts",
            ctx,
            &[("vals", ours.join(" "), theirs.join(" "))],
        );
        r.check(
            "tickangle used",
            ctx,
            &[(
                "tickangle_used",
                n(al.tick_angle),
                text(g.get("tickangle_used")),
            )],
        );
        // the dump lists the labels that have a <text> in their <g>: the
        // fallback's SVG drops the ones 'hide past div' hid
        let gl = g["ticklabels"].as_array().cloned().unwrap_or_default();
        let shown: Vec<&TickLabel> = al.labels.iter().filter(|l| !l.hidden).collect();
        r.check(
            "tick label count",
            ctx,
            &[("count", shown.len().to_string(), gl.len().to_string())],
        );
        for (i, (l, gl)) in shown.into_iter().zip(&gl).enumerate() {
            let tr = if l.transform.is_empty() {
                "null".to_string()
            } else {
                l.transform.clone()
            };
            r.check(
                "tick labels",
                &format!("{ctx} label {i}"),
                &[
                    ("text", l.text.clone(), text(gl.get("text"))),
                    ("anchor", l.anchor.to_string(), text(gl.get("anchor"))),
                    ("x", n(l.x), text(gl.get("x"))),
                    ("y", n(l.y), text(gl.get("y"))),
                    ("transform", tr, text(gl.get("transform"))),
                ],
            );
        }
        let gt = g.get("title_drawn").filter(|v| !v.is_null());
        let fields = match (&al.title, gt) {
            (Some(t), Some(gt)) => vec![
                ("text", t.text.clone(), text(gt.get("text"))),
                ("x", n(t.x), text(gt.get("x"))),
                ("y", n(t.y), text(gt.get("y"))),
                (
                    "transform",
                    t.transform.clone().unwrap_or_else(|| "null".into()),
                    text(gt.get("transform")),
                ),
            ],
            (a, b) => vec![("drawn", a.is_some().to_string(), b.is_some().to_string())],
        };
        if al.title.is_some() || gt.is_some() || has_title(ax) {
            r.check("axis title", ctx, &fields);
        }
        r.check("_depth", ctx, &[("_depth", on(d), text(g.get("_depth")))]);
    }

    fn compare_figure_title(r: &mut Report, ctx: &str, fig: &FullFigure, size: &Size, g: &Value) {
        let gt = g["figure"].get("title_drawn").filter(|v| !v.is_null());
        let ours = figure_title_layout(fig, size);
        let fields = match (&ours, gt) {
            (Some(t), Some(gt)) => vec![
                ("text", t.text.clone(), text(gt.get("text"))),
                ("x", n(t.x), text(gt.get("x"))),
                ("y", n(t.y), text(gt.get("y"))),
                ("anchor", t.anchor.to_string(), text(gt.get("anchor"))),
                ("dy", t.dy.to_string(), text(gt.get("dy"))),
            ],
            (a, b) => vec![("drawn", a.is_some().to_string(), b.is_some().to_string())],
        };
        r.check("figure title", ctx, &fields);
    }

    // -- SVG elements, for the drawing checks -------------------------------

    #[derive(Clone, Debug)]
    struct Elem {
        name: String,
        attrs: BTreeMap<String, String>,
        text: String,
        parent: Option<usize>,
    }

    fn unescape(s: &str) -> String {
        s.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
    }

    /// A small SVG reader: elements in document order with their
    /// attributes, text and parent.
    fn parse_svg(s: &str) -> Vec<Elem> {
        let mut out: Vec<Elem> = Vec::new();
        let mut stack: Vec<usize> = Vec::new();
        let mut rest = s;
        while let Some(i) = rest.find('<') {
            if let Some(&top) = stack.last() {
                out[top].text.push_str(&unescape(&rest[..i]));
            }
            rest = &rest[i + 1..];
            let end = rest.find('>').unwrap();
            let tag = &rest[..end];
            rest = &rest[end + 1..];
            if tag.starts_with('/') {
                stack.pop();
                continue;
            }
            if tag.starts_with('?') || tag.starts_with('!') {
                continue;
            }
            let self_closing = tag.ends_with('/');
            let tag = tag.trim_end_matches('/');
            let (name, mut a) = tag.split_at(tag.find(' ').unwrap_or(tag.len()));
            let mut attrs = BTreeMap::new();
            loop {
                a = a.trim_start();
                let Some(eq) = a.find("=\"") else { break };
                let key = a[..eq].to_string();
                let v = &a[eq + 2..];
                let close = v.find('"').unwrap();
                attrs.insert(key, unescape(&v[..close]));
                a = &v[close + 1..];
            }
            out.push(Elem {
                name: name.to_string(),
                attrs,
                text: String::new(),
                parent: stack.last().copied(),
            });
            if !self_closing {
                stack.push(out.len() - 1);
            }
        }
        out
    }

    fn has_class(e: &Elem, class: &str) -> bool {
        e.attrs.get("class").map(|c| c == class).unwrap_or(false)
    }

    fn children(all: &[Elem], i: usize) -> Vec<&Elem> {
        all.iter().filter(|e| e.parent == Some(i)).collect()
    }

    /// Attributes compared, with the title style's leading `opacity: 1;`
    /// (which [`Text`] cannot write) and `xml:space` set aside.
    fn attrs_of(e: &Elem) -> String {
        let mut a = e.attrs.clone();
        a.remove("xml:space");
        if e.name == "path" {
            // the SVG writer leaves out an empty `d` (no line drawn)
            a.entry("d".into()).or_default();
        }
        if let Some(s) = a.get_mut("style") {
            if let Some(t) = s.strip_prefix("opacity: 1; ") {
                *s = t.to_string();
            }
        }
        let mut s: Vec<String> = a.iter().map(|(k, v)| format!("{k}={v:?}")).collect();
        if !e.text.is_empty() {
            s.push(format!("text={:?}", e.text));
        }
        format!("<{} {}>", e.name, s.join(" "))
    }

    /// The elements of one kind, as text, in document order: paths with a
    /// class, tick label groups (with their text) or a title group.
    fn pick(all: &[Elem], class: &str) -> Vec<String> {
        let mut out = Vec::new();
        for (i, e) in all.iter().enumerate() {
            if !has_class(e, class) {
                continue;
            }
            if e.name == "g" {
                let kids: Vec<String> = children(all, i)
                    .into_iter()
                    .filter(|k| {
                        // a label plotly.js hides stays in the DOM
                        !k.attrs
                            .get("style")
                            .is_some_and(|s| s.contains("display: none"))
                    })
                    .map(attrs_of)
                    .collect();
                out.push(format!("{} [{}]", attrs_of(e), kids.join(", ")));
            } else {
                out.push(attrs_of(e));
            }
        }
        out
    }

    fn compare_drawing(
        r: &mut Report,
        ctx: &str,
        fig: &FullFigure,
        d: &Drawn,
        fallback: &str,
        m: &Measurer,
    ) {
        let mut nodes = Vec::new();
        for (ax, al) in [(&fig.xaxis, &d.x), (&fig.yaxis, &d.y)] {
            let a = draw(ax, al, fig, &d.draw_size, m);
            nodes.extend(a.grid);
            nodes.extend(a.zeroline);
            nodes.extend(a.line);
            nodes.extend(a.ticks);
            nodes.extend(a.title);
        }
        // drawMainTitle runs in lsInner, with the _size of the pass
        nodes.extend(figure_title(fig, &d.draw_size, m));
        let doc = Document {
            width: fig.width,
            height: fig.height,
            paper_bgcolor: fig.paper_bgcolor.clone(),
            clips: Vec::new(),
            children: nodes,
        };
        let ours = parse_svg(&svg::write(&doc));
        let theirs = parse_svg(fallback);
        for l in ['x', 'y'] {
            for (what, class) in [
                ("grid lines", format!("{l}grid crisp")),
                ("zero line", format!("{l}zl zl crisp")),
                ("axis line", format!("{l}lines-above crisp")),
                ("tick marks", format!("{l}tick ticks crisp")),
                ("tick label elements", format!("{l}tick")),
                ("axis title elements", format!("g-{l}title")),
            ] {
                let a = pick(&ours, &class);
                let b = pick(&theirs, &class);
                r.check(
                    what,
                    &format!("{ctx} {l}"),
                    &[(class.as_str(), a.join("\n    "), b.join("\n    "))],
                );
            }
        }
        // the figure title: plotly.js writes dy, the native text moves y
        let ours_t = ours.iter().find(|e| has_class(e, "gtitle"));
        let theirs_t = theirs.iter().find(|e| has_class(e, "gtitle"));
        let show = |e: Option<&Elem>, fold_dy: bool| -> String {
            let Some(e) = e else { return "none".into() };
            let mut e = e.clone();
            if fold_dy {
                let dy = e.attrs.remove("dy").unwrap_or_default();
                let em: f64 = dy.trim_end_matches("em").parse().unwrap_or(0.0);
                if em != 0.0 {
                    let y: f64 = e.attrs["y"].parse().unwrap();
                    let fs = fig.title.font.size;
                    e.attrs.insert("y".into(), n(y + em * d3_round(fs, 2)));
                }
            }
            attrs_of(&e)
        };
        r.check(
            "figure title element",
            ctx,
            &[("gtitle", show(ours_t, false), show(theirs_t, true))],
        );
    }

    /// Figures the defaults pass lets through and [`layout`] turns away.
    const LAYOUT_INELIGIBLE: &[(&str, &str)] = &[
        // exponentformat 'B' past 1e15 writes 1x10<sup>15</sup>
        ("huge_values", reason::TICK_LABEL_STYLE),
    ];

    /// Mismatches that come from other modules, as `(figure axis, check)`.
    const KNOWN: &[(&str, &str)] = &[
        // calc_ticks (ticks.rs) returns 5.9999999999999995e-5 and
        // 7.999999999999999e-5 where plotly.js has 6.000000000000001e-5 and
        // 8e-5 (labels and positions agree)
        ("exponent_e y", "tick values and texts"),
        // calc_ticks returns 0.0003 where plotly.js has 3.0000000000000003e-4
        ("tiny_values x", "tick values and texts"),
        // calc_ticks returns 0.0006 and 7.999999999999999e-4 where plotly.js
        // has 6.000000000000001e-4 and 8e-4
        ("axes/overflow_hidden y", "tick values and texts"),
    ];

    #[test]
    fn axes_match_plotly() {
        let m = measurer();
        let mut r = Report::default();
        let cases = cases();
        assert!(cases.len() >= 41, "only {} figures", cases.len());
        let mut figures = 0;
        for c in &cases {
            let ctx = c.name.as_str();
            let g = &c.golden;
            let w = number(g["figure"].get("width")).unwrap();
            let h = number(g["figure"].get("height")).unwrap();
            let fig = match supply(&c.figure, w, h) {
                Ok(f) => f,
                Err(e) => {
                    r.bad.push(format!("{ctx}: not eligible: {e:?}"));
                    continue;
                }
            };
            figures += 1;
            let gs = golden_size(g);
            let legend_drawn = g
                .get("legend")
                .and_then(|l| l.get("drawn"))
                .is_some_and(|d| !d.is_null());
            let automargin = !fig.xaxis.automargin.is_empty() || !fig.yaxis.automargin.is_empty();

            // autorange on the golden length
            for (letter, ax) in [('x', &fig.xaxis), ('y', &fig.yaxis)] {
                let ga = &g["axes"][letter.to_string()];
                let ex = axis_extremes(&fig, letter);
                let ex: Vec<&Extremes> = ex.iter().collect();
                let len = number(ga.get("_length")).unwrap();
                let rng = autorange(ax, &ex, len);
                let gr = ga["range"].as_array().unwrap();
                r.check(
                    "autorange",
                    &format!("{ctx} {letter}"),
                    &[
                        ("range[0]", n(rng[0]), text(gr.first())),
                        ("range[1]", n(rng[1]), text(gr.get(1))),
                    ],
                );
            }

            // the draw loop: with the margins the axes push, or (with a
            // legend, which pushes too) on the golden _size
            let expected = LAYOUT_INELIGIBLE.iter().find(|(n, _)| *n == ctx);
            // The ranges are ours (checked above): the dump's numbers went
            // through serde_json's float parsing, which can move the last
            // digit, so plotly.js's own ranges cannot be read back exactly.
            let fixed = if automargin && !legend_drawn {
                None
            } else {
                Some(gs)
            };
            let d = match (plot(&fig, &m, fixed), expected) {
                (Ok(d), None) => d,
                (Err(e), Some((_, code))) => {
                    r.check(
                        "layout turns away",
                        ctx,
                        &[("reason", e.reason.to_string(), code.to_string())],
                    );
                    continue;
                }
                (Ok(_), Some(_)) => {
                    r.bad
                        .push(format!("{ctx}: expected layout to turn it away"));
                    continue;
                }
                (Err(e), None) => {
                    r.bad.push(format!("{ctx}: layout: {e:?}"));
                    continue;
                }
            };
            if automargin && !legend_drawn {
                r.check(
                    "_size after automargin",
                    ctx,
                    &[("_size", size_text(&d.final_size), size_text(&gs))],
                );
            }
            for (letter, ax, al) in [('x', &fig.xaxis, &d.x), ('y', &fig.yaxis, &d.y)] {
                let ga = &g["axes"][letter.to_string()];
                let dp = depth(ax, al, &fig, &d.draw_size);
                compare_axis(&mut r, &format!("{ctx} {letter}"), ax, al, dp, ga);
            }
            compare_figure_title(&mut r, ctx, &fig, &d.draw_size, g);
            if let Some(svg) = &c.svg {
                compare_drawing(&mut r, ctx, &fig, &d, svg, &m);
            }
        }
        let known = r.known(KNOWN);
        println!("{figures} figures\n{}", r.summary());
        if !known.is_empty() {
            println!("known mismatches (other modules):\n{}", known.join("\n"));
        }
        assert!(
            r.bad.is_empty(),
            "{} mismatches:\n{}\n\n{}",
            r.bad.len(),
            r.bad.join("\n"),
            r.summary()
        );
    }

    /// The default range and the all-equal cases of `getAutoRange`.
    #[test]
    fn autorange_edge_cases() {
        let fig = supply(
            &serde_json::json!({"data": [{"type": "scatter", "y": [1, 2]}], "layout": {}}),
            700.0,
            500.0,
        )
        .unwrap();
        let mut x = fig.xaxis.clone();
        let mut y = fig.yaxis.clone();
        assert_eq!(autorange(&x, &[], 540.0), [-1.0, 6.0]);
        assert_eq!(autorange(&y, &[], 320.0), [-1.0, 4.0]);
        y.rangemode = RangeMode::ToZero;
        assert_eq!(autorange(&y, &[], 320.0), [0.0, 4.0]);
        let one = Extremes {
            min: vec![Bound {
                val: 2.0,
                pad: 0.0,
                extrapad: false,
            }],
            max: vec![Bound {
                val: 2.0,
                pad: 0.0,
                extrapad: false,
            }],
        };
        assert_eq!(autorange(&x, &[&one], 540.0), [1.0, 3.0]);
        x.rangemode = RangeMode::NonNegative;
        assert_eq!(autorange(&x, &[&one], 540.0), [1.0, 3.0]);
        x.rangemode = RangeMode::ToZero;
        assert_eq!(autorange(&x, &[&one], 540.0), [0.0, 2.0]);
        x.reversed = true;
        assert_eq!(autorange(&x, &[&one], 540.0), [2.0, 0.0]);
    }

    /// `Drawing.bBox` of a rotated label against the DOM shim's numbers
    /// (`rotated_tick_labels`: 90 degrees about (0, 227)).
    #[test]
    fn transform_matrix_matches_shim() {
        let m = transform_matrix(&[Op::Translate(90.75, 0.0), Op::Rotate(90.0, 0.0, 227.0)]);
        // translate, then rotate about (0, 227): (0, 227) stays put
        let x = m[0] * 0.0 + m[2] * 227.0 + m[4];
        let y = m[1] * 0.0 + m[3] * 227.0 + m[5];
        assert_eq!((x, y), (90.75, 227.0));
        assert_eq!(transform_matrix(&[]), IDENTITY);
    }
}
