//! The legend on the native route: item measurement, the legend box and
//! its margin push, and drawing (src/components/legend).
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.
//!
//! The defaults pass (`defaults/legend.rs`) lets through vertical and
//! horizontal legends on paper references at any `x`, `y`, `xanchor` and
//! `yanchor`, every `traceorder`, `itemwidth`, `entrywidth` (pixels or
//! fraction), per-trace `legendwidth`, `valign`, and every `title.side`.
//! It refuses container references, `indentation`, `itemheight`,
//! `maxheight`, group titles, scrollbars (a legend taller than
//! `_maxHeight`) and MathJax, which are not ported here.
//!
//! The layout loop calls [`measure`], then [`push`] (the options of
//! `Plots.autoMargin(gd, 'legend', o)`), solves the margins, and finally
//! [`draw`]s with the final `_size`, as plotly.js's `_doPlot` does: the
//! legend is drawn in every pass, and the drawing of the last pass (after
//! the margins stopped moving) is the one in the image.

use std::cmp::Ordering;

use crate::native::draw::{Clip, Group, Node, Path, Rect, Style, Text};
use crate::native::geom::{Push, Size};
use crate::native::jsnum::js_string;
use crate::native::model::{
    Bar, BoxTrace, Fill, Font, FullFigure, Legend, MarkerSize, PerPoint, Scatter, Trace, Visible,
};
use crate::native::plot::PlotCtx;
use crate::native::reason;
use crate::native::rich::{self, Rich};
use crate::native::scatter::{single_point_style, PointLook};
use crate::native::symbols::make_point_path;
use crate::native::text::{Measurer, LINE_SPACING};
use crate::native::NotEligible;

/// `constants.itemGap` (src/components/legend/constants.ts): px between
/// legend items and between the swatch and the text.
pub const ITEM_GAP: f64 = 5.0;
/// `constants.titlePad`: px between the legend title and the inner border.
pub const TITLE_PAD: f64 = 2.0;
/// `constants.dfltFillHeight`: height of the fill swatch at the default
/// `itemheight`.
pub const DFLT_FILL_HEIGHT: f64 = 6.0;
/// `constants.itemMinHeight`: minimum height of an item.
pub const ITEM_MIN_HEIGHT: f64 = 16.0;
/// `constants.itemHeightPad`: px added to the height of every item.
pub const ITEM_HEIGHT_PAD: f64 = 3.0;
/// Default `legend.itemheight` (the gate accepts no other value).
pub const ITEM_HEIGHT: f64 = 6.0;
/// `legend.indentation` (the gate accepts only 0).
const INDENTATION: f64 = 0.0;

/// `CST_MARKER_SIZE` in src/components/legend/style.js.
const CST_MARKER_SIZE: f64 = 12.0;
/// `CST_LINE_WIDTH`.
const CST_LINE_WIDTH: f64 = 5.0;
/// `CST_MARKER_LINE_WIDTH`.
const CST_MARKER_LINE_WIDTH: f64 = 2.0;
/// `MAX_LINE_WIDTH`.
const MAX_LINE_WIDTH: f64 = 10.0;

/// `fullLayout.margin.autoexpand` is always true on the native route (the
/// gate rejects `false`).
const AUTOEXPAND: bool = true;

/// One drawn legend entry (a `<g class="traces">`).
#[derive(Clone, Debug, PartialEq)]
pub struct LegendItem {
    /// Index of the trace in [`FullFigure::traces`].
    pub trace: usize,
    /// Index of the `<g class="groups">` the entry is drawn in.
    pub group: usize,
    /// The text (`trace.name()`).
    pub name: String,
    /// `legendItem.width`: the text width (`Drawing.bBox(text).width`).
    pub width: f64,
    /// `legendItem.lineHeight`: `font.size * LINE_SPACING`.
    pub line_height: f64,
    /// `legendItem.height`: the item height, padding included.
    pub height: f64,
    /// `x` of the item's translate (inside its group).
    pub x: f64,
    /// `y` of the item's translate (inside its group).
    pub y: f64,
    /// `x` attribute of the item text.
    pub text_x: f64,
    /// `y` attribute of the item text.
    pub text_y: f64,
    /// Width of the item's transparent toggle rectangle.
    pub toggle_width: f64,
}

/// The measured legend (`legend._width`, `legend._height` and the item
/// positions).
#[derive(Clone, Debug, Default)]
pub struct LegendLayout {
    /// `legend._width`.
    pub width: f64,
    /// `legend._height`.
    pub height: f64,
    /// `legend._effHeight`: the height drawn (`min(_height, _maxHeight)`).
    pub eff_height: f64,
    /// `legend._maxHeight`.
    pub max_height: f64,
    /// `legend._titleWidth`.
    pub title_width: f64,
    /// `legend._titleHeight`.
    pub title_height: f64,
    /// `x` attribute of the title text.
    pub title_x: f64,
    /// `y` attribute of the title text.
    pub title_y: f64,
    /// `legend._lgroupsLength`: number of `<g class="groups">`.
    pub groups: usize,
    /// Entries in drawing order.
    pub items: Vec<LegendItem>,
    /// `legend._maxWidth` (horizontal legends only; 0 otherwise).
    pub max_width: f64,
    /// The translate of each `<g class="groups">`.
    pub group_translates: Vec<Option<(f64, f64)>>,
    /// `fullLayout._uid`: appended to `legend` to name the clip path
    /// (empty unless the caller sets it).
    pub uid: String,
}

impl LegendLayout {
    /// No legend is drawn: `getLegendData` found no entry (every trace has
    /// `showlegend: false`), so draw.js removes the legend and its margin
    /// push.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The id of the legend's `<clipPath>` (`'legend' + fullLayout._uid`).
    pub fn clip_id(&self) -> String {
        format!("legend{}", self.uid)
    }
}

// ---------------------------------------------------------------------------
// anchors

/// Port of `getXanchor` (src/components/legend/draw.js) with
/// `Lib.isRightAnchor` / `Lib.isCenterAnchor` (src/lib/anchor_utils.js).
fn get_xanchor(legend: &Legend) -> &'static str {
    let auto = legend.xanchor == "auto";
    if legend.xanchor == "right" || (auto && legend.x >= 2.0 / 3.0) {
        "right"
    } else if legend.xanchor == "center" || (auto && legend.x > 1.0 / 3.0 && legend.x < 2.0 / 3.0) {
        "center"
    } else {
        "left"
    }
}

/// Port of `getYanchor` (src/components/legend/draw.js) with
/// `Lib.isBottomAnchor` / `Lib.isMiddleAnchor` (src/lib/anchor_utils.js).
fn get_yanchor(legend: &Legend) -> &'static str {
    let auto = legend.yanchor == "auto";
    if legend.yanchor == "bottom" || (auto && legend.y <= 1.0 / 3.0) {
        "bottom"
    } else if legend.yanchor == "middle" || (auto && legend.y > 1.0 / 3.0 && legend.y < 2.0 / 3.0) {
        "middle"
    } else {
        "top"
    }
}

/// `alignment.FROM_TL` (src/constants/alignment.ts).
fn from_tl(anchor: &str) -> f64 {
    match anchor {
        "center" | "middle" => 0.5,
        "right" | "bottom" => 1.0,
        _ => 0.0,
    }
}

/// `alignment.FROM_BR` (src/constants/alignment.ts).
fn from_br(anchor: &str) -> f64 {
    match anchor {
        "center" | "middle" => 0.5,
        "left" | "top" => 1.0,
        _ => 0.0,
    }
}

/// Port of `Lib.constrain` (src/lib/index.js).
fn constrain(v: f64, v0: f64, v1: f64) -> f64 {
    if v0 > v1 {
        v1.max(v0.min(v))
    } else {
        v0.max(v1.min(v))
    }
}

// ---------------------------------------------------------------------------
// legend data

