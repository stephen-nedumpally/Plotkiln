//! Colour parsing and the colour helpers plotly.js's drawing code uses.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`,
//! file `src/components/color/index.js`, and from culori 4.0.2 (MIT License,
//! Copyright (c) 2018 Dan Burzo), which that file uses for parsing and
//! formatting. plotly.js at this commit no longer uses tinycolor2.
//!
//! What is ported:
//!
//! - culori's `parse` with every parser the full culori bundle registers:
//!   named colours, `transparent`, hex (`#rgb`, `#rgba`, `#rrggbb`,
//!   `#rrggbbaa`), `rgb()`/`rgba()` and `hsl()`/`hsla()` in both the legacy
//!   comma syntax and the modern space syntax (with `/ alpha`, `none`,
//!   percentages, hue units), `hwb()`, `lab()`, `lch()`, `oklab()`,
//!   `oklch()`, and `color(<profile> ...)` for every profile culori knows.
//! - culori's conversion to sRGB for rgb, hsl, hwb, hsv, lab, lch, oklab,
//!   oklch, lab-d65, lch-d65, srgb-linear, display-p3, a98-rgb,
//!   prophoto-rgb, rec2020, xyz-d50 and xyz-d65. The exotic `color(--name
//!   ...)` profiles (cubehelix, din99o, hsi, ictcp, jzazbz, jzczhz, lchuv,
//!   luv, okhsl, okhsv, xyb, yiq) are recognised as valid, but
//!   [`Rgba::parse`] returns `None` for them: their conversions are not
//!   ported.
//! - plotly.js's `isValid`, `parse`, `rgb`, `rgbaString`, `opacity`,
//!   `addOpacity`, `combine`, `interpolate`, `mix`, `rgbaArray`, and the
//!   values `stroke`/`fill` write.
//!
//! Channels are kept as culori keeps them: `r`, `g`, `b` on a 0 to 1 scale,
//! not clamped (`rgb(300 0 0)` has `r = 300/255`), and NaN where culori
//! leaves a channel undefined (`none`). Formatting clamps and rounds, as
//! culori's `formatRgb` does.

use crate::native::coerce::js_number_to_string;

/// An sRGB colour as plotly.js's `Color.parse` returns it (a culori `rgb`
/// object with `alpha` filled in).
///
/// `r`, `g` and `b` are on culori's 0 to 1 scale and are not clamped; NaN
/// stands for a channel culori leaves undefined (`rgb(none 0 0)`), which
/// every formatter treats as 0. `a` is always set, in 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    /// Red, 0 to 1 (unclamped).
    pub r: f64,
    /// Green, 0 to 1 (unclamped).
    pub g: f64,
    /// Blue, 0 to 1 (unclamped).
    pub b: f64,
    /// Alpha, 0 to 1.
    pub a: f64,
}

