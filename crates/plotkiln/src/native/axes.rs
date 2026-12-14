//! Cartesian axes on the native route: ticks and labels, axis automargin
//! pushes and the axis drawing (grid, zero line, ticks, labels, lines,
//! titles), plus the figure title. Autorange is in `autorange.rs`, data and
//! range conversion (`set_convert.js`) in `convert.rs`.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.
//!
//! Ported functions, by file:
//!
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

use crate::native::convert::l2p;
use crate::native::deadline;
use crate::native::draw::{num, Group, Node, Path, Style, Text};
use crate::native::geom::{AxisGeom, Push, Reserved, Size};
use crate::native::jsnum::{js_round, math_max as js_max, math_min as js_min};
use crate::native::model::{Axis, AxisType, Font, FullFigure, TickSide};
use crate::native::reason;
use crate::native::rich::{self, Rich, TBox};
use crate::native::tags::Tag;
use crate::native::text::{Measurer, CAP_SHIFT, LINE_SPACING, MID_SHIFT};
use crate::native::ticks::{calc_ticks, DateSpec, Dtick, LogSpec, TickSpec, Ticks};
use crate::native::Failure;
use crate::native::NotEligible;

/// `FP_SAFE` (src/constants/numerical.ts): `Number.MAX_VALUE * 1e-4`.
pub const FP_SAFE: f64 = f64::MAX * 1e-4;

