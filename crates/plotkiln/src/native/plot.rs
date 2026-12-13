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
//!    measures it and records its push), allow the axis pushes, and
//!    `doAutoMargin`.
//! 2. `marginPushersAgain`: the same again if the margins moved by more
//!    than 1 px.
//! 3. `positionAndAutorange`: autorange both axes on the current plot size.
//! 4. `layoutStyles`: `doAutoMargin`, then `lsInner` (plot background,
//!    axis lines, the figure title).
//! 5. `drawAxes`: lay out and draw x then y; each records its automargin
//!    push.
//! 6. `drawData`, `finalDraw` (`_replotting` is cleared).
//! 7. `doAutoMargin`: if the margins moved by more than 1 px, run the whole
//!    pass again (`_redrawFromAutoMarginCount`), at most
//!    `3 * (1 + pushes)` times; at the cap plotly.js keeps the old margins.
//!
//! What a pass drew stays drawn, so the output is the last pass's drawing.

use std::sync::Arc;

use crate::fonts::Fonts;
use crate::native::autorange;
use crate::native::axes::{self, AxisNodes, Redraw};
use crate::native::bar;
use crate::native::calc::{self, Calc};
use crate::native::color;
use crate::native::draw::{Clip, Document, Group, Node, Rect, Style};
use crate::native::geom::Size;
use crate::native::legend;
use crate::native::margins::{self, AutoMargin, Opts};
use crate::native::model::{FullFigure, Trace, Visible};
use crate::native::scatter;
use crate::native::text::Measurer;
use crate::native::NotEligible;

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

/// The legend as `marginPushers` last drew it.
struct LegendDrawn {
    node: Node,
    clips: Vec<Clip>,
}

/// `marginPushers` in plot_api.js: legend, allowed ids, `doAutoMargin`.
fn margin_pushers(
    fig: &FullFigure,
    am: &mut AutoMargin,
    size: &mut Size,
    m: &Measurer,
) -> Result<Option<LegendDrawn>, NotEligible> {
    am.clear_ids();
    // subroutines.drawMarginPushers -> Legend.draw
    let drawn = match (&fig.legend, fig.showlegend) {
        (Some(lg), true) => {
            let mut ll = legend::measure(lg, fig, size, m)?;
            ll.uid = LAYOUT_UID.to_string();
            am.set(
                fig,
                "legend",
                legend::push(lg, &ll, fig, size).map(Opts::from),
            );
            if ll.is_empty() {
                None
            } else {
                let (node, clips) = legend::draw(lg, &ll, fig, size, m);
                Some(LegendDrawn { node, clips })
            }
        }
        _ => {
            am.set(fig, "legend", None);
            None
        }
    };
    // Axes.allowAutoMargin
    for ax in [&fig.xaxis, &fig.yaxis] {
        if !ax.automargin.is_empty() {
            am.allow(axis_margin_id(ax.letter));
        }
    }
    *size = am.solve(fig);
    Ok(drawn)
}

/// Everything one pass drew.
struct Pass {
    size: Size,
    legend: Option<LegendDrawn>,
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
fn draw_layers(
    fig: &FullFigure,
    calcs: &[Calc],
    xg: &crate::native::geom::AxisGeom,
    yg: &crate::native::geom::AxisGeom,
) -> Vec<Node> {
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
        for (index, (t, c)) in shown {
            match (t, c) {
                (Trace::Scatter(trace), Calc::Scatter(calc)) => {
                    scatters.push(scatter::LayerTrace { index, trace, calc })
                }
                (Trace::Bar(b), Calc::Bar(c)) => nodes.push(bar::draw(b, c, xg, yg, bar_opts)),
                _ => unreachable!("calc matches its trace"),
            }
        }
        // The scatter module draws its traces together (fills link them).
        if !scatters.is_empty() {
            nodes.extend(scatter::draw_layer(&scatters, xg, yg));
        }
        if !nodes.is_empty() {
            layers.push(Node::Group(Group::new(format!("{class} mlayer"), nodes)));
        }
    }
    layers
}

