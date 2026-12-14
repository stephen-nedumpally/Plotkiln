//! Rich text on the native route (phase 3, D3): plotly.js's pseudo-HTML in
//! titles, tick labels and legend text, parsed once and shared by the gate,
//! text measurement and drawing.
//!
//! Ported from plotly.js 4.3.1 (commit 86000aab7b90ac1a6855ba09bbfe26551fc8c712),
//! src/lib/svg_text_utils.js: `buildSVGText` (`SPLIT_TAGS`, `ONE_TAG`,
//! `BR_TAG`, `TAG_STYLES`, `SHIFT_DY`, `RESET_DY`, `STYLEMATCH`,
//! `COLORMATCH`, `convertEntities`) and `positionText`. Copyright (c) 2025
//! Plotly, Inc., MIT licence (see THIRD_PARTY.md). Text measurement is a
//! port of `layoutText` / `textBox` / `fontOf` / `StyleStore` in
//! js/src/dom.js, the fallback's DOM shim, so both routes measure from the
//! same tree and the same numbers.
//!
//! What the native route draws: `<br>` (and `<br ...>`), `<b>`, `<i>`,
//! `<em>`, `<sup>`, `<sub>`, `<span>`, each with an optional `style` of
//! `color`, `font-size` (px, % or em), `font-weight` (normal, bold or
//! 100 to 900), `font-style` and `font-family`; the 8 named entities and
//! numeric ones; newlines drawn as spaces; unmatched closing tags ignored;
//! `<br/>` drawn literally (plotly.js does not read it as a break).
//! Refused with gate reason `rich_text`: `<a>`, `<s>`, `<u>`, any other tag,
//! `</br>`, two or more `$` (MathJax), `%{` (templates), and styles outside
//! that list.

use crate::native::jsnum::js_string;
use crate::native::model::Font;
use crate::native::text::{css_weight, Measurer, LINE_SPACING};

/// `ZERO_WIDTH_SPACE`.
const ZWSP: &str = "\u{200b}";

/// Why a text is refused (the gate reason is `rich_text`; this is the
/// detail).
pub type Refusal = &'static str;

/// A parsed text: the children of the `<text>` element plotly.js builds.
#[derive(Clone, Debug, PartialEq)]
pub struct Rich {
    els: Vec<El>,
    /// Children of the `<text>` element itself.
    root: Vec<Child>,
    lines: usize,
}

#[derive(Clone, Debug, PartialEq)]
enum Child {
    Text(String),
    El(usize),
}

/// A `<tspan>`.
#[derive(Clone, Debug, PartialEq)]
struct El {
    /// `class="line"`: gets `x`, `y` from `positionText`.
    line: bool,
    /// `dy` as written (`"1.3em"`, `"-0.6em"`).
    dy: Option<String>,
    style: StyleMap,
    children: Vec<Child>,
}

/// One measured run of text (`layoutText` in js/src/dom.js), in the text
/// element's own user space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    /// Left edge of the run.
    pub x: f64,
    /// Baseline.
    pub y: f64,
    /// Advance width.
    pub w: f64,
    /// Ascent.
    pub a: f64,
    /// Descent.
    pub d: f64,
}

/// A box (`emptyBox` / `addPoint` in js/src/dom.js): empty until a point
/// is added.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TBox {
    /// Left.
    pub x1: f64,
    /// Top.
    pub y1: f64,
    /// Right.
    pub x2: f64,
    /// Bottom.
    pub y2: f64,
}

impl TBox {
    /// No points yet.
    pub fn empty() -> TBox {
        TBox {
            x1: f64::INFINITY,
            y1: f64::INFINITY,
            x2: f64::NEG_INFINITY,
            y2: f64::NEG_INFINITY,
        }
    }

    /// Whether no point was added.
    pub fn is_empty(&self) -> bool {
        !(self.x1 <= self.x2 && self.y1 <= self.y2)
    }

    fn add_point(&mut self, x: f64, y: f64) {
        self.x1 = self.x1.min(x);
        self.y1 = self.y1.min(y);
        self.x2 = self.x2.max(x);
        self.y2 = self.y2.max(y);
    }
}

/// `textBox`: the box of the runs.
pub fn runs_box(runs: &[Run]) -> TBox {
    let mut b = TBox::empty();
    for r in runs {
        b.add_point(r.x, r.y - r.a);
        b.add_point(r.x + r.w, r.y + r.d);
    }
    b
}

