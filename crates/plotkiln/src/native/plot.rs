//! The layout loop: a port of the parts of `_doPlot`
//! (src/plot_api/plot_api.js) that decide where things go, for one
//! cartesian subplot with scatter traces, and the assembly of the draw tree
//! in plotly.js's layer order.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.
//!
//! One pass of `_doPlot`, as plotly.js runs it while `_replotting` is set
//! (every `autoMargin` call only records its push):
//!
//! 1. `marginPushers`: clear the allowed ids, draw the legend (which
//!    measures it and records its push) and the colour bars (each records
//!    its push), allow the axis pushes, and `doAutoMargin`.
//! 2. `marginPushersAgain`: the same again if the margins moved by more
//!    than 1 px.
//! 3. `positionAndAutorange`: autorange both axes on the current plot size.
//! 4. `layoutStyles`: `doAutoMargin`, then `lsInner` (plot background,
//!    axis lines, the figure title, which with `title.automargin` records
//!    its push and, under a container reference, reserves margin).
//! 5. `drawAxes`: lay out and draw x then y; each records its automargin
//!    push.
//! 6. `drawData`, `finalDraw` (`_replotting` is cleared).
//! 7. `doAutoMargin`: if the margins moved by more than 1 px, run the whole
//!    pass again (`_redrawFromAutoMarginCount`), at most
//!    `3 * (1 + pushes)` times; at the cap plotly.js keeps the old margins.
//!
//! What a pass drew stays drawn, so the output is the last pass's drawing.
//!
//! `Plotly.toImage` then runs the snapshot's redraw function, which draws
//! the colour bars again at the final size; each colour bar's push now runs
//! `doAutoMargin`, and a margin change replots (see [`run`]).

use std::sync::Arc;

use crate::fonts::Fonts;
use crate::native::autorange;
use crate::native::axes::{self, AxisLayout, AxisNodes, Redraw};
use crate::native::bar;
use crate::native::boxes;
use crate::native::calc::{self, Calc, CalcState};
use crate::native::color;
use crate::native::components::{colorbar, colorscale};
use crate::native::deadline;
use crate::native::draw::{Clip, Defs, Document, Group, LinearGradient, Node, Rect, Style};
use crate::native::geom::Size;
use crate::native::legend;
use crate::native::margins::{self, AutoMargin, Opts};
use crate::native::model::{FullFigure, Trace, Visible};
use crate::native::scatter;
use crate::native::text::Measurer;
use crate::native::Failure;

/// `fullLayout._uid` on the native route. plotly.js draws it from
/// `Math.random`; it only names clip paths, so a fixed id draws the same.
pub const LAYOUT_UID: &str = "native";

/// `axAutoMarginID` in axes.js.
fn axis_margin_id(letter: char) -> &'static str {
    if letter == 'x' {
        "x.automargin"
    } else {
        "y.automargin"
    }
}

/// `titleID` in subroutines.js `applyTitleAutoMargin`.
const TITLE_MARGIN_ID: &str = "title.automargin";

/// The legend as `marginPushers` last drew it.
struct LegendDrawn {
    node: Node,
    clips: Vec<Clip>,
}

/// What `marginPushers` drew: the legend and the colour bars (phase 4,
/// D4), each bar's group and gradient.
struct PushersDrawn {
    legend: Option<LegendDrawn>,
    color_bars: Vec<(Node, LinearGradient)>,
}

/// What the steps after calc read (plotly.js keeps it all on `gd`): the
/// full figure, each trace's calc data, the state the modules shared in
/// calc (`_minDtick`, colour axes, box and violin counts) and the text
/// measurer.
#[derive(Clone, Copy)]
pub struct PlotCtx<'a> {
    /// `gd._fullLayout` and `gd._fullData`.
    pub fig: &'a FullFigure,
    /// `gd.calcdata`, one entry per entry of `fig.traces`.
    pub calcs: &'a [Calc],
    /// What the modules shared in calc.
    pub state: &'a CalcState,
    /// Measures text as the browser would.
    pub m: &'a Measurer,
}

/// The axis layouts the last `drawAxes` left (`ax._vals`, `_offset`,
/// `_length`, the tick labels), x then y.
#[derive(Clone, Copy)]
pub struct AxesDrawn<'a> {
    /// The x axis.
    pub x: &'a AxisLayout,
    /// The y axis.
    pub y: &'a AxisLayout,
}