/// Runs `_doPlot` until the margins settle and returns the last pass.
fn run(fig: &FullFigure, calcs: &[Calc], m: &Measurer) -> Result<Pass, NotEligible> {
    let xext = calc::shown_extremes(fig, calcs, 'x');
    let yext = calc::shown_extremes(fig, calcs, 'y');

    let mut am = AutoMargin::new();
    let mut size = margins::init(fig);
    let mut prev_angles: (Option<f64>, Option<f64>) = (None, None);
    // `ax.range` as each pass leaves it (doAutoRange writes it back).
    let mut ranges = (fig.xaxis.range, fig.yaxis.range);
    loop {
        let old = size;
        // 1, 2: marginPushers, marginPushersAgain
        let mut legend = margin_pushers(fig, &mut am, &mut size, m)?;
        if margins::did_margin_change(&old, &size) {
            legend = margin_pushers(fig, &mut am, &mut size, m)?;
        }
        // 3: positionAndAutorange
        let xr = autorange::autorange_from(&fig.xaxis, &xext, size.w, ranges.0);
        let yr = autorange::autorange_from(&fig.yaxis, &yext, size.h, ranges.1);
        ranges = (xr, yr);
        // 4: layoutStyles
        size = am.solve(fig);
        let title = axes::figure_title(fig, &size, m);
        // 5: drawAxes, x then y, each recording its push
        let from_automargin = am.redraws > 0;
        let redraw = |prev| Redraw {
            prev_tick_angle: prev,
            from_automargin,
        };
        let xl = axes::layout_redraw(&fig.xaxis, xr, &size, fig, m, redraw(prev_angles.0))?;
        let xpush = axes::push_full(&fig.xaxis, &xl);
        am.set(fig, axis_margin_id('x'), xpush.map(Opts::from));
        let yl = axes::layout_redraw(&fig.yaxis, yr, &size, fig, m, redraw(prev_angles.1))?;
        let ypush = axes::push_full(&fig.yaxis, &yl);
        am.set(fig, axis_margin_id('y'), ypush.map(Opts::from));
        prev_angles = (Some(xl.tick_angle), Some(yl.tick_angle));
        let xn = axes::draw(&fig.xaxis, &xl, fig, &size, m);
        let yn = axes::draw(&fig.yaxis, &yl, fig, &size, m);
        // 6: drawData
        let layers = draw_layers(fig, calcs, &xl.geom, &yl.geom);
        let pass = Pass {
            size,
            legend,
            xn,
            yn,
            title,
            layers,
        };
        // 7: doAutoMargin, no longer replotting
        let new = am.solve(fig);
        if margins::did_margin_change(&size, &new) {
            am.redraws += 1;
            if am.redraws < am.max_redraws() {
                size = new;
                continue;
            }
            // 'Too many auto-margin redraws': _size goes back to `size`.
        }
        return Ok(pass);
    }
}

/// `noNeedForBg` in subroutines.js `lsInner`.
fn needs_plot_bg(fig: &FullFigure) -> bool {
    !(color::opacity(&fig.paper_bgcolor) == 1.0
        && color::opacity(&fig.plot_bgcolor) == 1.0
        && fig.paper_bgcolor == fig.plot_bgcolor)
}

/// Lays out and draws a figure that passed the defaults pass, as a draw
/// tree in plotly.js's layer order.
pub fn layout_figure(fig: &FullFigure, fonts: &Arc<Fonts>) -> Result<Document, NotEligible> {
    let m = Measurer::new(fonts.clone());
    let out = calc::calc_figure(fig);
    // `ax._minDtick` / `ax._forceTick0` from bar cross-trace calc, read by
    // prepTicks.
    let with_dtick = out.with_min_dtick(fig);
    let fig = with_dtick.as_ref().unwrap_or(fig);
    let calcs = out.calcs;
    let p = run(fig, &calcs, &m)?;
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
        bg.push(Node::Rect(Rect {
            class: "bg".into(),
            x: gs.l,
            y: gs.t,
            width: gs.w,
            height: gs.h,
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
        clips,
        children,
    })
}
