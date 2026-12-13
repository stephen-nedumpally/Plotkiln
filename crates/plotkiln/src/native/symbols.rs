//! Marker symbols on the native route, ported from plotly.js.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`:
//!
//! - src/components/drawing/symbol_defs.js: all 55 symbol path functions
//!   (numbers 0 to 54) with their `noDot`, `needLine`, `noFill` and
//!   `backoff` flags. The gate refuses `marker.angle` and
//!   `marker.standoff`, so `align` always returns the path unchanged and is
//!   not ported;
//! - src/components/drawing/index.js: `symbolNumber` and `makePointPath`
//!   (the dot drawn for symbols 200 and up).
//!
//! Each function builds its path by string concatenation in JavaScript, so
//! numbers here are printed with [`js_string`] and the literal `-` signs
//! stay literal: a radius of 0 gives `-0`, as plotly.js prints it.

use std::f64::consts::PI;

use super::jsnum::{js_round, js_string};

const SQRT2: f64 = std::f64::consts::SQRT_2;
/// `Math.sqrt(3)`.
const SQRT3: f64 = 1.7320508075688772;

/// One marker symbol: its name, its path function and its flags. Only
/// scattergl reads `noDot`, `needLine` and `noFill`; they are kept so the
/// table matches symbol_defs.js (checked by the tests).
#[derive(Clone, Copy)]
#[allow(dead_code)]
pub(crate) struct Symbol {
    pub name: &'static str,
    pub f: fn(f64) -> String,
    /// No `-dot` variant (the name list leaves it out).
    pub no_dot: bool,
    /// Drawn with lines only (scattergl uses this).
    pub need_line: bool,
    /// Never filled (scattergl uses this).
    pub no_fill: bool,
    /// How far a line backs off at this symbol (`line.backoff: 'auto'`).
    pub backoff: f64,
}

/// The `-dot` path that `makePointPath` appends for symbols 200 and up.
pub const DOT_PATH: &str = "M0,0.5L0.5,0L0,-0.5L-0.5,0Z";

/// A piece of a path string: literal text or a number printed as
/// JavaScript prints it.
enum P<'a> {
    S(&'a str),
    N(f64),
}
use P::{N, S};