/// Port of `getLegendData` (src/components/legend/get_legend_data.js) for
/// scatter traces in one legend, outside hover: the entries grouped as
/// draw.js binds them to `<g class="groups">`, as indices into
/// `fig.traces`, sorted by `legendrank` (groups by their smallest rank).
/// Returns no groups when nothing is shown.
pub fn legend_data(legend: &Legend, fig: &FullFigure) -> Vec<Vec<usize>> {
    let grouped = legend.grouped;
    let reversed = legend.reversed;

    let mut lgroups: Vec<String> = Vec::new();
    let mut lgroup_to_traces: Vec<Vec<usize>> = Vec::new();
    let mut has_one_non_blank_group = false;
    let mut lgroupi = 0usize;

    for (i, trace) in fig.traces.iter().enumerate() {
        // `!trace.visible() || !trace.showlegend()`: every trace in the model is
        // visible (true or 'legendonly').
        if !trace.showlegend() {
            continue;
        }
        let lgroup = &trace.legendgroup();
        // addOneItem
        if lgroup.is_empty() || !grouped {
            // each '' legend group is treated as a separate group
            lgroups.push(format!("~~i{lgroupi}"));
            lgroup_to_traces.push(vec![i]);
            lgroupi += 1;
        } else if let Some(k) = lgroups.iter().position(|g| g == lgroup) {
            lgroup_to_traces[k].push(i);
        } else {
            lgroups.push(lgroup.to_string());
            has_one_non_blank_group = true;
            lgroup_to_traces.push(vec![i]);
        }
    }

    if lgroups.is_empty() {
        return Vec::new();
    }

    // collapse all groups into one if all groups are blank
    let should_collapse = !has_one_non_blank_group || !grouped;
    let mut data: Vec<Vec<usize>> = if should_collapse {
        vec![lgroup_to_traces.iter().map(|t| t[0]).collect()]
    } else {
        lgroup_to_traces
    };

    let rank = |i: usize| fig.traces[i].legendrank();
    // `a - b || preSort` comparisons: NaN and 0 fall through to the
    // original order.
    let order = |ra: f64, rb: f64, pa: usize, pb: usize| -> Ordering {
        let d = ra - rb;
        if d != 0.0 && !d.is_nan() {
            if d < 0.0 {
                Ordering::Less
            } else {
                Ordering::Greater
            }
        } else {
            pa.cmp(&pb)
        }
    };

    // find minimum rank within group (`groupMinRank > rank` skips NaN)
    let mut keyed: Vec<(f64, usize, Vec<usize>)> = data
        .drain(..)
        .enumerate()
        .map(|(k, g)| {
            let mut min = f64::INFINITY;
            for &t in &g {
                let r = rank(t);
                if min > r {
                    min = r;
                }
            }
            (min, k, g)
        })
        .collect();
    keyed.sort_by(|a, b| order(a.0, b.0, a.1, b.1));

    keyed
        .into_iter()
        .map(|(_, _, g)| {
            let mut items: Vec<(usize, usize)> = g.into_iter().enumerate().collect();
            items.sort_by(|a, b| order(rank(a.1), rank(b.1), a.0, b.0));
            let mut out: Vec<usize> = items.into_iter().map(|(_, t)| t).collect();
            if reversed {
                out.reverse();
            }
            out
        })
        .collect()
}

// ---------------------------------------------------------------------------
// measure

/// `Drawing.bBox(textNode).width` of a legend text (measured at 0, 0).
fn text_width(text: &Rich, font: &Font, m: &Measurer) -> f64 {
    let b = text.text_box(m, font, 0.0, 0.0, 0.0, "start");
    if b.is_empty() {
        0.0
    } else {
        b.x2 - b.x1
    }
}

/// Port of `computeTextDimensions` (src/components/legend/draw.js) for a
/// legend item: `(width, lineHeight, height, text y)`. The text `x` is
/// `itemGap * 2 + indentation + itemwidth`.
fn item_text_dimensions(name: &str, font: &Font, m: &Measurer) -> (f64, f64, f64, f64) {
    let line_height = font.size * LINE_SPACING;
    let text = rich::admitted(name);
    let text_lines = text.line_count() as f64;
    let height = line_height * text_lines;
    let width = text_width(&text, font, m);
    // positionText(textEl, x, -lineHeight * ((textLines - 1) / 2 - 0.3))
    let text_y = -line_height * ((text_lines - 1.0) / 2.0 - 0.3);
    let fill_item_height = ITEM_MIN_HEIGHT + ITEM_HEIGHT - DFLT_FILL_HEIGHT;
    let item_height = height.max(ITEM_MIN_HEIGHT).max(fill_item_height) + ITEM_HEIGHT_PAD;
    (width, line_height, item_height, text_y)
}

/// Port of `getTitleSize` (src/components/legend/draw.js): `[w, h]`, the
/// title width when `title.side` contains `left` and its height when it
/// contains `top`.
fn title_size(legend: &Legend, title_width: f64, title_height: f64) -> (f64, f64) {
    let side = &legend.title_side;
    let w = if side.contains("left") {
        title_width
    } else {
        0.0
    };
    let h = if side.contains("top") {
        title_height
    } else {
        0.0
    };
    (w, h)
}

/// Port of `getTraceWidth` (src/components/legend/draw.js): the room an
/// entry takes in a horizontal legend.
fn trace_width(
    legend: &Legend,
    item: &LegendItem,
    trace_legendwidth: f64,
    max_width: f64,
    text_gap: f64,
) -> f64 {
    // `legendItem.trace.legendwidth || legendObj.entrywidth`
    let w = if trace_legendwidth != 0.0 && !trace_legendwidth.is_nan() {
        trace_legendwidth
    } else {
        legend.entrywidth
    };
    if legend.entrywidth_fraction {
        return max_width * w;
    }
    // `textGap + (traceLegendWidth || legendWidth)`
    text_gap
        + if w != 0.0 && !w.is_nan() {
            w
        } else {
            item.width
        }
}