/// `marginPushers` in plot_api.js: legend, allowed ids, `doAutoMargin`.
/// `axes` are the axes as the previous pass drew them (none in the first
/// pass), which margin pushers that size themselves on an axis read.
fn margin_pushers(
    ctx: PlotCtx,
    bars: &[colorbar::BarSpec],
    axes: Option<AxesDrawn>,
    am: &mut AutoMargin,
    size: &mut Size,
) -> Result<PushersDrawn, Failure> {
    let fig = ctx.fig;
    // No margin pusher reads the axes yet (a colour bar draws its own).
    let _ = axes;
    am.clear_ids();
    // subroutines.drawMarginPushers -> Legend.draw
    let drawn = match (&fig.legend, fig.showlegend) {
        (Some(lg), true) => {
            let mut ll = legend::measure(lg, ctx, size)?;
            ll.uid = LAYOUT_UID.to_string();
            am.set(
                fig,
                "legend",
                legend::push(lg, &ll, fig, size).map(Opts::from),
            );
            if ll.is_empty() {
                None
            } else {
                let (node, clips) = legend::draw(lg, &ll, ctx, size);
                Some(LegendDrawn { node, clips })
            }
        }
        _ => {
            am.set(fig, "legend", None);
            None
        }
    };
    // subroutines.drawMarginPushers -> Colorbar.draw (after the legend;
    // rangeselector, sliders and updatemenus are refused by the gate)
    let mut color_bars = Vec::with_capacity(bars.len());
    let mut tick_budget = crate::native::defaults::MAX_COLORBAR_TICKS_TOTAL;
    for b in bars {
        deadline::check()?;
        let d = colorbar::draw(b, fig, size, ctx.m, tick_budget)?;
        tick_budget -= d.ticks;
        am.set(fig, &b.id, Some(d.push));
        color_bars.push((d.node, d.gradient));
    }
    // Axes.allowAutoMargin
    for ax in [&fig.xaxis, &fig.yaxis] {
        if !ax.automargin.is_empty() {
            am.allow(axis_margin_id(ax.letter));
        }
    }
    // `if(title.text && title.automargin) allowAutoMargin(gd,
    // 'title.automargin')` (phase 4, D10)
    if fig.title.automargin {
        am.allow(TITLE_MARGIN_ID);
    }
    *size = am.solve(fig);
    Ok(PushersDrawn {
        legend: drawn,
        color_bars,
    })
}

/// Everything one pass drew.
struct Pass {
    size: Size,
    legend: Option<LegendDrawn>,
    color_bars: Vec<(Node, LinearGradient)>,
    /// The axes as `drawAxes` laid them out.
    xl: AxisLayout,
    /// See `xl`.
    yl: AxisLayout,
    xn: AxisNodes,
    yn: AxisNodes,
    title: Option<Node>,
    /// The trace layers (`g.mlayer`), in plotly.js's layer order.
    layers: Vec<Node>,
}

/// `traceLayerClasses` in src/plots/cartesian/constants.ts: the order of
/// the trace layers inside a subplot.
const TRACE_LAYER_CLASSES: &[&str] = &[
    "imagelayer",
    "heatmaplayer",
    "contourcarpetlayer",
    "contourlayer",
    "funnellayer",
    "waterfalllayer",
    "barlayer",
    "carpetlayer",
    "violinlayer",
    "boxlayer",
    "ohlclayer",
    "scattercarpetlayer",
    "scatterlayer",
];