fn cat(parts: &[P<'_>]) -> String {
    let mut s = String::new();
    for p in parts {
        match p {
            S(t) => s.push_str(t),
            N(x) => s.push_str(&js_string(*x)),
        }
    }
    s
}

/// d3's `round(x, 2)` as symbol_defs.js defines it.
fn round2(x: f64) -> f64 {
    js_round(x * 100.0) / 100.0
}

fn sym_circle(r: f64) -> String {
    let rs = round2(r);
    // `standoff` is unset, so the circle is returned without `align`.
    cat(&[
        S("M"),
        N(rs),
        S(",0A"),
        N(rs),
        S(","),
        N(rs),
        S(" 0 1,1 0,-"),
        N(rs),
        S("A"),
        N(rs),
        S(","),
        N(rs),
        S(" 0 0,1 "),
        N(rs),
        S(",0Z"),
    ])
}

fn sym_square(r: f64) -> String {
    let rs = round2(r);
    cat(&[
        S("M"),
        N(rs),
        S(","),
        N(rs),
        S("H-"),
        N(rs),
        S("V-"),
        N(rs),
        S("H"),
        N(rs),
        S("Z"),
    ])
}

fn sym_diamond(r: f64) -> String {
    let rd = round2(r * 1.3);
    cat(&[
        S("M"),
        N(rd),
        S(",0L0,"),
        N(rd),
        S("L-"),
        N(rd),
        S(",0L0,-"),
        N(rd),
        S("Z"),
    ])
}

fn sym_cross(r: f64) -> String {
    let rc = round2(r * 0.4);
    let rc2 = round2(r * 1.2);
    cat(&[
        S("M"),
        N(rc2),
        S(","),
        N(rc),
        S("H"),
        N(rc),
        S("V"),
        N(rc2),
        S("H-"),
        N(rc),
        S("V"),
        N(rc),
        S("H-"),
        N(rc2),
        S("V-"),
        N(rc),
        S("H-"),
        N(rc),
        S("V-"),
        N(rc2),
        S("H"),
        N(rc),
        S("V-"),
        N(rc),
        S("H"),
        N(rc2),
        S("Z"),
    ])
}

fn sym_x(r: f64) -> String {
    let rx = round2(r * 0.8 / SQRT2);
    let ne = cat(&[S("l"), N(rx), S(","), N(rx)]);
    let se = cat(&[S("l"), N(rx), S(",-"), N(rx)]);
    let sw = cat(&[S("l-"), N(rx), S(",-"), N(rx)]);
    let nw = cat(&[S("l-"), N(rx), S(","), N(rx)]);
    cat(&[
        S("M0,"),
        N(rx),
        S(&ne),
        S(&se),
        S(&sw),
        S(&se),
        S(&sw),
        S(&nw),
        S(&sw),
        S(&nw),
        S(&ne),
        S(&nw),
        S(&ne),
        S("Z"),
    ])
}

fn sym_triangle_up(r: f64) -> String {
    let rt = round2(r * 2.0 / SQRT3);
    let r2 = round2(r / 2.0);
    let rs = round2(r);
    cat(&[
        S("M-"),
        N(rt),
        S(","),
        N(r2),
        S("H"),
        N(rt),
        S("L0,-"),
        N(rs),
        S("Z"),
    ])
}

fn sym_triangle_down(r: f64) -> String {
    let rt = round2(r * 2.0 / SQRT3);
    let r2 = round2(r / 2.0);
    let rs = round2(r);
    cat(&[
        S("M-"),
        N(rt),
        S(",-"),
        N(r2),
        S("H"),
        N(rt),
        S("L0,"),
        N(rs),
        S("Z"),
    ])
}

fn sym_triangle_left(r: f64) -> String {
    let rt = round2(r * 2.0 / SQRT3);
    let r2 = round2(r / 2.0);
    let rs = round2(r);
    cat(&[
        S("M"),
        N(r2),
        S(",-"),
        N(rt),
        S("V"),
        N(rt),
        S("L-"),
        N(rs),
        S(",0Z"),
    ])
}

fn sym_triangle_right(r: f64) -> String {
    let rt = round2(r * 2.0 / SQRT3);
    let r2 = round2(r / 2.0);
    let rs = round2(r);
    cat(&[
        S("M-"),
        N(r2),
        S(",-"),
        N(rt),
        S("V"),
        N(rt),
        S("L"),
        N(rs),
        S(",0Z"),
    ])
}

fn sym_triangle_ne(r: f64) -> String {
    let r1 = round2(r * 0.6);
    let r2 = round2(r * 1.2);
    cat(&[
        S("M-"),
        N(r2),
        S(",-"),
        N(r1),
        S("H"),
        N(r1),
        S("V"),
        N(r2),
        S("Z"),
    ])
}

fn sym_triangle_se(r: f64) -> String {
    let r1 = round2(r * 0.6);
    let r2 = round2(r * 1.2);
    cat(&[
        S("M"),
        N(r1),
        S(",-"),
        N(r2),
        S("V"),
        N(r1),
        S("H-"),
        N(r2),
        S("Z"),
    ])
}

fn sym_triangle_sw(r: f64) -> String {
    let r1 = round2(r * 0.6);
    let r2 = round2(r * 1.2);
    cat(&[
        S("M"),
        N(r2),
        S(","),
        N(r1),
        S("H-"),
        N(r1),
        S("V-"),
        N(r2),
        S("Z"),
    ])
}

fn sym_triangle_nw(r: f64) -> String {
    let r1 = round2(r * 0.6);
    let r2 = round2(r * 1.2);
    cat(&[
        S("M-"),
        N(r1),
        S(","),
        N(r2),
        S("V-"),
        N(r1),
        S("H"),
        N(r2),
        S("Z"),
    ])
}

fn sym_pentagon(r: f64) -> String {
    let x1 = round2(r * 0.951);
    let x2 = round2(r * 0.588);
    let y0 = round2(-r);
    let y1 = round2(r * -0.309);
    let y2 = round2(r * 0.809);
    cat(&[
        S("M"),
        N(x1),
        S(","),
        N(y1),
        S("L"),
        N(x2),
        S(","),
        N(y2),
        S("H-"),
        N(x2),
        S("L-"),
        N(x1),
        S(","),
        N(y1),
        S("L0,"),
        N(y0),
        S("Z"),
    ])
}

fn sym_hexagon(r: f64) -> String {
    let y0 = round2(r);
    let y1 = round2(r / 2.0);
    let x = round2(r * SQRT3 / 2.0);
    cat(&[
        S("M"),
        N(x),
        S(",-"),
        N(y1),
        S("V"),
        N(y1),
        S("L0,"),
        N(y0),
        S("L-"),
        N(x),
        S(","),
        N(y1),
        S("V-"),
        N(y1),
        S("L0,-"),
        N(y0),
        S("Z"),
    ])
}

fn sym_hexagon2(r: f64) -> String {
    let x0 = round2(r);
    let x1 = round2(r / 2.0);
    let y = round2(r * SQRT3 / 2.0);
    cat(&[
        S("M-"),
        N(x1),
        S(","),
        N(y),
        S("H"),
        N(x1),
        S("L"),
        N(x0),
        S(",0L"),
        N(x1),
        S(",-"),
        N(y),
        S("H-"),
        N(x1),
        S("L-"),
        N(x0),
        S(",0Z"),
    ])
}

fn sym_octagon(r: f64) -> String {
    let a = round2(r * 0.924);
    let b = round2(r * 0.383);
    cat(&[
        S("M-"),
        N(b),
        S(",-"),
        N(a),
        S("H"),
        N(b),
        S("L"),
        N(a),
        S(",-"),
        N(b),
        S("V"),
        N(b),
        S("L"),
        N(b),
        S(","),
        N(a),
        S("H-"),
        N(b),
        S("L-"),
        N(a),
        S(","),
        N(b),
        S("V-"),
        N(b),
        S("Z"),
    ])
}

fn sym_star(r: f64) -> String {
    let rs = r * 1.4;
    let x1 = round2(rs * 0.225);
    let x2 = round2(rs * 0.951);
    let x3 = round2(rs * 0.363);
    let x4 = round2(rs * 0.588);
    let y0 = round2(-rs);
    let y1 = round2(rs * -0.309);
    let y3 = round2(rs * 0.118);
    let y4 = round2(rs * 0.809);
    let y5 = round2(rs * 0.382);
    cat(&[
        S("M"),
        N(x1),
        S(","),
        N(y1),
        S("H"),
        N(x2),
        S("L"),
        N(x3),
        S(","),
        N(y3),
        S("L"),
        N(x4),
        S(","),
        N(y4),
        S("L0,"),
        N(y5),
        S("L-"),
        N(x4),
        S(","),
        N(y4),
        S("L-"),
        N(x3),
        S(","),
        N(y3),
        S("L-"),
        N(x2),
        S(","),
        N(y1),
        S("H-"),
        N(x1),
        S("L0,"),
        N(y0),
        S("Z"),
    ])
}

fn sym_hexagram(r: f64) -> String {
    let y = round2(r * 0.66);
    let x1 = round2(r * 0.38);
    let x2 = round2(r * 0.76);
    cat(&[
        S("M-"),
        N(x2),
        S(",0l-"),
        N(x1),
        S(",-"),
        N(y),
        S("h"),
        N(x2),
        S("l"),
        N(x1),
        S(",-"),
        N(y),
        S("l"),
        N(x1),
        S(","),
        N(y),
        S("h"),
        N(x2),
        S("l-"),
        N(x1),
        S(","),
        N(y),
        S("l"),
        N(x1),
        S(","),
        N(y),
        S("h-"),
        N(x2),
        S("l-"),
        N(x1),
        S(","),
        N(y),
        S("l-"),
        N(x1),
        S(",-"),
        N(y),
        S("h-"),
        N(x2),
        S("Z"),
    ])
}

fn sym_star_triangle_up(r: f64) -> String {
    let x = round2(r * SQRT3 * 0.8);
    let y1 = round2(r * 0.8);
    let y2 = round2(r * 1.6);
    let rc = round2(r * 4.0);
    let a_part = cat(&[S("A "), N(rc), S(","), N(rc), S(" 0 0 1 ")]);
    cat(&[
        S("M-"),
        N(x),
        S(","),
        N(y1),
        S(&a_part),
        N(x),
        S(","),
        N(y1),
        S(&a_part),
        S("0,-"),
        N(y2),
        S(&a_part),
        S("-"),
        N(x),
        S(","),
        N(y1),
        S("Z"),
    ])
}

fn sym_star_triangle_down(r: f64) -> String {
    let x = round2(r * SQRT3 * 0.8);
    let y1 = round2(r * 0.8);
    let y2 = round2(r * 1.6);
    let rc = round2(r * 4.0);
    let a_part = cat(&[S("A "), N(rc), S(","), N(rc), S(" 0 0 1 ")]);
    cat(&[
        S("M"),
        N(x),
        S(",-"),
        N(y1),
        S(&a_part),
        S("-"),
        N(x),
        S(",-"),
        N(y1),
        S(&a_part),
        S("0,"),
        N(y2),
        S(&a_part),
        N(x),
        S(",-"),
        N(y1),
        S("Z"),
    ])
}

fn sym_star_square(r: f64) -> String {
    let rp = round2(r * 1.1);
    let rc = round2(r * 2.0);
    let a_part = cat(&[S("A "), N(rc), S(","), N(rc), S(" 0 0 1 ")]);
    cat(&[
        S("M-"),
        N(rp),
        S(",-"),
        N(rp),
        S(&a_part),
        S("-"),
        N(rp),
        S(","),
        N(rp),
        S(&a_part),
        N(rp),
        S(","),
        N(rp),
        S(&a_part),
        N(rp),
        S(",-"),
        N(rp),
        S(&a_part),
        S("-"),
        N(rp),
        S(",-"),
        N(rp),
        S("Z"),
    ])
}

fn sym_star_diamond(r: f64) -> String {
    let rp = round2(r * 1.4);
    let rc = round2(r * 1.9);
    let a_part = cat(&[S("A "), N(rc), S(","), N(rc), S(" 0 0 1 ")]);
    cat(&[
        S("M-"),
        N(rp),
        S(",0"),
        S(&a_part),
        S("0,"),
        N(rp),
        S(&a_part),
        N(rp),
        S(",0"),
        S(&a_part),
        S("0,-"),
        N(rp),
        S(&a_part),
        S("-"),
        N(rp),
        S(",0"),
        S("Z"),
    ])
}

fn sym_diamond_tall(r: f64) -> String {
    let x = round2(r * 0.7);
    let y = round2(r * 1.4);
    cat(&[
        S("M0,"),
        N(y),
        S("L"),
        N(x),
        S(",0L0,-"),
        N(y),
        S("L-"),
        N(x),
        S(",0Z"),
    ])
}

fn sym_diamond_wide(r: f64) -> String {
    let x = round2(r * 1.4);
    let y = round2(r * 0.7);
    cat(&[
        S("M0,"),
        N(y),
        S("L"),
        N(x),
        S(",0L0,-"),
        N(y),
        S("L-"),
        N(x),
        S(",0Z"),
    ])
}

fn sym_hourglass(r: f64) -> String {
    let rs = round2(r);
    cat(&[
        S("M"),
        N(rs),
        S(","),
        N(rs),
        S("H-"),
        N(rs),
        S("L"),
        N(rs),
        S(",-"),
        N(rs),
        S("H-"),
        N(rs),
        S("Z"),
    ])
}

fn sym_bowtie(r: f64) -> String {
    let rs = round2(r);
    cat(&[
        S("M"),
        N(rs),
        S(","),
        N(rs),
        S("V-"),
        N(rs),
        S("L-"),
        N(rs),
        S(","),
        N(rs),
        S("V-"),
        N(rs),
        S("Z"),
    ])
}

fn sym_circle_cross(r: f64) -> String {
    let rs = round2(r);
    cat(&[
        S("M0,"),
        N(rs),
        S("V-"),
        N(rs),
        S("M"),
        N(rs),
        S(",0H-"),
        N(rs),
        S("M"),
        N(rs),
        S(",0A"),
        N(rs),
        S(","),
        N(rs),
        S(" 0 1,1 0,-"),
        N(rs),
        S("A"),
        N(rs),
        S(","),
        N(rs),
        S(" 0 0,1 "),
        N(rs),
        S(",0Z"),
    ])
}

fn sym_circle_x(r: f64) -> String {
    let rs = round2(r);
    let rc = round2(r / SQRT2);
    cat(&[
        S("M"),
        N(rc),
        S(","),
        N(rc),
        S("L-"),
        N(rc),
        S(",-"),
        N(rc),
        S("M"),
        N(rc),
        S(",-"),
        N(rc),
        S("L-"),
        N(rc),
        S(","),
        N(rc),
        S("M"),
        N(rs),
        S(",0A"),
        N(rs),
        S(","),
        N(rs),
        S(" 0 1,1 0,-"),
        N(rs),
        S("A"),
        N(rs),
        S(","),
        N(rs),
        S(" 0 0,1 "),
        N(rs),
        S(",0Z"),
    ])
}

fn sym_square_cross(r: f64) -> String {
    let rs = round2(r);
    cat(&[
        S("M0,"),
        N(rs),
        S("V-"),
        N(rs),
        S("M"),
        N(rs),
        S(",0H-"),
        N(rs),
        S("M"),
        N(rs),
        S(","),
        N(rs),
        S("H-"),
        N(rs),
        S("V-"),
        N(rs),
        S("H"),
        N(rs),
        S("Z"),
    ])
}

fn sym_square_x(r: f64) -> String {
    let rs = round2(r);
    cat(&[
        S("M"),
        N(rs),
        S(","),
        N(rs),
        S("L-"),
        N(rs),
        S(",-"),
        N(rs),
        S("M"),
        N(rs),
        S(",-"),
        N(rs),
        S("L-"),
        N(rs),
        S(","),
        N(rs),
        S("M"),
        N(rs),
        S(","),
        N(rs),
        S("H-"),
        N(rs),
        S("V-"),
        N(rs),
        S("H"),
        N(rs),
        S("Z"),
    ])
}

fn sym_diamond_cross(r: f64) -> String {
    let rd = round2(r * 1.3);
    cat(&[
        S("M"),
        N(rd),
        S(",0L0,"),
        N(rd),
        S("L-"),
        N(rd),
        S(",0L0,-"),
        N(rd),
        S("Z"),
        S("M0,-"),
        N(rd),
        S("V"),
        N(rd),
        S("M-"),
        N(rd),
        S(",0H"),
        N(rd),
    ])
}

fn sym_diamond_x(r: f64) -> String {
    let rd = round2(r * 1.3);
    let r2 = round2(r * 0.65);
    cat(&[
        S("M"),
        N(rd),
        S(",0L0,"),
        N(rd),
        S("L-"),
        N(rd),
        S(",0L0,-"),
        N(rd),
        S("Z"),
        S("M-"),
        N(r2),
        S(",-"),
        N(r2),
        S("L"),
        N(r2),
        S(","),
        N(r2),
        S("M-"),
        N(r2),
        S(","),
        N(r2),
        S("L"),
        N(r2),
        S(",-"),
        N(r2),
    ])
}

fn sym_cross_thin(r: f64) -> String {
    let rc = round2(r * 1.4);
    cat(&[
        S("M0,"),
        N(rc),
        S("V-"),
        N(rc),
        S("M"),
        N(rc),
        S(",0H-"),
        N(rc),
    ])
}

fn sym_x_thin(r: f64) -> String {
    let rx = round2(r);
    cat(&[
        S("M"),
        N(rx),
        S(","),
        N(rx),
        S("L-"),
        N(rx),
        S(",-"),
        N(rx),
        S("M"),
        N(rx),
        S(",-"),
        N(rx),
        S("L-"),
        N(rx),
        S(","),
        N(rx),
    ])
}

fn sym_asterisk(r: f64) -> String {
    let rc = round2(r * 1.2);
    let rs = round2(r * 0.85);
    cat(&[
        S("M0,"),
        N(rc),
        S("V-"),
        N(rc),
        S("M"),
        N(rc),
        S(",0H-"),
        N(rc),
        S("M"),
        N(rs),
        S(","),
        N(rs),
        S("L-"),
        N(rs),
        S(",-"),
        N(rs),
        S("M"),
        N(rs),
        S(",-"),
        N(rs),
        S("L-"),
        N(rs),
        S(","),
        N(rs),
    ])
}

fn sym_hash(r: f64) -> String {
    let r1 = round2(r / 2.0);
    let r2 = round2(r);
    cat(&[
        S("M"),
        N(r1),
        S(","),
        N(r2),
        S("V-"),
        N(r2),
        S("M"),
        N(r1 - r2),
        S(",-"),
        N(r2),
        S("V"),
        N(r2),
        S("M"),
        N(r2),
        S(","),
        N(r1),
        S("H-"),
        N(r2),
        S("M-"),
        N(r2),
        S(","),
        N(r1 - r2),
        S("H"),
        N(r2),
    ])
}

fn sym_y_up(r: f64) -> String {
    let x = round2(r * 1.2);
    let y0 = round2(r * 1.6);
    let y1 = round2(r * 0.8);
    cat(&[
        S("M-"),
        N(x),
        S(","),
        N(y1),
        S("L0,0M"),
        N(x),
        S(","),
        N(y1),
        S("L0,0M0,-"),
        N(y0),
        S("L0,0"),
    ])
}

fn sym_y_down(r: f64) -> String {
    let x = round2(r * 1.2);
    let y0 = round2(r * 1.6);
    let y1 = round2(r * 0.8);
    cat(&[
        S("M-"),
        N(x),
        S(",-"),
        N(y1),
        S("L0,0M"),
        N(x),
        S(",-"),
        N(y1),
        S("L0,0M0,"),
        N(y0),
        S("L0,0"),
    ])
}

fn sym_y_left(r: f64) -> String {
    let y = round2(r * 1.2);
    let x0 = round2(r * 1.6);
    let x1 = round2(r * 0.8);
    cat(&[
        S("M"),
        N(x1),
        S(","),
        N(y),
        S("L0,0M"),
        N(x1),
        S(",-"),
        N(y),
        S("L0,0M-"),
        N(x0),
        S(",0L0,0"),
    ])
}

fn sym_y_right(r: f64) -> String {
    let y = round2(r * 1.2);
    let x0 = round2(r * 1.6);
    let x1 = round2(r * 0.8);
    cat(&[
        S("M-"),
        N(x1),
        S(","),
        N(y),
        S("L0,0M-"),
        N(x1),
        S(",-"),
        N(y),
        S("L0,0M"),
        N(x0),
        S(",0L0,0"),
    ])
}

fn sym_line_ew(r: f64) -> String {
    let rc = round2(r * 1.4);
    cat(&[S("M"), N(rc), S(",0H-"), N(rc)])
}

fn sym_line_ns(r: f64) -> String {
    let rc = round2(r * 1.4);
    cat(&[S("M0,"), N(rc), S("V-"), N(rc)])
}

fn sym_line_ne(r: f64) -> String {
    let rx = round2(r);
    cat(&[S("M"), N(rx), S(",-"), N(rx), S("L-"), N(rx), S(","), N(rx)])
}

fn sym_line_nw(r: f64) -> String {
    let rx = round2(r);
    cat(&[S("M"), N(rx), S(","), N(rx), S("L-"), N(rx), S(",-"), N(rx)])
}

fn sym_arrow_up(r: f64) -> String {
    let rx = round2(r);
    let ry = round2(r * 2.0);
    cat(&[S("M0,0L-"), N(rx), S(","), N(ry), S("H"), N(rx), S("Z")])
}

fn sym_arrow_down(r: f64) -> String {
    let rx = round2(r);
    let ry = round2(r * 2.0);
    cat(&[S("M0,0L-"), N(rx), S(",-"), N(ry), S("H"), N(rx), S("Z")])
}

fn sym_arrow_left(r: f64) -> String {
    let rx = round2(r * 2.0);
    let ry = round2(r);
    cat(&[S("M0,0L"), N(rx), S(",-"), N(ry), S("V"), N(ry), S("Z")])
}

fn sym_arrow_right(r: f64) -> String {
    let rx = round2(r * 2.0);
    let ry = round2(r);
    cat(&[S("M0,0L-"), N(rx), S(",-"), N(ry), S("V"), N(ry), S("Z")])
}

fn sym_arrow_bar_up(r: f64) -> String {
    let rx = round2(r);
    let ry = round2(r * 2.0);
    cat(&[
        S("M-"),
        N(rx),
        S(",0H"),
        N(rx),
        S("M0,0L-"),
        N(rx),
        S(","),
        N(ry),
        S("H"),
        N(rx),
        S("Z"),
    ])
}

fn sym_arrow_bar_down(r: f64) -> String {
    let rx = round2(r);
    let ry = round2(r * 2.0);
    cat(&[
        S("M-"),
        N(rx),
        S(",0H"),
        N(rx),
        S("M0,0L-"),
        N(rx),
        S(",-"),
        N(ry),
        S("H"),
        N(rx),
        S("Z"),
    ])
}

fn sym_arrow_bar_left(r: f64) -> String {
    let rx = round2(r * 2.0);
    let ry = round2(r);
    cat(&[
        S("M0,-"),
        N(ry),
        S("V"),
        N(ry),
        S("M0,0L"),
        N(rx),
        S(",-"),
        N(ry),
        S("V"),
        N(ry),
        S("Z"),
    ])
}

fn sym_arrow_bar_right(r: f64) -> String {
    let rx = round2(r * 2.0);
    let ry = round2(r);
    cat(&[
        S("M0,-"),
        N(ry),
        S("V"),
        N(ry),
        S("M0,0L-"),
        N(rx),
        S(",-"),
        N(ry),
        S("V"),
        N(ry),
        S("Z"),
    ])
}

fn sym_arrow(r: f64) -> String {
    let head_angle = PI / 2.5;
    let x = 2.0 * r * head_angle.cos();
    let y = 2.0 * r * head_angle.sin();
    cat(&[
        S("M0,0"),
        S("L"),
        N(-x),
        S(","),
        N(y),
        S("L"),
        N(x),
        S(","),
        N(y),
        S("Z"),
    ])
}

fn sym_arrow_wide(r: f64) -> String {
    let head_angle = PI / 4.0;
    let x = 2.0 * r * head_angle.cos();
    let y = 2.0 * r * head_angle.sin();
    cat(&[
        S("M0,0"),
        S("L"),
        N(-x),
        S(","),
        N(y),
        S("A "),
        N(2.0 * r),
        S(","),
        N(2.0 * r),
        S(" 0 0 1 "),
        N(x),
        S(","),
        N(y),
        S("Z"),
    ])
}

pub(crate) const SYMBOLS: [Symbol; 55] = [
    Symbol {
        name: "circle",
        f: sym_circle,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "square",
        f: sym_square,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "diamond",
        f: sym_diamond,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "cross",
        f: sym_cross,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "x",
        f: sym_x,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "triangle-up",
        f: sym_triangle_up,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "triangle-down",
        f: sym_triangle_down,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "triangle-left",
        f: sym_triangle_left,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "triangle-right",
        f: sym_triangle_right,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "triangle-ne",
        f: sym_triangle_ne,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "triangle-se",
        f: sym_triangle_se,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "triangle-sw",
        f: sym_triangle_sw,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "triangle-nw",
        f: sym_triangle_nw,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "pentagon",
        f: sym_pentagon,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "hexagon",
        f: sym_hexagon,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "hexagon2",
        f: sym_hexagon2,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "octagon",
        f: sym_octagon,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "star",
        f: sym_star,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "hexagram",
        f: sym_hexagram,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "star-triangle-up",
        f: sym_star_triangle_up,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "star-triangle-down",
        f: sym_star_triangle_down,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "star-square",
        f: sym_star_square,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "star-diamond",
        f: sym_star_diamond,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "diamond-tall",
        f: sym_diamond_tall,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "diamond-wide",
        f: sym_diamond_wide,
        no_dot: false,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "hourglass",
        f: sym_hourglass,
        no_dot: true,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "bowtie",
        f: sym_bowtie,
        no_dot: true,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "circle-cross",
        f: sym_circle_cross,
        no_dot: true,
        need_line: true,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "circle-x",
        f: sym_circle_x,
        no_dot: true,
        need_line: true,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "square-cross",
        f: sym_square_cross,
        no_dot: true,
        need_line: true,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "square-x",
        f: sym_square_x,
        no_dot: true,
        need_line: true,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "diamond-cross",
        f: sym_diamond_cross,
        no_dot: true,
        need_line: true,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "diamond-x",
        f: sym_diamond_x,
        no_dot: true,
        need_line: true,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "cross-thin",
        f: sym_cross_thin,
        no_dot: true,
        need_line: true,
        no_fill: true,
        backoff: 0.0,
    },
    Symbol {
        name: "x-thin",
        f: sym_x_thin,
        no_dot: true,
        need_line: true,
        no_fill: true,
        backoff: 0.0,
    },
    Symbol {
        name: "asterisk",
        f: sym_asterisk,
        no_dot: true,
        need_line: true,
        no_fill: true,
        backoff: 0.0,
    },
    Symbol {
        name: "hash",
        f: sym_hash,
        no_dot: false,
        need_line: true,
        no_fill: true,
        backoff: 0.0,
    },
    Symbol {
        name: "y-up",
        f: sym_y_up,
        no_dot: true,
        need_line: true,
        no_fill: true,
        backoff: 0.0,
    },
    Symbol {
        name: "y-down",
        f: sym_y_down,
        no_dot: true,
        need_line: true,
        no_fill: true,
        backoff: 0.0,
    },
    Symbol {
        name: "y-left",
        f: sym_y_left,
        no_dot: true,
        need_line: true,
        no_fill: true,
        backoff: 0.0,
    },
    Symbol {
        name: "y-right",
        f: sym_y_right,
        no_dot: true,
        need_line: true,
        no_fill: true,
        backoff: 0.0,
    },
    Symbol {
        name: "line-ew",
        f: sym_line_ew,
        no_dot: true,
        need_line: true,
        no_fill: true,
        backoff: 0.0,
    },
    Symbol {
        name: "line-ns",
        f: sym_line_ns,
        no_dot: true,
        need_line: true,
        no_fill: true,
        backoff: 0.0,
    },
    Symbol {
        name: "line-ne",
        f: sym_line_ne,
        no_dot: true,
        need_line: true,
        no_fill: true,
        backoff: 0.0,
    },
    Symbol {
        name: "line-nw",
        f: sym_line_nw,
        no_dot: true,
        need_line: true,
        no_fill: true,
        backoff: 0.0,
    },
    Symbol {
        name: "arrow-up",
        f: sym_arrow_up,
        no_dot: true,
        need_line: false,
        no_fill: false,
        backoff: 1.0,
    },
    Symbol {
        name: "arrow-down",
        f: sym_arrow_down,
        no_dot: true,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "arrow-left",
        f: sym_arrow_left,
        no_dot: true,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "arrow-right",
        f: sym_arrow_right,
        no_dot: true,
        need_line: false,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "arrow-bar-up",
        f: sym_arrow_bar_up,
        no_dot: true,
        need_line: true,
        no_fill: false,
        backoff: 1.0,
    },
    Symbol {
        name: "arrow-bar-down",
        f: sym_arrow_bar_down,
        no_dot: true,
        need_line: true,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "arrow-bar-left",
        f: sym_arrow_bar_left,
        no_dot: true,
        need_line: true,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "arrow-bar-right",
        f: sym_arrow_bar_right,
        no_dot: true,
        need_line: true,
        no_fill: false,
        backoff: 0.0,
    },
    Symbol {
        name: "arrow",
        f: sym_arrow,
        no_dot: true,
        need_line: false,
        no_fill: false,
        backoff: 0.9,
    },
    Symbol {
        name: "arrow-wide",
        f: sym_arrow_wide,
        no_dot: true,
        need_line: false,
        no_fill: false,
        backoff: 0.4,
    },
];

/// Looks a symbol name up (`symbolNames.indexOf`).
fn name_index(name: &str) -> Option<usize> {
    SYMBOLS.iter().position(|s| s.name == name)
}

/// `Drawing.symbolNumber`: a symbol number or name to its number, with
/// 100 for `-open` and 200 for `-dot`. Unknown names and out-of-range
/// numbers give 0 (circle). `v` is the value as JavaScript sees it: a
/// number, or a string.
pub fn symbol_number(v: &serde_json::Value) -> u32 {
    use super::coerce::{is_numeric, js_to_number};
    let mut x: f64;
    if is_numeric(v) {
        x = js_to_number(v);
    } else if let Some(s0) = v.as_str() {
        let mut s = s0.to_string();
        let mut vbase = 0.0;
        if let Some(i) = s.find("-open") {
            if i > 0 {
                vbase = 100.0;
                s = s.replacen("-open", "", 1);
            }
        }
        if let Some(i) = s.find("-dot") {
            if i > 0 {
                vbase += 200.0;
                s = s.replacen("-dot", "", 1);
            }
        }
        x = match name_index(&s) {
            Some(i) => i as f64 + vbase,
            None => -1.0,
        };
    } else {
        // `+v` of anything else (booleans, null, arrays) is not used: the
        // gate only lets numbers and strings through.
        x = js_to_number(v);
    }
    if x.is_nan() {
        x = 0.0;
    }
    if x % 100.0 >= 55.0 || x >= 400.0 {
        0
    } else {
        x.max(0.0).floor() as u32
    }
}

/// `Drawing.makePointPath` (with `angle` and `standoff` unset).
pub fn make_point_path(x: u32, r: f64) -> String {
    let mut p = (SYMBOLS[(x % 100) as usize].f)(r);
    if x >= 200 {
        p.push_str(DOT_PATH);
    }
    p
}

/// The symbol with this number (`x % 100`).
pub(crate) fn symbol(x: u32) -> &'static Symbol {
    &SYMBOLS[(x % 100) as usize]
}