// ---------------------------------------------------------------------------
// JavaScript helpers
// ---------------------------------------------------------------------------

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
pub(crate) fn js_trim(s: &str) -> &str {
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
pub(crate) fn str_translate(x: f64, y: f64) -> String {
    if truthy(x) || truthy(y) {
        format!("translate({},{})", num(x), num(y))
    } else {
        String::new()
    }
}

/// `strTranslate` for a node attribute: `None` where plotly.js writes no
/// transform.
pub(crate) fn translate_attr(x: f64, y: f64) -> Option<(f64, f64)> {
    (truthy(x) || truthy(y)).then_some((x, y))
}

/// Port of src/components/drawing/index.js `crispRound` for a static plot
/// (`toImage` sets `staticPlot`): the width itself, or `dflt` when it is
/// missing or 0.
pub(crate) fn crisp_round(w: Option<f64>, dflt: f64) -> f64 {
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
    ax.title_given
}

/// `ax._lw` (`lsInner`): the crisp-rounded line width.
fn lw(ax: &Axis) -> f64 {
    crisp_round(linewidth(ax), 1.0)
}

// ---------------------------------------------------------------------------
// Text boxes as the fallback's DOM shim computes them
// ---------------------------------------------------------------------------

/// A 2D affine matrix `[a, b, c, d, e, f]` as `js/src/dom.js` keeps it.
pub(crate) type Matrix = [f64; 6];

pub(crate) const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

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
pub(crate) enum Op {
    Translate(f64, f64),
    Rotate(f64, f64, f64),
}

/// `parseTransform` in js/src/dom.js for a transform built from `ops`
/// (numbers survive `String(x)` and `Number(s)` unchanged).
pub(crate) fn transform_matrix(ops: &[Op]) -> Matrix {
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
pub(crate) struct RawBox {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

impl RawBox {
    pub(crate) fn empty() -> RawBox {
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

    pub(crate) fn add_point(&mut self, x: f64, y: f64) {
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
    pub(crate) fn add_box(&mut self, o: &RawBox, m: &Matrix) {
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
    pub(crate) fn to_box(self) -> LabelBox {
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

/// `layoutText` + `textBox` in js/src/dom.js for a `<text>` with `x`, `y`
/// and `text-anchor` attributes (`tspan.line` children at `x`, `y`).
pub(crate) fn text_box(
    text: &Rich,
    font: &Font,
    m: &Measurer,
    x: f64,
    y: f64,
    anchor: &str,
) -> RawBox {
    let TBox { x1, y1, x2, y2 } = text.text_box(m, font, x, y, 0.0, anchor);
    RawBox { x1, y1, x2, y2 }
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

    pub(crate) fn side(&self, side: &str) -> f64 {
        match side {
            "left" => self.left,
            "right" => self.right,
            "top" => self.top,
            _ => self.bottom,
        }
    }
}

/// Port of src/lib/index.js `bBoxIntersect`.
pub(crate) fn bbox_intersect(a: &LabelBox, b: &LabelBox, pad: f64) -> bool {
    a.left <= b.right + pad
        && b.left <= a.right + pad
        && a.top <= b.bottom + pad
        && b.top <= a.bottom + pad
}

/// `Drawing.bBox(g)` for a `<g>` whose one child is a one-line `<text>`
/// drawn at `x`, `y` with `anchor` and the transform `ops` (src/components/
/// drawing/index.js `bBox`, the single-child path; through the shim's
/// `getBoundingClientRect` when there is a transform).
#[allow(clippy::too_many_arguments)]
pub(crate) fn group_bbox(
    text: &Rich,
    font: &Font,
    m: &Measurer,
    x: f64,
    y: f64,
    anchor: &str,
    ops: &[Op],
) -> LabelBox {
    if ops.is_empty() {
        // no transform: the text measured at (0, 0), then moved by x, y
        let mut bb = text_box(text, font, m, 0.0, 0.0, anchor).to_box();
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
    let inner = text_box(text, font, m, x, y, anchor);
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

/// Port of axes.js `clipEnds`: whether `l` lies more than 1 px inside both
/// ends of the axis.
pub(crate) fn clip_end(geom: &AxisGeom, l: f64) -> bool {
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

/// The axis settings `makeLabelFns` reads (with plotly.js's deleted
/// attributes as `None`), so the colour bar's mock axis can use it too.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LabelAxis {
    /// `'x'` or `'y'`.
    pub letter: char,
    /// `ax.side`.
    pub side: &'static str,
    /// `ax.ticks`.
    pub ticks: TickSide,
    /// `ax.ticklen`.
    pub ticklen: Option<f64>,
    /// `ax.showticklabels`.
    pub showticklabels: bool,
    /// `ax.showline`.
    pub showline: bool,
    /// `ax.tickfont.size`.
    pub tickfont_size: f64,
    /// `ax.linewidth`.
    pub linewidth: Option<f64>,
    /// `ax.tickangle` (`None` for `'auto'`).
    pub tickangle: Option<f64>,
}

/// Port of axes.js `makeLabelFns` for `ticklabelposition: 'outside'`
/// (no `angle` argument, as `drawOne` calls it).
#[derive(Clone, Copy, Debug)]
pub(crate) struct LabelFns {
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
        LabelFns::from_parts(
            &LabelAxis {
                letter: ax.letter,
                side: side(ax),
                ticks: ax.ticks,
                ticklen: ticklen(ax),
                showticklabels: ax.showticklabels,
                showline: ax.showline,
                tickfont_size: ax.tickfont.size,
                linewidth: linewidth(ax),
                tickangle: ax.tickangle,
            },
            shift,
        )
    }

    /// `makeLabelFns` for the axis settings `ax`.
    pub(crate) fn from_parts(ax: &LabelAxis, shift: f64) -> LabelFns {
        let labels_over_ticks = ax.ticks == TickSide::Outside;
        let tick_len = if labels_over_ticks {
            ax.ticklen.unwrap_or(f64::NAN)
        } else {
            0.0
        };
        let mut label_standoff = 0.0;
        let label_shift = 0.0;
        if labels_over_ticks {
            label_standoff += tick_len;
        }
        if ax.showticklabels && (labels_over_ticks || ax.showline) {
            label_standoff += 0.2 * ax.tickfont_size;
        }
        label_standoff += or(ax.linewidth, 1.0) / 2.0 * 1.0;

        let side = ax.side;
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

    /// `xFn(d)` for a label of `d.fontSize` `font_size` and `d.dx` `dx`.
    pub(crate) fn x(&self, font_size: f64, dx: f64) -> f64 {
        if self.letter == 'x' {
            dx + self.x0 + self.x_q * font_size
        } else {
            dx + self.shift - (self.x0 + font_size * self.ff) * self.flip_it + self.x_q * font_size
        }
    }

    /// `yFn(d)` for a label of `d.fontSize` `font_size` and `d.dy` `dy`.
    pub(crate) fn y(&self, font_size: f64, dy: f64) -> f64 {
        if self.letter == 'x' {
            dy + self.y0 + font_size * self.ff
        } else {
            dy + self.y0 + font_size * MID_SHIFT
        }
    }

    /// `anchorFn(d, a)`; `None` is a non-numeric angle (`'auto'`).
    pub(crate) fn anchor(&self, a: Option<f64>) -> &'static str {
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
    /// The label text as drawn (rich text parsed).
    pub rich: Rich,
    /// `svgTextUtils.lineCount` of the label.
    pub lines: usize,
    /// `d.fontSize` ([`Tick::font_size`](crate::native::ticks::Tick)).
    pub font_size: f64,
    /// `d.dx`: horizontal offset `formatLog` gives some labels.
    pub dx: f64,
    /// `d.dy`: vertical offset `formatLog` gives some labels.
    pub dy: f64,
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
    /// The text as drawn.
    pub rich: Rich,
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
    /// `fullLayout._reservedMargin` gathered per side, which `scootTitle`
    /// keeps the axis title inside (phase 4, D10).
    pub reserved: Reserved,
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
    /// `labelFns.heightFn(d, a, h)` for outside labels.
    fn height_fn(&self, a: f64, h: f64) -> f64 {
        if self.ax.letter == 'x' {
            if !(-60.0..=60.0).contains(&a) {
                -0.5 * h
            } else if side(self.ax) == "top" {
                -h
            } else {
                0.0
            }
        } else {
            let a = if side(self.ax) == "right" { -a } else { a };
            if a < -30.0 {
                -h
            } else if a < 30.0 {
                -0.5 * h
            } else {
                0.0
            }
        }
    }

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
        // `d.fontSize`: the tick font's size, or formatLog's per label
        let fs = l.font_size;
        let font = label_font(self.ax, fs);
        l.anchor = self.fns.anchor(angle);
        let (tx, ty) = self.trans(l.value);
        let mut transform = str_translate(tx, ty);
        let mut ops = Vec::new();
        if !transform.is_empty() {
            ops.push(Op::Translate(tx, ty));
        }
        if let Some(a) = angle.filter(|a| *a != 0.0 && !a.is_nan()) {
            let cy = self.fns.y(fs, l.dy) - fs / 2.0;
            let cx = self.fns.x(fs, l.dx);
            transform.push_str(&format!(" rotate({},{},{})", num(a), num(cx), num(cy)));
            ops.push(Op::Rotate(a, cx, cy));
        }
        // how much to shift a multi-line label to center it vertically
        let line_height = LINE_SPACING * fs;
        let a = angle.filter(|a| !a.is_nan()).unwrap_or(0.0);
        let anchor_height = self.height_fn(a, (l.lines as f64 - 1.0) * line_height);
        if anchor_height != 0.0 && !anchor_height.is_nan() {
            transform.push_str(&str_translate(0.0, anchor_height));
            ops.push(Op::Translate(0.0, anchor_height));
        }
        l.transform = transform;
        l.ops = ops;
        l.bbox = group_bbox(&l.rich, &font, m, l.x, l.y, l.anchor, &l.ops);
        // _adjustTickLabelsOverflow: 'allow' hides nothing, 'hide past div'
        // hides labels past the figure edge.
        let bb = &l.bbox;
        l.hidden = self.ax.ticklabeloverflow != "allow"
            && if self.ax.letter == 'x' {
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

/// The font of a tick label (`Drawing.font` with `size: d.fontSize`): the
/// axis tick font at the label's own size (log labels change it per label,
/// phase 4, D3).
fn label_font(ax: &Axis, font_size: f64) -> Font {
    if font_size == ax.tickfont.size {
        ax.tickfont.clone()
    } else {
        Font {
            size: font_size,
            ..ax.tickfont.clone()
        }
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
        // `tickVal2l` is `ax.d2l`: toLog (no clip) on a log axis
        tickvals: if ax.kind == AxisType::Log {
            ax.tickvals
                .iter()
                .map(|&v| geom.c2l(v, false).unwrap_or(f64::NAN))
                .collect()
        } else {
            ax.tickvals.clone()
        },
        ticktext: ax.ticktext.clone(),
        format: ax.format.clone(),
        categories: (ax.kind == AxisType::Category).then(|| ax.categories.names.clone()),
        tickfont_size: ax.showticklabels.then_some(ax.tickfont.size),
        date: (ax.kind == AxisType::Date).then(|| DateSpec {
            months: ax.dtick_months,
            tickformat: ax.tickformat.clone(),
        }),
        min_dtick: ax.min_dtick,
        log: (ax.kind == AxisType::Log).then_some(LogSpec {
            minorloglabels: ax.minorloglabels,
            dtick: ax.dtick_log,
        }),
    }
}

/// Refuses an axis or colour bar with more than `most` ticks
/// ([`MAX_TICKS`](crate::native::defaults::MAX_TICKS) on an axis,
/// [`MAX_COLORBAR_TICKS`](crate::native::defaults::MAX_COLORBAR_TICKS) on
/// a colour bar; phase-4 review, R3 and R5): a late refusal with
/// [`reason::WORK_LIMIT`], before the labels are measured.
pub(crate) fn check_tick_count(n: usize, most: usize, path: &str) -> Result<(), NotEligible> {
    if n > most {
        return Err(NotEligible::new(
            reason::WORK_LIMIT,
            format!("{path}: {n} ticks (most {most})"),
        ));
    }
    Ok(())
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
) -> Result<AxisLayout, Failure> {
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
) -> Result<AxisLayout, Failure> {
    let geom = AxisGeom::build(axis.letter, axis.kind, range, size, [0.0, 1.0], None);
    // drawOne's `ax.setScale()` throws on a bad scale (phase-4 review, R7)
    geom.check_scale()?;
    let ticks = calc_ticks(&tick_spec(axis, &geom))?;
    check_tick_count(
        ticks.ticks.len(),
        crate::native::defaults::MAX_TICKS,
        &format!("layout.{}axis", axis.letter),
    )?;
    let lw = lw(axis);
    let main_line_position = line_position(axis, size, side(axis)) + 0.0;
    let shift = main_line_position;
    let fns = LabelFns::new(axis, shift);

    // drawLabels: `vals = opts.vals.filter(function(d) { return d.text; })`
    // (`d.x`, `d.text`, `d.fontSize`, `d.dx`, `d.dy`)
    let vals: Vec<(f64, &str, f64, f64, f64)> = ticks
        .ticks
        .iter()
        .filter(|t| !t.text.is_empty())
        .map(|t| (t.value, t.text.as_str(), t.font_size, t.dx, t.dy))
        .collect();
    // exponentformat 'power' writes 1×10<sup>6</sup>, and the gate tagged
    // the figure rich_text for it. 'B' past 1e15 and 'SI' past 1e24 write
    // the same markup, which the gate cannot foresee: those figures carry no
    // rich_text tag, so they stay refused here.
    // Date labels put the date's head on a second line with <br>.
    // Log labels write 10<sup>6</sup> (formatLog's power form) as part of
    // the log_axis tag (phase 4, D3).
    let rich_ok = fig.features.contains(Tag::RichText)
        || (axis.kind == AxisType::Log && fig.features.contains(Tag::LogAxis));
    for (_, t, _, _, _) in &vals {
        let date_head = axis.kind == AxisType::Date && !t.replace("<br>", "").contains('<');
        // A `<` that starts no tag ("a < b") is plain text to plotly.js too.
        let plain = || matches!(Rich::parse(t), Ok(r) if r.as_plain() == Some(*t));
        if t.contains('<') && !plain() && !((rich_ok || date_head) && Rich::parse(t).is_ok()) {
            return Err(NotEligible::new(
                reason::TICK_LABEL_STYLE,
                format!(
                    "{}axis tick label {t:?} has markup the gate did not admit",
                    axis.letter
                ),
            )
            .into());
        }
    }

    let mut labels: Vec<TickLabel> = if axis.showticklabels {
        vals.iter()
            .map(|&(value, text, font_size, dx, dy)| TickLabel {
                value,
                text: text.to_string(),
                rich: rich::admitted(text),
                lines: rich::admitted(text).line_count(),
                font_size,
                dx,
                dy,
                x: fns.x(font_size, dx),
                y: fns.y(font_size, dy),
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
    // each label is measured: the deadline is checked per label (phase-4
    // review, R1)
    let position_all = |labels: &mut Vec<TickLabel>, angle: Option<f64>| {
        for l in labels.iter_mut() {
            deadline::check()?;
            ctx.position(l, angle, m);
        }
        Ok::<(), deadline::Expired>(())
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
        position_all(&mut labels, Some(90.0))?;
    } else {
        // fixLabelOverlaps
        position_all(&mut labels, tick_angle_attr)?;
        // don't auto-angle at all for log axes with base and digit format
        let log_digits = axis.kind == AxisType::Log && matches!(ticks.dtick, Dtick::D1 | Dtick::D2);
        if !vals.is_empty() && !autotickangles.is_empty() && !log_digits {
            autoangle = Some(autotickangles[0]);
            let mut max_font_size: f64 = 0.0;
            let mut max_lines: f64 = 1.0;
            let mut lbb: Vec<LabelBox> = Vec::with_capacity(labels.len());
            for l in &labels {
                deadline::check()?;
                max_font_size = js_max(max_font_size, l.font_size);
                let x = l2p(&geom, l.value);
                // Drawing.bBox of the <text>: hidden text measures 0
                let w = if l.hidden {
                    0.0
                } else {
                    text_box(
                        &l.rich,
                        &label_font(axis, l.font_size),
                        m,
                        0.0,
                        0.0,
                        l.anchor,
                    )
                    .to_box()
                    .width
                };
                max_lines = js_max(max_lines, l.lines as f64);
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
                position_all(&mut labels, Some(a))?;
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
        let (top, left) = (fns.y(0.0, 0.0), fns.x(0.0, 0.0));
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
    let title = draw_title(
        axis,
        &geom,
        &labels,
        standoff_depth,
        pos,
        fig,
        m,
        &redraw.reserved,
    );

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
#[allow(clippy::too_many_arguments)]
fn draw_title(
    ax: &Axis,
    geom: &AxisGeom,
    labels: &[TickLabel],
    depth: Option<f64>,
    pos: f64,
    fig: &FullFigure,
    m: &Measurer,
    reserved: &Reserved,
) -> Option<AxisTitle> {
    let font_size = ax.title_font.size;
    let side = side(ax);
    let extra_lines = rich::br_tag_count(&ax.title_text) as f64;
    let title_standoff = if let Some(standoff) = ax.title_standoff {
        let depth = depth.unwrap_or(f64::NAN);
        if side == "bottom" || side == "right" {
            depth + standoff + font_size * CAP_SHIFT
        } else {
            depth + standoff + font_size * (MID_SHIFT + (extra_lines * LINE_SPACING))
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
    let text = rich::admitted(txt);
    let mut titlebb = group_bbox(&text, &font, m, x, y, "middle", &ops);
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
    // paperbb inside the reserved margins (`width` and `height` are not
    // read)
    let paperbb = LabelBox {
        left: reserved.l,
        top: reserved.t,
        right: fig.width - reserved.r,
        bottom: fig.height - reserved.b,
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
        rich: text,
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

/// Port of axes.js `approxTitleDepth`.
fn approx_title_depth(ax: &Axis) -> f64 {
    let font_size = ax.title_font.size;
    let extra_lines = rich::br_tag_count(&ax.title_text) as f64;
    if ax.title_standoff.is_some() {
        font_size * (CAP_SHIFT + (extra_lines * LINE_SPACING))
    } else if extra_lines != 0.0 {
        font_size * (extra_lines + 1.0) * LINE_SPACING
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
pub fn push_full(axis: &Axis, al: &AxisLayout) -> Option<AxisPush> {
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
pub fn push(axis: &Axis, al: &AxisLayout) -> Option<Push> {
    push_full(axis, al).map(|p| p.push)
}

/// `ax._depth` at the end of `drawOne`: the automargin depth, else the
/// `title.standoff` depth, else `None` (plotly.js's `null`).
pub fn depth(axis: &Axis, al: &AxisLayout) -> Option<f64> {
    match push_full(axis, al) {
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
/// `anyCounterAxLineAtZero` and `hasBarsOrFill`).
fn should_show_zero_line(
    ax: &Axis,
    geom: &AxisGeom,
    counter: &Axis,
    size: &Size,
    fig: &FullFigure,
) -> bool {
    let rng = geom.range;
    // `ax.type === 'linear' || ax.type === '-'`
    ax.kind == AxisType::Linear
        && rng[0] * rng[1] <= 0.0
        && ax.zeroline
        && (clip_end(geom, 0.0)
            || !any_counter_ax_line_at_zero(ax, geom, counter, size)
            || has_bars_or_fill(fig, ax.letter))
}

/// Port of axes.js `hasBarsOrFill`: a visible trace on the subplot (the
/// native route draws one, `xy`) that is bar-like (`bar`, `histogram`)
/// with `orientation` `{x: 'h', y: 'v'}[axLetter]`, or whose `fill` ends
/// in the axis letter.
fn has_bars_or_fill(fig: &FullFigure, letter: char) -> bool {
    use crate::native::model::{Orientation, Trace, Visible};
    let want = if letter == 'x' {
        Orientation::H
    } else {
        Orientation::V
    };
    fig.traces.iter().any(|t| {
        // `trace.visible === true`
        t.visible() == Visible::Yes
            && match t {
                Trace::Bar(_) | Trace::Histogram(_) => {
                    t.bar_like().is_some_and(|b| b.orientation == want)
                }
                // `trace.fill.charAt(trace.fill.length - 1) === axLetter`
                Trace::Scatter(s) => s.fill.as_str().ends_with(letter),
                Trace::Box(_) => false,
            }
    })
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
    let show_zl = should_show_zero_line(axis, geom, counter, size, fig);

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
                    xi.abs() < al.ticks.dtick.num() / 100.0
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
                transform_last: false,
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
            transform_last: false,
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
                transform_last: false,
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
                dy: None,
                transform: (!l.transform.is_empty()).then(|| l.transform.clone()),
                font: label_font(axis, l.font_size),
                fill: axis.tickfont.color.clone(),
                text: l.rich.clone(),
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
            dy: None,
            transform: t.transform.clone(),
            font: t.font.clone(),
            fill: t.font.color.clone(),
            text: t.rich.clone(),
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
        transform_last: false,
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
    /// `dy` attribute (`0em`, `0.35em` or `0.7em`; after a title
    /// automargin push, `getMainTitleDyAdj`: `1em`, `-0.3em` or
    /// `0.35em`).
    pub dy: &'static str,
    /// `dy` in em (0, `MID_SHIFT` or `CAP_SHIFT`) as `getMainTitleDy`
    /// gives it, before any automargin change.
    pub dy_em: f64,
    /// After a title automargin push (phase 4, D10): the em subtracted
    /// from the `dy` of each `tspan.line` (`delta` in `drawMainTitle`),
    /// `None` when the lines keep theirs.
    pub line_shift: Option<f64>,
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

/// Port of `isBottomAnchor`.
fn is_bottom_anchor(yanchor: &str, y: Option<f64>) -> bool {
    yanchor == "bottom" || (yanchor == "auto" && y.is_some_and(|y| y <= 1.0 / 3.0))
}

/// Where `drawMainTitle` puts the title (`getMainTitleTextAnchor`,
/// `getMainTitleDy`, `getMainTitleY`, `getMainTitleX`), computed whether
/// or not there is a text: `(x, y, text-anchor, dy, dy in em)`.
fn main_title_place(fig: &FullFigure, size: &Size) -> (f64, f64, &'static str, &'static str, f64) {
    let title = &fig.title;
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
    (x, y, anchor, dy, dy_em)
}

/// `Drawing.bBox(g.g-gtitle).height`: the title text measured at (0, 0)
/// (`g-gtitle` holds only `text.gtitle`; with no text it is empty, 0).
fn main_title_height(t: Option<&FigureTitle>, m: &Measurer) -> f64 {
    match t {
        Some(t) => {
            let text = rich::admitted(&t.text);
            group_bbox(&text, &t.font, m, t.x, t.y, t.anchor, &[]).height
        }
        None => 0.0,
    }
}

/// Port of subroutines.js `containerPushVal`.
fn container_push_val(position: char, title_y: f64, yanchor: &str, height: f64, depth: f64) -> f64 {
    let mut push = 0.0;
    if yanchor == "middle" {
        push += depth / 2.0;
    }
    if position == 't' {
        if yanchor == "top" {
            push += depth;
        }
        push += height - title_y * height;
    } else {
        if yanchor == "bottom" {
            push += depth;
        }
        push += title_y * height;
    }
    push
}

/// `title.y > 0.5 ? 't' : 'b'` (the defaults settle `y` to a number when
/// `automargin` is on).
fn title_position(fig: &FullFigure) -> char {
    if fig.title.y.unwrap_or(f64::NAN) > 0.5 {
        't'
    } else {
        'b'
    }
}

/// Port of subroutines.js `needsMarginPush`: the margin the title needs
/// on its side, or 0 when the requested margin is enough.
fn needs_margin_push(fig: &FullFigure, title_height: f64) -> f64 {
    let title = &fig.title;
    let [pad_t, _, pad_b, _] = title.pad;
    let position = title_position(fig);
    let cur_margin = if position == 't' {
        fig.margin.t
    } else {
        fig.margin.b
    };
    let push_margin = if title.yref == "paper" {
        title_height + pad_t + pad_b
    } else if title.yref == "container" {
        container_push_val(
            position,
            title.y.unwrap_or(f64::NAN),
            &title.yanchor,
            fig.height,
            title_height,
        ) + pad_t
            + pad_b
    } else {
        0.0
    };
    if push_margin > cur_margin {
        push_margin
    } else {
        0.0
    }
}

/// Port of subroutines.js `isOutsideContainer`.
fn is_outside_container(
    fig: &FullFigure,
    size: &Size,
    position: char,
    y: f64,
    title_height: f64,
) -> bool {
    let title = &fig.title;
    let plot_height = if title.yref == "paper" {
        size.h
    } else {
        fig.height
    };
    let top = is_top_anchor(&title.yanchor, title.y);
    let y_pos_top = if top { y } else { y - title_height };
    let y_pos_rel = if position == 'b' {
        plot_height - y_pos_top
    } else {
        y_pos_top
    };
    if (top && position == 't') || (is_bottom_anchor(&title.yanchor, title.y) && position == 'b') {
        false
    } else {
        y_pos_rel < title_height
    }
}

/// What `applyTitleAutoMargin` hands `Plots.autoMargin` and
/// `fullLayout._reservedMargin` (phase 4, D10).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TitlePush {
    /// The push of id `title.automargin`: `{x, y, t: 0, b: 0}` with the
    /// title's side set under a paper reference when the title is outside
    /// the container; it has no `l` and `r` (NaN, as `undefined + pad`).
    pub push: Push,
    /// `_reservedMargin['title.automargin']` as `[t, b, l, r]`, set under
    /// a container reference.
    pub reserved: Option<[Option<f64>; 4]>,
}

/// The automargin part of `drawMainTitle` (`title.text &&
/// title.automargin`): `needsMarginPush`, then `applyTitleAutoMargin`
/// when it is positive. `None` when the title pushes nothing (no
/// automargin, or the requested margin is enough).
pub fn figure_title_push(fig: &FullFigure, size: &Size, m: &Measurer) -> Option<TitlePush> {
    if !fig.title.automargin {
        return None;
    }
    let t = title_text_layout(fig, size);
    let height = main_title_height(t.as_ref(), m);
    let push_margin = needs_margin_push(fig, height);
    if push_margin <= 0.0 {
        return None;
    }
    let (_, y, ..) = main_title_place(fig, size);
    let title = &fig.title;
    let position = title_position(fig);
    let mut push = Push {
        x: title.x,
        y: title.y.unwrap_or(f64::NAN),
        l: f64::NAN,
        r: f64::NAN,
        t: 0.0,
        b: 0.0,
    };
    let mut reserved = None;
    if title.yref == "paper" && is_outside_container(fig, size, position, y, height) {
        if position == 't' {
            push.t = push_margin;
        } else {
            push.b = push_margin;
        }
    } else if title.yref == "container" {
        reserved = Some(if position == 't' {
            [Some(push_margin), None, None, None]
        } else {
            [None, Some(push_margin), None, None]
        });
    }
    Some(TitlePush { push, reserved })
}

/// `getMainTitleDyAdj`.
fn main_title_dy_adj(yanchor: &str) -> &'static str {
    match yanchor {
        // CAP_SHIFT + 0.3 + 'em': 0.7 + 0.3 is exactly 1 in doubles
        "top" => "1em",
        "bottom" => "-0.3em",
        _ => "0.35em",
    }
}

/// The title text placed as `Titles.draw` first draws it, before any
/// automargin change; `None` without a text.
fn title_text_layout(fig: &FullFigure, size: &Size) -> Option<FigureTitle> {
    let title = &fig.title;
    let txt = js_trim(&title.text);
    if txt.is_empty() {
        return None;
    }
    let (x, y, anchor, dy, dy_em) = main_title_place(fig, size);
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
        line_shift: None,
    })
}

/// Port of src/plot_api/subroutines.js `drawMainTitle`: where `Titles.draw`
/// puts the `gtitle` text, or `None` without a title. With
/// `title.automargin` and a positive `needsMarginPush` (phase 4, D10) the
/// title keeps its `x` and `y`, takes `getMainTitleDyAdj`'s `dy`, and each
/// `tspan.line` of a title with `<br>` moves by `LINE_SPACING` times the
/// extra lines plus `MID_SHIFT` (up, or down when `title.y` is 0).
pub fn figure_title_layout(fig: &FullFigure, size: &Size, m: &Measurer) -> Option<FigureTitle> {
    let mut t = title_text_layout(fig, size)?;
    let title = &fig.title;
    if title.automargin && needs_margin_push(fig, main_title_height(Some(&t), m)) > 0.0 {
        t.dy = main_title_dy_adj(&title.yanchor);
        let extra_lines = rich::br_tag_count(&title.text);
        if extra_lines > 0 {
            let mut delta = LINE_SPACING * extra_lines as f64 + MID_SHIFT;
            if title.y == Some(0.0) {
                delta = -delta;
            }
            t.line_shift = Some(delta);
        }
    }
    Some(t)
}

/// The figure title (`Titles.draw` for `gtitle`), or `None` without one:
/// `<g class="g-gtitle"><text class="gtitle">`.
///
/// The text carries the `dy` plotly.js writes (`0em` for `y: 'auto'`), as
/// plotly.js writes it (phase-3 review: it used to be folded into `y`).
pub fn figure_title(fig: &FullFigure, size: &Size, m: &Measurer) -> Option<Node> {
    let t = figure_title_layout(fig, size, m)?;
    let mut text = rich::admitted(&t.text);
    if let Some(delta) = t.line_shift {
        text.shift_line_dy(delta);
    }
    Some(Node::Group(Group::new(
        "g-gtitle",
        vec![Node::Text(Text {
            class: "gtitle".into(),
            x: t.x,
            y: t.y,
            anchor: t.anchor,
            dy: Some(t.dy),
            transform: None,
            fill: t.font.color.clone(),
            font: t.font,
            text,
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
    use crate::native::autorange::autorange;
    use crate::native::draw::{Defs, Document};
    use crate::native::geom::{Bound, Extremes};
    use crate::native::jsnum::js_string;
    use crate::native::model::RangeMode;
    use crate::native::supply_defaults as supply;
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

    /// A golden date (string, or a number `r2l` reads as a date string) in
    /// ms, as [`n`] writes it.
    fn date_ms(v: Option<&Value>) -> String {
        // load_quoted keeps numbers as NUM-prefixed strings
        let v2 = match v {
            Some(Value::String(s)) => match s.strip_prefix(NUM) {
                Some(num) => serde_json::from_str::<Value>(num).ok(),
                None => v.cloned(),
            },
            _ => v.cloned(),
        };
        match v2.as_ref().map(crate::native::dates::date_time_2ms) {
            Some(crate::native::dates::DateMs::Ms(x)) => n(x),
            _ => format!("not a date: {}", text(v)),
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
    /// out of the engine. serde_json reads numbers exactly
    /// (`float_roundtrip`), so this is the shortest form of `x`.
    fn n(x: f64) -> String {
        let s = js_string(x);
        match serde_json::from_str::<Value>(&s) {
            Ok(v) => v.to_string(),
            Err(_) => s,
        }
    }

    /// `ours` as [`n`] writes it, or the golden's own text when both are
    /// within 4 ulp: on log axes (phase 4, D3) the native route takes
    /// `Math.log` and `Math.pow` as V8 computes them, the goldens come from
    /// QuickJS's C library, and the two differ in the last bits for some
    /// inputs (phase-4 plan, decision 4).
    fn ulp4(ours: f64, theirs: Option<&Value>) -> String {
        let t: f64 = text(theirs).parse().unwrap_or(f64::NAN);
        let close = ours.is_finite()
            && t.is_finite()
            && (ours < 0.0) == (t < 0.0)
            && ours.to_bits().abs_diff(t.to_bits()) <= 4;
        if close && ours != t {
            text(theirs)
        } else {
            n(ours)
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

    /// The extremes of the traces drawn on one axis, from the native calc
    /// stage (ported in `scatter.rs`; checked against plotly.js in its own
    /// tests).
    fn axis_extremes(fig: &FullFigure, letter: char) -> Vec<Extremes> {
        let calcs = crate::native::calc::calc_all(fig);
        crate::native::calc::shown_extremes(fig, &calcs, letter)
            .into_iter()
            .cloned()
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
            p: js_round(fig.margin.pad),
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

    /// `_reservedMargin` as the figure title leaves it on a plot of
    /// `size` (phase 4, D10).
    fn title_reserved(fig: &FullFigure, size: &Size, m: &Measurer) -> Reserved {
        let mut am = crate::native::margins::AutoMargin::new();
        if let Some(r) = figure_title_push(fig, size, m).and_then(|tp| tp.reserved) {
            am.reserve("title.automargin", r);
        }
        am.reserved()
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
    fn plot(fig: &FullFigure, m: &Measurer, fixed: Option<Size>) -> Result<Drawn, Failure> {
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
                reserved: title_reserved(fig, &size, m),
            };
            let xr = autorange(&fig.xaxis, &ex, size.w);
            let yr = autorange(&fig.yaxis, &ey, size.h);
            let x = layout_redraw(&fig.xaxis, xr, &size, fig, m, redraw(0))?;
            let y = layout_redraw(&fig.yaxis, yr, &size, fig, m, redraw(1))?;
            pushes[0] = push_full(&fig.xaxis, &x).map(|p| push_margin(fig, &p));
            pushes[1] = push_full(&fig.yaxis, &y).map(|p| push_margin(fig, &p));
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

    /// The figures checked: the native set and `tests/data/axes`. Fallback SVGs of the native
    /// set are read from `PLOTKILN_AXES_SVG_DIR` when it is set.
    fn cases() -> Vec<Case> {
        let mut out = Vec::new();
        let native = root().join("figures/native");
        let svg_dir = std::env::var_os("PLOTKILN_AXES_SVG_DIR").map(PathBuf::from);
        for name in json_names(&native, "\u{0}") {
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
        // log axes: within 4 ulp (`ulp4`)
        let lg = |x: f64, k: &str| {
            if ax.kind == AxisType::Log {
                ulp4(x, g.get(k))
            } else {
                n(x)
            }
        };
        r.check(
            "setScale",
            ctx,
            &[
                ("_length", n(al.geom.length), text(g.get("_length"))),
                ("_offset", n(al.geom.offset), text(g.get("_offset"))),
                ("_m", lg(al.geom.m, "_m"), text(g.get("_m"))),
                ("_b", lg(al.geom.b, "_b"), text(g.get("_b"))),
            ],
        );
        if ax.kind == AxisType::Date {
            // dtick is ms or 'M<n>'; tick0 a date string
            r.check(
                "dtick, tick0",
                ctx,
                &[
                    ("dtick", al.ticks.dtick_js(), text(g.get("dtick"))),
                    ("tick0", n(al.ticks.tick0), date_ms(g.get("tick0"))),
                ],
            );
        } else if ax.kind == AxisType::Log {
            // dtick is a number of decades, 'L<f>', 'D1' or 'D2'
            r.check(
                "dtick, tick0",
                ctx,
                &[
                    ("dtick", al.ticks.dtick_js(), text(g.get("dtick"))),
                    ("tick0", n(al.ticks.tick0), text(g.get("tick0"))),
                ],
            );
        } else {
            r.check(
                "dtick, tick0",
                ctx,
                &[
                    ("dtick", n(al.ticks.dtick.num()), text(g.get("dtick"))),
                    ("tick0", n(al.ticks.tick0), text(g.get("tick0"))),
                ],
            );
        }
        let gv = g["vals"].as_array().cloned().unwrap_or_default();
        // phase 4 (D11): each label's font size and offsets too (NaN, as
        // undefined, when tick labels are off)
        let nn = |x: f64| if x.is_nan() { "null".to_string() } else { n(x) };
        let ours: Vec<String> = al
            .ticks
            .ticks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let value = if ax.kind == AxisType::Log {
                    ulp4(t.value, gv.get(i).and_then(|v| v.get("x")))
                } else {
                    n(t.value)
                };
                format!(
                    "{}:{}:{}:{}:{}",
                    value,
                    t.text,
                    nn(t.font_size),
                    nn(t.dx),
                    nn(t.dy)
                )
            })
            .collect();
        let theirs: Vec<String> = gv
            .iter()
            .map(|v| {
                format!(
                    "{}:{}:{}:{}:{}",
                    text(v.get("x")),
                    text(v.get("text")),
                    text(v.get("fontSize")),
                    text(v.get("dx")),
                    text(v.get("dy"))
                )
            })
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
                    ("text", l.rich.text_content(), text(gl.get("text"))),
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
                ("text", t.rich.text_content(), text(gt.get("text"))),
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
        let ours = figure_title_layout(fig, size, &measurer());
        let fields = match (&ours, gt) {
            (Some(t), Some(gt)) => vec![
                (
                    "text",
                    rich::admitted(&t.text).text_content(),
                    text(gt.get("text")),
                ),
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
            defs: Defs::default(),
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
        // the figure title, dy included
        let ours_t = ours.iter().find(|e| has_class(e, "gtitle"));
        let theirs_t = theirs.iter().find(|e| has_class(e, "gtitle"));
        let show = |e: Option<&Elem>| -> String { e.map_or_else(|| "none".into(), attrs_of) };
        r.check(
            "figure title element",
            ctx,
            &[("gtitle", show(ours_t), show(theirs_t))],
        );
    }

    /// Figures the defaults pass lets through and [`layout`] turns away.
    const LAYOUT_INELIGIBLE: &[(&str, &str)] = &[
        // exponentformat 'B' past 1e15 writes 1x10<sup>15</sup>
        ("huge_values", reason::TICK_LABEL_STYLE),
    ];

    /// Mismatches that come from other modules, as `(figure axis, check)`.
    ///
    /// All of them are one engine difference: the native route takes
    /// `Math.pow(10, k)` as V8 computes it (`jsnum::pow10`, so that it draws
    /// what plotly.js draws in a browser), and V8 gives
    /// 9.999999999999999e-6 for `Math.pow(10, -5)` and similar. The goldens
    /// come from plotly.js in QuickJS, whose `Math.pow` is correctly rounded.
    /// So the small `dtick`s below differ in the last digit, and the tick
    /// values built from them too; labels and pixel positions agree.
    const KNOWN: &[(&str, &str)] = &[
        // dtick 1.9999999999999998e-5 (V8) against 2e-5
        ("exponent_e y", "dtick, tick0"),
        ("exponent_e y", "tick values and texts"),
        // dtick 4.9999999999999996e-5 (V8) against 5e-5
        ("tiny_values x", "dtick, tick0"),
        ("tiny_values x", "tick values and texts"),
        // dtick 1.9999999999999998e-4 (V8) against 2e-4
        ("axes/overflow_hidden y", "dtick, tick0"),
        ("axes/overflow_hidden y", "tick values and texts"),
        // histogram bin size 9.999999999999999e-5 (V8) against 1e-4, so the
        // bins, the autorange (0.0003999999999999999 against
        // 0.00039999999999999996) and the axis dtick built on it
        ("hist_tiny x", "autorange"),
        ("hist_tiny x", "dtick, tick0"),
        ("hist_tiny x", "tick values and texts"),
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
                // bar cross-trace calc can force the minimum dtick
                Ok(f) => crate::native::calc::calc_figure(&f)
                    .with_min_dtick(&f)
                    .unwrap_or(f),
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
            // A figure title with automargin (phase 4, D10) moves the
            // margins outside this loop: those are drawn on the golden
            // _size, like figures with a legend.
            let automargin = (!fig.xaxis.automargin.is_empty() || !fig.yaxis.automargin.is_empty())
                && !fig.title.automargin;

            // autorange on the golden length
            for (letter, ax) in [('x', &fig.xaxis), ('y', &fig.yaxis)] {
                let ga = &g["axes"][letter.to_string()];
                let ex = axis_extremes(&fig, letter);
                let ex: Vec<&Extremes> = ex.iter().collect();
                let len = number(ga.get("_length")).unwrap();
                let rng = autorange(ax, &ex, len);
                let gr = ga["range"].as_array().unwrap();
                // a date range is date strings: read them back (r2l)
                let end = |v: Option<&Value>| {
                    if ax.kind == AxisType::Date {
                        date_ms(v)
                    } else {
                        text(v)
                    }
                };
                // log axes: within 4 ulp (`ulp4`)
                let ours = |x: f64, v: Option<&Value>| {
                    if ax.kind == AxisType::Log {
                        ulp4(x, v)
                    } else {
                        n(x)
                    }
                };
                r.check(
                    "autorange",
                    &format!("{ctx} {letter}"),
                    &[
                        ("range[0]", ours(rng[0], gr.first()), end(gr.first())),
                        ("range[1]", ours(rng[1], gr.get(1)), end(gr.get(1))),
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
                        &[(
                            "reason",
                            e.reason_and_detail().0.to_string(),
                            code.to_string(),
                        )],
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
                let dp = depth(ax, al);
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
        // with no extremes getAutoRange keeps the range defaults cleaned,
        // which starts at 0 under rangemode tozero
        y.rangemode = RangeMode::ToZero;
        y.range = crate::native::convert::default_range('y', RangeMode::ToZero);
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
            ..Extremes::default()
        };
        assert_eq!(autorange(&x, &[&one], 540.0), [1.0, 3.0]);
        x.rangemode = RangeMode::NonNegative;
        assert_eq!(autorange(&x, &[&one], 540.0), [1.0, 3.0]);
        x.rangemode = RangeMode::ToZero;
        assert_eq!(autorange(&x, &[&one], 540.0), [0.0, 2.0]);
        x.autorange = crate::native::model::AutoRange::Reversed;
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