/// Port of `computeLegendDimensions` (src/components/legend/draw.js) on a
/// plot area of `size`, with the text measurement of `drawTexts` /
/// `textLayout` / `computeTextDimensions` before it and the title
/// alignment of `horizontalAlignTitle` after it: vertical legends, and
/// horizontal ones with their wrapping into rows (by entry, or by legend
/// group when `traceorder` is grouped). The layout loop calls it in every
/// pass, so the wrapping follows the plot width the margins leave, as it
/// does in plotly.js. A legend that would scroll (taller than
/// `_maxHeight`) is not eligible.
pub fn measure(legend: &Legend, ctx: PlotCtx, size: &Size) -> Result<LegendLayout, NotEligible> {
    let (fig, m) = (ctx.fig, ctx.m);
    let data = legend_data(legend, fig);
    let mut ll = LegendLayout::default();
    if data.is_empty() {
        return Ok(ll);
    }
    let gs = size;

    let is_vertical = !legend.horizontal;
    let bw = legend.borderwidth;
    let bw2 = 2.0 * bw;
    let item_gap = ITEM_GAP;
    let text_gap = INDENTATION + legend.itemwidth + item_gap * 2.0;
    let end_pad = 2.0 * (bw + item_gap);

    // title: textLayout(titleEl, ..., MAIN_TITLE)
    if !legend.title_text.is_empty() {
        let font = &legend.title_font;
        let line_height = font.size * LINE_SPACING;
        let text = rich::admitted(&legend.title_text);
        ll.title_height = line_height * text.line_count() as f64;
        ll.title_width = text_width(&text, font, m);
        if legend.title_side == "left" {
            // add extra space between legend title and items
            ll.title_width += ITEM_GAP * 2.0;
        }
        // svgTextUtils.positionText(textEl, bw + titlePad, bw + lineHeight)
        ll.title_x = bw + TITLE_PAD;
        ll.title_y = bw + line_height;
    }

    let yanchor = get_yanchor(legend);
    let is_below_plot_area = legend.y < 0.0 || (legend.y == 0.0 && yanchor == "top");
    let is_above_plot_area = legend.y > 1.0 || (legend.y == 1.0 && yanchor == "bottom");
    // yref 'paper' (the gate allows nothing else)
    let use_full_layout_height = is_below_plot_area || is_above_plot_area || !is_vertical;
    // `maxheight ||= ...` (the gate rejects maxheight)
    let maxheight = if use_full_layout_height { 0.5 } else { 1.0 };
    let height_to_be_scaled = if use_full_layout_height {
        fig.height
    } else {
        gs.h
    };
    ll.max_height = (if maxheight > 1.0 {
        maxheight
    } else {
        maxheight * height_to_be_scaled
    })
    .max(30.0);

    let title_size = title_size(legend, ll.title_width, ll.title_height);

    // drawTexts / computeTextDimensions for every entry
    for (gi, group) in data.iter().enumerate() {
        for &ti in group {
            let trace = &fig.traces[ti];
            let (w, line_height, h, text_y) = item_text_dimensions(trace.name(), &legend.font, m);
            ll.items.push(LegendItem {
                trace: ti,
                group: gi,
                name: trace.name().to_string(),
                width: w,
                line_height,
                height: h,
                x: 0.0,
                y: 0.0,
                text_x: item_gap * 2.0 + INDENTATION + legend.itemwidth,
                text_y,
                toggle_width: 0.0,
            });
        }
    }
    ll.groups = data.len();
    ll.group_translates = vec![None; ll.groups];

    let mut width = 0.0_f64;
    let mut height = 0.0_f64;
    let mut toggle_rect_width = 0.0_f64;
    // `legendGroupWidths[legendgroup]` (grouped horizontal legends)
    let mut legend_group_widths: Vec<(String, f64)> = Vec::new();

    if is_vertical {
        for item in ll.items.iter_mut() {
            let h = item.height;
            item.x = bw + title_size.0;
            item.y = bw + title_size.1 + height + h / 2.0 + item_gap;
            height += h;
            width = width.max(item.width);
        }
        toggle_rect_width = text_gap + width;
        width += item_gap + text_gap + bw2;
        height += end_pad;
        if legend.grouped {
            for (gi, t) in ll.group_translates.iter_mut().enumerate() {
                *t = translate(0.0, gi as f64 * legend.tracegroupgap);
            }
            height += (ll.groups as f64 - 1.0) * legend.tracegroupgap;
        }
    } else {
        let xanchor = get_xanchor(legend);
        let is_left_of_plot_area = legend.x < 0.0 || (legend.x == 0.0 && xanchor == "right");
        let is_right_of_plot_area = legend.x > 1.0 || (legend.x == 1.0 && xanchor == "left");
        let is_beyond_plot_area_y = is_above_plot_area || is_below_plot_area;
        let hw = fig.width / 2.0;

        // - if placed within x-margins, extend the width of the plot area
        // - else if below/above plot area and anchored in the margin, extend to opposite margin,
        // - otherwise give it the maximum potential margin-push value
        ll.max_width = (if is_left_of_plot_area {
            if is_beyond_plot_area_y && xanchor == "left" {
                gs.l + gs.w
            } else {
                hw
            }
        } else if is_right_of_plot_area {
            if is_beyond_plot_area_y && xanchor == "right" {
                gs.r + gs.w
            } else {
                hw
            }
        } else {
            gs.w
        })
        .max(2.0 * text_gap);
        let max_width = ll.max_width;

        let tw = |item: &LegendItem| {
            trace_width(
                legend,
                item,
                fig.traces[item.trace].legendwidth(),
                max_width,
                text_gap,
            )
        };
        let mut max_item_width = 0.0_f64;
        let mut combined_item_width = 0.0_f64;
        for item in &ll.items {
            let w = tw(item);
            max_item_width = max_item_width.max(w);
            combined_item_width += w;
        }

        let mut max_row_width = 0.0_f64;
        if legend.grouped {
            let mut max_group_height_in_row = 0.0_f64;
            let mut group_offset_x = 0.0_f64;
            let mut group_offset_y = 0.0_f64;
            for gi in 0..ll.groups {
                let mut max_width_in_group = 0.0_f64;
                let mut offset_y = 0.0_f64;
                for k in 0..ll.items.len() {
                    if ll.items[k].group != gi {
                        continue;
                    }
                    let w = tw(&ll.items[k]);
                    let item = &mut ll.items[k];
                    let h = item.height;
                    item.x = title_size.0;
                    item.y = title_size.1 + bw + item_gap + h / 2.0 + offset_y;
                    offset_y += h;
                    max_width_in_group = max_width_in_group.max(w);
                    let lg = fig.traces[item.trace].legendgroup().to_string();
                    match legend_group_widths.iter_mut().find(|(g, _)| *g == lg) {
                        Some(e) => e.1 = max_width_in_group,
                        None => legend_group_widths.push((lg, max_width_in_group)),
                    }
                }
                let next = max_width_in_group + item_gap;
                // horizontal_wrapping
                if group_offset_x > 0.0 && next + bw + group_offset_x > max_width {
                    max_row_width = max_row_width.max(group_offset_x);
                    group_offset_x = 0.0;
                    group_offset_y += max_group_height_in_row + legend.tracegroupgap;
                    max_group_height_in_row = offset_y;
                } else {
                    max_group_height_in_row = max_group_height_in_row.max(offset_y);
                }
                ll.group_translates[gi] = translate(group_offset_x, group_offset_y);
                group_offset_x += next;
            }
            width = max_row_width.max(group_offset_x) + bw;
            height = group_offset_y + max_group_height_in_row + end_pad;
        } else {
            let n_traces = ll.items.len() as f64;
            let one_row_legend =
                (combined_item_width + bw2 + (n_traces - 1.0) * item_gap) < max_width;
            let mut max_item_height_in_row = 0.0_f64;
            let mut offset_x = 0.0_f64;
            let mut offset_y = 0.0_f64;
            let mut row_width = 0.0_f64;
            for k in 0..ll.items.len() {
                let w = tw(&ll.items[k]);
                let item = &mut ll.items[k];
                let h = item.height;
                let mut next = if one_row_legend { w } else { max_item_width };
                if !legend.entrywidth_fraction {
                    next += item_gap;
                }
                if (next + bw + offset_x - item_gap) >= max_width {
                    max_row_width = max_row_width.max(row_width);
                    offset_x = 0.0;
                    offset_y += max_item_height_in_row;
                    height += max_item_height_in_row;
                    max_item_height_in_row = 0.0;
                }
                item.x = title_size.0 + bw + offset_x;
                item.y = title_size.1 + bw + offset_y + h / 2.0 + item_gap;
                row_width = offset_x + w + item_gap;
                offset_x += next;
                max_item_height_in_row = max_item_height_in_row.max(h);
            }
            if one_row_legend {
                width = offset_x + bw2;
                height = max_item_height_in_row + end_pad;
            } else {
                width = max_row_width.max(row_width) + bw2;
                height += max_item_height_in_row + end_pad;
            }
        }
    }

    ll.width = (width + title_size.0)
        .max(ll.title_width + 2.0 * (bw + TITLE_PAD))
        .ceil();
    ll.height = (height + title_size.1)
        .max(ll.title_height + 2.0 * (bw + ITEM_GAP))
        .ceil();
    ll.eff_height = ll.height.min(ll.max_height);

    // the toggle rectangles: `toggleRectWidth || traceWidth`, the group's
    // widest entry for a grouped horizontal legend, plus itemGap / 2 for a
    // horizontal legend in pixels
    let max_width = ll.max_width;
    for k in 0..ll.items.len() {
        let item = &ll.items[k];
        let mut trace_w = trace_width(
            legend,
            item,
            fig.traces[item.trace].legendwidth(),
            max_width,
            text_gap,
        );
        let lg = fig.traces[item.trace].legendgroup();
        if legend.grouped && !lg.is_empty() {
            trace_w = legend_group_widths
                .iter()
                .find(|(g, _)| g == lg)
                .map_or(f64::NAN, |e| e.1);
        }
        let mut w = if toggle_rect_width != 0.0 && !toggle_rect_width.is_nan() {
            toggle_rect_width
        } else {
            trace_w
        };
        if !is_vertical && !legend.entrywidth_fraction {
            w += item_gap / 2.0;
        }
        ll.items[k].toggle_width = w;
    }

    // horizontalAlignTitle
    if !legend.title_text.is_empty()
        && (legend.title_side == "top center" || legend.title_side == "top right")
    {
        let text = rich::admitted(&legend.title_text);
        let w = text_width(&text, &legend.title_font, m);
        let room = ll.width - 2.0 * bw - 2.0 * TITLE_PAD - w;
        let offset = if legend.title_side == "top center" {
            0.5 * room
        } else {
            room
        };
        ll.title_x = bw + TITLE_PAD + offset;
    }

    // drawOne: `legendObj._height <= legendObj._maxHeight || staticPlot`.
    // The fallback renders with staticPlot (no scrollbar, the legend is
    // cut at _effHeight); the native route does not draw cut legends.
    let fits = ll.height <= ll.max_height;
    if !fits {
        return Err(NotEligible::new(
            reason::LEGEND_LAYOUT,
            "layout.legend (taller than the plot)",
        ));
    }
    Ok(ll)
}