/// `d.om`: an open marker (100 to 199, or 300 to 399).
pub fn is_open(x: u32) -> bool {
    x % 200 >= 100
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn golden() -> Value {
        let text = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/symbol_golden.json"
        ));
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn paths_match_plotly() {
        let g = golden();
        let radii: Vec<f64> = g["radii"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        let paths = g["paths"].as_object().unwrap();
        assert_eq!(paths.len(), SYMBOLS.len());
        for (i, sym) in SYMBOLS.iter().enumerate() {
            let want = paths[sym.name].as_array().unwrap();
            for (r, w) in radii.iter().zip(want) {
                assert_eq!((sym.f)(*r), w.as_str().unwrap(), "{} r={r}", sym.name);
            }
            assert_eq!(name_index(sym.name), Some(i));
        }
    }

    #[test]
    fn flags_match_plotly() {
        let g = golden();
        for (sym, f) in SYMBOLS.iter().zip(g["flags"].as_array().unwrap()) {
            assert_eq!(sym.name, f[0].as_str().unwrap());
            assert_eq!(sym.no_dot, f[1].as_bool().unwrap(), "{}", sym.name);
            assert_eq!(sym.need_line, f[2].as_bool().unwrap(), "{}", sym.name);
            assert_eq!(sym.no_fill, f[3].as_bool().unwrap(), "{}", sym.name);
            assert_eq!(sym.backoff, f[4].as_f64().unwrap(), "{}", sym.name);
        }
    }

    #[test]
    fn symbol_numbers_match_plotly() {
        let g = golden();
        for pair in g["numbers"].as_array().unwrap() {
            assert_eq!(
                symbol_number(&pair[0]) as u64,
                pair[1].as_u64().unwrap(),
                "{}",
                pair[0]
            );
        }
    }

    #[test]
    fn dot_and_open() {
        assert_eq!(
            make_point_path(200, 3.0),
            format!("{}{}", sym_circle(3.0), DOT_PATH)
        );
        assert_eq!(make_point_path(101, 3.0), sym_square(3.0));
        assert!(is_open(101) && is_open(301) && !is_open(201) && !is_open(1));
    }
}
