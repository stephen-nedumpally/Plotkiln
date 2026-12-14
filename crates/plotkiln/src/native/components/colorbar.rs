//! The colour bar component (src/components/colorbar): the settings the
//! defaults pass fills in (colorbar/defaults.js, in `defaults/colorscale.rs`)
//! and `draw` (colorbar/draw.js): a margin pusher drawn after the legend,
//! with a gradient fill, the ticks and labels of a hidden linear axis, a
//! title, a background box and an outline.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.

use std::f64::consts::PI;

use crate::native::axes::{
    bbox_intersect, clip_end, crisp_round, group_bbox, str_translate, transform_matrix,
    translate_attr, LabelAxis, LabelBox, LabelFns, Op, RawBox,
};
use crate::native::color;
use crate::native::components::colorscale::{
    containers, stop_offset, FigureScales, Resolved, ScaleSource, Scaled,
};
use crate::native::convert::l2p;
use crate::native::deadline;
use crate::native::draw::{
    num, GradientStop, Group, LinearGradient, Node, Path, Rect, Style, Text,
};
use crate::native::geom::{AxisGeom, Push, Size};
use crate::native::jsnum::{js_round, math_max, math_min};
use crate::native::margins::Opts;
use crate::native::model::{AxisType, Font, FullFigure, TickSide, Visible};
use crate::native::reason;
use crate::native::rich::{self, Rich};
use crate::native::tags::Tag;
use crate::native::text::{Measurer, LINE_SPACING};
use crate::native::ticks::{calc_ticks, TickFormat, TickMode, TickSpec};
use crate::native::{Failure, NotEligible};

/// JavaScript truthiness of a number.
fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

/// `marker.colorbar` or `layout.coloraxis*.colorbar` after the defaults
/// pass (with `xref` and `yref` `'paper'`; the gate refuses `'container'`).
#[derive(Clone, Debug, PartialEq)]
pub struct ColorBar {
    /// `orientation: 'v'`.
    pub vertical: bool,
    /// `thickness`.
    pub thickness: f64,
    /// `thicknessmode: 'fraction'` (else `'pixels'`).
    pub thickness_fraction: bool,
    /// `len`.
    pub len: f64,
    /// `lenmode: 'fraction'` (else `'pixels'`).
    pub len_fraction: bool,
    /// `x` (paper fraction).
    pub x: f64,
    /// `y` (paper fraction).
    pub y: f64,
    /// `xanchor`: `left`, `center` or `right`.
    pub xanchor: String,
    /// `yanchor`: `top`, `middle` or `bottom`.
    pub yanchor: String,
    /// `xpad`.
    pub xpad: f64,
    /// `ypad`.
    pub ypad: f64,
    /// `outlinecolor`.
    pub outlinecolor: String,
    /// `outlinewidth`.
    pub outlinewidth: f64,
    /// `bordercolor`.
    pub bordercolor: String,
    /// `borderwidth`.
    pub borderwidth: f64,
    /// `bgcolor`.
    pub bgcolor: String,
    /// `tickmode`.
    pub tickmode: TickMode,
    /// `nticks`.
    pub nticks: u32,
    /// `tick0`.
    pub tick0: f64,
    /// `dtick`.
    pub dtick: f64,
    /// `tickvals` (array mode).
    pub tickvals: Vec<f64>,
    /// `ticktext` (array mode).
    pub ticktext: Vec<String>,
    /// Label settings (`exponentformat`, prefix, suffix, separators).
    pub format: TickFormat,
    /// `ticks`.
    pub ticks: TickSide,
    /// `ticklen`.
    pub ticklen: f64,
    /// `tickwidth`.
    pub tickwidth: f64,
    /// `tickcolor`.
    pub tickcolor: String,
    /// `showticklabels`.
    pub showticklabels: bool,
    /// `tickfont`.
    pub tickfont: Font,
    /// `tickangle`; `None` for `'auto'`.
    pub tickangle: Option<f64>,
    /// `autotickangles` of the hidden axis (horizontal bars, `tickangle:
    /// 'auto'`; plotly.js coerces it on the x axis it builds).
    pub autotickangles: Vec<f64>,
    /// `ticklabeloverflow`.
    pub ticklabeloverflow: String,
    /// `title.text`, empty when not given (plotly.js's placeholder is not
    /// drawn).
    pub title_text: String,
    /// `title.font`.
    pub title_font: Font,
    /// `title.side`: `top`, `bottom` or `right` (vertical); `right`,
    /// `top` or `bottom` (horizontal).
    pub title_side: String,
}

// ---------------------------------------------------------------------------
// draw
// ---------------------------------------------------------------------------

/// One colour bar to draw (an entry of draw.js `makeColorBarData`): a
/// trace's `marker.colorbar` or a colour axis's, with the scale after calc.
#[derive(Clone, Debug)]
pub(crate) struct BarSpec<'a> {
    /// `opts._id`: `cb<trace index>` (plotly.js uses the trace's `uid`; the
    /// id only names classes and the gradient) or `cb<colour axis id>`.
    pub id: String,
    /// The settings.
    pub cb: &'a ColorBar,
    /// The scale (`_fillgradient`, `_zrange`).
    pub scale: &'a Resolved,
}