/// The `Plots.autoMargin(gd, 'legend', ...)` push of the legend, or `None`
/// when the legend does not push.
///
/// Port of `expandMargin` (src/components/legend/draw.js) for a legend on
/// paper references. The options carry no `pad`: `Plots.autoMargin` then
/// adds `Math.min(12, margin.l, margin.r, margin.t, margin.b)` to every
/// side, which the caller does when it solves the margins.
pub fn push(legend: &Legend, ll: &LegendLayout, fig: &FullFigure, size: &Size) -> Option<Push> {
    let _ = (fig, size);
    if ll.is_empty() {
        // `Plots.autoMargin(gd, legendId)` with no options: no push.
        return None;
    }
    let xanchor = get_xanchor(legend);
    let yanchor = get_yanchor(legend);
    Some(Push {
        x: legend.x,
        y: legend.y,
        l: ll.width * from_tl(xanchor),
        r: ll.width * from_br(xanchor),
        b: ll.eff_height * from_br(yanchor),
        t: ll.eff_height * from_tl(yanchor),
    })
}

/// Where draw.js puts the legend group: `(lx, ly)` from `_size`, the
/// anchors and `legend._width` / `_effHeight`, constrained to the figure
/// when `margin.autoexpand` is on (it always is on the native route).
///
/// Port of the positioning block of `drawOne` (src/components/legend/draw.js).
pub fn position(legend: &Legend, ll: &LegendLayout, fig: &FullFigure, size: &Size) -> (f64, f64) {
    let gs = size;
    let mut lx = gs.l + gs.w * legend.x - from_tl(get_xanchor(legend)) * ll.width;
    let mut ly = gs.t + gs.h * (1.0 - legend.y) - from_tl(get_yanchor(legend)) * ll.eff_height;
    if AUTOEXPAND {
        lx = constrain(lx, 0.0, fig.width - ll.width);
        ly = constrain(ly, 0.0, fig.height - ll.eff_height);
    }
    (lx, ly)
}

// ---------------------------------------------------------------------------
// draw

/// `Lib.strTranslate(x, y)`: no transform when both are 0.
fn translate(x: f64, y: f64) -> Option<(f64, f64)> {
    if x != 0.0 || y != 0.0 {
        Some((x, y))
    } else {
        None
    }
}

/// Port of `Drawing.dashStyle` (src/components/drawing/index.js).
pub fn dash_style(dash: &str, line_width: f64) -> String {
    let lw = if line_width == 0.0 || line_width.is_nan() {
        1.0
    } else {
        line_width
    };
    let dlw = lw.max(3.0);
    let p = |k: f64| format!("{}px", js_string(k * dlw));
    match dash {
        "solid" => String::new(),
        "dot" => format!("{},{}", p(1.0), p(1.0)),
        "dash" => format!("{},{}", p(3.0), p(3.0)),
        "longdash" => format!("{},{}", p(5.0), p(5.0)),
        "dashdot" => format!("{},{},{},{}", p(3.0), p(1.0), p(1.0), p(1.0)),
        "longdashdot" => format!("{},{},{},{}", p(5.0), p(2.0), p(1.0), p(2.0)),
        // otherwise user wrote the dasharray themselves - leave it be
        other => other.to_string(),
    }
}

/// Port of `Lib.mean` (src/lib/stats.js, via `aggNums`): the mean of the
/// numeric entries; NaN when there are none.
fn js_mean(values: &[Option<f64>]) -> f64 {
    let mut len = 0.0;
    let mut sum = 0.0;
    for v in values.iter().flatten() {
        if v.is_finite() {
            len += 1.0;
            sum += v;
        }
    }
    sum / len
}

/// `boundVal(attr, Lib.mean)` before bounding: the number, or the mean of
/// the array.
fn per_point_mean(v: &PerPoint<f64>) -> f64 {
    match v {
        PerPoint::Scalar(x) => *x,
        PerPoint::Array(a) => js_mean(&a.iter().map(|x| Some(*x)).collect::<Vec<_>>()),
    }
}

/// `boundVal(attr, fn, bounds, cst)` of `stylePoints`
/// (src/components/legend/style.js) for a number.
fn bound_val(v: f64, bounds: Option<(f64, f64)>, cst: Option<f64>, constant: bool) -> f64 {
    let mut v = v;
    if let Some(c) = cst {
        // `valToBound` truthy: not 0, not NaN
        if constant && v != 0.0 && !v.is_nan() {
            v = c;
        }
    }
    if let Some((lo, hi)) = bounds {
        if v < lo {
            return lo;
        } else if v > hi {
            return hi;
        }
    }
    v
}

/// `pathStart` of `styleLines`: with a fill and no markers, the line and
/// fill move up a bit (2px with a line, 3px without).
fn path_start(trace: &Scatter) -> &'static str {
    let any_fill = trace.fill != Fill::None;
    if trace.mode.markers || !any_fill {
        "M5,0"
    } else if trace.mode.lines {
        "M5,-2"
    } else {
        "M5,-3"
    }
}

/// The fill part of `styleLines`: with `showFill` a `path.js-fill`
/// rectangle `itemwidth` by `itemheight`, styled by
/// `Drawing.fillGroupStyle(.., forLegend)` (`stroke-width: 0`, then the
/// fill color). `fillShiftY` is 0 at the default `itemheight`.
fn swatch_fill(trace: &Scatter, legend: &Legend) -> Vec<Node> {
    if trace.fill == Fill::None {
        return Vec::new();
    }
    let w = js_string(legend.itemwidth);
    vec![Node::Path(Path {
        transform_last: false,
        class: "js-fill".into(),
        d: format!("{}h{w}v{}h-{w}z", path_start(trace), js_string(ITEM_HEIGHT)),
        translate: None,
        style: Style::new()
            .prop("stroke-width", "0")
            .fill(&trace.fillcolor)
            .build(),
    })]
}

/// Port of `styleLines` (src/components/legend/style.js) for a scatter
/// trace: the `<path class="js-line">` of the swatch, styled by
/// `Drawing.lineGroupStyle` with the line width bounded by
/// `boundLineWidth`.
fn swatch_line(trace: &Scatter, legend: &Legend) -> Option<Node> {
    // getStyleGuide: showLine = subTypes.hasLines(trace)
    if !trace.mode.lines {
        return None;
    }
    // boundLineWidth(undefined, trace.line, MAX_LINE_WIDTH, CST_LINE_WIDTH)
    let lw = if trace.line_width > 0.0 {
        if legend.itemsizing_constant {
            CST_LINE_WIDTH
        } else {
            trace.line_width.min(MAX_LINE_WIDTH)
        }
    } else {
        0.0
    };
    let d = format!("{}h{}", path_start(trace), js_string(legend.itemwidth));
    // Drawing.lineGroupStyle: fill none, Color.stroke, Drawing.dashLine
    let dash = dash_style(&trace.line_dash, lw);
    let mut style = Style::new().fill_none().stroke(&trace.line_color);
    if !dash.is_empty() {
        style = style.dasharray(&dash);
    }
    let style = style.stroke_width(lw);
    Some(Node::Group(Group::new(
        "legendlines",
        vec![Node::Path(Path {
            transform_last: false,
            class: "js-line".into(),
            d,
            translate: None,
            style: style.build(),
        })],
    )))
}