/// Opaque black, what plotly.js's `parse` returns for an invalid colour.
pub const BLACK: Rgba = Rgba {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// `src/components/color/attributes.js` `defaults`: the default colorway.
pub const DEFAULTS: [&str; 10] = [
    "#1f77b4", "#ff7f0e", "#2ca02c", "#d62728", "#9467bd", "#8c564b", "#e377c2", "#7f7f7f",
    "#bcbd22", "#17becf",
];

/// `src/components/color/attributes.js` `defaultLine`.
pub const DEFAULT_LINE: &str = "#444";

/// `src/components/color/attributes.js` `lightLine`.
pub const LIGHT_LINE: &str = "#eee";

/// `src/components/color/attributes.js` `background`.
pub const BACKGROUND: &str = "#fff";

/// `src/components/color/attributes.js` `borderLine`.
pub const BORDER_LINE: &str = "#BEC8D9";

/// `src/components/color/attributes.js` `lightFraction`:
/// `100 * (0xe - 0x4) / (0xf - 0x4)`.
pub const LIGHT_FRACTION: f64 = 100.0 * (0xe - 0x4) as f64 / (0xf - 0x4) as f64;

impl Rgba {
    /// Parses a colour specifier as plotly.js's `toColor` does (trim,
    /// lower-case, reject bare hex digits, culori `parse` and conversion to
    /// rgb), then fills in alpha (`c.alpha ??= 1`). `None` when the string
    /// is not a colour, and for the exotic `color(--name ...)` profiles
    /// whose conversion is not ported (they are still [`is_valid`]).
    ///
    /// Port of `src/components/color/index.js` `toColor` and the non-black
    /// branch of `parse`.
    pub fn parse(s: &str) -> Option<Rgba> {
        let c = to_color(s)?;
        let (r, g, b, alpha) = to_rgb(&c)?;
        Some(Rgba {
            r,
            g,
            b,
            a: alpha.unwrap_or(1.0),
        })
    }
}

/// Whether `cstr` is a colour plotly.js accepts.
///
/// Port of `src/components/color/index.js` `isValid`.
pub fn is_valid(cstr: &str) -> bool {
    to_color(cstr).is_some()
}

/// plotly.js's `Color.parse`: the colour, or opaque black when it cannot
/// be parsed.
///
/// Port of `src/components/color/index.js` `parse` (without the warning).
pub fn parse(cstr: &str) -> Rgba {
    Rgba::parse(cstr).unwrap_or(BLACK)
}

/// `rgb(r, g, b)` with alpha dropped, as plotly.js writes `stroke` and
/// `fill` values.
///
/// Port of `src/components/color/index.js` `rgb`.
pub fn rgb(cstr: &str) -> String {
    let c = parse(cstr);
    format_rgb(c.r, c.g, c.b, Some(1.0))
}

/// `rgb(...)` or `rgba(..., a)` keeping alpha.
///
/// Port of `src/components/color/index.js` `rgbaString`.
pub fn rgba_string(cstr: &str) -> String {
    let c = parse(cstr);
    format_rgb(c.r, c.g, c.b, Some(c.a))
}

/// Alpha of a colour; 0 for an empty specifier (plotly.js's falsy case).
///
/// Port of `src/components/color/index.js` `opacity`.
pub fn opacity(cstr: &str) -> f64 {
    if cstr.is_empty() {
        0.0
    } else {
        parse(cstr).a
    }
}

/// The colour with its alpha replaced by `op` (clamped to 0..1).
///
/// Port of `src/components/color/index.js` `addOpacity`.
pub fn add_opacity(cstr: &str, op: f64) -> String {
    let c = parse(cstr);
    format_rgb(c.r, c.g, c.b, Some(clamp01(op)))
}

/// `front` composited over `back` (or over [`BACKGROUND`] when `back` is
/// `None` or empty), as an opaque `rgb(...)` string. A translucent `back`
/// is flattened against white.
///
/// Port of `src/components/color/index.js` `combine`.
pub fn combine(front: &str, back: Option<&str>) -> String {
    let fc = parse(front);
    let fa = fc.a;
    if fa == 1.0 {
        return format_rgb(fc.r, fc.g, fc.b, Some(fc.a));
    }
    let back = match back {
        Some(b) if !b.is_empty() => b,
        _ => BACKGROUND,
    };
    let bc = parse(back);
    let ba = bc.a;
    let over =
        |f: f64, b: f64| (if ba == 1.0 { b } else { 1.0 - ba + b * ba }) * (1.0 - fa) + f * fa;
    format_rgb(over(fc.r, bc.r), over(fc.g, bc.g), over(fc.b, bc.b), None)
}

/// Linear interpolation `factor * first + (1 - factor) * second`, alpha
/// ignored, as an `rgb(...)` string.
///
/// Port of `src/components/color/index.js` `interpolate`.
pub fn interpolate(first: &str, second: &str, factor: f64) -> String {
    let fc = parse(first);
    let sc = parse(second);
    let lerp = |a: f64, b: f64| factor * a + (1.0 - factor) * b;
    format_rgb(lerp(fc.r, sc.r), lerp(fc.g, sc.g), lerp(fc.b, sc.b), None)
}

/// Mixes two colours by `weight` percent (0 is all `c1`, 100 all `c2`),
/// weighting channels by the alpha difference as Sass does. Used for the
/// default `gridcolor` (`line_grid_defaults.js`).
///
/// Port of `src/components/color/index.js` `mix`.
pub fn mix(c1: &str, c2: &str, weight: f64) -> String {
    let c1 = parse(c1);
    let c2 = parse(c2);
    let p = weight / 100.0;
    let d = c2.a - c1.a;
    let w = 2.0 * p - 1.0;
    let w2 = ((if w * d == -1.0 {
        w
    } else {
        (w + d) / (1.0 + w * d)
    }) + 1.0)
        / 2.0;
    let w1 = 1.0 - w2;
    let blend = |x: f64, y: f64| w1 * x + w2 * y;
    format_rgb(
        blend(c1.r, c2.r),
        blend(c1.g, c2.g),
        blend(c1.b, c2.b),
        Some(c1.a * (1.0 - p) + c2.a * p),
    )
}

/// `[r, g, b, a]` with r, g, b clamped and scaled to 0..255 (unrounded)
/// and a clamped to 0..1.
///
/// Port of `src/components/color/index.js` `rgbaArray`.
pub fn rgba_array(cstr: &str) -> [f64; 4] {
    let c = parse(cstr);
    [
        clamp01(c.r) * 255.0,
        clamp01(c.g) * 255.0,
        clamp01(c.b) * 255.0,
        clamp01(c.a),
    ]
}

/// `[r, g, b, a]` (r, g, b in 0..255, unrounded) as a colour string.
///
/// Port of `src/components/color/index.js` `rgbaArrayToString`.
pub fn rgba_array_to_string(c: [f64; 4]) -> String {
    format_rgb(c[0] / 255.0, c[1] / 255.0, c[2] / 255.0, Some(c[3]))
}

/// The two style values plotly.js's `Color.stroke` / `Color.fill` set:
/// the colour as `rgb(r, g, b)` and its alpha for `stroke-opacity` /
/// `fill-opacity`.
#[derive(Clone, Debug, PartialEq)]
pub struct Paint {
    /// `rgb(r, g, b)` with spaces after the commas.
    pub color: String,
    /// The alpha, written by d3 as `String(alpha)`; see [`Paint::opacity_text`].
    pub opacity: f64,
}

impl Paint {
    /// The opacity as JavaScript's `String(number)` writes it (`1`, `0.5`).
    pub fn opacity_text(&self) -> String {
        js_number_to_string(self.opacity)
    }
}

/// Values of `Color.stroke(s, cstr)`: `stroke` and `stroke-opacity`.
///
/// Port of `src/components/color/index.js` `stroke`.
pub fn stroke(cstr: &str) -> Paint {
    Paint {
        color: rgb(cstr),
        opacity: parse(cstr).a,
    }
}

/// Values of `Color.fill(s, cstr)`: `fill` and `fill-opacity`.
///
/// Port of `src/components/color/index.js` `fill`.
pub fn fill(cstr: &str) -> Paint {
    stroke(cstr)
}

// ---------------------------------------------------------------------------
// plotly.js helpers

/// Port of the `clamp01` helper in `src/components/color/index.js`:
/// NaN maps to 0.
fn clamp01(v: f64) -> f64 {
    if v > 0.0 {
        if v > 1.0 {
            1.0
        } else {
            v
        }
    } else {
        0.0
    }
}

/// JavaScript `Math.round` (halves round up).
fn js_round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let f = x.floor();
    if x - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

/// JavaScript `Math.sign`.
fn js_sign(x: f64) -> f64 {
    if x.is_nan() || x == 0.0 {
        x
    } else if x > 0.0 {
        1.0
    } else {
        -1.0
    }
}

/// Port of `snap01` in `src/components/color/index.js`.
fn snap01(v: f64) -> f64 {
    js_round(v * 255e6) / 255e6
}

/// Port of `formatRgb` in `src/components/color/index.js` (snap, then
/// culori `formatRgb` / `serializeRgb` in `formatter.js`). `alpha` `None`
/// is culori's undefined alpha.
fn format_rgb(r: f64, g: f64, b: f64, alpha: Option<f64>) -> String {
    // culori formatter.js `clamp` and `fixup`.
    let clamp = |v: f64| {
        let v = if v.is_nan() { 0.0 } else { v };
        0f64.max(1f64.min(v))
    };
    let fixup = |v: f64| js_round(clamp(v) * 255.0);
    let r = fixup(snap01(r));
    let g = fixup(snap01(g));
    let b = fixup(snap01(b));
    match alpha {
        Some(a) if a != 1.0 => {
            // culori round.js `round(2)`.
            let a = js_round(clamp(a) * 100.0) / 100.0 + 0.0;
            format!(
                "rgba({}, {}, {}, {})",
                r as i64,
                g as i64,
                b as i64,
                js_number_to_string(a)
            )
        }
        _ => format!("rgb({}, {}, {})", r as i64, g as i64, b as i64),
    }
}

/// JavaScript `String.prototype.trim` white space.
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{d}'
            | ' '
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

/// Port of `toColor` in `src/components/color/index.js`, stopping before
/// the conversion to rgb: trim, lower-case, reject bare hex digits, parse.
fn to_color(cstr: &str) -> Option<Culori> {
    let s = cstr.trim_matches(is_js_space).to_lowercase();
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    culori_parse(&s)
}

// ---------------------------------------------------------------------------
// culori: parsing (src/parse.js and the per-mode parsers)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Rgb,
    Hsl,
    Hwb,
    Hsv,
    Lab,
    Lch,
    Lab65,
    Lch65,
    Oklab,
    Oklch,
    Lrgb,
    P3,
    A98,
    Prophoto,
    Rec2020,
    Xyz50,
    Xyz65,
    /// A profile culori parses but whose conversion is not ported.
    Other,
}

/// A culori colour object: mode, three channels (undefined is `None`) and
/// alpha.
#[derive(Clone, Copy, Debug)]
struct Culori {
    mode: Mode,
    c: [Option<f64>; 3],
    alpha: Option<f64>,
}