/// Port of draw.js `makeColorBarData`: the traces with `visible: true`
/// whose `marker.showscale` is on, in calcdata order, then the colour axes
/// with `showscale`.
pub(crate) fn bars<'a>(fig: &'a FullFigure, scales: &'a FigureScales) -> Vec<BarSpec<'a>> {
    let mut out = Vec::new();
    for (t, res) in fig.traces.iter().zip(&scales.traces) {
        if t.visible() != Visible::Yes {
            continue;
        }
        // the scatter and bar modules' colorbar container is `marker`
        let Some(Scaled {
            source: ScaleSource::Own(o),
            ..
        }) = containers(t)[0]
        else {
            continue;
        };
        if let (true, Some(cb), Some(r)) = (o.showscale, &o.colorbar, &res[0]) {
            out.push(BarSpec {
                id: format!("cb{}", t.index()),
                cb,
                scale: r,
            });
        }
    }
    for (a, r) in fig.color_axes.iter().zip(&scales.axes) {
        if let (true, Some(cb), Some(r)) = (a.opts.showscale, &a.opts.colorbar, r) {
            out.push(BarSpec {
                id: format!("cb{}", a.id),
                cb,
                scale: r,
            });
        }
    }
    out
}

/// What drawing one colour bar gives.
#[derive(Clone, Debug)]
pub(crate) struct BarDrawn {
    /// `g.<id>.colorbar` in the info layer.
    pub node: Node,
    /// The fill's gradient, for `<defs>`.
    pub gradient: LinearGradient,
    /// The margin push (`Plots.autoMargin(gd, opts._id, marginOpts)`).
    pub push: Opts,
    /// How many ticks the bar's axis laid out.
    pub ticks: usize,
}

/// `Lib.constrain`.
fn constrain(v: f64, lo: f64, hi: f64) -> f64 {
    if lo > hi {
        math_max(math_min(v, lo), hi)
    } else {
        math_max(math_min(v, hi), lo)
    }
}

/// `insetDomainStart`: move `domain[0]` toward `domain[1]` by `delta`.
fn inset_start(d: [f64; 2], delta: f64) -> [f64; 2] {
    [math_min(d[0] + delta, d[1]), d[1]]
}

/// `insetDomainEnd`: move `domain[1]` toward `domain[0]` by `delta`.
fn inset_end(d: [f64; 2], delta: f64) -> [f64; 2] {
    [d[0], math_max(d[1] - delta, d[0])]
}

/// `d3.round(x, 2)`.
fn round2(x: f64) -> f64 {
    js_round(x * 100.0) / 100.0
}

/// `alignment.FROM_TL`.
fn from_tl(anchor: &str) -> f64 {
    match anchor {
        "center" | "middle" => 0.5,
        "right" | "bottom" => 1.0,
        _ => 0.0,
    }
}

/// `alignment.FROM_BR`.
fn from_br(anchor: &str) -> f64 {
    match anchor {
        "center" | "middle" => 0.5,
        "left" | "top" => 1.0,
        _ => 0.0,
    }
}

/// A tick label of the colour bar's axis.
struct Label {
    value: f64,
    rich: Rich,
    lines: usize,
    font_size: f64,
    dx: f64,
    dy: f64,
    x: f64,
    y: f64,
    anchor: &'static str,
    transform: String,
    ops: Vec<Op>,
    hidden: bool,
    bbox: LabelBox,
}

/// The colour bar's mock axis (draw.js `mockColorBarAxis`): linear, the
/// scale's range, `showline` on (width 1), on the right of a vertical bar
/// and below a horizontal one.
struct MockAxis<'a> {
    cb: &'a ColorBar,
    letter: char,
    id: String,
    geom: AxisGeom,
}