/// Port of `stylePoints` (src/components/legend/style.js) with
/// `Drawing.singlePointStyle` (src/components/drawing/index.js) for a
/// scatter trace with markers: the `<path class="scatterpts">` of the
/// swatch, with plotly.js's size, opacity and line-width bounds.
fn swatch_marker(trace: &Scatter, legend: &Legend) -> Option<Node> {
    if !trace.mode.markers {
        return None;
    }
    let constant = legend.itemsizing_constant;
    // dEdit.mo = boundVal('marker.opacity', Lib.mean, [0.2, 1])
    let mo = bound_val(
        per_point_mean(&trace.marker_opacity),
        Some((0.2, 1.0)),
        None,
        constant,
    );
    // dEdit.mlw = boundVal('marker.line.width', Lib.mean, [0, 5], CST_MARKER_LINE_WIDTH)
    let mlw = bound_val(
        per_point_mean(&trace.marker_line_width),
        Some((0.0, 5.0)),
        Some(CST_MARKER_LINE_WIDTH),
        constant,
    );
    // ms = boundVal('marker.size', Lib.mean, [2, 16], CST_MARKER_SIZE)
    let size_in = match &trace.marker_size {
        MarkerSize::Scalar(s) => *s,
        MarkerSize::Array(a) => js_mean(a),
    };
    let ms = bound_val(size_in, Some((2.0, 16.0)), Some(CST_MARKER_SIZE), constant);
    // tMod.marker.size = ms is a number, so `ms2mrc` is the plain
    // `(marker.size || 6) / 2` of makePointStyleFns.
    let r = (if ms == 0.0 || ms.is_nan() { 6.0 } else { ms }) / 2.0;
    // lineWidth = (d.mlw + 1 || ...) - 1 || 0
    let line_width = {
        let a = mlw + 1.0;
        let v = if a != 0.0 && !a.is_nan() {
            a - 1.0
        } else {
            0.0
        };
        if v.is_nan() {
            0.0
        } else {
            v
        }
    };
    // dEdit.mc, dEdit.mx and dEdit.mlc = boundVal(attr, pickFirst); then
    // `d.mx || marker.symbol` as for point 0.
    let look = PointLook {
        symbol: trace.point_symbol(0),
        opacity: mo,
        line_width,
        line_color: trace
            .legend_marker_line_color
            .as_deref()
            .unwrap_or_else(|| trace.marker_line_color.first()),
        fill: trace
            .legend_marker_color
            .as_deref()
            .unwrap_or_else(|| trace.marker_color.first()),
    };
    // centerTransform = strTranslate((itemWidth + itemGap * 2) / 2, 0)
    let center = (legend.itemwidth + ITEM_GAP * 2.0) / 2.0;
    Some(Node::Path(Path {
        transform_last: false,
        class: "scatterpts".into(),
        d: make_point_path(look.symbol, r),
        translate: translate(center, 0.0),
        style: single_point_style(&look),
    }))
}

/// The `<g class="layers">` of one item: `style` (src/components/legend/style.js)
/// for a scatter trace.
fn swatch(trace: &Scatter, legend: &Legend, item: &LegendItem) -> Node {
    let mut layers = layers_group(trace.opacity, legend, item);
    let fill = Node::Group(Group::new("legendfill", swatch_fill(trace, legend)));
    let lines = swatch_line(trace, legend)
        .unwrap_or_else(|| Node::Group(Group::new("legendlines", Vec::new())));
    let points: Vec<Node> = swatch_marker(trace, legend).into_iter().collect();
    let symbols = Node::Group(Group::new(
        "legendsymbols",
        vec![Node::Group(Group::new("legendpoints", points))],
    ));
    layers.children = vec![fill, lines, symbols];
    Node::Group(layers)
}

/// The `g.layers` of a legend item with the trace opacity and the
/// `valign` shift, before its children.
fn layers_group(opacity: Option<f64>, legend: &Legend, item: &LegendItem) -> Group {
    let mut layers = Group::new("layers", Vec::new());
    layers.style = Style::new().opacity_opt(opacity).build();
    // valign: 'middle' with no indentation draws the swatch on the text's
    // centre line; 'top' / 'bottom' move it.
    if !((legend.valign == "middle" && INDENTATION == 0.0)
        || item.line_height == 0.0
        || item.height == 0.0)
    {
        let factor = match legend.valign.as_str() {
            "top" => 1.0,
            "bottom" => -1.0,
            _ => f64::NAN,
        };
        let mut dy = factor * (0.5 * (item.line_height - item.height + 3.0));
        if dy.is_nan() {
            dy = 0.0;
        }
        layers.translate = translate(INDENTATION, dy);
    }
    layers
}

/// The layers group of a bar trace's legend item: empty fill and line
/// groups, and the square in `legendpoints` (`styleBars`).
fn bar_swatch(trace: &Bar, legend: &Legend, item: &LegendItem) -> Node {
    let mut layers = layers_group(Some(trace.opacity), legend, item);
    let center = (legend.itemwidth + ITEM_GAP * 2.0) / 2.0;
    let points = vec![crate::native::bar::legend_swatch(
        trace,
        legend,
        center,
        CST_MARKER_LINE_WIDTH,
    )];
    layers.children = vec![
        Node::Group(Group::new("legendfill", Vec::new())),
        Node::Group(Group::new("legendlines", Vec::new())),
        Node::Group(Group::new(
            "legendsymbols",
            vec![Node::Group(Group::new("legendpoints", points))],
        )),
    ];
    Node::Group(layers)
}

/// The layers group of a box trace's legend item: empty fill and line
/// groups, and the swatch of `styleBoxes` in `legendpoints`.
fn box_swatch(trace: &BoxTrace, legend: &Legend, item: &LegendItem) -> Node {
    let mut layers = layers_group(Some(trace.opacity), legend, item);
    let center = (legend.itemwidth + ITEM_GAP * 2.0) / 2.0;
    let points = vec![crate::native::boxes::legend_swatch(
        trace,
        legend,
        center,
        CST_MARKER_LINE_WIDTH,
    )];
    layers.children = vec![
        Node::Group(Group::new("legendfill", Vec::new())),
        Node::Group(Group::new("legendlines", Vec::new())),
        Node::Group(Group::new(
            "legendsymbols",
            vec![Node::Group(Group::new("legendpoints", points))],
        )),
    ];
    Node::Group(layers)
}

/// Draws the legend: the `<g class="legend">` group in figure coordinates,
/// and the clip paths it uses.
///
/// Port of `drawOne` (src/components/legend/draw.js) with `drawTexts`,
/// `setupTraceToggle` (the transparent click rectangles plotly.js draws even
/// in static plots) and `style` (src/components/legend/style.js), on the
/// no-scrollbar branch.
pub fn draw(legend: &Legend, ll: &LegendLayout, ctx: PlotCtx, size: &Size) -> (Node, Vec<Clip>) {
    let fig = ctx.fig;
    if ll.is_empty() {
        // draw.js removes the legend group; an empty group paints nothing.
        return (Node::Group(Group::new("legend", Vec::new())), Vec::new());
    }
    let bw = legend.borderwidth;
    let (lx, ly) = position(legend, ll, fig, size);
    let height = ll.eff_height;
    let clip_id = ll.clip_id();

    let bg = Node::Rect(Rect {
        class: "bg".into(),
        x: bw / 2.0,
        y: bw / 2.0,
        width: ll.width - bw,
        height: height - bw,
        crisp: true,
        style: Style::new()
            .stroke(&legend.bordercolor)
            .fill(&legend.bgcolor)
            .stroke_width(bw)
            .build(),
    });
    let clip = Clip {
        id: clip_id.clone(),
        x: bw,
        y: bw,
        width: ll.width - 2.0 * bw,
        height: height - 2.0 * bw,
    };

    let mut scrollbox = Group::new("scrollbox", Vec::new());
    scrollbox.clip = Some(clip_id);

    if !legend.title_text.is_empty() {
        let any_visible = fig.traces.iter().any(|t| t.visible() == Visible::Yes);
        let text = Node::Text(Text {
            class: "legendtitletext".into(),
            x: ll.title_x,
            y: ll.title_y,
            anchor: "start",
            dy: None,
            transform: None,
            font: legend.title_font.clone(),
            fill: legend.title_font.color.clone(),
            text: rich::admitted(&legend.title_text),
        });
        if any_visible {
            scrollbox.children.push(text);
        } else {
            // titleEl.style('opacity', 0.5): the draw tree has no opacity
            // on <text>, so a group carries it.
            let mut g = Group::new("", vec![text]);
            g.style = Style::new().opacity(0.5).build();
            scrollbox.children.push(Node::Group(g));
        }
    }

    for gi in 0..ll.groups {
        let mut group = Group::new("groups", Vec::new());
        group.translate = ll.group_translates.get(gi).copied().flatten();
        for item in ll.items.iter().filter(|it| it.group == gi) {
            let trace = &fig.traces[item.trace];
            let mut g = Group::new("traces", Vec::new());
            g.translate = translate(item.x, item.y);
            let opacity = if trace.visible() == Visible::LegendOnly {
                0.5
            } else {
                1.0
            };
            g.style = Style::new().opacity(opacity).build();
            g.children.push(Node::Text(Text {
                class: "legendtext".into(),
                x: item.text_x,
                y: item.text_y,
                anchor: "start",
                dy: None,
                transform: None,
                font: legend.font.clone(),
                fill: legend.font.color.clone(),
                text: rich::admitted(&item.name),
            }));
            g.children.push(match trace {
                Trace::Scatter(s) => swatch(s, legend, item),
                Trace::Bar(b) => bar_swatch(b, legend, item),
                Trace::Histogram(h) => bar_swatch(&h.bar, legend, item),
                Trace::Box(b) => box_swatch(b, legend, item),
            });
            // traceToggle: setRect(0, -h / 2, w, h)
            let w = item.toggle_width;
            g.children.push(Node::Rect(Rect {
                class: "legendtoggle".into(),
                x: 0.0,
                y: -item.height / 2.0,
                width: w,
                height: item.height,
                crisp: false,
                style: Style::new().fill("rgba(0,0,0,0)").build(),
            }));
            group.children.push(Node::Group(g));
        }
        scrollbox.children.push(Node::Group(group));
    }

    let mut root = Group::new("legend", vec![bg, Node::Group(scrollbox)]);
    root.translate = translate(lx, ly);
    (Node::Group(root), vec![clip])
}