impl Rich {
    /// Text that is drawn as written, with no markup: the one text node a
    /// plain string becomes.
    pub fn plain(s: &str) -> Rich {
        Rich {
            els: Vec::new(),
            root: vec![Child::Text(s.to_string())],
            lines: 0,
        }
    }

    /// Parses `s` as plotly.js does (`buildSVGText`), or says why the
    /// native route does not draw it.
    pub fn parse(s: &str) -> Result<Rich, Refusal> {
        if s.contains("%{") {
            return Err("template");
        }
        if s.matches('$').count() >= 2 {
            // FIND_TEX: a pair of `$` is MathJax
            return Err("mathjax");
        }
        let fast = !s.contains('<') && !s.contains('&') && !s.contains('\n') && !s.contains('\r');
        if fast {
            return Ok(Rich::plain(s));
        }
        Builder::default().build(s)
    }

    /// `svgTextUtils.lineCount`: the number of `tspan.line`, or 1.
    pub fn line_count(&self) -> usize {
        self.lines.max(1)
    }

    /// Whether the text has `tspan.line` children (a `<br>`).
    pub fn has_lines(&self) -> bool {
        self.lines > 0
    }

    /// The text content (`textContent`), zero-width spaces included.
    pub fn text_content(&self) -> String {
        let mut s = String::new();
        self.content(&self.root, &mut s);
        s
    }

    fn content(&self, kids: &[Child], out: &mut String) {
        for c in kids {
            match c {
                Child::Text(t) => out.push_str(t),
                Child::El(i) => self.content(&self.els[*i].children, out),
            }
        }
    }

    /// The text when it is one plain text node.
    pub fn as_plain(&self) -> Option<&str> {
        match self.root.as_slice() {
            [Child::Text(t)] if self.els.is_empty() => Some(t),
            [] => Some(""),
            _ => None,
        }
    }

    /// `layoutText` of the `<text>` element with attributes `x`, `y`, `dy`
    /// (`root_dy_em`, in em of `font`) and `text-anchor` `anchor`, drawn in
    /// `font`. `tspan.line` children are at `x`, `y` (`positionText`).
    pub fn layout(
        &self,
        m: &Measurer,
        font: &Font,
        x: f64,
        y: f64,
        root_dy_em: f64,
        anchor: &str,
    ) -> Vec<Run> {
        let root = Ctx {
            family: font.family.clone(),
            size: font.size,
            weight: css_weight(&font.weight).to_string(),
            style: font.style.clone(),
        };
        let mut st = Layout {
            m,
            runs: Vec::new(),
            chunks: Vec::new(),
            pos: (x, y),
            root_xy: (x, y),
        };
        // visit(root): x, y set, a new chunk, then dy
        st.chunks.push(Vec::new());
        st.pos.1 += root_dy_em * font.size;
        st.visit(self, &self.root, &root);
        let Layout {
            mut runs, chunks, ..
        } = st;
        for ch in chunks {
            let (Some(&first), Some(&last)) = (ch.first(), ch.last()) else {
                continue;
            };
            let w = runs[last].x + runs[last].w - runs[first].x;
            let off = match anchor {
                "middle" => -w / 2.0,
                "end" => -w,
                _ => 0.0,
            };
            if off != 0.0 && !off.is_nan() {
                for i in ch {
                    runs[i].x += off;
                }
            }
        }
        runs
    }

    /// `textBox` of the `<text>` element (see [`Rich::layout`]).
    pub fn text_box(
        &self,
        m: &Measurer,
        font: &Font,
        x: f64,
        y: f64,
        root_dy_em: f64,
        anchor: &str,
    ) -> TBox {
        runs_box(&self.layout(m, font, x, y, root_dy_em, anchor))
    }

    /// Moves every `tspan.line` by `delta` em, as `drawMainTitle` does
    /// after a title automargin push (phase 4, D10):
    /// `+(dy).slice(0, -2) - delta + 'em'`.
    pub fn shift_line_dy(&mut self, delta: f64) {
        for el in self.els.iter_mut().filter(|e| e.line) {
            if let Some(dy) = &el.dy {
                let n: f64 = dy
                    .strip_suffix("em")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(f64::NAN);
                el.dy = Some(format!("{}em", js_string(n - delta)));
            }
        }
    }