impl MockAxis<'_> {
    fn side(&self) -> &'static str {
        if self.letter == 'y' {
            "right"
        } else {
            "bottom"
        }
    }

    fn label_axis(&self) -> LabelAxis {
        LabelAxis {
            letter: self.letter,
            side: self.side(),
            ticks: self.cb.ticks,
            ticklen: (self.cb.ticks != TickSide::None).then_some(self.cb.ticklen),
            showticklabels: self.cb.showticklabels,
            showline: true,
            tickfont_size: self.cb.tickfont.size,
            linewidth: Some(1.0),
            tickangle: self.cb.tickangle,
        }
    }

    /// `ax.l2p` (`ax.c2p` on a linear axis).
    fn c2p(&self, v: f64) -> f64 {
        l2p(&self.geom, v)
    }

    /// `makeTransTickFn` / `makeTransTickLabelFn` (outside labels).
    fn trans(&self, v: f64) -> (f64, f64) {
        let p = self.geom.offset + self.c2p(v);
        if self.letter == 'x' {
            (p, 0.0)
        } else {
            (0.0, p)
        }
    }

    fn label_font(&self, size: f64) -> Font {
        Font {
            size,
            ..self.cb.tickfont.clone()
        }
    }

    /// `labelFns.heightFn` for outside labels.
    fn height_fn(&self, a: f64, h: f64) -> f64 {
        if self.letter == 'x' {
            if !(-60.0..=60.0).contains(&a) {
                -0.5 * h
            } else {
                0.0
            }
        } else {
            // side 'right'
            let a = -a;
            if a < -30.0 {
                -h
            } else if a < 30.0 {
                -0.5 * h
            } else {
                0.0
            }
        }
    }

    /// `positionLabels` for one label, then `_adjustTickLabelsOverflow`.
    fn position(
        &self,
        l: &mut Label,
        fns: &LabelFns,
        angle: Option<f64>,
        fig: &FullFigure,
        m: &Measurer,
    ) {
        let fs = l.font_size;
        let font = self.label_font(fs);
        l.anchor = fns.anchor(angle);
        let (tx, ty) = self.trans(l.value);
        let mut transform = str_translate(tx, ty);
        let mut ops = Vec::new();
        if !transform.is_empty() {
            ops.push(Op::Translate(tx, ty));
        }
        if let Some(a) = angle.filter(|a| *a != 0.0 && !a.is_nan()) {
            let cy = fns.y(fs, l.dy) - fs / 2.0;
            let cx = fns.x(fs, l.dx);
            transform.push_str(&format!(" rotate({},{},{})", num(a), num(cx), num(cy)));
            ops.push(Op::Rotate(a, cx, cy));
        }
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
        let bb = &l.bbox;
        l.hidden = self.cb.ticklabeloverflow != "allow"
            && if self.letter == 'x' {
                bb.right > fig.width || bb.left < 0.0
            } else {
                // the mock axis's tickangle is 'auto' (truthy) or a number
                let tickangle_truthy = match self.cb.tickangle {
                    None => true,
                    Some(a) => a != 0.0 && !a.is_nan(),
                };
                bb.bottom > fig.height
                    || bb.top + (if tickangle_truthy { 0.0 } else { fs / 4.0 }) < 0.0
            };
    }
}