/// Port of src/plots/cartesian/index.js `plotOne` for one subplot with no
/// `zorder`: one `g.mlayer` per trace layer that has a trace to draw
/// (`getModuleCalcData` skips traces that are not `visible: true` and
/// traces with no points), in `traceLayerClasses` order, each holding its
/// traces in `data` order (the scatter layer in the order `linkTraces`
/// leaves them).
fn draw_layers(ctx: PlotCtx, axes: AxesDrawn) -> Vec<Node> {
    let (fig, calcs) = (ctx.fig, ctx.calcs);
    let (xg, yg) = (&axes.x.geom, &axes.y.geom);
    let mut layers = Vec::new();
    let bar_opts = bar::DrawOpts::new(fig);
    for class in TRACE_LAYER_CLASSES {
        let shown = fig
            .traces
            .iter()
            .zip(calcs)
            .enumerate()
            .filter(|(_, (t, _))| {
                t.layer_class() == *class && t.visible() == Visible::Yes && !t.is_empty()
            });
        let mut scatters = Vec::new();
        let mut nodes: Vec<Node> = Vec::new();
        // a box trace with no box still makes its layer (plot.js removes
        // only the trace group)
        let mut any_box = false;
        for (index, (t, c)) in shown {
            match (t, c) {
                (Trace::Box(b), Calc::Box(c)) => {
                    any_box = true;
                    nodes.extend(boxes::draw(b, c, xg, yg));
                }
                (Trace::Scatter(trace), Calc::Scatter(calc)) => {
                    scatters.push(scatter::LayerTrace { index, trace, calc })
                }
                (Trace::Bar(b), Calc::Bar(c)) => nodes.push(bar::draw(b, c, xg, yg, bar_opts)),
                // plot.js `shouldDisplayZeros` is false for histograms
                (Trace::Histogram(h), Calc::Bar(c)) => nodes.push(bar::draw(
                    &h.bar,
                    c,
                    xg,
                    yg,
                    bar::DrawOpts {
                        display_zeros: false,
                        ..bar_opts
                    },
                )),
                _ => unreachable!("calc matches its trace"),
            }
        }
        // The scatter module draws its traces together (fills link them).
        if !scatters.is_empty() {
            nodes.extend(scatter::draw_layer(&scatters, xg, yg));
        }
        if !nodes.is_empty() || any_box {
            layers.push(Node::Group(Group::new(format!("{class} mlayer"), nodes)));
        }
    }
    layers
}

/// What `_doPlot` passes leave in `gd._fullLayout` for the next one.
struct PlotState {
    am: AutoMargin,
    /// `fullLayout._size`.
    size: Size,
    prev_angles: (Option<f64>, Option<f64>),
    /// `ax.range` as each pass leaves it (doAutoRange writes it back).
    ranges: ([f64; 2], [f64; 2]),
}

/// Runs `_doPlot` from `st.size` until the margins settle and returns the
/// last pass; `st.size` is left as the last `doAutoMargin` set it.
fn do_plot(
    ctx: PlotCtx,
    bars: &[colorbar::BarSpec],
    st: &mut PlotState,
    mut last: Option<Pass>,
) -> Result<Pass, Failure> {
    let (fig, calcs, m) = (ctx.fig, ctx.calcs, ctx.m);
    let xext = calc::shown_extremes(fig, calcs, 'x');
    let yext = calc::shown_extremes(fig, calcs, 'y');
    let PlotState {
        am,
        size,
        prev_angles,
        ranges,
    } = st;
    loop {
        deadline::check()?;
        let old = *size;
        let prev = last.as_ref().map(|p| AxesDrawn { x: &p.xl, y: &p.yl });
        // 1, 2: marginPushers, marginPushersAgain
        let mut pushers = margin_pushers(ctx, bars, prev, am, size)?;
        if margins::did_margin_change(&old, size) {
            pushers = margin_pushers(ctx, bars, prev, am, size)?;
        }
        let PushersDrawn { legend, color_bars } = pushers;
        // 3: positionAndAutorange; doAutoRange starts with `ax.setScale()`
        // on the range the previous pass left, which throws on a bad
        // scale (phase-4 review, R7)
        check_scale(&fig.xaxis, ranges.0, size)?;
        check_scale(&fig.yaxis, ranges.1, size)?;
        let xr = autorange::autorange_from(&fig.xaxis, &xext, size.w, ranges.0);
        let yr = autorange::autorange_from(&fig.yaxis, &yext, size.h, ranges.1);
        *ranges = (xr, yr);
        // 4: layoutStyles
        *size = am.solve(fig);
        let title = axes::figure_title(fig, size, m);
        // drawMainTitle's automargin (phase 4, D10): the reserved margin
        // first, then the push, which only records while replotting
        if let Some(tp) = axes::figure_title_push(fig, size, m) {
            if let Some(r) = tp.reserved {
                am.reserve(TITLE_MARGIN_ID, r);
            }
            am.set(fig, TITLE_MARGIN_ID, Some(Opts::from(tp.push)));
        }
        // 5: drawAxes, x then y, each recording its push
        let from_automargin = am.redraws > 0;
        let reserved = am.reserved();
        let redraw = |prev| Redraw {
            prev_tick_angle: prev,
            from_automargin,
            reserved,
        };
        let xl = axes::layout_redraw(&fig.xaxis, xr, size, fig, m, redraw(prev_angles.0))?;
        let xpush = axes::push_full(&fig.xaxis, &xl);
        am.set(fig, axis_margin_id('x'), xpush.map(Opts::from));
        let yl = axes::layout_redraw(&fig.yaxis, yr, size, fig, m, redraw(prev_angles.1))?;
        let ypush = axes::push_full(&fig.yaxis, &yl);
        am.set(fig, axis_margin_id('y'), ypush.map(Opts::from));
        *prev_angles = (Some(xl.tick_angle), Some(yl.tick_angle));
        let xn = axes::draw(&fig.xaxis, &xl, fig, size, m);
        let yn = axes::draw(&fig.yaxis, &yl, fig, size, m);
        // 6: drawData
        let layers = draw_layers(ctx, AxesDrawn { x: &xl, y: &yl });
        let pass = Pass {
            size: *size,
            legend,
            color_bars,
            xl,
            yl,
            xn,
            yn,
            title,
            layers,
        };
        // 7: doAutoMargin, no longer replotting
        let new = am.solve(fig);
        if margins::did_margin_change(size, &new) {
            am.redraws += 1;
            if am.redraws < am.max_redraws() {
                *size = new;
                last = Some(pass);
                continue;
            }
            // 'Too many auto-margin redraws': _size goes back to `size`.
            return Ok(pass);
        }
        *size = new;
        return Ok(pass);
    }
}