    /// The children of the `<text>` element as SVG (`<tspan>`s and escaped
    /// text), with `tspan.line` at `x`, `y`.
    pub fn write_svg(&self, out: &mut String, x: &str, y: &str, escape: fn(&str) -> String) {
        self.write_kids(&self.root, out, x, y, escape);
    }

    fn write_kids(
        &self,
        kids: &[Child],
        out: &mut String,
        x: &str,
        y: &str,
        escape: fn(&str) -> String,
    ) {
        for c in kids {
            match c {
                Child::Text(t) => out.push_str(&escape(t)),
                Child::El(i) => {
                    let el = &self.els[*i];
                    out.push_str("<tspan");
                    if el.line {
                        out.push_str(r#" class="line""#);
                    }
                    if let Some(dy) = &el.dy {
                        out.push_str(&format!(r#" dy="{}""#, escape(dy)));
                    }
                    if el.line {
                        out.push_str(&format!(r#" x="{x}" y="{y}""#));
                    }
                    if !el.style.is_empty() {
                        out.push_str(&format!(r#" style="{}""#, escape(&el.style.text())));
                    }
                    out.push('>');
                    self.write_kids(&el.children, out, x, y, escape);
                    out.push_str("</tspan>");
                }
            }
        }
    }
}

/// Parses text the gate admitted. The gate runs [`Rich::parse`] on the
/// same strings, so this does not fail; if it did, the text is drawn as
/// written.
pub fn admitted(s: &str) -> Rich {
    match Rich::parse(s) {
        Ok(r) => r,
        Err(why) => {
            debug_assert!(
                false,
                "text the gate admitted does not parse ({why}): {s:?}"
            );
            Rich::plain(s)
        }
    }
}

/// `(str.match(BR_TAG_ALL) || []).length` with `BR_TAG_ALL =
/// /<br(\s+.*)?>/gi`: what axes.js counts as a title's extra lines. A
/// match with attributes runs to the last `>` of its line, so it can
/// swallow later breaks.
pub fn br_tag_count(s: &str) -> usize {
    let lower = s.to_lowercase();
    let mut count = 0;
    let mut from = 0;
    while let Some(k) = lower[from..].find("<br") {
        let i = from + k;
        let after = i + 3;
        let rest = &s[after..];
        let first = rest.chars().next();
        if first.is_some_and(is_js_space) && !first.is_some_and(is_line_terminator) {
            // \s+ then .* up to the last '>' before the end of the line
            let line_end = rest.find(is_line_terminator).unwrap_or(rest.len());
            if let Some(j) = rest[..line_end].rfind('>') {
                count += 1;
                from = after + j + 1;
                continue;
            }
        }
        if first == Some('>') {
            count += 1;
            from = after + 1;
            continue;
        }
        from = i + 1;
    }
    count
}

fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

// ---------------------------------------------------------------------------
// buildSVGText
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Spec {
    node: usize,
    kind: String,
    style: Option<String>,
}

/// Index of the `<text>` element in the node stack.
const ROOT: usize = usize::MAX;

#[derive(Default)]
struct Builder {
    els: Vec<El>,
    root: Vec<Child>,
    stack: Vec<Spec>,
    current: usize,
    line: i64,
}

impl Builder {
    fn kids(&mut self, node: usize) -> &mut Vec<Child> {
        if node == ROOT {
            &mut self.root
        } else {
            &mut self.els[node].children
        }
    }

    fn add_text(&mut self, node: usize, text: String) {
        self.kids(node).push(Child::Text(text));
    }

    fn new_el(&mut self, parent: usize, el: El) -> usize {
        self.els.push(el);
        let i = self.els.len() - 1;
        self.kids(parent).push(Child::El(i));
        i
    }

    fn new_line(&mut self) {
        self.line += 1;
        let dy = format!("{}em", js_string(self.line as f64 * LINE_SPACING));
        let line = self.new_el(
            ROOT,
            El {
                line: true,
                dy: Some(dy),
                style: StyleMap::default(),
                children: Vec::new(),
            },
        );
        self.current = line;
        let old = std::mem::replace(
            &mut self.stack,
            vec![Spec {
                node: line,
                kind: String::new(),
                style: None,
            }],
        );
        for spec in old.into_iter().skip(1) {
            self.enter(spec);
        }
    }

    fn enter(&mut self, mut spec: Spec) {
        let style = StyleMap::parse(spec.style.as_deref().unwrap_or(""));
        let sup_sub = match spec.kind.as_str() {
            "sup" => Some(("-0.6em", "0.42em")),
            "sub" => Some(("0.3em", "-0.21em")),
            _ => None,
        };
        let cur = self.current;
        let node = if let Some((shift, reset)) = sup_sub {
            self.add_text(cur, ZWSP.to_string());
            let n = self.new_el(
                cur,
                El {
                    line: false,
                    dy: Some(shift.to_string()),
                    style,
                    children: Vec::new(),
                },
            );
            self.new_el(
                cur,
                El {
                    line: false,
                    dy: Some(reset.to_string()),
                    style: StyleMap::default(),
                    children: vec![Child::Text(ZWSP.to_string())],
                },
            );
            n
        } else {
            self.new_el(
                cur,
                El {
                    line: false,
                    dy: None,
                    style,
                    children: Vec::new(),
                },
            )
        };
        self.current = node;
        spec.node = node;
        self.stack.push(spec);
    }

    fn exit(&mut self) {
        // a closing tag with nothing open is ignored; a mismatched one
        // closes the innermost tag
        if self.stack.len() == 1 {
            return;
        }
        self.stack.pop();
        self.current = self.stack.last().map_or(ROOT, |s| s.node);
    }

    fn build(mut self, s: &str) -> Result<Rich, Refusal> {
        // NEWLINES: \r\n, \r and \n each become one space
        let s = s.replace("\r\n", " ").replace(['\r', '\n'], " ");
        let parts = split_tags(&s);
        let mut has_lines = false;
        for p in &parts {
            match p {
                Part::Text(t) => {
                    if t.to_ascii_lowercase().contains("<br") {
                        // BR_TAG can match across such text
                        return Err("br_in_text");
                    }
                }
                Part::Tag(t) => {
                    let tag = one_tag(t);
                    if tag.name.to_lowercase() == "br" {
                        if tag.closing {
                            return Err("closing_br");
                        }
                        has_lines = true;
                    }
                }
            }
        }
        if has_lines {
            self.line = -1;
            self.new_line();
        } else {
            self.current = ROOT;
            self.stack = vec![Spec {
                node: ROOT,
                kind: String::new(),
                style: None,
            }];
        }
        for p in parts {
            match p {
                Part::Text(t) => {
                    let t = convert_entities(&t)?;
                    let cur = self.current;
                    self.add_text(cur, t);
                }
                Part::Tag(t) => {
                    let tag = one_tag(&t);
                    let kind = tag.name.to_lowercase();
                    let tag_style = match kind.as_str() {
                        "br" => {
                            self.new_line();
                            continue;
                        }
                        "br/" => {
                            // not a tag to plotly.js: drawn as written
                            let cur = self.current;
                            self.add_text(cur, t.clone());
                            continue;
                        }
                        "sup" | "sub" => "font-size:70%",
                        "b" => "font-weight:bold",
                        "i" => "font-style:italic",
                        "em" => "font-style:italic;font-weight:bold",
                        "span" => "",
                        "a" => return Err("link"),
                        "s" | "u" => return Err("decoration"),
                        _ => return Err("unknown_tag"),
                    };
                    if tag.closing {
                        self.exit();
                        continue;
                    }
                    let css = match tag.extra.and_then(style_attr) {
                        Some(css) => {
                            let mut css = color_to_fill(&convert_entities(&css)?);
                            if !tag_style.is_empty() {
                                css.push(';');
                                css.push_str(tag_style);
                            }
                            Some(css)
                        }
                        None => (!tag_style.is_empty()).then(|| tag_style.to_string()),
                    };
                    if let Some(css) = &css {
                        check_style(&StyleMap::parse(css))?;
                    }
                    self.enter(Spec {
                        node: 0,
                        kind,
                        style: css.filter(|c| !c.is_empty()),
                    });
                }
            }
        }
        let lines = self.els.iter().filter(|e| e.line).count();
        Ok(Rich {
            els: self.els,
            root: self.root,
            lines,
        })
    }
}

enum Part {
    Text(String),
    Tag(String),
}

/// `str.split(SPLIT_TAGS)` with `SPLIT_TAGS = /(<[^<>]*>)/`: text and
/// tags in order (empty texts kept, as `split` keeps them).
fn split_tags(s: &str) -> Vec<Part> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'<' {
            // the shortest `<[^<>]*>` starting here
            let mut j = i + 1;
            while j < b.len() && b[j] != b'<' && b[j] != b'>' {
                j += 1;
            }
            if j < b.len() && b[j] == b'>' {
                out.push(Part::Text(s[start..i].to_string()));
                out.push(Part::Tag(s[i..=j].to_string()));
                i = j + 1;
                start = i;
                continue;
            }
        }
        i += 1;
    }
    out.push(Part::Text(s[start..].to_string()));
    out
}

struct OneTag<'a> {
    closing: bool,
    name: &'a str,
    /// `match[4]`: what follows the name and its white space.
    extra: Option<&'a str>,
}

/// `ONE_TAG = /<(\/?)([^ >]*)(\s+(.*))?>/i` on one `<...>` part.
fn one_tag(t: &str) -> OneTag<'_> {
    let inner = &t[1..t.len() - 1];
    let (closing, rest) = match inner.strip_prefix('/') {
        Some(r) => (true, r),
        None => (false, inner),
    };
    let end = rest.find(' ').unwrap_or(rest.len());
    let name = &rest[..end];
    let after = &rest[end..];
    let extra = if after.is_empty() {
        None
    } else {
        Some(after.trim_start_matches(is_js_space))
    };
    OneTag {
        closing,
        name,
        extra,
    }
}

fn is_js_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

/// `getQuotedMatch(extra, STYLEMATCH)` without the entity step:
/// `/(^|[\s"'])style\s*=\s*("([^"]*);?"|'([^']*);?')/i`. An empty value
/// counts as none.
fn style_attr(extra: &str) -> Option<String> {
    let lower = extra.to_ascii_lowercase();
    let mut from = 0;
    while let Some(k) = lower[from..].find("style") {
        let i = from + k;
        from = i + 1;
        let ok_before = i == 0
            || extra[..i]
                .chars()
                .next_back()
                .is_some_and(|c| is_js_space(c) || c == '"' || c == '\'');
        if !ok_before {
            continue;
        }
        let rest = extra[i + 5..].trim_start_matches(is_js_space);
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start_matches(is_js_space);
        let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            continue;
        };
        let body = &rest[1..];
        let Some(end) = body.find(q) else {
            continue;
        };
        let v = &body[..end];
        return (!v.is_empty()).then(|| v.to_string());
    }
    None
}

/// `css.replace(COLORMATCH, '$1 fill:')` with `COLORMATCH =
/// /(^|;)\s*color:/` (first match only).
fn color_to_fill(css: &str) -> String {
    let b = css.as_bytes();
    let try_at = |start: usize| -> Option<usize> {
        // white space, then "color:"; returns the index after the colon
        let rest = &css[start..];
        let trimmed = rest.trim_start_matches(is_js_space);
        let skip = rest.len() - trimmed.len();
        trimmed.starts_with("color:").then_some(start + skip + 6)
    };
    if let Some(end) = try_at(0) {
        return format!(" fill:{}", &css[end..]);
    }
    for (i, &c) in b.iter().enumerate() {
        if c == b';' {
            if let Some(end) = try_at(i + 1) {
                return format!("{}; fill:{}", &css[..i], &css[end..]);
            }
        }
    }
    css.to_string()
}

/// `convertEntities`, refusing what XML cannot carry.
fn convert_entities(s: &str) -> Result<String, Refusal> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let end = after.find(';');
        let decoded = end.and_then(|e| {
            let inner = &after[..e];
            entity(inner).map(|c| (c, e))
        });
        match decoded {
            Some((c, e)) => {
                let c = c?;
                out.push(c);
                rest = &after[e + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    if out.chars().any(|c| {
        (c.is_control() && !matches!(c, '\t' | '\n' | '\r')) || c == '\u{FFFE}' || c == '\u{FFFF}'
    }) {
        return Err("control_character");
    }
    Ok(out)
}

/// One entity body (`#\d+`, `#x[\da-fA-F]+` or `[a-z]+`): `None` when it
/// is not decoded (left as written), `Some(Err)` when it decodes to a code
/// point the native route does not draw (a lone surrogate).
fn entity(inner: &str) -> Option<Result<char, Refusal>> {
    if let Some(num) = inner.strip_prefix('#') {
        let code = if let Some(hex) = num.strip_prefix('x') {
            if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            u64::from_str_radix(hex.trim_start_matches('0'), 16)
                .ok()
                .or((hex.trim_start_matches('0').is_empty()).then_some(0))
                .unwrap_or(u64::MAX)
        } else {
            if num.is_empty() || !num.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            num.trim_start_matches('0')
                .parse::<u64>()
                .ok()
                .or((num.trim_start_matches('0').is_empty()).then_some(0))
                .unwrap_or(u64::MAX)
        };
        if code > 0x10FFFF {
            return None;
        }
        return Some(char::from_u32(code as u32).ok_or("surrogate"));
    }
    if inner.is_empty() || !inner.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    let c = match inner {
        "mu" => 'μ',
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "nbsp" => '\u{a0}',
        "times" => '×',
        "plusmn" => '±',
        "deg" => '°',
        _ => return None,
    };
    Some(Ok(c))
}

// ---------------------------------------------------------------------------
// StyleStore (js/src/dom.js)
// ---------------------------------------------------------------------------

/// The style of one element as the shim keeps it: declarations in the
/// order they were first set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleMap(Vec<(String, String)>);

impl StyleMap {
    /// `StyleStore.parse`.
    pub fn parse(s: &str) -> StyleMap {
        let mut m = StyleMap::default();
        for decl in s.split(';') {
            let Some(i) = decl.find(':') else {
                continue;
            };
            let k = decl[..i].trim_matches(is_js_space);
            let v = decl[i + 1..].trim_matches(is_js_space);
            if !k.is_empty() {
                m.set(k, v);
            }
        }
        m
    }

    /// `StyleStore.set`.
    fn set(&mut self, name: &str, value: &str) {
        let name = dashed(name);
        let name = name.trim_matches(is_js_space).to_string();
        let mut value = value.trim_matches(is_js_space).to_string();
        if !value.is_empty() && name == "font-family" {
            value = normalize_font_family(&value);
        }
        if value.is_empty() {
            self.0.retain(|(k, _)| *k != name);
            return;
        }
        match self.0.iter_mut().find(|(k, _)| *k == name) {
            Some(e) => e.1 = value,
            None => self.0.push((name, value)),
        }
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `StyleStore.text`.
    pub fn text(&self) -> String {
        self.0
            .iter()
            .map(|(k, v)| format!("{k}: {v};"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// `dashed`: `fontSize` to `font-size`.
fn dashed(name: &str) -> String {
    let mut s = String::with_capacity(name.len() + 2);
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            s.push('-');
            s.push(c.to_ascii_lowercase());
        } else {
            s.push(c);
        }
    }
    s
}

/// `normalizeFontFamily` in js/src/dom.js.
fn normalize_font_family(v: &str) -> String {
    let mut names = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in v.chars() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None
                } else {
                    cur.push(c)
                }
            }
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == ',' => names.push(std::mem::take(&mut cur)),
            None => cur.push(c),
        }
    }
    names.push(cur);
    const GENERIC: &[&str] = &[
        "serif",
        "sans-serif",
        "monospace",
        "cursive",
        "fantasy",
        "system-ui",
        "inherit",
        "initial",
    ];
    names
        .iter()
        .filter_map(|n| {
            let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
            if n.is_empty() || n.chars().any(|c| c == ';' || c == '\\' || c.is_control()) {
                return None;
            }
            let lower = n.to_lowercase();
            if GENERIC.contains(&lower.as_str()) {
                return Some(lower);
            }
            let ident = n
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '-')
                && n.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
            Some(if ident {
                n
            } else {
                format!("\"{}\"", n.replace('\\', "\\\\").replace('"', "\\\""))
            })
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The declarations the native route draws the way the browser does.
fn check_style(style: &StyleMap) -> Result<(), Refusal> {
    for (k, v) in &style.0 {
        match k.as_str() {
            "fill" => {
                let lower = v.to_ascii_lowercase();
                let known_form = lower.starts_with('#')
                    || lower.starts_with("rgb")
                    || lower.starts_with("hsl")
                    || lower.chars().all(|c| c.is_ascii_alphabetic());
                if !known_form || !crate::native::color::is_valid(v) {
                    return Err("style_color");
                }
            }
            "font-size" => {
                if size_value(v).is_none() {
                    return Err("style_font_size");
                }
            }
            "font-weight" => {
                let ok = matches!(v.as_str(), "normal" | "bold")
                    || matches!(
                        v.as_str(),
                        "100" | "200" | "300" | "400" | "500" | "600" | "700" | "800" | "900"
                    );
                if !ok {
                    return Err("style_font_weight");
                }
            }
            "font-style" => {
                if !matches!(v.as_str(), "normal" | "italic" | "oblique") {
                    return Err("style_font_style");
                }
            }
            "font-family" => {}
            _ => return Err("style_property"),
        }
    }
    Ok(())
}

/// A font size the native route reads like the browser: a positive number
/// with `px`, `%` or `em`. Returns the number and the unit.
fn size_value(v: &str) -> Option<(f64, &str)> {
    let (num, unit) = ["px", "%", "em"]
        .into_iter()
        .find_map(|u| v.strip_suffix(u).map(|n| (n, u)))?;
    let digits_ok = !num.is_empty()
        && num.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && num.bytes().filter(|b| *b == b'.').count() <= 1
        && num.bytes().next().is_some_and(|b| b.is_ascii_digit());
    if !digits_ok {
        return None;
    }
    let n: f64 = num.parse().ok()?;
    (n > 0.0 && n.is_finite() && n <= 1000.0).then_some((n, unit))
}

// ---------------------------------------------------------------------------
// layoutText (js/src/dom.js)
// ---------------------------------------------------------------------------

/// The inherited font of an element (`fontOf`).
#[derive(Clone)]
struct Ctx {
    family: String,
    size: f64,
    /// As passed to the measurer: `"400"`, `"700"` or a number.
    weight: String,
    style: String,
}

struct Layout<'a> {
    m: &'a Measurer,
    runs: Vec<Run>,
    /// Indices into `runs`, per chunk.
    chunks: Vec<Vec<usize>>,
    pos: (f64, f64),
    root_xy: (f64, f64),
}

impl Layout<'_> {
    fn visit(&mut self, rich: &Rich, kids: &[Child], ctx: &Ctx) {
        for c in kids {
            match c {
                Child::Text(t) => {
                    if t.is_empty() {
                        continue;
                    }
                    let text: String = t
                        .chars()
                        .map(|c| {
                            if matches!(c, '\t' | '\n' | '\r') {
                                ' '
                            } else {
                                c
                            }
                        })
                        .collect();
                    let tm = self.m.fonts().measure(
                        &text,
                        &ctx.family,
                        ctx.size,
                        &ctx.weight,
                        &ctx.style,
                    );
                    self.runs.push(Run {
                        x: self.pos.0,
                        y: self.pos.1,
                        w: tm.width,
                        a: tm.ascent,
                        d: tm.descent,
                    });
                    let i = self.runs.len() - 1;
                    if let Some(ch) = self.chunks.last_mut() {
                        ch.push(i);
                    }
                    self.pos.0 += tm.width;
                }
                Child::El(i) => {
                    let el = &rich.els[*i];
                    let ctx = child_ctx(ctx, &el.style);
                    if el.line {
                        self.pos = self.root_xy;
                        self.chunks.push(Vec::new());
                    }
                    if let Some(dy) = &el.dy {
                        // lengthAttr: em of the element's own font
                        let n: f64 = dy.trim_end_matches("em").parse().unwrap_or(0.0);
                        self.pos.1 += n * ctx.size;
                    }
                    self.visit(rich, &el.children, &ctx);
                }
            }
        }
    }
}

/// `fontOf` for a child with `style` under a parent with `parent`.
fn child_ctx(parent: &Ctx, style: &StyleMap) -> Ctx {
    let mut c = parent.clone();
    if let Some(v) = style.get("font-size") {
        if let Some((n, unit)) = size_value(v) {
            c.size = match unit {
                // relative to the parent of the declaring element
                "%" => n / 100.0 * parent.size,
                "em" => n * parent.size,
                _ => n,
            };
        }
    }
    if let Some(v) = style.get("font-weight") {
        c.weight = match v {
            "normal" => "400".to_string(),
            "bold" => "700".to_string(),
            other => other.to_string(),
        };
    }
    if let Some(v) = style.get("font-style") {
        c.style = v.to_string();
    }
    if let Some(v) = style.get("font-family") {
        c.family = v.to_string();
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svg(s: &str) -> String {
        let r = Rich::parse(s).expect("parse");
        let mut out = String::new();
        r.write_svg(&mut out, "350", "50", crate::native::svg::escape);
        out
    }

    #[test]
    fn plain_text_is_one_node() {
        let r = Rich::parse("Sales by region").unwrap();
        assert_eq!(r.as_plain(), Some("Sales by region"));
        assert_eq!(r.line_count(), 1);
    }

    #[test]
    fn builds_the_tree_plotly_builds() {
        // compare with the fallback's SVG of the same text
        assert_eq!(
            svg("<b>Bold</b> x<sup>2</sup> &mu; <span style='color:red;font-size:20px'>red</span><br>second line"),
            "<tspan class=\"line\" dy=\"0em\" x=\"350\" y=\"50\"><tspan style=\"font-weight: bold;\">Bold</tspan> x\u{200b}<tspan dy=\"-0.6em\" style=\"font-size: 70%;\">2</tspan><tspan dy=\"0.42em\">\u{200b}</tspan> μ <tspan style=\"fill: red; font-size: 20px;\">red</tspan></tspan><tspan class=\"line\" dy=\"1.3em\" x=\"350\" y=\"50\">second line</tspan>"
        );
        assert_eq!(
            svg("a<sub>1</sub> &amp; <i>b</i>"),
            "a\u{200b}<tspan dy=\"0.3em\" style=\"font-size: 70%;\">1</tspan><tspan dy=\"-0.21em\">\u{200b}</tspan> &amp; <tspan style=\"font-style: italic;\">b</tspan>"
        );
    }

    #[test]
    fn open_tags_continue_on_the_next_line() {
        assert_eq!(
            svg("<b>a<br>b</b>"),
            "<tspan class=\"line\" dy=\"0em\" x=\"350\" y=\"50\"><tspan style=\"font-weight: bold;\">a</tspan></tspan><tspan class=\"line\" dy=\"1.3em\" x=\"350\" y=\"50\"><tspan style=\"font-weight: bold;\">b</tspan></tspan>"
        );
        let r = Rich::parse("a<br>b<br>c<br>d").unwrap();
        assert_eq!(r.line_count(), 4);
        assert!(svg("a<br>b<br>c<br>d").contains("dy=\"3.9000000000000004em\""));
    }

    #[test]
    fn quirks_kept() {
        // newlines are spaces, <br/> is text, stray closers are ignored
        assert_eq!(svg("a\nb\r\nc"), "a b c");
        assert_eq!(svg("a<br/>b"), "a&lt;br/&gt;b");
        assert_eq!(svg("a</b>c"), "ac");
        assert_eq!(svg("&#x41;&#66;&foo; &lt;"), "AB&amp;foo; &lt;");
        assert_eq!(
            svg("<em>x</em>"),
            "<tspan style=\"font-style: italic; font-weight: bold;\">x</tspan>"
        );
        // <br > with attributes is a break
        assert_eq!(Rich::parse("a<br class='x'>b").unwrap().line_count(), 2);
    }

    #[test]
    fn refusals() {
        for (s, why) in [
            ("<a href='x'>l</a>", "link"),
            ("<s>x</s>", "decoration"),
            ("<u>x</u>", "decoration"),
            ("<foo>x", "unknown_tag"),
            ("a</br>b", "closing_br"),
            ("$x^2$", "mathjax"),
            ("%{x}", "template"),
            (
                "<span style='letter-spacing:2px'>x</span>",
                "style_property",
            ),
            ("<span style='font-size:20'>x</span>", "style_font_size"),
            (
                "<span style='font-weight:bolder'>x</span>",
                "style_font_weight",
            ),
            ("&#0;", "control_character"),
            ("&#xD800;", "surrogate"),
        ] {
            assert_eq!(Rich::parse(s).err(), Some(why), "{s}");
        }
        // one dollar is text
        assert!(Rich::parse("$100").is_ok());
    }

    #[test]
    fn br_tag_all_counts_like_the_regex() {
        assert_eq!(br_tag_count("a<br>b<BR>c"), 2);
        assert_eq!(br_tag_count("a<br class='x'>b<br>c"), 1);
        assert_eq!(br_tag_count("a<br/>b"), 0);
        assert_eq!(br_tag_count("a<br >b"), 1);
        assert_eq!(br_tag_count("plain"), 0);
    }
}