/// Port of src/components/colorbar/draw.js `drawColorBar` for a
/// continuous scale (`_fillgradient`), on the plot area `gs` of the
/// current margin pass.
pub(crate) fn draw(
    spec: &BarSpec,
    fig: &FullFigure,
    gs: &Size,
    m: &Measurer,
    tick_budget: usize,
) -> Result<BarDrawn, Failure> {
    let cb = spec.cb;
    let v = cb.vertical;
    let len = cb.len;
    let thickness = cb.thickness;
    let ow = cb.outlinewidth;
    let bw = cb.borderwidth;
    let (xpad, ypad) = (cb.xpad, cb.ypad);
    let opts_x = cb.x;
    let opts_y = if v { cb.y } else { 1.0 - cb.y };
    let title_side = cb.title_side.as_str();
    let zrange = [spec.scale.cmin, spec.scale.cmax];

    let thick_px = js_round(
        thickness
            * if cb.thickness_fraction {
                if v {
                    gs.w
                } else {
                    gs.h
                }
            } else {
                1.0
            },
    );
    let thick_frac = thick_px / if v { gs.w } else { gs.h };
    let len_px = js_round(
        len * if cb.len_fraction {
            if v {
                gs.h
            } else {
                gs.w
            }
        } else {
            1.0
        },
    );
    let len_frac = len_px / if v { gs.h } else { gs.w };
    // xref and yref are 'paper'
    let (pos_w, pos_h) = (gs.w, gs.h);
    let u_px = js_round(if v {
        opts_x * pos_w + xpad
    } else {
        opts_y * pos_h + ypad
    });
    let x_ratio = match cb.xanchor.as_str() {
        "center" => 0.5,
        "right" => 1.0,
        _ => 0.0,
    };
    let y_ratio = match cb.yanchor.as_str() {
        "top" => 1.0,
        "middle" => 0.5,
        _ => 0.0,
    };
    let v_frac = if v {
        opts_y - y_ratio * len_frac
    } else {
        opts_x - x_ratio * len_frac
    };
    let v_px = js_round(if v {
        pos_h * (1.0 - v_frac)
    } else {
        pos_w * v_frac
    });

    let letter = if v { 'y' } else { 'x' };
    let ax_id = format!("{letter}{}", spec.id);
    let position = thick_frac
        + if v {
            opts_x + xpad / gs.w
        } else {
            opts_y + ypad / gs.h
        };
    let top_or_bottom = matches!(title_side, "top" | "bottom");
    let pad_frac = if v { ypad / gs.h } else { xpad / gs.w };
    let mut domain = inset_end(inset_start([v_frac, v_frac + len_frac], pad_frac), pad_frac);
    let build =
        |domain: [f64; 2]| AxisGeom::build(letter, AxisType::Linear, zrange, gs, domain, None);
    let mut ax = MockAxis {
        cb,
        letter,
        id: ax_id.clone(),
        geom: build(domain),
    };
    // `ax.setScale()` throws on a bad scale (phase-4 review, R7)
    ax.geom.check_scale()?;

    // ---- the title (Titles.draw) ----
    let title_font = Font {
        size: round2(cb.title_font.size),
        ..cb.title_font.clone()
    };
    let title_fs = cb.title_font.size;
    let has_title = !cb.title_text.is_empty();
    let title_rich = rich::admitted(&cb.title_text);
    // (x, y, anchor, class, rotate)
    struct TitleEl {
        x: f64,
        y: f64,
        anchor: &'static str,
        class: String,
        rotate: f64,
    }
    let mut title: Option<TitleEl> = None;
    // the translate of g.cbtitle
    let mut title_group: (f64, f64) = (0.0, 0.0);
    let mut title_height = 0.0;
    let mut title_width = 0.0;

    // drawDummyTitle
    let dummy = (v && top_or_bottom) || (!v && !top_or_bottom);
    if dummy && has_title {
        let (x, y) = match title_side {
            "top" => (
                xpad + gs.l + pos_w * opts_x,
                ypad + gs.t + pos_h * (1.0 - v_frac - len_frac) + 3.0 + title_fs * 0.75,
            ),
            "bottom" => (
                xpad + gs.l + pos_w * opts_x,
                ypad + gs.t + pos_h * (1.0 - v_frac) - 3.0 - title_fs * 0.25,
            ),
            // 'right' (the dummy title of a horizontal bar)
            _ => (
                xpad + gs.l + pos_w * v_frac,
                ypad + gs.t + pos_h * opts_y + 3.0 + title_fs * 0.75,
            ),
        };
        title = Some(TitleEl {
            x,
            y,
            anchor: if v { "start" } else { "middle" },
            class: format!("{ax_id}title"),
            rotate: 0.0,
        });
    }

    // ---- drawAxis ----
    if dummy && has_title {
        let mut trans = [-ow / 2.0, ow / 2.0];
        // Drawing.bBox of the <text> (measured at 0, 0)
        let bb = rich_box(
            &title_rich,
            &title_font,
            m,
            0.0,
            0.0,
            if v { "start" } else { "middle" },
            &[],
        );
        title_width = bb.width;
        title_height = bb.height;
        if v {
            if truthy(title_height) {
                title_height += 5.0;
                if title_side == "top" {
                    domain = inset_end(domain, title_height / gs.h);
                    trans[1] *= -1.0;
                } else {
                    domain = inset_start(domain, title_height / gs.h);
                    // one line: (1 - nlines) * lineSize is 0
                }
                title_group = (trans[0], trans[1]);
                ax.geom = build(domain);
                ax.geom.check_scale()?;
            }
        } else if truthy(title_width) {
            if title_side == "right" {
                domain = inset_start(domain, (title_width + title_fs / 2.0) / gs.w);
            }
            title_group = (trans[0], trans[1]);
            ax.geom = build(domain);
            ax.geom.check_scale()?;
        }
    }
    let fills_translate = if v {
        (0.0, js_round(gs.h * (1.0 - domain[1])))
    } else {
        (js_round(gs.w * domain[0]), 0.0)
    };
    let ax_layer_translate = if v {
        (0.0, js_round(-gs.t))
    } else {
        (js_round(-gs.l), 0.0)
    };

    // the fill
    let mut z_bounds = [js_round(ax.c2p(zrange[0])), js_round(ax.c2p(zrange[1]))];
    z_bounds.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut z = [js_round(ax.c2p(zrange[0])), js_round(ax.c2p(zrange[1]))];
    if v {
        // `Lib.constrain(z[1] + (z[1] > z[0]) ? 1 : -1, ...)`: the
        // conditional takes the whole sum.
        let sum = z[1] + if z[1] > z[0] { 1.0 } else { 0.0 };
        let c = if sum != 0.0 && !sum.is_nan() {
            1.0
        } else {
            -1.0
        };
        z[1] = constrain(c, z_bounds[0], z_bounds[1]);
    }
    let (zmin, zmax) = (math_min(z[0], z[1]), math_max(z[0], z[1]));
    let grad_id = format!("g{}-{}", crate::native::plot::LAYOUT_UID, spec.id);
    let (fx, fy, fw, fh) = if v {
        (
            u_px,
            zmin,
            math_max(thick_px, 2.0),
            math_max(zmax - zmin, 2.0),
        )
    } else {
        (
            zmin,
            u_px,
            math_max(zmax - zmin, 2.0),
            math_max(thick_px, 2.0),
        )
    };
    let fill = Node::Rect(Rect {
        class: "cbfill gradient_filled".into(),
        x: fx,
        y: fy,
        width: fw,
        height: fh,
        crisp: false,
        style: Style::new()
            .prop("fill", &format!("url(#{grad_id})"))
            .build(),
    });
    let gradient = gradient(&grad_id, &spec.scale.fill_gradient(), !v);

    // ticks and labels
    let shift = u_px + thick_px + ow / 2.0
        - if cb.ticks == TickSide::Outside {
            1.0
        } else {
            0.0
        };
    let ticks = calc_ticks(&TickSpec {
        axis_letter: letter,
        range: ax.geom.range,
        length: ax.geom.length,
        tickmode: cb.tickmode,
        nticks: cb.nticks,
        tick0: cb.tick0,
        dtick: cb.dtick,
        tickvals: cb.tickvals.clone(),
        ticktext: cb.ticktext.clone(),
        format: cb.format.clone(),
        categories: None,
        tickfont_size: cb.showticklabels.then_some(cb.tickfont.size),
        date: None,
        min_dtick: None,
        log: None,
    })?;
    // one bar at most MAX_COLORBAR_TICKS, and the figure's bars together
    // at most MAX_COLORBAR_TICKS_TOTAL (`tick_budget` is what is left)
    let n_ticks = ticks.ticks.len();
    crate::native::axes::check_tick_count(
        n_ticks,
        crate::native::defaults::MAX_COLORBAR_TICKS,
        &format!("colour bar {}", spec.id),
    )?;
    if n_ticks > tick_budget {
        return Err(Failure::NotEligible(NotEligible::new(
            crate::native::reason::WORK_LIMIT,
            format!(
                "colour bars: more than {} ticks together",
                crate::native::defaults::MAX_COLORBAR_TICKS_TOTAL
            ),
        )));
    }
    let mut ax_children: Vec<Node> = Vec::new();
    let mut ax_box = RawBox::empty();
    if cb.ticks != TickSide::None {
        // getTickSigns(ax)[2]: 1 outside, -1 inside, for both letters here
        let sgn = if cb.ticks == TickSide::Inside {
            -1.0
        } else {
            1.0
        };
        let pad = 0.5;
        let (d, p0, p1) = if v {
            let a = shift + pad * sgn;
            (
                format!("M{},0h{}", num(a), num(cb.ticklen * sgn)),
                (a, 0.0),
                (a + cb.ticklen * sgn, 0.0),
            )
        } else {
            let a = shift + pad * sgn;
            (
                format!("M0,{}v{}", num(a), num(cb.ticklen * sgn)),
                (0.0, a),
                (0.0, a + cb.ticklen * sgn),
            )
        };
        let style = Style::new()
            .stroke(&cb.tickcolor)
            .stroke_width(crisp_round(Some(cb.tickwidth), 1.0))
            .build();
        for t in &ticks.ticks {
            if cb.ticks == TickSide::Inside && !clip_end(&ax.geom, t.value) {
                continue;
            }
            let (tx, ty) = ax.trans(t.value);
            let mut pb = RawBox::empty();
            pb.add_point(p0.0, p0.1);
            pb.add_point(p1.0, p1.1);
            ax_box.add_box(&pb, &transform_matrix(&[Op::Translate(tx, ty)]));
            ax_children.push(Node::Path(Path {
                transform_last: false,
                class: format!("{ax_id}tick ticks crisp"),
                d: d.clone(),
                translate: translate_attr(tx, ty),
                style: style.clone(),
            }));
        }
    }

    let rich_ok = fig.features.contains(Tag::RichText);
    let fns = LabelFns::from_parts(&ax.label_axis(), shift);
    let mut labels: Vec<Label> = Vec::new();
    if cb.showticklabels {
        for t in ticks.ticks.iter().filter(|t| !t.text.is_empty()) {
            let plain =
                matches!(Rich::parse(&t.text), Ok(r) if r.as_plain() == Some(t.text.as_str()));
            if t.text.contains('<') && !plain && !(rich_ok && Rich::parse(&t.text).is_ok()) {
                return Err(Failure::NotEligible(NotEligible::new(
                    reason::TICK_LABEL_STYLE,
                    format!(
                        "colour bar tick label {:?} has markup the gate did not admit",
                        t.text
                    ),
                )));
            }
            let r = rich::admitted(&t.text);
            labels.push(Label {
                value: t.value,
                lines: r.line_count(),
                rich: r,
                font_size: t.font_size,
                dx: t.dx,
                dy: t.dy,
                x: fns.x(t.font_size, t.dx),
                y: fns.y(t.font_size, t.dy),
                anchor: "middle",
                transform: String::new(),
                ops: Vec::new(),
                hidden: false,
                bbox: LabelBox::ZERO,
            });
        }
    }
    // fixLabelOverlaps: autotickangles only on a horizontal bar's labels
    // with tickangle 'auto'
    // each label is measured: the deadline is checked per label (phase-4
    // review, R1)
    for l in labels.iter_mut() {
        deadline::check()?;
        ax.position(l, &fns, cb.tickangle, fig, m);
    }
    if !labels.is_empty() && !cb.autotickangles.is_empty() {
        let mut autoangle = cb.autotickangles[0];
        let mut max_font_size: f64 = 0.0;
        let mut max_lines: f64 = 1.0;
        let mut lbb: Vec<LabelBox> = Vec::with_capacity(labels.len());
        for l in &labels {
            deadline::check()?;
            max_font_size = math_max(max_font_size, l.font_size);
            let x = ax.c2p(l.value);
            let w = if l.hidden {
                0.0
            } else {
                rich_box(
                    &l.rich,
                    &ax.label_font(l.font_size),
                    m,
                    0.0,
                    0.0,
                    l.anchor,
                    &[],
                )
                .width
            };
            max_lines = math_max(max_lines, l.lines as f64);
            lbb.push(LabelBox {
                top: 0.0,
                bottom: 10.0,
                height: 10.0,
                left: x - w / 2.0,
                right: x + w / 2.0 + 2.0,
                width: w + 2.0,
            });
        }
        let n = labels.len();
        let tick_spacing =
            ((labels[n - 1].value - labels[0].value) * ax.geom.m).abs() / (n as f64 - 1.0);
        let adjacent = tick_spacing;
        let opposite = max_font_size * 1.25 * max_lines;
        let hypotenuse = (adjacent.powf(2.0) + opposite.powf(2.0)).sqrt();
        let max_cos = adjacent / hypotenuse;
        let rads: Vec<f64> = cb.autotickangles.iter().map(|d| d * PI / 180.0).collect();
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
        for i in 0..lbb.len().saturating_sub(1) {
            if bbox_intersect(&lbb[i], &lbb[i + 1], 0.0) {
                autoangle = new_angle;
                break;
            }
        }
        if autoangle != 0.0 && !autoangle.is_nan() {
            for l in labels.iter_mut() {
                deadline::check()?;
                ax.position(l, &fns, Some(autoangle), fig, m);
            }
        }
    }
    for l in &labels {
        deadline::check()?;
        let font = ax.label_font(l.font_size);
        if !l.hidden {
            let inner = text_raw_box(&l.rich, &font, m, l.x, l.y, l.anchor);
            ax_box.add_box(&inner, &transform_matrix(&l.ops));
        }
        let children = if l.hidden {
            Vec::new()
        } else {
            vec![Node::Text(Text {
                class: String::new(),
                x: l.x,
                y: l.y,
                anchor: l.anchor,
                dy: None,
                transform: (!l.transform.is_empty()).then(|| l.transform.clone()),
                font,
                fill: cb.tickfont.color.clone(),
                text: l.rich.clone(),
            })]
        };
        ax_children.push(Node::Group(Group::new(format!("{ax_id}tick"), children)));
    }

    // ---- drawCbTitle ----
    let cb_title = (v && !top_or_bottom) || (!v && top_or_bottom);
    if cb_title && has_title {
        let mid = ax.geom.offset + ax.geom.length / 2.0;
        let (x, y) = match title_side {
            "right" => (
                gs.l + pos_w * position
                    + 10.0
                    + title_fs * if cb.showticklabels { 1.0 } else { 0.5 },
                mid,
            ),
            "bottom" => {
                if !cb.showticklabels {
                    // `ax.tickfont` is undefined there and plotly.js throws
                    return Err(Failure::NotEligible(NotEligible::new(
                        reason::COLORBAR,
                        "colour bar with a bottom title and no tick labels",
                    )));
                }
                (
                    mid,
                    gs.t + pos_h * position
                        + 10.0
                        + cb.tickfont.size
                        + if cb.ticks != TickSide::Inside && cb.ticks != TickSide::None {
                            cb.ticklen
                        } else {
                            0.0
                        },
                )
            }
            // 'top': one line
            _ => (
                mid,
                gs.t + pos_h * position + 10.0 - thick_px - LINE_SPACING * title_fs * 1.0,
            ),
        };
        let rotate = if v { -90.0 } else { 0.0 };
        title = Some(TitleEl {
            x,
            y,
            anchor: "middle",
            class: format!("{}{ax_id}title", if v { 'h' } else { 'v' }),
            rotate,
        });
        // scootTitle
        let t = title.as_ref().expect("set above");
        let ops: Vec<Op> = if rotate != 0.0 {
            vec![Op::Rotate(rotate, x, y)]
        } else {
            Vec::new()
        };
        let mut tbb = group_bbox(&title_rich, &title_font, m, t.x, t.y, "middle", &ops);
        let (off_left, off_top) = if v { (gs.l, 0.0) } else { (0.0, gs.t) };
        let maxshift = if v { fig.width } else { fig.height };
        tbb.left -= off_left;
        tbb.right -= off_left;
        tbb.top -= off_top;
        tbb.bottom -= off_top;
        let (sign, backside) = match title_side {
            "top" => (-1.0, "bottom"),
            "bottom" => (1.0, "top"),
            _ => (1.0, "left"),
        };
        let pad = 2.0;
        let mut s: f64 = 0.0;
        for l in &labels {
            let abb = if l.hidden { LabelBox::ZERO } else { l.bbox };
            if bbox_intersect(&tbb, &abb, pad) {
                s = math_max(s, sign * (abb.side(title_side) - tbb.side(backside)) + pad);
            }
        }
        s = math_min(maxshift, s);
        if s > 0.0 {
            title_group = match title_side {
                "right" => (s, 0.0),
                "bottom" => (0.0, s),
                _ => (0.0, -s),
            };
        }
    }

    // ---- positionCB ----
    let ax_bb = ax_box.to_box();
    let mut inner = thick_px + ow / 2.0 + if v { ax_bb.width } else { ax_bb.height };
    let top_side_vertical = v && title_side == "top";
    let right_side_horizontal = !v && title_side == "right";
    let mut move_y = 0.0;
    let mut title_text_translate: Option<(f64, f64)> = None;
    if let Some(t) = &title {
        let mut ops = Vec::new();
        if title_group != (0.0, 0.0) {
            ops.push(Op::Translate(title_group.0, title_group.1));
        }
        if t.rotate != 0.0 {
            ops.push(Op::Rotate(t.rotate, t.x, t.y));
        }
        let raw = text_raw_box(&title_rich, &title_font, m, t.x, t.y, t.anchor);
        let mut b = RawBox::empty();
        b.add_box(&raw, &transform_matrix(&ops));
        let bb = b.to_box();
        let mut tw = bb.right - gs.l - if v { u_px } else { v_px };
        let th = bb.bottom - gs.t - if v { v_px } else { u_px };
        if !v && title_side == "top" {
            inner += bb.height;
            move_y = bb.height;
        }
        if right_side_horizontal {
            title_text_translate = Some((tw / 2.0 + title_fs / 2.0, 0.0));
            tw *= 2.0;
        }
        inner = math_max(inner, if v { tw } else { th });
        title_width = tw;
    }
    let outer = if v { xpad } else { ypad } * 2.0 + inner + bw + ow / 2.0;
    let extra_w = bw + ow;
    let lx = if v { u_px } else { v_px } - extra_w / 2.0 - if v { xpad } else { 0.0 };
    let ly = if v { v_px } else { u_px } - if v { len_px } else { ypad + move_y };
    let (bg_w, bg_h) = if v {
        (math_max(outer, 2.0), math_max(len_px + extra_w, 2.0))
    } else {
        (math_max(len_px + extra_w, 2.0), math_max(outer, 2.0))
    };
    let bg = Node::Rect(Rect {
        class: "cbbg".into(),
        x: lx,
        y: ly,
        width: bg_w,
        height: bg_h,
        crisp: false,
        style: Style::new()
            .fill(&cb.bgcolor)
            .stroke(&cb.bordercolor)
            .prop("stroke-width", &num(bw))
            .build(),
    });
    let move_x = if right_side_horizontal {
        math_max(title_width - 10.0, 0.0)
    } else {
        0.0
    };
    let ol_x = if v { u_px } else { v_px + xpad } + move_x;
    let ol_y = if v { v_px + ypad - len_px } else { u_px }
        + if top_side_vertical { title_height } else { 0.0 };
    let ol_thick = math_max(thick_px, 2.0);
    let ol_len = math_max(
        len_px
            - if v {
                2.0 * ypad + title_height
            } else {
                2.0 * xpad + move_x
            },
        2.0,
    );
    let (ol_w, ol_h) = if v {
        (ol_thick, ol_len)
    } else {
        (ol_len, ol_thick)
    };
    let outline = Node::Rect(Rect {
        class: "cboutline".into(),
        x: ol_x,
        y: ol_y,
        width: ol_w,
        height: ol_h,
        crisp: false,
        style: Style::new()
            .stroke(&cb.outlinecolor)
            .fill_none()
            .prop("stroke-width", &num(ow))
            .build(),
    });
    let x_shift = gs.l - if v { x_ratio * outer } else { 0.0 };
    let y_shift = gs.t
        - if v {
            0.0
        } else {
            (1.0 - y_ratio) * outer - move_y
        };

    // auto margin
    let (l_frac, r_frac) = (from_tl(&cb.xanchor), from_br(&cb.xanchor));
    let (t_frac, b_frac) = (from_tl(&cb.yanchor), from_br(&cb.yanchor));
    let extra = outer - thick_px;
    let mut push = Push {
        x: f64::NAN,
        y: f64::NAN,
        l: 0.0,
        r: 0.0,
        t: 0.0,
        b: 0.0,
    };
    let mut o = Opts::default();
    if v {
        if !cb.len_fraction {
            push.y = opts_y;
            push.t = len_px * t_frac;
            push.b = len_px * b_frac;
        } else {
            o.yt = Some(opts_y + len * t_frac);
            o.yb = Some(opts_y - len * b_frac);
        }
        if !cb.thickness_fraction {
            push.x = opts_x;
            push.l = outer * l_frac;
            push.r = outer * r_frac;
        } else {
            push.l = extra * l_frac;
            push.r = extra * r_frac;
            o.xl = Some(opts_x - thickness * l_frac);
            o.xr = Some(opts_x + thickness * r_frac);
        }
    } else {
        if !cb.len_fraction {
            push.x = opts_x;
            push.l = len_px * l_frac;
            push.r = len_px * r_frac;
        } else {
            o.xl = Some(opts_x + len * l_frac);
            o.xr = Some(opts_x - len * r_frac);
        }
        if !cb.thickness_fraction {
            push.y = 1.0 - opts_y;
            push.t = outer * t_frac;
            push.b = outer * b_frac;
        } else {
            push.t = extra * t_frac;
            push.b = extra * b_frac;
            o.yt = Some(opts_y - thickness * t_frac);
            o.yb = Some(opts_y + thickness * b_frac);
        }
    }
    o.push = push;

    // the tree
    let mut title_children = Vec::new();
    if let Some(t) = &title {
        let mut transform = String::new();
        if t.rotate != 0.0 {
            transform = format!("rotate({},{},{})", num(t.rotate), num(t.x), num(t.y));
        }
        if let Some((tx, ty)) = title_text_translate {
            transform = str_translate(tx, ty);
        }
        title_children.push(Node::Text(Text {
            class: t.class.clone(),
            x: t.x,
            y: t.y,
            anchor: t.anchor,
            dy: None,
            transform: (!transform.is_empty()).then_some(transform),
            font: title_font.clone(),
            fill: title_font.color.clone(),
            text: title_rich.clone(),
        }));
    }
    let mut cbtitle = Group::new("cbtitle", title_children);
    cbtitle.translate = translate_attr(title_group.0, title_group.1);
    let mut unshift = Group::new("cbtitleunshift", vec![Node::Group(cbtitle)]);
    unshift.translate = translate_attr(-js_round(gs.l), -js_round(gs.t));
    let mut fills = Group::new("cbfills", vec![fill]);
    fills.translate = translate_attr(fills_translate.0, fills_translate.1);
    let mut lines = Group::new("cblines", Vec::new());
    lines.translate = translate_attr(fills_translate.0, fills_translate.1);
    let mut axis = Group::new("cbaxis crisp", ax_children);
    axis.translate = translate_attr(ax_layer_translate.0, ax_layer_translate.1);
    let mut g = Group::new(
        format!("{} colorbar", spec.id),
        vec![
            bg,
            Node::Group(fills),
            Node::Group(lines),
            Node::Group(axis),
            Node::Group(unshift),
            outline,
        ],
    );
    g.translate = translate_attr(x_shift, y_shift);
    let _ = &ax.id;
    Ok(BarDrawn {
        node: Node::Group(g),
        gradient,
        push: o,
        ticks: n_ticks,
    })
}