impl Culori {
    fn new(mode: Mode) -> Culori {
        Culori {
            mode,
            c: [None; 3],
            alpha: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Number,
    Percentage,
    Hue,
    None,
}

#[derive(Clone, Copy, Debug)]
struct Num {
    kind: Kind,
    value: f64,
}

const NONE: Num = Num {
    kind: Kind::None,
    value: f64::NAN,
};

#[derive(Clone, Debug)]
enum Tok {
    Function(String),
    Ident(String),
    N(Num),
    ParenClose,
    Alpha(Num),
}

fn digit_at(ch: &[char], i: usize) -> bool {
    ch.get(i).is_some_and(|c| c.is_ascii_digit())
}

/// culori `IdentStartCodePoint`.
fn ident_start(c: char) -> bool {
    !c.is_ascii() || c.is_ascii_alphabetic() || c == '_'
}

/// culori `IdentCodePoint`.
fn ident_code(c: char) -> bool {
    !c.is_ascii() || c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// Port of culori `parse.js` `is_num`.
fn is_num(ch: &[char], i: usize) -> bool {
    match ch.get(i) {
        Some('-') | Some('+') => {
            digit_at(ch, i + 1) || (ch.get(i + 1) == Some(&'.') && digit_at(ch, i + 2))
        }
        Some('.') => digit_at(ch, i + 1),
        _ => digit_at(ch, i),
    }
}

/// Port of culori `parse.js` `is_ident`.
fn is_ident(ch: &[char], i: usize) -> bool {
    let Some(&c) = ch.get(i) else {
        return false;
    };
    if ident_start(c) {
        return true;
    }
    if c == '-' {
        if ch.len() - i < 2 {
            return false;
        }
        let c1 = ch[i + 1];
        return c1 == '-' || ident_start(c1);
    }
    false
}

/// Port of culori `parse.js` `digits`.
fn digits(ch: &[char], i: &mut usize, out: &mut String) {
    while digit_at(ch, *i) {
        out.push(ch[*i]);
        *i += 1;
    }
}

/// Port of culori `parse.js` `ident`.
fn ident(ch: &[char], i: &mut usize) -> String {
    let mut v = String::new();
    while *i < ch.len() && ident_code(ch[*i]) {
        v.push(ch[*i]);
        *i += 1;
    }
    v
}

/// JavaScript `+str` for the decimal literals the culori tokenizer and the
/// legacy regexes produce (sign, digits, optional fraction and exponent).
fn decimal(s: &str) -> f64 {
    s.parse::<f64>().unwrap_or(f64::NAN)
}

/// Port of culori `parse.js` `num`. `None` is culori's `undefined` token
/// (an unknown unit), which always ends in an invalid colour.
fn num(ch: &[char], i: &mut usize) -> Option<Num> {
    let mut value = String::new();
    if matches!(ch.get(*i), Some('-') | Some('+')) {
        value.push(ch[*i]);
        *i += 1;
    }
    digits(ch, i, &mut value);
    if ch.get(*i) == Some(&'.') && digit_at(ch, *i + 1) {
        value.push('.');
        *i += 1;
        digits(ch, i, &mut value);
    }
    if matches!(ch.get(*i), Some('e') | Some('E')) {
        if matches!(ch.get(*i + 1), Some('-') | Some('+')) && digit_at(ch, *i + 2) {
            value.push('e');
            value.push(ch[*i + 1]);
            *i += 2;
            digits(ch, i, &mut value);
        } else if digit_at(ch, *i + 1) {
            value.push('e');
            *i += 1;
            digits(ch, i, &mut value);
        }
    }
    if is_ident(ch, *i) {
        let id = ident(ch, i);
        let unit = match id.as_str() {
            "deg" => 1.0,
            "rad" => 180.0 / std::f64::consts::PI,
            "grad" => 9.0 / 10.0,
            "turn" => 360.0,
            _ => return None,
        };
        return Some(Num {
            kind: Kind::Hue,
            value: decimal(&value) * unit,
        });
    }
    if ch.get(*i) == Some(&'%') {
        *i += 1;
        return Some(Num {
            kind: Kind::Percentage,
            value: decimal(&value),
        });
    }
    Some(Num {
        kind: Kind::Number,
        value: decimal(&value),
    })
}

/// Port of culori `parse.js` `identlike`.
fn identlike(ch: &[char], i: &mut usize) -> Tok {
    let v = ident(ch, i);
    if ch.get(*i) == Some(&'(') {
        *i += 1;
        return Tok::Function(v);
    }
    if v == "none" {
        return Tok::N(NONE);
    }
    Tok::Ident(v)
}

fn is_tok_space(c: char) -> bool {
    c == '\n' || c == '\t' || c == ' '
}

/// Port of culori `parse.js` `tokenize`. `None` is culori's `undefined`;
/// a string with an unknown unit also gives `None` (culori pushes an
/// `undefined` token that makes every later step fail or throw, and
/// plotly.js treats a throw as invalid).
fn tokenize(s: &str) -> Option<Vec<Tok>> {
    let ch: Vec<char> = s.trim_matches(is_js_space).chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < ch.len() {
        let c = ch[i];
        i += 1;
        if is_tok_space(c) {
            while i < ch.len() && is_tok_space(ch[i]) {
                i += 1;
            }
            continue;
        }
        match c {
            ',' => return None,
            ')' => tokens.push(Tok::ParenClose),
            '+' | '.' => {
                i -= 1;
                if is_num(&ch, i) {
                    tokens.push(Tok::N(num(&ch, &mut i)?));
                } else {
                    return None;
                }
            }
            '-' => {
                i -= 1;
                if is_num(&ch, i) {
                    tokens.push(Tok::N(num(&ch, &mut i)?));
                } else if is_ident(&ch, i) {
                    tokens.push(Tok::Ident(ident(&ch, &mut i)));
                } else {
                    return None;
                }
            }
            '/' => {
                while i < ch.len() && is_tok_space(ch[i]) {
                    i += 1;
                }
                if is_num(&ch, i) {
                    let alpha = num(&ch, &mut i)?;
                    if alpha.kind != Kind::Hue {
                        tokens.push(Tok::Alpha(alpha));
                        continue;
                    }
                }
                if is_ident(&ch, i) && ident(&ch, &mut i) == "none" {
                    tokens.push(Tok::Alpha(NONE));
                    continue;
                }
                return None;
            }
            c if c.is_ascii_digit() => {
                i -= 1;
                tokens.push(Tok::N(num(&ch, &mut i)?));
            }
            c if ident_start(c) => {
                i -= 1;
                tokens.push(identlike(&ch, &mut i));
            }
            _ => return None,
        }
    }
    Some(tokens)
}

/// Port of culori `parse.js` `consumeCoords`: four coordinates, the last
/// being alpha (`None` kind when absent).
fn consume_coords(tokens: &[Tok], mut i: usize, include_hue: bool) -> Option<[Num; 4]> {
    // Coordinates with a flag for "this was an Alpha token".
    let mut coords: Vec<(Num, bool)> = Vec::new();
    while i < tokens.len() {
        let t = &tokens[i];
        i += 1;
        match t {
            Tok::N(n) if n.kind != Kind::Hue || include_hue => coords.push((*n, false)),
            Tok::Alpha(n) => coords.push((*n, true)),
            Tok::ParenClose => {
                if i < tokens.len() {
                    return None;
                }
            }
            _ => return None,
        }
    }
    if coords.len() < 3 || coords.len() > 4 {
        return None;
    }
    if coords.len() == 4 {
        if !coords[3].1 {
            return None;
        }
        coords[3].1 = false;
    } else {
        coords.push((NONE, false));
    }
    if coords.iter().any(|c| c.1) {
        return None;
    }
    Some([coords[0].0, coords[1].0, coords[2].0, coords[3].0])
}

/// Port of culori `parse.js` `parseModernSyntax` (with hues allowed).
fn parse_modern(tokens: &[Tok]) -> Option<(String, [Num; 4])> {
    match tokens.first() {
        Some(Tok::Function(name)) => {
            let coords = consume_coords(tokens, 1, true)?;
            Some((name.clone(), coords))
        }
        _ => None,
    }
}

/// culori `colorProfiles` (the string parsers of every mode in the bundle).
fn color_profile(name: &str) -> Option<Mode> {
    Some(match name {
        "srgb" => Mode::Rgb,
        "srgb-linear" => Mode::Lrgb,
        "display-p3" => Mode::P3,
        "a98-rgb" => Mode::A98,
        "prophoto-rgb" => Mode::Prophoto,
        "rec2020" => Mode::Rec2020,
        "xyz" | "xyz-d65" => Mode::Xyz65,
        "xyz-d50" => Mode::Xyz50,
        "--hsv" => Mode::Hsv,
        "--lab-d65" => Mode::Lab65,
        "--lch-d65" => Mode::Lch65,
        "--cubehelix" | "--din99o-lab" | "--din99o-lch" | "--hsi" | "--ictcp" | "--jzazbz"
        | "--jzczhz" | "--lchuv" | "--luv" | "--okhsl" | "--okhsv" | "--xyb" | "--yiq" => {
            Mode::Other
        }
        _ => return None,
    })
}

/// Alpha as every culori parser computes it from the fourth coordinate.
fn alpha_of(n: Num) -> Option<f64> {
    match n.kind {
        Kind::None => None,
        Kind::Number => Some(1f64.min(0f64.max(n.value))),
        _ => Some(1f64.min(0f64.max(n.value / 100.0))),
    }
}

/// Port of culori `parse.js` `parseColorSyntax`.
fn parse_color_syntax(tokens: &[Tok]) -> Option<Culori> {
    match tokens.first() {
        Some(Tok::Function(f)) if f == "color" => {}
        _ => return None,
    }
    let mode = match tokens.get(1) {
        Some(Tok::Ident(name)) => color_profile(name)?,
        _ => return None,
    };
    let coords = consume_coords(tokens, 2, false)?;
    let mut res = Culori::new(mode);
    for (k, c) in coords.iter().take(3).enumerate() {
        if c.kind != Kind::None {
            res.c[k] = Some(if c.kind == Kind::Number {
                c.value
            } else {
                c.value / 100.0
            });
        }
    }
    res.alpha = alpha_of(coords[3]);
    Some(res)
}

type Parsed = (String, [Num; 4]);

/// Port of culori `hsl/parseHsl.js` (also `hwb/parseHwb.js`, which has the
/// same shape).
fn parse_hue_first(parsed: Option<&Parsed>, names: &[&str], mode: Mode) -> Option<Culori> {
    let (name, [h, s, l, alpha]) = parsed?;
    if !names.contains(&name.as_str()) {
        return None;
    }
    let mut res = Culori::new(mode);
    if h.kind != Kind::None {
        if h.kind == Kind::Percentage {
            return None;
        }
        res.c[0] = Some(h.value);
    }
    for (k, ch) in [(1, s), (2, l)] {
        if ch.kind != Kind::None {
            if ch.kind == Kind::Hue {
                return None;
            }
            res.c[k] = Some(ch.value / 100.0);
        }
    }
    res.alpha = alpha_of(*alpha);
    Some(res)
}

/// Port of culori `lab/parseLab.js` and `oklab/parseOklab.js` (`mode`
/// picks the scales: lab takes a percentage lightness as is and 100% a/b
/// as 125, oklab divides lightness percentages by 100 and 100% a/b is 0.4).
fn parse_lab_like(parsed: Option<&Parsed>, fname: &str, mode: Mode) -> Option<Culori> {
    let (name, [l, a, b, alpha]) = parsed?;
    if name != fname {
        return None;
    }
    if l.kind == Kind::Hue || a.kind == Kind::Hue || b.kind == Kind::Hue {
        return None;
    }
    let ok = mode == Mode::Oklab;
    let mut res = Culori::new(mode);
    if l.kind != Kind::None {
        res.c[0] = Some(if ok {
            (0f64.max(if l.kind == Kind::Number {
                l.value
            } else {
                l.value / 100.0
            }))
            .min(1.0)
        } else {
            0f64.max(l.value).min(100.0)
        });
    }
    for (k, ch) in [(1, a), (2, b)] {
        if ch.kind != Kind::None {
            res.c[k] = Some(if ch.kind == Kind::Number {
                ch.value
            } else if ok {
                (ch.value * 0.4) / 100.0
            } else {
                (ch.value * 125.0) / 100.0
            });
        }
    }
    res.alpha = alpha_of(*alpha);
    Some(res)
}

/// Port of culori `lch/parseLch.js` and `oklch/parseOklch.js`.
fn parse_lch_like(parsed: Option<&Parsed>, fname: &str, mode: Mode) -> Option<Culori> {
    let (name, [l, c, h, alpha]) = parsed?;
    if name != fname {
        return None;
    }
    let ok = mode == Mode::Oklch;
    let mut res = Culori::new(mode);
    if l.kind != Kind::None {
        if l.kind == Kind::Hue {
            return None;
        }
        res.c[0] = Some(if ok {
            (0f64.max(if l.kind == Kind::Number {
                l.value
            } else {
                l.value / 100.0
            }))
            .min(1.0)
        } else {
            0f64.max(l.value).min(100.0)
        });
    }
    if c.kind != Kind::None {
        // culori checks no unit here: a hue on chroma is taken as a number.
        res.c[1] = Some(0f64.max(if c.kind == Kind::Percentage {
            if ok {
                (c.value * 0.4) / 100.0
            } else {
                (c.value * 150.0) / 100.0
            }
        } else {
            c.value
        }));
    }
    if h.kind != Kind::None {
        if h.kind == Kind::Percentage {
            return None;
        }
        res.c[2] = Some(h.value);
    }
    res.alpha = alpha_of(*alpha);
    Some(res)
}

/// Port of culori `rgb/parseRgb.js`.
fn parse_rgb_modern(parsed: Option<&Parsed>) -> Option<Culori> {
    let (name, [r, g, b, alpha]) = parsed?;
    if name != "rgb" && name != "rgba" {
        return None;
    }
    if r.kind == Kind::Hue || g.kind == Kind::Hue || b.kind == Kind::Hue {
        return None;
    }
    let mut res = Culori::new(Mode::Rgb);
    for (k, ch) in [r, g, b].into_iter().enumerate() {
        if ch.kind != Kind::None {
            res.c[k] = Some(if ch.kind == Kind::Number {
                ch.value / 255.0
            } else {
                ch.value / 100.0
            });
        }
    }
    res.alpha = alpha_of(*alpha);
    Some(res)
}

/// Port of culori `rgb/parseNumber.js` for hex digits.
fn parse_number(color: u32, len: usize) -> Culori {
    let mut res = Culori::new(Mode::Rgb);
    let f = |v: u32| Some(v as f64 / 255.0);
    match len {
        3 => {
            res.c = [
                f(((color >> 8) & 0xf) | ((color >> 4) & 0xf0)),
                f(((color >> 4) & 0xf) | (color & 0xf0)),
                f((color & 0xf) | ((color << 4) & 0xf0)),
            ];
        }
        4 => {
            res.c = [
                f(((color >> 12) & 0xf) | ((color >> 8) & 0xf0)),
                f(((color >> 8) & 0xf) | ((color >> 4) & 0xf0)),
                f(((color >> 4) & 0xf) | (color & 0xf0)),
            ];
            res.alpha = f((color & 0xf) | ((color << 4) & 0xf0));
        }
        6 => {
            res.c = [
                f((color >> 16) & 0xff),
                f((color >> 8) & 0xff),
                f(color & 0xff),
            ];
        }
        _ => {
            res.c = [
                f((color >> 24) & 0xff),
                f((color >> 16) & 0xff),
                f((color >> 8) & 0xff),
            ];
            res.alpha = f(color & 0xff);
        }
    }
    res
}

/// Port of culori `rgb/parseHex.js` (`/^#?([0-9a-f]{8}|...{3})$/i`).
fn parse_hex(s: &str) -> Option<Culori> {
    let h = s.strip_prefix('#').unwrap_or(s);
    if !matches!(h.len(), 3 | 4 | 6 | 8) || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(parse_number(v, h.len()))
}

/// Port of culori `rgb/parseNamed.js`.
fn parse_named(s: &str) -> Option<Culori> {
    let key = s.to_lowercase();
    let i = NAMED
        .binary_search_by(|(n, _)| (*n).cmp(key.as_str()))
        .ok()?;
    Some(parse_number(NAMED[i].1, 6))
}

/// A scanner for the legacy-syntax regular expressions of culori
/// (`util/regex.js`), hand-matched.
struct Scan<'a> {
    s: &'a [char],
    i: usize,
}

impl Scan<'_> {
    /// `\s*` (JavaScript white space and line terminators).
    fn ws(&mut self) {
        while self.i < self.s.len() && is_js_space(self.s[self.i]) {
            self.i += 1;
        }
    }

    fn lit(&mut self, t: &str) -> bool {
        let n = t.chars().count();
        if self.i + n <= self.s.len() && self.s[self.i..self.i + n].iter().copied().eq(t.chars()) {
            self.i += n;
            true
        } else {
            false
        }
    }

    /// `num` from culori `util/regex.js`:
    /// `[+-]?\d*\.?\d+(?:[eE][+-]?\d+)?`, matched as far as it goes (every
    /// pattern that follows it starts with a character a number cannot).
    fn number(&mut self) -> Option<String> {
        let start = self.i;
        let s = self.s;
        let mut out = String::new();
        let mut i = self.i;
        if matches!(s.get(i), Some('+') | Some('-')) {
            out.push(s[i]);
            i += 1;
        }
        let before = out.len();
        digits(s, &mut i, &mut out);
        let int_digits = out.len() - before;
        if s.get(i) == Some(&'.') && digit_at(s, i + 1) {
            out.push('.');
            i += 1;
            digits(s, &mut i, &mut out);
        } else if int_digits == 0 {
            self.i = start;
            return None;
        }
        if matches!(s.get(i), Some('e') | Some('E')) {
            if matches!(s.get(i + 1), Some('+') | Some('-')) && digit_at(s, i + 2) {
                out.push('e');
                out.push(s[i + 1]);
                i += 2;
                digits(s, &mut i, &mut out);
            } else if digit_at(s, i + 1) {
                out.push('e');
                i += 1;
                digits(s, &mut i, &mut out);
            }
        }
        self.i = i;
        Some(out)
    }

    /// `c`: `\s*,\s*`.
    fn comma(&mut self) -> bool {
        self.ws();
        if self.lit(",") {
            self.ws();
            true
        } else {
            false
        }
    }

    /// The optional `(?:,\s*${num_per}\s*)?\)$` tail. Returns the alpha
    /// (`Some(None)` when absent) or `None` when the tail does not match.
    fn alpha_tail(&mut self) -> Option<Option<f64>> {
        self.ws();
        let mut alpha = None;
        if self.lit(",") {
            self.ws();
            let n = decimal(&self.number()?);
            alpha = Some(if self.lit("%") {
                0f64.max(1f64.min(n / 100.0))
            } else {
                0f64.max(1f64.min(n))
            });
            self.ws();
        }
        if self.lit(")") && self.i == self.s.len() {
            Some(alpha)
        } else {
            None
        }
    }
}

/// Port of culori `rgb/parseRgbLegacy.js` (`rgb_num_old`, then
/// `rgb_per_old`).
fn parse_rgb_legacy(s: &str) -> Option<Culori> {
    let ch: Vec<char> = s.chars().collect();
    let mut sc = Scan { s: &ch, i: 0 };
    if !sc.lit("rgb") {
        return None;
    }
    sc.lit("a");
    if !sc.lit("(") {
        return None;
    }
    sc.ws();
    let mut vals = [0.0; 3];
    let mut pct = [false; 3];
    for k in 0..3 {
        if k > 0 && !sc.comma() {
            return None;
        }
        vals[k] = decimal(&sc.number()?);
        pct[k] = sc.lit("%");
    }
    if pct[0] != pct[1] || pct[1] != pct[2] {
        return None;
    }
    let alpha = sc.alpha_tail()?;
    let div = if pct[0] { 100.0 } else { 255.0 };
    let mut res = Culori::new(Mode::Rgb);
    res.c = [
        Some(vals[0] / div),
        Some(vals[1] / div),
        Some(vals[2] / div),
    ];
    res.alpha = alpha;
    Some(res)
}

/// Port of culori `hsl/parseHslLegacy.js` (`hsl_old`).
fn parse_hsl_legacy(s: &str) -> Option<Culori> {
    let ch: Vec<char> = s.chars().collect();
    let mut sc = Scan { s: &ch, i: 0 };
    if !sc.lit("hsl") {
        return None;
    }
    sc.lit("a");
    if !sc.lit("(") {
        return None;
    }
    sc.ws();
    let hnum = sc.number()?;
    let mut h = decimal(&hnum);
    // util/hue.js hueToDeg
    if sc.lit("deg") {
    } else if sc.lit("grad") {
        h = (h / 10.0) * 9.0;
    } else if sc.lit("rad") {
        h = (h / std::f64::consts::PI) * 180.0;
    } else if sc.lit("turn") {
        h *= 360.0;
    }
    let mut sl = [0.0; 2];
    for v in sl.iter_mut() {
        if !sc.comma() {
            return None;
        }
        let n = decimal(&sc.number()?);
        if !sc.lit("%") {
            return None;
        }
        *v = 0f64.max(n / 100.0).min(1.0);
    }
    let alpha = sc.alpha_tail()?;
    let mut res = Culori::new(Mode::Hsl);
    res.c = [Some(h), Some(sl[0]), Some(sl[1])];
    res.alpha = alpha;
    Some(res)
}

/// Port of culori `parse.js` `parse`, with the parsers in the order the
/// full culori bundle registers them (hsl, hwb, lab, lch, oklab, oklch,
/// rgb), then `color()`.
fn culori_parse(s: &str) -> Option<Culori> {
    let tokens = tokenize(s);
    let parsed = tokens.as_deref().and_then(parse_modern);
    let p = parsed.as_ref();
    parse_hue_first(p, &["hsl", "hsla"], Mode::Hsl)
        .or_else(|| parse_hsl_legacy(s))
        .or_else(|| parse_hue_first(p, &["hwb"], Mode::Hwb))
        .or_else(|| parse_lab_like(p, "lab", Mode::Lab))
        .or_else(|| parse_lch_like(p, "lch", Mode::Lch))
        .or_else(|| parse_lab_like(p, "oklab", Mode::Oklab))
        .or_else(|| parse_lch_like(p, "oklch", Mode::Oklch))
        .or_else(|| parse_rgb_modern(p))
        .or_else(|| parse_hex(s))
        .or_else(|| parse_rgb_legacy(s))
        .or_else(|| parse_named(s))
        .or_else(|| {
            (s == "transparent").then_some(Culori {
                mode: Mode::Rgb,
                c: [Some(0.0), Some(0.0), Some(0.0)],
                alpha: Some(0.0),
            })
        })
        .or_else(|| parse_color_syntax(tokens.as_deref()?))
}

// ---------------------------------------------------------------------------
// culori: conversion to rgb

type Rgb = (f64, f64, f64, Option<f64>);

/// culori `constants.js` `D50` and `D65`.
const D50: [f64; 3] = [0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585];
const D65: [f64; 3] = [0.3127 / 0.329, 1.0, (1.0 - 0.3127 - 0.329) / 0.329];
/// culori `xyz50/constants.js` `k` and `e` (`29^3 / 3^3`, `6^3 / 29^3`).
const LAB_K: f64 = 24389.0 / 27.0;
const LAB_E: f64 = 216.0 / 24389.0;

/// Port of culori `util/normalizeHue.js`.
fn normalize_hue(h: f64) -> f64 {
    let h = h % 360.0;
    if h < 0.0 {
        h + 360.0
    } else {
        h
    }
}

/// `Math.floor(h / 60)` as the `switch` in the hsl and hsv converters sees
/// it: 0 to 5, or -1 for anything else (NaN included).
fn sector(h: f64) -> i32 {
    let f = (h / 60.0).floor();
    if (0.0..=5.0).contains(&f) {
        f as i32
    } else {
        -1
    }
}

/// Port of culori `hsl/convertHslToRgb.js`.
fn hsl_to_rgb(h: Option<f64>, s: Option<f64>, l: Option<f64>, alpha: Option<f64>) -> Rgb {
    let h = normalize_hue(h.unwrap_or(0.0));
    let s = s.unwrap_or(0.0);
    let l = l.unwrap_or(0.0);
    let m1 = l + s * (if l < 0.5 { l } else { 1.0 - l });
    let m2 = m1 - (m1 - l) * 2.0 * (((h / 60.0) % 2.0) - 1.0).abs();
    let x = 2.0 * l - m1;
    let (r, g, b) = match sector(h) {
        0 => (m1, m2, x),
        1 => (m2, m1, x),
        2 => (x, m1, m2),
        3 => (x, m2, m1),
        4 => (m2, x, m1),
        5 => (m1, x, m2),
        _ => (x, x, x),
    };
    (r, g, b, alpha)
}

/// Port of culori `hsv/convertHsvToRgb.js`.
fn hsv_to_rgb(h: Option<f64>, s: Option<f64>, v: Option<f64>, alpha: Option<f64>) -> Rgb {
    let h = normalize_hue(h.unwrap_or(0.0));
    let s = s.unwrap_or(0.0);
    let v = v.unwrap_or(0.0);
    let f = (((h / 60.0) % 2.0) - 1.0).abs();
    let (r, g, b) = match sector(h) {
        0 => (v, v * (1.0 - s * f), v * (1.0 - s)),
        1 => (v * (1.0 - s * f), v, v * (1.0 - s)),
        2 => (v * (1.0 - s), v, v * (1.0 - s * f)),
        3 => (v * (1.0 - s), v * (1.0 - s * f), v),
        4 => (v * (1.0 - s * f), v * (1.0 - s), v),
        5 => (v, v * (1.0 - s), v * (1.0 - s * f)),
        _ => (v * (1.0 - s), v * (1.0 - s), v * (1.0 - s)),
    };
    (r, g, b, alpha)
}

/// Port of culori `hwb/convertHwbToRgb.js`.
fn hwb_to_rgb(h: Option<f64>, w: Option<f64>, b: Option<f64>, alpha: Option<f64>) -> Rgb {
    let mut w = w.unwrap_or(0.0);
    let mut b = b.unwrap_or(0.0);
    if w + b > 1.0 {
        let s = w + b;
        w /= s;
        b /= s;
    }
    hsv_to_rgb(
        h,
        Some(if b == 1.0 { 1.0 } else { 1.0 - w / (1.0 - b) }),
        Some(1.0 - b),
        alpha,
    )
}

/// Port of culori `lrgb/convertLrgbToRgb.js`.
fn lrgb_to_rgb(r: f64, g: f64, b: f64, alpha: Option<f64>) -> Rgb {
    let f = |c: f64| {
        let abs = c.abs();
        if abs > 0.0031308 {
            let sign = js_sign(c);
            (if sign == 0.0 || sign.is_nan() {
                1.0
            } else {
                sign
            }) * (1.055 * abs.powf(1.0 / 2.4) - 0.055)
        } else {
            c * 12.92
        }
    };
    (f(r), f(g), f(b), alpha)
}

/// Port of culori `lrgb/convertRgbToLrgb.js` (one channel).
fn rgb_to_lrgb(c: f64) -> f64 {
    let abs = c.abs();
    if abs <= 0.04045 {
        return c / 12.92;
    }
    let sign = js_sign(c);
    (if sign == 0.0 || sign.is_nan() {
        1.0
    } else {
        sign
    }) * ((abs + 0.055) / 1.055).powf(2.4)
}

/// Port of culori `xyz50/convertXyz50ToRgb.js`.
fn xyz50_to_rgb(x: f64, y: f64, z: f64, alpha: Option<f64>) -> Rgb {
    lrgb_to_rgb(
        x * 3.1341359569958707 - y * 1.6173863321612538 - 0.4906619460083532 * z,
        x * -0.978795502912089 + y * 1.916254567259524 + 0.03344273116131949 * z,
        x * 0.07195537988411677 - y * 0.2289768264158322 + 1.405386058324125 * z,
        alpha,
    )
}

/// Port of culori `xyz65/convertXyz65ToRgb.js`.
// Constants as culori writes them (they parse to the same f64).
#[allow(clippy::excessive_precision)]
fn xyz65_to_rgb(x: f64, y: f64, z: f64, alpha: Option<f64>) -> Rgb {
    lrgb_to_rgb(
        x * 3.2409699419045226 - y * 1.5373831775700939 - 0.4986107602930034 * z,
        x * -0.9692436362808796 + y * 1.8759675015077204 + 0.0415550574071756 * z,
        x * 0.0556300796969936 - y * 0.2039769588889765 + 1.0569715142428784 * z,
        alpha,
    )
}

/// Port of culori `lab/convertLabToXyz50.js` and
/// `lab65/convertLab65ToXyz65.js` (white point `wp`).
fn lab_to_xyz(l: Option<f64>, a: Option<f64>, b: Option<f64>, wp: [f64; 3]) -> [f64; 3] {
    let fun = |v: f64| {
        if v.powf(3.0) > LAB_E {
            v.powf(3.0)
        } else {
            (116.0 * v - 16.0) / LAB_K
        }
    };
    let l = l.unwrap_or(0.0);
    let a = a.unwrap_or(0.0);
    let b = b.unwrap_or(0.0);
    let fy = (l + 16.0) / 116.0;
    let fx = a / 500.0 + fy;
    let fz = fy - b / 200.0;
    [fun(fx) * wp[0], fun(fy) * wp[1], fun(fz) * wp[2]]
}

/// Port of culori `lch/convertLchToLab.js`: (l, a, b).
fn lch_to_lab(l: Option<f64>, c: Option<f64>, h: Option<f64>) -> [Option<f64>; 3] {
    let h = h.unwrap_or(0.0);
    let c = c.filter(|c| *c != 0.0 && !c.is_nan());
    let ang = (h / 180.0) * std::f64::consts::PI;
    [
        l,
        Some(c.map_or(0.0, |c| c * ang.cos())),
        Some(c.map_or(0.0, |c| c * ang.sin())),
    ]
}

/// Port of culori `oklab/convertOklabToRgb.js` (via
/// `convertOklabToLrgb.js`).
// Constants as culori writes them (they parse to the same f64).
#[allow(clippy::excessive_precision)]
fn oklab_to_rgb(l: Option<f64>, a: Option<f64>, b: Option<f64>, alpha: Option<f64>) -> Rgb {
    let l = l.unwrap_or(0.0);
    let a = a.unwrap_or(0.0);
    let b = b.unwrap_or(0.0);
    let ll = (l + 0.3963377773761749 * a + 0.2158037573099136 * b).powf(3.0);
    let m = (l - 0.1055613458156586 * a - 0.0638541728258133 * b).powf(3.0);
    let s = (l - 0.0894841775298119 * a - 1.2914855480194092 * b).powf(3.0);
    lrgb_to_rgb(
        4.0767416360759574 * ll - 3.3077115392580616 * m + 0.2309699031821044 * s,
        -1.2684379732850317 * ll + 2.6097573492876887 * m - 0.3413193760026573 * s,
        -0.0041960761386756 * ll - 0.7034186179359362 * m + 1.7076146940746117 * s,
        alpha,
    )
}

/// Port of culori's `converter('rgb')` (`converter.js`) for the ported
/// modes. `None` for the modes whose conversion is not ported.
fn to_rgb(c: &Culori) -> Option<Rgb> {
    let [c0, c1, c2] = c.c;
    let z = |v: Option<f64>| v.unwrap_or(0.0);
    let alpha = c.alpha;
    Some(match c.mode {
        Mode::Rgb => (
            c0.unwrap_or(f64::NAN),
            c1.unwrap_or(f64::NAN),
            c2.unwrap_or(f64::NAN),
            alpha,
        ),
        Mode::Hsl => hsl_to_rgb(c0, c1, c2, alpha),
        Mode::Hwb => hwb_to_rgb(c0, c1, c2, alpha),
        Mode::Hsv => hsv_to_rgb(c0, c1, c2, alpha),
        Mode::Lab => {
            let [x, y, zz] = lab_to_xyz(c0, c1, c2, D50);
            xyz50_to_rgb(x, y, zz, alpha)
        }
        Mode::Lab65 => {
            let [x, y, zz] = lab_to_xyz(c0, c1, c2, D65);
            xyz65_to_rgb(x, y, zz, alpha)
        }
        Mode::Lch => {
            let [l, a, b] = lch_to_lab(c0, c1, c2);
            let [x, y, zz] = lab_to_xyz(l, a, b, D50);
            xyz50_to_rgb(x, y, zz, alpha)
        }
        Mode::Lch65 => {
            let [l, a, b] = lch_to_lab(c0, c1, c2);
            let [x, y, zz] = lab_to_xyz(l, a, b, D65);
            xyz65_to_rgb(x, y, zz, alpha)
        }
        Mode::Oklab => oklab_to_rgb(c0, c1, c2, alpha),
        Mode::Oklch => {
            let [l, a, b] = lch_to_lab(c0, c1, c2);
            oklab_to_rgb(l, a, b, alpha)
        }
        Mode::Lrgb => lrgb_to_rgb(z(c0), z(c1), z(c2), alpha),
        Mode::P3 => {
            // p3/convertP3ToXyz65.js
            let (r, g, b) = (rgb_to_lrgb(z(c0)), rgb_to_lrgb(z(c1)), rgb_to_lrgb(z(c2)));
            xyz65_to_rgb(
                0.486570948648216 * r + 0.265667693169093 * g + 0.1982172852343625 * b,
                0.2289745640697487 * r + 0.6917385218365062 * g + 0.079286914093745 * b,
                0.0 * r + 0.0451133818589026 * g + 1.043944368900976 * b,
                alpha,
            )
        }
        Mode::A98 => {
            // a98/convertA98ToXyz65.js
            let lin = |v: f64| v.abs().powf(563.0 / 256.0) * js_sign(v);
            let (r, g, b) = (lin(z(c0)), lin(z(c1)), lin(z(c2)));
            xyz65_to_rgb(
                0.5766690429101305 * r + 0.1855582379065463 * g + 0.1882286462349947 * b,
                0.297344975250536 * r + 0.6273635662554661 * g + 0.0752914584939979 * b,
                0.0270313613864123 * r + 0.0706888525358272 * g + 0.9913375368376386 * b,
                alpha,
            )
        }
        Mode::Prophoto => {
            // prophoto/convertProphotoToXyz50.js
            let lin = |v: f64| {
                let abs = v.abs();
                if abs >= 16.0 / 512.0 {
                    js_sign(v) * abs.powf(1.8)
                } else {
                    v / 16.0
                }
            };
            let (r, g, b) = (lin(z(c0)), lin(z(c1)), lin(z(c2)));
            xyz50_to_rgb(
                0.7977666449006423 * r + 0.1351812974005331 * g + 0.0313477341283922 * b,
                0.2880748288194013 * r + 0.7118352342418731 * g + 0.0000899369387256 * b,
                0.0 * r + 0.0 * g + 0.8251046025104602 * b,
                alpha,
            )
        }
        Mode::Rec2020 => {
            // rec2020/convertRec2020ToXyz65.js
            const ALPHA: f64 = 1.09929682680944;
            const BETA: f64 = 0.018053968510807;
            let lin = |v: f64| {
                let abs = v.abs();
                if abs < BETA * 4.5 {
                    return v / 4.5;
                }
                let sign = js_sign(v);
                (if sign == 0.0 || sign.is_nan() {
                    1.0
                } else {
                    sign
                }) * ((abs + ALPHA - 1.0) / ALPHA).powf(1.0 / 0.45)
            };
            let (r, g, b) = (lin(z(c0)), lin(z(c1)), lin(z(c2)));
            xyz65_to_rgb(
                0.6369580483012911 * r + 0.1446169035862083 * g + 0.1688809751641721 * b,
                0.262700212011267 * r + 0.6779980715188708 * g + 0.059301716469862 * b,
                0.0 * r + 0.0280726930490874 * g + 1.0609850577107909 * b,
                alpha,
            )
        }
        Mode::Xyz50 => xyz50_to_rgb(z(c0), z(c1), z(c2), alpha),
        Mode::Xyz65 => xyz65_to_rgb(z(c0), z(c1), z(c2), alpha),
        Mode::Other => return None,
    })
}

/// culori `colors/named.js`, sorted for binary search.
static NAMED: &[(&str, u32)] = &[
    ("aliceblue", 0xf0f8ff),
    ("antiquewhite", 0xfaebd7),
    ("aqua", 0x00ffff),
    ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff),
    ("beige", 0xf5f5dc),
    ("bisque", 0xffe4c4),
    ("black", 0x000000),
    ("blanchedalmond", 0xffebcd),
    ("blue", 0x0000ff),
    ("blueviolet", 0x8a2be2),
    ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887),
    ("cadetblue", 0x5f9ea0),
    ("chartreuse", 0x7fff00),
    ("chocolate", 0xd2691e),
    ("coral", 0xff7f50),
    ("cornflowerblue", 0x6495ed),
    ("cornsilk", 0xfff8dc),
    ("crimson", 0xdc143c),
    ("cyan", 0x00ffff),
    ("darkblue", 0x00008b),
    ("darkcyan", 0x008b8b),
    ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9),
    ("darkgreen", 0x006400),
    ("darkgrey", 0xa9a9a9),
    ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b),
    ("darkolivegreen", 0x556b2f),
    ("darkorange", 0xff8c00),
    ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000),
    ("darksalmon", 0xe9967a),
    ("darkseagreen", 0x8fbc8f),
    ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f),
    ("darkslategrey", 0x2f4f4f),
    ("darkturquoise", 0x00ced1),
    ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493),
    ("deepskyblue", 0x00bfff),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff),
    ("firebrick", 0xb22222),
    ("floralwhite", 0xfffaf0),
    ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff),
    ("gainsboro", 0xdcdcdc),
    ("ghostwhite", 0xf8f8ff),
    ("gold", 0xffd700),
    ("goldenrod", 0xdaa520),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("greenyellow", 0xadff2f),
    ("grey", 0x808080),
    ("honeydew", 0xf0fff0),
    ("hotpink", 0xff69b4),
    ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082),
    ("ivory", 0xfffff0),
    ("khaki", 0xf0e68c),
    ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5),
    ("lawngreen", 0x7cfc00),
    ("lemonchiffon", 0xfffacd),
    ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff),
    ("lightgoldenrodyellow", 0xfafad2),
    ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90),
    ("lightgrey", 0xd3d3d3),
    ("lightpink", 0xffb6c1),
    ("lightsalmon", 0xffa07a),
    ("lightseagreen", 0x20b2aa),
    ("lightskyblue", 0x87cefa),
    ("lightslategray", 0x778899),
    ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de),
    ("lightyellow", 0xffffe0),
    ("lime", 0x00ff00),
    ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6),
    ("magenta", 0xff00ff),
    ("maroon", 0x800000),
    ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd),
    ("mediumorchid", 0xba55d3),
    ("mediumpurple", 0x9370db),
    ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee),
    ("mediumspringgreen", 0x00fa9a),
    ("mediumturquoise", 0x48d1cc),
    ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970),
    ("mintcream", 0xf5fffa),
    ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead),
    ("navy", 0x000080),
    ("oldlace", 0xfdf5e6),
    ("olive", 0x808000),
    ("olivedrab", 0x6b8e23),
    ("orange", 0xffa500),
    ("orangered", 0xff4500),
    ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa),
    ("palegreen", 0x98fb98),
    ("paleturquoise", 0xafeeee),
    ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5),
    ("peachpuff", 0xffdab9),
    ("peru", 0xcd853f),
    ("pink", 0xffc0cb),
    ("plum", 0xdda0dd),
    ("powderblue", 0xb0e0e6),
    ("purple", 0x800080),
    ("rebeccapurple", 0x663399),
    ("red", 0xff0000),
    ("rosybrown", 0xbc8f8f),
    ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072),
    ("sandybrown", 0xf4a460),
    ("seagreen", 0x2e8b57),
    ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d),
    ("silver", 0xc0c0c0),
    ("skyblue", 0x87ceeb),
    ("slateblue", 0x6a5acd),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("snow", 0xfffafa),
    ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4),
    ("tan", 0xd2b48c),
    ("teal", 0x008080),
    ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347),
    ("turquoise", 0x40e0d0),
    ("violet", 0xee82ee),
    ("wheat", 0xf5deb3),
    ("white", 0xffffff),
    ("whitesmoke", 0xf5f5f5),
    ("yellow", 0xffff00),
    ("yellowgreen", 0x9acd32),
];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn golden() -> Value {
        let text = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/color_golden.json"
        ));
        serde_json::from_str(text).unwrap()
    }

    fn close(a: f64, b: &Value) -> bool {
        match b.as_f64() {
            None => a.is_nan(),
            Some(b) => a == b || (a - b).abs() <= 1e-12 * b.abs().max(1.0),
        }
    }

    /// Every colour in the golden file (written by
    /// `tools/color_goldens.mjs` from plotly.js and culori in node).
    #[test]
    fn colors_match_plotly() {
        let g = golden();
        let colors = g["colors"].as_array().unwrap();
        let mut failures = Vec::new();
        let mut unported = 0;
        for c in colors {
            let s = c["input"].as_str().unwrap();
            let valid = c["valid"].as_bool().unwrap();
            if is_valid(s) != valid {
                failures.push(format!("{s:?}: valid {valid}"));
                continue;
            }
            if valid && Rgba::parse(s).is_none() {
                // An exotic color(--name) profile: validity only.
                unported += 1;
                continue;
            }
            let p = parse(s);
            if !(close(p.r, &c["r"]) && close(p.g, &c["g"]) && close(p.b, &c["b"]))
                || !close(p.a, &c["a"])
            {
                failures.push(format!("{s:?}: channels {p:?} vs {c}"));
            }
            for (got, key) in [
                (rgb(s), "rgb"),
                (rgba_string(s), "rgba"),
                (stroke(s).opacity_text(), "stroke_opacity"),
            ] {
                if got != c[key].as_str().unwrap() {
                    failures.push(format!("{s:?}: {key} {got} vs {}", c[key]));
                }
            }
            if !close(opacity(s), &c["opacity"]) {
                failures.push(format!("{s:?}: opacity"));
            }
        }
        assert!(colors.len() > 500);
        assert!(unported <= 5, "{unported} unported");
        assert!(
            failures.is_empty(),
            "{} failures:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    #[test]
    fn helpers_match_plotly() {
        let g = golden();
        let mut failures = Vec::new();
        for p in g["pairs"].as_array().unwrap() {
            let f = p["front"].as_str().unwrap();
            let b = p["back"].as_str();
            let got = combine(f, b);
            if got != p["combine"].as_str().unwrap() {
                failures.push(format!("combine({f}, {b:?}) {got} vs {}", p["combine"]));
            }
            let Some(b) = b else { continue };
            for (got, key) in [
                (mix(f, b, LIGHT_FRACTION), "mix"),
                (mix(f, b, 30.0), "mix30"),
                (interpolate(f, b, 0.3), "interpolate"),
            ] {
                if got != p[key].as_str().unwrap() {
                    failures.push(format!("{key}({f}, {b}) {got} vs {}", p[key]));
                }
            }
        }
        for o in g["opacities"].as_array().unwrap() {
            let s = o["input"].as_str().unwrap();
            let op = o["op"].as_f64().unwrap();
            let got = add_opacity(s, op);
            if got != o["out"].as_str().unwrap() {
                failures.push(format!("addOpacity({s}, {op}) {got} vs {}", o["out"]));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn svg_values() {
        assert_eq!(rgb("#1f77b4"), "rgb(31, 119, 180)");
        let p = fill("rgba(255, 0, 0, 0.5)");
        assert_eq!(
            (p.color.as_str(), p.opacity_text()),
            ("rgb(255, 0, 0)", "0.5".into())
        );
        assert_eq!(stroke("#444").opacity_text(), "1");
        assert_eq!(rgb("nope"), "rgb(0, 0, 0)");
        assert_eq!(opacity(""), 0.0);
    }
}
