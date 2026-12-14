//! Margins: a port of `Plots.autoMargin`, `Plots.doAutoMargin`,
//! `initMargins`, `clearAutoMarginIds`, `allowAutoMargin` and
//! `didMarginChange` (src/plots/plots.js).
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`.
//!
//! plotly.js keeps the pushes in `fullLayout._pushmargin`, an object whose
//! key order is insertion order; [`AutoMargin`] keeps them in a `Vec` in the
//! same order, because the pairwise solve in `doAutoMargin` keeps the first
//! of two equally good pairs. `margin.autoexpand` is always true on the
//! native route (the gate refuses `false`). `_size.p` is
//! `Math.round(margin.pad)` and `_reservedMargin` holds what the figure
//! title reserves with `yref: 'container'` and `automargin` (phase 4,
//! D10); legends and colour bars in container units, the other components
//! that reserve margin, are refused by the gate.

use crate::native::axes::AxisPush;
use crate::native::geom::{Push, Reserved, Size};
use crate::native::jsnum::{js_round, math_max as js_max};
use crate::native::model::FullFigure;

/// `MIN_SPECIFIED_WIDTH` / `MIN_SPECIFIED_HEIGHT` in plots.js.
const MIN_SPECIFIED: f64 = 2.0;

/// The options of one `Plots.autoMargin(gd, id, o)` call, with the per-side
/// anchors (`xl`, `xr`, `yt`, `yb`) that override `x` / `y`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Opts {
    /// The push (`x`, `y`, `l`, `r`, `t`, `b`).
    pub push: Push,
    /// Anchor of `l`.
    pub xl: Option<f64>,
    /// Anchor of `r`.
    pub xr: Option<f64>,
    /// Anchor of `t`.
    pub yt: Option<f64>,
    /// Anchor of `b`.
    pub yb: Option<f64>,
}

impl From<Push> for Opts {
    fn from(push: Push) -> Opts {
        Opts {
            push,
            ..Opts::default()
        }
    }
}

impl From<AxisPush> for Opts {
    fn from(p: AxisPush) -> Opts {
        Opts {
            push: p.push,
            xl: p.xl,
            xr: p.xr,
            yt: p.yt,
            yb: p.yb,
        }
    }
}

/// One side of a `_pushmargin` entry: anchor fraction and px.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Side {
    val: f64,
    size: f64,
}

/// One `_pushmargin[id]` entry.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Entry {
    l: Side,
    r: Side,
    t: Side,
    b: Side,
}

/// `fullLayout._pushmargin`, `_pushmarginIds` and
/// `_redrawFromAutoMarginCount` for one render.
#[derive(Clone, Debug, Default)]
pub struct AutoMargin {
    /// `_pushmargin` in key order.
    entries: Vec<(String, Entry)>,
    /// `_pushmarginIds` in key order.
    ids: Vec<String>,
    /// `_redrawFromAutoMarginCount` (0 when unset).
    pub redraws: usize,
    /// `_reservedMargin` in key order: per component, the sides it
    /// reserves (`None` where it reserves nothing).
    reserved: Vec<(String, [Option<f64>; 4])>,
}

/// `Lib.constrain`.
fn constrain(v: f64, v0: f64, v1: f64) -> f64 {
    if v0 > v1 {
        v1.max(v0.min(v))
    } else {
        v0.max(v1.min(v))
    }
}

/// `maxSpaceW` / `maxSpaceH` as `autoMargin` and `doAutoMargin` compute
/// them: the most margin the requested margins and `minreducedwidth` /
/// `minreducedheight` leave room for.
fn max_space(fig: &FullFigure) -> (f64, f64) {
    let m = &fig.margin;
    let min_final_w = constrain(fig.width - m.l - m.r, MIN_SPECIFIED, fig.minreducedwidth);
    let min_final_h = constrain(fig.height - m.t - m.b, MIN_SPECIFIED, fig.minreducedheight);
    (
        (fig.width - min_final_w).max(0.0),
        (fig.height - min_final_h).max(0.0),
    )
}

/// `isNumeric` for a number.
fn numeric(v: f64) -> bool {
    v.is_finite()
}

/// Port of `initMargins` (plots.js): `_size` from the requested margins.
pub fn init(fig: &FullFigure) -> Size {
    let m = &fig.margin;
    let l = js_round(m.l);
    let r = js_round(m.r);
    let t = js_round(m.t);
    let b = js_round(m.b);
    Size {
        l,
        r,
        t,
        b,
        p: js_round(m.pad),
        w: js_round(fig.width) - l - r,
        h: js_round(fig.height) - t - b,
    }
}

/// Port of `plots.didMarginChange`: any of `l r t b p w h` moved by more
/// than 1 px.
pub fn did_margin_change(m0: &Size, m1: &Size) -> bool {
    let a = [m0.l, m0.r, m0.t, m0.b, m0.p, m0.w, m0.h];
    let b = [m1.l, m1.r, m1.t, m1.b, m1.p, m1.w, m1.h];
    a.iter()
        .zip(b.iter())
        .any(|(x, y)| !numeric(*x) || (y - x).abs() > 1.0)
}

impl AutoMargin {
    /// No pushes yet.
    pub fn new() -> AutoMargin {
        AutoMargin::default()
    }

    /// Port of `plots.clearAutoMarginIds`.
    pub fn clear_ids(&mut self) {
        self.ids.clear();
    }

    /// Port of `plots.allowAutoMargin`.
    pub fn allow(&mut self, id: &str) {
        if !self.ids.iter().any(|i| i == id) {
            self.ids.push(id.to_string());
        }
    }

    /// `gd._fullLayout._reservedMargin[id] = r` (`r` as `[t, b, l, r]`,
    /// `None` for a side the object does not have). plotly.js never
    /// deletes an entry, so it lasts for the rest of the render.
    pub fn reserve(&mut self, id: &str, r: [Option<f64>; 4]) {
        match self.reserved.iter_mut().find(|(k, _)| k == id) {
            Some((_, e)) => *e = r,
            None => self.reserved.push((id.to_string(), r)),
        }
    }

    /// The reserved margins as `scootTitle` and `doAutoMargin` first
    /// gather them: per side, the largest value over every component,
    /// from 0.
    pub fn reserved(&self) -> Reserved {
        let mut out = [0.0f64; 4];
        for (_, e) in &self.reserved {
            for (o, v) in out.iter_mut().zip(e) {
                if let Some(v) = v {
                    // `Math.max(reservedMargins[side], val)`
                    *o = js_max(*o, *v);
                }
            }
        }
        Reserved {
            t: out[0],
            b: out[1],
            l: out[2],
            r: out[3],
        }
    }

    /// The number of keys of `_pushmarginIds`.
    pub fn id_count(&self) -> usize {
        self.ids.len()
    }

    /// `3 * (1 + Object.keys(pushMarginIds).length)` in `doAutoMargin`.
    pub fn max_redraws(&self) -> usize {
        3 * (1 + self.ids.len())
    }

    /// The recording part of `plots.autoMargin(gd, id, o)`: stores (or,
    /// with `None`, removes) the push of component `id`. plotly.js then
    /// calls `doAutoMargin` unless `_replotting`; on the native route every
    /// push happens while replotting, so the caller solves with [`solve`]
    /// at the points where `_doPlot` does.
    ///
    /// [`solve`]: AutoMargin::solve
    pub fn set(&mut self, fig: &FullFigure, id: &str, o: Option<Opts>) {
        let Some(o) = o else {
            self.entries.retain(|(k, _)| k != id);
            self.ids.retain(|k| k != id);
            return;
        };
        let m = &fig.margin;
        // `pad` is never given, so: 12px unless a requested margin is smaller.
        let pad = 12f64.min(m.l).min(m.r).min(m.t).min(m.b);
        let (max_w, max_h) = max_space(fig);
        let mut p = o.push;
        if max_w != 0.0 {
            let rw = (p.l + p.r) / max_w;
            if rw > 1.0 {
                p.l /= rw;
                p.r /= rw;
            }
        }
        if max_h != 0.0 {
            let rh = (p.t + p.b) / max_h;
            if rh > 1.0 {
                p.t /= rh;
                p.b /= rh;
            }
        }
        let entry = Entry {
            l: Side {
                val: o.xl.unwrap_or(p.x),
                size: p.l + pad,
            },
            r: Side {
                val: o.xr.unwrap_or(p.x),
                size: p.r + pad,
            },
            b: Side {
                val: o.yb.unwrap_or(p.y),
                size: p.b + pad,
            },
            t: Side {
                val: o.yt.unwrap_or(p.y),
                size: p.t + pad,
            },
        };
        match self.entries.iter_mut().find(|(k, _)| k == id) {
            Some((_, e)) => *e = entry,
            None => self.entries.push((id.to_string(), entry)),
        }
        self.allow(id);
    }

    /// The margin computation of `plots.doAutoMargin`: drops pushes whose
    /// id is not allowed, sets the `base` push from the requested margins,
    /// solves every left/right and bottom/top pair, scales down to the
    /// room `minreducedwidth` / `minreducedheight` leave, and rounds. The
    /// redraw decision is the caller's (see [`did_margin_change`] and
    /// [`AutoMargin::max_redraws`]).
    pub fn solve(&mut self, fig: &FullFigure) -> Size {
        let margin = &fig.margin;
        let (width, height) = (fig.width, fig.height);
        let mut ml = margin.l;
        let mut mr = margin.r;
        let mut mt = margin.t;
        let mut mb = margin.b;

        let ids = &self.ids;
        self.entries
            .retain(|(k, _)| k == "base" || ids.iter().any(|i| i == k));
        let base = Entry {
            l: Side { val: 0.0, size: ml },
            r: Side { val: 1.0, size: mr },
            t: Side { val: 1.0, size: mt },
            b: Side { val: 0.0, size: mb },
        };
        match self.entries.iter_mut().find(|(k, _)| k == "base") {
            Some((_, e)) => *e = base,
            None => self.entries.push(("base".into(), base)),
        }

        // reservedMargins from `_reservedMargin`, then "make sure that the
        // reservedMargin is the minimum needed", sides in key order t, b,
        // l, r (each side reads only itself).
        let mut res = self.reserved();
        for side in ['t', 'b', 'l', 'r'] {
            let pick = |e: &Entry| match side {
                't' => e.t.size,
                'b' => e.b.size,
                'l' => e.l.size,
                _ => e.r.size,
            };
            let mut auto_margin_push = 0.0;
            for (k, e) in &self.entries {
                if k != "base" && numeric(pick(e)) && pick(e) > auto_margin_push {
                    auto_margin_push = pick(e);
                }
            }
            let (requested, slot) = match side {
                't' => (margin.t, &mut res.t),
                'b' => (margin.b, &mut res.b),
                'l' => (margin.l, &mut res.l),
                _ => (margin.r, &mut res.r),
            };
            let extra_margin = js_max(0.0, requested - auto_margin_push);
            *slot = js_max(0.0, *slot - extra_margin);
        }
        let available_w = width - res.r - res.l;
        let available_h = height - res.t - res.b;
        for (_, e1) in &self.entries {
            let fl = e1.l.val;
            let pl = e1.l.size;
            let fb = e1.b.val;
            let pb = e1.b.size;
            for (_, e2) in &self.entries {
                if numeric(pl) {
                    let fr = e2.r.val;
                    let pr = e2.r.size;
                    if fr > fl {
                        let new_l = (pl * fr + (pr - available_w) * fl) / (fr - fl);
                        let new_r = (pr * (1.0 - fl) + (pl - available_w) * (1.0 - fr)) / (fr - fl);
                        if new_l + new_r > ml + mr {
                            ml = new_l;
                            mr = new_r;
                        }
                    }
                }
                if numeric(pb) {
                    let ft = e2.t.val;
                    let pt = e2.t.size;
                    if ft > fb {
                        let new_b = (pb * ft + (pt - available_h) * fb) / (ft - fb);
                        let new_t = (pt * (1.0 - fb) + (pb - available_h) * (1.0 - ft)) / (ft - fb);
                        if new_b + new_t > mb + mt {
                            mb = new_b;
                            mt = new_t;
                        }
                    }
                }
            }
        }

        let (max_w, max_h) = max_space(fig);
        if max_w != 0.0 {
            let rw = (ml + mr) / max_w;
            if rw > 1.0 {
                ml /= rw;
                mr /= rw;
            }
        }
        if max_h != 0.0 {
            let rh = (mb + mt) / max_h;
            if rh > 1.0 {
                mb /= rh;
                mt /= rh;
            }
        }

        let l = js_round(ml) + res.l;
        let r = js_round(mr) + res.r;
        let t = js_round(mt) + res.t;
        let b = js_round(mb) + res.b;
        Size {
            l,
            r,
            t,
            b,
            p: js_round(margin.pad),
            w: js_round(width) - l - r,
            h: js_round(height) - t - b,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fig(layout: serde_json::Value) -> FullFigure {
        crate::native::supply_defaults(
            &json!({"data": [{"y": [1, 2]}], "layout": layout}),
            700.0,
            500.0,
        )
        .expect("eligible")
    }

    #[test]
    fn requested_margins_without_pushes() {
        let f = fig(json!({}));
        let mut am = AutoMargin::new();
        let s = am.solve(&f);
        assert_eq!(s, init(&f));
        assert_eq!(
            (s.l, s.r, s.t, s.b, s.w, s.h),
            (80.0, 80.0, 100.0, 80.0, 540.0, 320.0)
        );
    }

    #[test]
    fn legend_push_widens_the_right_margin() {
        // The legend of `titles_and_legend`: 86 px wide at x = 1.02 of a
        // 512 px plot gives r = 108 (goldens: _size.r 108, w 512).
        let f = fig(json!({}));
        let mut am = AutoMargin::new();
        am.set(
            &f,
            "legend",
            Some(Opts::from(Push {
                x: 1.02,
                y: 1.0,
                l: 0.0,
                r: 86.0,
                t: 0.0,
                b: 48.0,
            })),
        );
        let s = am.solve(&f);
        assert_eq!((s.l, s.r, s.w), (80.0, 108.0, 512.0));
    }

    #[test]
    fn unallowed_pushes_are_dropped() {
        let f = fig(json!({}));
        let mut am = AutoMargin::new();
        am.set(
            &f,
            "x.automargin",
            Some(Opts::from(Push {
                x: 0.0,
                y: 0.0,
                l: 0.0,
                r: 0.0,
                t: 0.0,
                b: 200.0,
            })),
        );
        assert!(am.solve(&f).b > 80.0);
        am.clear_ids();
        assert_eq!(am.solve(&f).b, 80.0);
    }

    #[test]
    fn margin_change_has_one_px_tolerance() {
        let a = Size {
            l: 80.0,
            r: 80.0,
            t: 100.0,
            b: 80.0,
            w: 540.0,
            h: 320.0,
            p: 0.0,
        };
        let mut b = a;
        b.r = 81.0;
        b.w = 539.0;
        assert!(!did_margin_change(&a, &b));
        b.r = 82.0;
        b.w = 538.0;
        assert!(did_margin_change(&a, &b));
    }
}