/// `textBox` of a `<text>` at `x`, `y` (no transform).
fn text_raw_box(text: &Rich, font: &Font, m: &Measurer, x: f64, y: f64, anchor: &str) -> RawBox {
    let t = text.text_box(m, font, x, y, 0.0, anchor);
    RawBox {
        x1: t.x1,
        y1: t.y1,
        x2: t.x2,
        y2: t.y2,
    }
}

/// `Drawing.bBox` of a `<text>` (or its one-child `<g>`), see
/// [`group_bbox`].
fn rich_box(
    text: &Rich,
    font: &Font,
    m: &Measurer,
    x: f64,
    y: f64,
    anchor: &str,
    ops: &[Op],
) -> LabelBox {
    group_bbox(text, font, m, x, y, anchor, ops)
}

/// Port of drawing/index.js `gradient` with type `'vertical'` (a
/// vertical bar) or `'horizontalreversed'` (a horizontal one), as
/// `gradientWithBounds` builds it.
fn gradient(id: &str, scl: &[(f64, String)], reversed: bool) -> LinearGradient {
    let n = scl.len();
    let mut stops: Vec<GradientStop> = Vec::with_capacity(n);
    let stop = |f: f64, c: &str| GradientStop {
        offset: format!("{}%", stop_offset(f * 100.0)),
        color: color::rgb(c),
        opacity: color::parse(c).a,
    };
    if reversed {
        for (f, c) in scl.iter().rev() {
            stops.push(stop(1.0 - f, c));
        }
    } else {
        for (f, c) in scl {
            stops.push(stop(*f, c));
        }
    }
    let (x1, y1) = if reversed { ("1", "0") } else { ("0", "1") };
    LinearGradient {
        id: id.to_string(),
        x1: x1.into(),
        y1: y1.into(),
        x2: "0".into(),
        y2: "0".into(),
        user_space: false,
        stops,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use crate::fonts::{FontConfig, Fonts};
    use crate::native::plot::layout_figure;
    use crate::native::reason;
    use crate::native::{supply_defaults, Failure};

    /// The draw-time refusals: what only the draw code sees.
    #[test]
    fn draw_refuses_what_is_not_ported() {
        let fonts = Arc::new(Fonts::new(FontConfig::default()));
        let reason_of = |cb: serde_json::Value| {
            let fig = json!({"data": [{"y": [1, 2, 3],
                "marker": {"color": [1, 2, 3], "showscale": true, "colorbar": cb}}]});
            let full = supply_defaults(&fig, 700.0, 500.0).expect("passes the gate");
            match layout_figure(&full, &fonts) {
                Ok(_) => None,
                Err(Failure::NotEligible(e)) => Some(e.reason),
                Err(_) => panic!("draw failed"),
            }
        };
        assert_eq!(reason_of(json!({})), None);
        let h = |more: serde_json::Value| {
            let mut cb = json!({"orientation": "h", "y": -0.3, "yanchor": "top",
                "title": {"text": "t", "side": "bottom"}});
            for (k, v) in more.as_object().unwrap() {
                cb[k] = v.clone();
            }
            cb
        };
        assert_eq!(reason_of(h(json!({}))), None);
        // a horizontal bar's bottom title with no tick labels to sit under
        // (plotly.js throws there)
        assert_eq!(
            reason_of(h(json!({"showticklabels": false}))),
            Some(reason::COLORBAR)
        );
        // tick labels with markup are drawn as rich text
        assert_eq!(
            reason_of(json!({"tickvals": [1, 2], "ticktext": ["<b>a</b>", "b<sup>2</sup>"]})),
            None
        );
    }
}