/// Renders the figure as `Plotly.toImage` does (src/plot_api/to_image.js):
/// `newPlot`, which runs `_doPlot` until the margins settle, then the
/// snapshot's redraw function (`helpers.getRedrawFunc`), which draws the
/// colour bars once more at the final plot size. No longer replotting,
/// each colour bar's `autoMargin` runs `doAutoMargin`, which replots if
/// the margins moved.
fn run(ctx: PlotCtx, bars: &[colorbar::BarSpec]) -> Result<Pass, Failure> {
    let fig = ctx.fig;
    let mut st = PlotState {
        am: AutoMargin::new(),
        size: margins::init(fig),
        prev_angles: (None, None),
        ranges: (fig.xaxis.range, fig.yaxis.range),
    };
    let mut pass = do_plot(ctx, bars, &mut st, None)?;
    // Every redraw's afterplot took one off `_redrawFromAutoMarginCount`.
    st.am.redraws = 0;
    // the colour-bar tick budget over this loop's draws (each replot's
    // margin_pushers checks the same budget over all its bars)
    let mut tick_budget = crate::native::defaults::MAX_COLORBAR_TICKS_TOTAL;
    for (i, b) in bars.iter().enumerate() {
        deadline::check()?;
        let d = colorbar::draw(b, fig, &st.size, ctx.m, tick_budget)?;
        tick_budget -= d.ticks;
        st.am.set(fig, &b.id, Some(d.push));
        pass.color_bars[i] = (d.node, d.gradient);
        let new = st.am.solve(fig);
        if margins::did_margin_change(&st.size, &new) {
            st.am.redraws += 1;
            if st.am.redraws < st.am.max_redraws() {
                st.size = new;
                // The replot draws every colour bar again; the redraw goes
                // on with the bars after this one.
                pass = do_plot(ctx, bars, &mut st, Some(pass))?;
                st.am.redraws = 0;
            }
            // Otherwise 'Too many auto-margin redraws': `_size` stays.
        } else {
            st.size = new;
        }
    }
    Ok(pass)
}

/// `ax.setScale()` of a main axis on `range` and the plot area `size`,
/// for its throw only (set_convert.js; phase-4 review, R7).
fn check_scale(
    axis: &crate::native::model::Axis,
    range: [f64; 2],
    size: &Size,
) -> Result<(), Failure> {
    let range = crate::native::convert::set_scale_range(axis, range);
    crate::native::geom::AxisGeom::build(axis.letter, axis.kind, range, size, [0.0, 1.0], None)
        .check_scale()
}

/// `noNeedForBg` in subroutines.js `lsInner`.
fn needs_plot_bg(fig: &FullFigure) -> bool {
    !(color::opacity(&fig.paper_bgcolor) == 1.0
        && color::opacity(&fig.plot_bgcolor) == 1.0
        && fig.paper_bgcolor == fig.plot_bgcolor)
}