#[cfg(test)]
mod tests {
    //! The native legend against plotly.js: every figure in
    //! `tests/figures/native` and `tests/data/legend/figures` goes through
    //! the defaults pass, then [`measure`] / [`push`] / [`draw`] with the
    //! `_size` plotly.js ended with, and the result is compared with the
    //! inspect dump (`tests/goldens`, `tests/data/legend/goldens`) and with
    //! the legend part of plotly.js's SVG (`tests/data/legend/svg`).

    use std::path::PathBuf;
    use std::sync::Arc;

    use serde_json::Value;

    use super::*;
    use crate::fonts::{FontConfig, Fonts};
    use crate::native::calc::calc_figure;
    use crate::native::draw::{Defs, Document};
    use crate::native::jsnum::js_round;
    use crate::native::supply_defaults as supply;
    use crate::native::svg;

    fn tests_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
    }

    fn load(p: &PathBuf) -> Value {
        let s = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        serde_json::from_str(&s).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }

    fn names_in(dir: &PathBuf) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .filter_map(|e| {
                let p = e.ok()?.path();
                if p.extension()? != "json" {
                    return None;
                }
                Some(p.file_stem()?.to_string_lossy().into_owned())
            })
            .collect();
        names.sort();
        names
    }

    /// `(name, figure, golden)` for every fixture.
    fn fixtures() -> Vec<(String, PathBuf, PathBuf)> {
        let t = tests_dir();
        let mut out = Vec::new();
        let native = t.join("figures/native");
        for n in names_in(&native) {
            out.push((
                n.clone(),
                native.join(format!("{n}.json")),
                t.join(format!("goldens/{n}.json")),
            ));
        }
        let extra = t.join("data/legend/figures");
        for n in names_in(&extra) {
            out.push((
                n.clone(),
                extra.join(format!("{n}.json")),
                t.join(format!("data/legend/goldens/{n}.json")),
            ));
        }
        out
    }

    /// Fixtures the defaults pass turns away, with the reason.
    const EXPECTED_INELIGIBLE: &[(&str, &str)] = &[
        // every trace 'legendonly': plotly.js draws an empty plot area
        ("all_legendonly", reason::NO_VISIBLE_DATA),
    ];

    fn measurer() -> Measurer {
        Measurer::new(Arc::new(Fonts::new(FontConfig::default())))
    }

    fn golden_size(g: &Value) -> Size {
        let s = &g["figure"]["_size"];
        let f = |k: &str| s[k].as_f64().unwrap();
        Size {
            l: f("l"),
            r: f("r"),
            t: f("t"),
            b: f("b"),
            w: f("w"),
            h: f("h"),
            p: f("p"),
        }
    }

    fn js_translate(t: Option<(f64, f64)>) -> Value {
        match t {
            Some((x, y)) => Value::from(format!("translate({},{})", js_string(x), js_string(y))),
            None => Value::Null,
        }
    }

    /// Numbers compare as numbers.
    fn same(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
            // plotly.js writes no transform as "" or leaves it out
            (Value::Null, Value::String(s)) | (Value::String(s), Value::Null) => s.is_empty(),
            _ => a == b,
        }
    }

    /// Port of `Plots.autoMargin` + `Plots.doAutoMargin`
    /// (src/plots/plots.js) for the base margins and one push, as the
    /// caller's layout loop will run them; used to check [`push`].
    fn do_auto_margin(fig: &FullFigure, o: Option<Push>) -> Size {
        let width = fig.width;
        let height = fig.height;
        let margin = fig.margin;
        let min_final_width = constrain(width - margin.l - margin.r, 2.0, fig.minreducedwidth);
        let min_final_height = constrain(height - margin.t - margin.b, 2.0, fig.minreducedheight);
        let max_space_w = (width - min_final_width).max(0.0);
        let max_space_h = (height - min_final_height).max(0.0);
        // (val, size) per side
        let mut pushes: Vec<[(f64, f64); 4]> = vec![[
            (0.0, margin.l),
            (1.0, margin.r),
            (1.0, margin.t),
            (0.0, margin.b),
        ]];
        if let Some(mut o) = o {
            let pad = 12.0_f64
                .min(margin.l)
                .min(margin.r)
                .min(margin.t)
                .min(margin.b);
            if max_space_w != 0.0 {
                let rw = (o.l + o.r) / max_space_w;
                if rw > 1.0 {
                    o.l /= rw;
                    o.r /= rw;
                }
            }
            if max_space_h != 0.0 {
                let rh = (o.t + o.b) / max_space_h;
                if rh > 1.0 {
                    o.t /= rh;
                    o.b /= rh;
                }
            }
            pushes.push([
                (o.x, o.l + pad),
                (o.x, o.r + pad),
                (o.y, o.t + pad),
                (o.y, o.b + pad),
            ]);
        }
        let (mut ml, mut mr, mut mt, mut mb) = (margin.l, margin.r, margin.t, margin.b);
        for p1 in &pushes {
            let (fl, pl) = p1[0];
            let (fb, pb) = p1[3];
            for p2 in &pushes {
                let (fr, pr) = p2[1];
                if fr > fl {
                    let new_l = (pl * fr + (pr - width) * fl) / (fr - fl);
                    let new_r = (pr * (1.0 - fl) + (pl - width) * (1.0 - fr)) / (fr - fl);
                    if new_l + new_r > ml + mr {
                        ml = new_l;
                        mr = new_r;
                    }
                }
                let (ft, pt) = p2[2];
                if ft > fb {
                    let new_b = (pb * ft + (pt - height) * fb) / (ft - fb);
                    let new_t = (pt * (1.0 - fb) + (pb - height) * (1.0 - ft)) / (ft - fb);
                    if new_b + new_t > mb + mt {
                        mb = new_b;
                        mt = new_t;
                    }
                }
            }
        }
        if max_space_w != 0.0 {
            let rw = (ml + mr) / max_space_w;
            if rw > 1.0 {
                ml /= rw;
                mr /= rw;
            }
        }
        if max_space_h != 0.0 {
            let rh = (mb + mt) / max_space_h;
            if rh > 1.0 {
                mb /= rh;
                mt /= rh;
            }
        }
        let l = js_round(ml);
        let r = js_round(mr);
        let t = js_round(mt);
        let b = js_round(mb);
        Size {
            l,
            r,
            t,
            b,
            w: js_round(width) - l - r,
            h: js_round(height) - t - b,
            p: js_round(fig.margin.pad),
        }
    }

    /// Counts of exact matches per check.
    #[derive(Default)]
    struct Tally {
        checks: Vec<(&'static str, usize, usize)>,
        mismatches: Vec<String>,
    }

    impl Tally {
        fn check(
            &mut self,
            what: &'static str,
            name: &str,
            path: &str,
            native: Value,
            golden: Value,
        ) {
            let ok = same(&native, &golden);
            match self.checks.iter_mut().find(|c| c.0 == what) {
                Some(c) => {
                    c.1 += ok as usize;
                    c.2 += 1;
                }
                None => self.checks.push((what, ok as usize, 1)),
            }
            if !ok {
                self.mismatches.push(format!(
                    "{name}: {path}: native {native} != plotly.js {golden}"
                ));
            }
        }

        fn report(&self) -> String {
            self.checks
                .iter()
                .map(|(w, k, n)| format!("{w}: {k}/{n}"))
                .collect::<Vec<_>>()
                .join(", ")
        }
    }

    /// The `<g class="traces">` groups of a drawn legend, in order.
    fn drawn_items(node: &Node) -> Vec<&Group> {
        fn walk<'a>(n: &'a Node, out: &mut Vec<&'a Group>) {
            if let Node::Group(g) = n {
                if g.class == "traces" {
                    out.push(g);
                    return;
                }
                for c in &g.children {
                    walk(c, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(node, &mut out);
        out
    }

    // ---- a minimal reader for plotly.js's legend SVG --------------------

    /// One start tag (or text content, as tag `#text`) with its attributes.
    #[derive(Debug)]
    struct Tag {
        name: String,
        attrs: Vec<(String, String)>,
    }

    impl Tag {
        fn get(&self, k: &str) -> Option<&str> {
            self.attrs
                .iter()
                .find(|(a, _)| a == k)
                .map(|(_, v)| v.as_str())
        }
    }

    fn unescape(s: &str) -> String {
        s.replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
    }

    /// Start tags and text nodes in document order.
    fn tags(svg: &str) -> Vec<Tag> {
        let mut out = Vec::new();
        let mut rest = svg;
        while let Some(i) = rest.find('<') {
            let text = &rest[..i];
            if !text.trim().is_empty() {
                out.push(Tag {
                    name: "#text".into(),
                    attrs: vec![("".into(), unescape(text))],
                });
            }
            rest = &rest[i + 1..];
            let end = rest.find('>').expect("unclosed tag");
            let body = &rest[..end];
            rest = &rest[end + 1..];
            if body.starts_with('/') {
                continue;
            }
            let body = body.trim_end_matches('/');
            let (name, mut a) = match body.find(' ') {
                Some(k) => (&body[..k], &body[k + 1..]),
                None => (body, ""),
            };
            let mut attrs = Vec::new();
            loop {
                a = a.trim_start();
                let Some(eq) = a.find("=\"") else { break };
                let key = a[..eq].to_string();
                let after = &a[eq + 2..];
                let close = after.find('"').expect("unclosed attribute");
                attrs.push((key, unescape(&after[..close])));
                a = &after[close + 1..];
            }
            out.push(Tag {
                name: name.to_string(),
                attrs,
            });
        }
        out
    }

    /// `font-family: ...;` with the quotes removed from every name.
    fn normalize_family(style: &str) -> String {
        let Some(i) = style.find("font-family: ") else {
            return style.to_string();
        };
        let start = i + "font-family: ".len();
        let end = start + style[start..].find(';').unwrap_or(style.len() - start);
        let fam = style[start..end].replace(['\'', '"'], "");
        format!("{}{}{}", &style[..start], fam, &style[end..])
    }

    /// The elements both writers produce, reduced to the attributes that
    /// change the image, as comparable lines.
    fn comparable(svg: &str) -> Vec<String> {
        let mut out = Vec::new();
        for t in tags(svg) {
            let class = t.get("class").unwrap_or("");
            let keep: &[&str] = match t.name.as_str() {
                "#text" => &[""],
                "g" if class.is_empty() => continue,
                "g" => &["class", "transform", "clip-path", "style"],
                "path" => &["class", "transform", "d", "style"],
                "rect" if class == "scrollbar" => continue,
                "rect" => &["class", "x", "y", "width", "height", "style"],
                "text" => &["class", "text-anchor", "x", "y", "transform", "style"],
                _ => continue,
            };
            let mut line = t.name.clone();
            for k in keep {
                let mut v = t.get(k).unwrap_or("").to_string();
                // plotly.js writes the title text's opacity on the <text>;
                // the draw tree puts it on a group around it.
                if t.name == "text" && *k == "style" {
                    for o in [" opacity: 1;", " opacity: 0.5;"] {
                        v = v.replace(o, "");
                    }
                    // svg.rs writes the family list as given; the shim
                    // quotes names that are not identifiers (see the
                    // report on svg.rs `css_family`).
                    v = normalize_family(&v);
                    // ... and puts font-weight / font-style before the
                    // fill, where Drawing.font sets them after it.
                    let mut decls: Vec<&str> = v.split(';').map(str::trim).collect();
                    decls.retain(|d| !d.is_empty());
                    decls.sort_unstable();
                    v = decls.join("; ");
                }
                if !v.is_empty() {
                    line.push_str(&format!(" {k}={v:?}"));
                }
            }
            out.push(line);
        }
        out
    }

    #[test]
    fn legend_matches_plotly() {
        let m = measurer();
        let mut tally = Tally::default();
        let mut not_eligible = Vec::new();
        let mut dump_artifacts = Vec::new();
        let mut checked = 0;
        for (name, fig_path, golden_path) in fixtures() {
            let figure = load(&fig_path);
            let golden = load(&golden_path);
            let gf = &golden["figure"];
            let w = gf["width"].as_f64().unwrap();
            let h = gf["height"].as_f64().unwrap();
            let expected = EXPECTED_INELIGIBLE.iter().find(|(n, _)| *n == name);
            let fig = match (supply(&figure, w, h), expected) {
                (Ok(f), None) => f,
                (Err(e), Some((_, code))) => {
                    tally.check(
                        "defaults gate",
                        &name,
                        "reason",
                        e.reason.into(),
                        (*code).into(),
                    );
                    continue;
                }
                (Ok(_), Some(_)) => {
                    tally
                        .mismatches
                        .push(format!("{name}: expected not eligible"));
                    continue;
                }
                (Err(e), None) => {
                    tally
                        .mismatches
                        .push(format!("{name}: defaults not eligible: {e:?}"));
                    continue;
                }
            };
            let gl = &golden["legend"];
            let drawn = &gl["drawn"];
            let legend = match (&fig.legend, fig.showlegend) {
                (Some(l), true) => l,
                _ => {
                    tally.check(
                        "no legend",
                        &name,
                        "legend.drawn",
                        Value::Null,
                        drawn.clone(),
                    );
                    continue;
                }
            };
            let size = golden_size(&golden);
            // the point and swatch colours of a colour scale (phase 4, D4),
            // as `plot::layout_figure` resolves them before calc
            let fig = crate::native::components::colorscale::with_colors(fig.clone());
            let out = calc_figure(&fig);
            let ctx = PlotCtx {
                fig: &fig,
                calcs: &out.calcs,
                state: &out.state,
                m: &m,
            };
            let mut ll = match measure(legend, ctx, &size) {
                Ok(ll) => ll,
                Err(e) => {
                    // plotly.js (staticPlot) cuts such a legend at _effHeight.
                    let gh = gl["_height"].as_f64().unwrap_or(f64::NAN);
                    let taller = gh > size.h.max(30.0);
                    tally.check(
                        "not eligible when taller",
                        &name,
                        "_height > _maxHeight",
                        Value::from(true),
                        Value::from(taller),
                    );
                    not_eligible.push(format!("{name} ({})", e.detail));
                    continue;
                }
            };
            if ll.is_empty() {
                tally.check(
                    "no legend",
                    &name,
                    "legend.drawn",
                    Value::Null,
                    drawn.clone(),
                );
                continue;
            }
            checked += 1;
            tally.check(
                "_width",
                &name,
                "_width",
                ll.width.into(),
                gl["_width"].clone(),
            );
            tally.check(
                "_height",
                &name,
                "_height",
                ll.height.into(),
                gl["_height"].clone(),
            );
            tally.check(
                "_effHeight",
                &name,
                "_effHeight",
                ll.eff_height.into(),
                gl["_effHeight"].clone(),
            );

            // push: plotly.js's final _size from the base margins and the
            // legend push (a figure whose colour bars or figure title push
            // too is checked by native_diff and the hashes instead)
            let p = push(legend, &ll, &fig, &size);
            let solved = do_auto_margin(&fig, p);
            let only_pusher = golden.get("colorbars").is_none() && !fig.title.automargin;
            for (k, v) in [
                ("l", solved.l),
                ("r", solved.r),
                ("t", solved.t),
                ("b", solved.b),
                ("w", solved.w),
                ("h", solved.h),
            ] {
                if !only_pusher {
                    break;
                }
                tally.check(
                    "_size from push",
                    &name,
                    &format!("_size.{k}"),
                    v.into(),
                    gf["_size"][k].clone(),
                );
            }

            // draw, with plotly.js's clip id
            let svg_path = tests_dir().join(format!("data/legend/svg/{name}.svg"));
            let plotly_svg = std::fs::read_to_string(&svg_path).ok();
            if let Some(s) = &plotly_svg {
                if let Some(i) = s.find("<clipPath id=\"legend") {
                    let rest = &s[i + "<clipPath id=\"legend".len()..];
                    ll.uid = rest[..rest.find('"').unwrap()].to_string();
                }
            }
            let (node, clips) = draw(legend, &ll, ctx, &size);
            let Node::Group(root) = &node else {
                panic!("legend is not a group")
            };
            tally.check(
                "group transform",
                &name,
                "drawn.transform",
                js_translate(root.translate),
                drawn["transform"].clone(),
            );
            let bg = root.children.iter().find_map(|c| match c {
                Node::Rect(r) if r.class == "bg" => Some(r),
                _ => None,
            });
            let bg = bg.expect("bg rect");
            for (k, v) in [
                ("x", bg.x),
                ("y", bg.y),
                ("width", bg.width),
                ("height", bg.height),
            ] {
                tally.check(
                    "bg rect",
                    &name,
                    &format!("bg.{k}"),
                    v.into(),
                    drawn["bg"][k].clone(),
                );
            }
            let gitems = drawn["items"].as_array().cloned().unwrap_or_default();
            // The item text positions as plotly.js wrote them in the SVG:
            // the inspect dump reads them back through QuickJS's
            // `Number(attr)`, which can lose the last digit
            // (3.7049999999999996 comes back as 3.705).
            let svg_text_xy: Vec<(String, String)> = plotly_svg
                .as_deref()
                .map(|s| {
                    tags(s)
                        .into_iter()
                        .filter(|t| t.name == "text" && t.get("class") == Some("legendtext"))
                        .map(|t| {
                            (
                                t.get("x").unwrap_or("").to_string(),
                                t.get("y").unwrap_or("").to_string(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            let items = drawn_items(&node);
            tally.check(
                "item count",
                &name,
                "items.len",
                items.len().into(),
                gitems.len().into(),
            );
            for (i, (g, gi)) in items.iter().zip(&gitems).enumerate() {
                tally.check(
                    "item transform",
                    &name,
                    &format!("items[{i}].transform"),
                    js_translate(g.translate),
                    gi["transform"].clone(),
                );
                let Some(Node::Text(t)) = g.children.first() else {
                    panic!("item without text")
                };
                let mut gt = gi["text"].clone();
                if let Some((sx, sy)) = svg_text_xy.get(i) {
                    for (k, sv, nv) in [("x", sx, t.x), ("y", sy, t.y)] {
                        let gv = gt[k].as_f64().unwrap_or(f64::NAN);
                        if gv != nv && *sv == js_string(nv) {
                            dump_artifacts
                                .push(format!("{name}: items[{i}].text.{k}: dump {gv}, SVG {sv}"));
                            gt[k] = Value::from(nv);
                        }
                    }
                }
                for (k, v) in [
                    ("x", Value::from(t.x)),
                    ("y", Value::from(t.y)),
                    ("anchor", Value::from(t.anchor)),
                    ("text", Value::from(t.text.text_content())),
                    ("dy", Value::Null),
                    ("transform", Value::Null),
                ] {
                    tally.check(
                        "item text",
                        &name,
                        &format!("items[{i}].text.{k}"),
                        v,
                        gt[k].clone(),
                    );
                }
            }

            // the SVG the draw tree writes against plotly.js's
            if let Some(s) = plotly_svg {
                let doc = Document {
                    width: fig.width,
                    height: fig.height,
                    paper_bgcolor: fig.paper_bgcolor.clone(),
                    defs: Defs {
                        clips,
                        gradients: Vec::new(),
                    },
                    children: vec![node.clone()],
                };
                let ours = svg::write(&doc);
                let a = comparable(&ours[ours.find("<g class=\"legend\"").unwrap()..]);
                let b = comparable(&s[s.find("<g class=\"legend\"").unwrap()..]);
                let n = a.len().max(b.len());
                for i in 0..n {
                    let x = a.get(i).cloned().unwrap_or_default();
                    let y = b.get(i).cloned().unwrap_or_default();
                    tally.check(
                        "svg element",
                        &name,
                        &format!("svg[{i}]"),
                        x.into(),
                        y.into(),
                    );
                }
                let clip_line = |s: &str| {
                    let i = s.find("<clipPath id=\"legend").unwrap();
                    let t = &s[i..];
                    let r = &t[t.find("<rect").unwrap()..];
                    let tag = &tags(&r[..r.find("/>").unwrap() + 2])[0];
                    ["x", "y", "width", "height"]
                        .iter()
                        .map(|k| tag.get(k).unwrap_or("").to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                };
                tally.check(
                    "clip rect",
                    &name,
                    "clipPath",
                    clip_line(&ours).into(),
                    clip_line(&s).into(),
                );
            }
        }
        println!(
            "legend checks over {checked} drawn legends: {}",
            tally.report()
        );
        println!("not eligible: {}", not_eligible.join(", "));
        println!(
            "text positions taken from the SVG (inspect dump lost digits): {}",
            dump_artifacts.join("; ")
        );
        assert!(
            tally.mismatches.is_empty(),
            "{} mismatches ({}):\n{}",
            tally.mismatches.len(),
            tally.report(),
            tally.mismatches.join("\n")
        );
    }

    #[test]
    fn no_entries_no_legend() {
        let fig = serde_json::json!({
            "data": [{"y": [1, 2], "showlegend": false}, {"y": [2, 1], "showlegend": false}],
            "layout": {"showlegend": true}
        });
        let f = supply(&fig, 700.0, 500.0).expect("eligible");
        let legend = f.legend.as_ref().expect("legend shown");
        let size = Size {
            l: 80.0,
            r: 80.0,
            t: 100.0,
            b: 80.0,
            w: 540.0,
            h: 320.0,
            p: 0.0,
        };
        let out = calc_figure(&f);
        let m = measurer();
        let ctx = PlotCtx {
            fig: &f,
            calcs: &out.calcs,
            state: &out.state,
            m: &m,
        };
        let ll = measure(legend, ctx, &size).expect("measure");
        assert!(ll.is_empty());
        assert_eq!(push(legend, &ll, &f, &size), None);
    }

    #[test]
    fn helpers_match_plotly() {
        assert_eq!(dash_style("solid", 2.0), "");
        assert_eq!(dash_style("dot", 0.0), "3px,3px");
        assert_eq!(dash_style("dashdot", 10.0), "30px,10px,10px,10px");
        assert_eq!(dash_style("longdashdot", 1.0), "15px,6px,3px,6px");
        assert_eq!(dash_style("4px,2px", 3.0), "4px,2px");
        assert!(js_mean(&[None]).is_nan());
        assert_eq!(js_mean(&[Some(10.0), None, Some(40.0)]), 25.0);
        assert_eq!(constrain(5.0, 0.0, 3.0), 3.0);
        assert_eq!(constrain(-1.0, 0.0, 3.0), 0.0);
    }
}