/// Lays out and draws a figure that passed the defaults pass, as a draw
/// tree in plotly.js's layer order.
pub fn layout_figure(fig: &FullFigure, fonts: &Arc<Fonts>) -> Result<Document, Failure> {
    let m = Measurer::new(fonts.clone());
    // The colour scales' calc (colorscale/calc.js from each trace's calc)
    // and the colours it gives the points (phase 4, D4).
    let scales = colorscale::calc_figure(fig);
    colorscale::check_finite(fig, &scales)?;
    let with_colors = colorscale::resolve(fig, &scales)?;
    let fig = with_colors.as_ref().unwrap_or(fig);
    let bars = colorbar::bars(fig, &scales);
    let out = calc::try_calc_figure(fig)?;
    // `ax._minDtick` / `ax._forceTick0` from bar cross-trace calc, read by
    // prepTicks.
    let with_dtick = out.with_min_dtick(fig);
    let fig = with_dtick.as_ref().unwrap_or(fig);
    let ctx = PlotCtx {
        fig,
        calcs: &out.calcs,
        state: &out.state,
        m: &m,
    };
    let p = run(ctx, &bars)?;
    let gs = p.size;

    let plot_clip = format!("clip{LAYOUT_UID}xyplot");
    let mut clips = vec![Clip {
        id: plot_clip.clone(),
        x: 0.0,
        y: 0.0,
        width: gs.w,
        height: gs.h,
    }];
    let mut children = Vec::new();

    // bglayer
    let mut bg = Vec::new();
    if needs_plot_bg(fig) {
        // lsInner: `xa._offset - pad, ya._offset - pad, xa._length + 2 *
        // pad, ya._length + 2 * pad` (`pad = gs.p`, phase 4, D10)
        let pad = gs.p;
        bg.push(Node::Rect(Rect {
            class: "bg".into(),
            x: gs.l - pad,
            y: gs.t - pad,
            width: gs.w + 2.0 * pad,
            height: gs.h + 2.0 * pad,
            crisp: false,
            style: Style::new()
                .fill(&fig.plot_bgcolor)
                .prop("stroke-width", "0")
                .build(),
        }));
    }
    children.push(Node::Group(Group::new("bglayer", bg)));

    // cartesianlayer > subplot xy
    let AxisNodes {
        grid: xgrid,
        zeroline: xzl,
        line: xline,
        ticks: xticks,
        title: xtitle,
    } = p.xn;
    let AxisNodes {
        grid: ygrid,
        zeroline: yzl,
        line: yline,
        ticks: yticks,
        title: ytitle,
    } = p.yn;
    let mut zerolines = xzl;
    zerolines.extend(yzl);
    let mut xy = Group::new("xy", p.layers);
    xy.translate = Some((gs.l, gs.t));
    xy.clip = Some(plot_clip);
    let mut subplot = vec![
        Node::Group(Group::new(
            "gridlayer",
            vec![
                Node::Group(Group::new("x", xgrid)),
                Node::Group(Group::new("y", ygrid)),
            ],
        )),
        Node::Group(Group::new("zerolinelayer", zerolines)),
        Node::Group(Group::new("overplot", vec![Node::Group(xy)])),
    ];
    subplot.extend(xline);
    subplot.extend(yline);
    subplot.push(Node::Group(Group::new("xaxislayer-above", xticks)));
    subplot.push(Node::Group(Group::new("yaxislayer-above", yticks)));
    children.push(Node::Group(Group::new(
        "cartesianlayer",
        vec![Node::Group(Group::new("subplot xy", subplot))],
    )));

    // infolayer: legend, figure title, axis titles
    let mut info = Vec::new();
    if let Some(l) = p.legend {
        clips.extend(l.clips);
        info.push(l.node);
    }
    let mut gradients = Vec::with_capacity(p.color_bars.len());
    for (node, gradient) in p.color_bars {
        info.push(node);
        gradients.push(gradient);
    }
    // `figure_title` gives the whole `g.g-gtitle`; plotly.js keeps an
    // empty one when there is no title.
    info.push(
        p.title
            .unwrap_or_else(|| Node::Group(Group::new("g-gtitle", Vec::new()))),
    );
    info.extend(xtitle);
    info.extend(ytitle);
    children.push(Node::Group(Group::new("infolayer", info)));

    Ok(Document {
        width: fig.width,
        height: fig.height,
        paper_bgcolor: fig.paper_bgcolor.clone(),
        defs: Defs { clips, gradients },
        children,
    })
}
