//! Writes a [`Document`] as SVG text.

use std::fmt::Write as _;

use crate::native::color;
use crate::native::draw::{num, Document, Node};
use crate::native::jsnum::js_string;

/// The SVG text of `doc`.
pub fn write(doc: &Document) -> String {
    let mut s = String::with_capacity(16 * 1024);
    let w = num(doc.width);
    let h = num(doc.height);
    let _ = write!(
        s,
        r#"<svg class="main-svg" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}" viewBox="0 0 {w} {h}">"#
    );
    let bg = color::fill(&doc.paper_bgcolor);
    let _ = write!(
        s,
        r#"<rect x="0" y="0" width="{w}" height="{h}" style="fill: {}; fill-opacity: {};"/>"#,
        bg.color,
        bg.opacity_text()
    );
    if !doc.clips.is_empty() {
        s.push_str("<defs>");
        for c in &doc.clips {
            let _ = write!(
                s,
                r#"<clipPath id="{}"><rect x="{}" y="{}" width="{}" height="{}"/></clipPath>"#,
                escape(&c.id),
                num(c.x),
                num(c.y),
                num(c.width),
                num(c.height)
            );
        }
        s.push_str("</defs>");
    }
    for n in &doc.children {
        node(&mut s, n);
    }
    s.push_str("</svg>");
    s
}

fn attr(s: &mut String, name: &str, value: &str) {
    if value.is_empty() {
        return;
    }
    s.push(' ');
    s.push_str(name);
    s.push_str("=\"");
    s.push_str(&escape(value));
    s.push('"');
}

fn translate(t: Option<(f64, f64)>) -> String {
    t.map(|(x, y)| format!("translate({},{})", num(x), num(y)))
        .unwrap_or_default()
}

fn node(s: &mut String, n: &Node) {
    match n {
        Node::Group(g) => {
            s.push_str("<g");
            attr(s, "class", &g.class);
            attr(s, "transform", &translate(g.translate));
            if let Some(c) = &g.clip {
                attr(s, "clip-path", &format!("url(#{c})"));
            }
            if g.crisp {
                attr(s, "shape-rendering", "crispEdges");
            }
            attr(s, "style", &g.style);
            if g.children.is_empty() {
                s.push_str("/>");
                return;
            }
            s.push('>');
            for c in &g.children {
                node(s, c);
            }
            s.push_str("</g>");
        }
        Node::Path(p) => {
            s.push_str("<path");
            attr(s, "class", &p.class);
            if p.transform_last {
                attr(s, "d", &p.d);
                attr(s, "transform", &translate(p.translate));
            } else {
                attr(s, "transform", &translate(p.translate));
                attr(s, "d", &p.d);
            }
            attr(s, "style", &p.style);
            s.push_str("/>");
        }
        Node::Rect(r) => {
            s.push_str("<rect");
            attr(s, "class", &r.class);
            if r.crisp {
                attr(s, "shape-rendering", "crispEdges");
            }
            let _ = write!(
                s,
                r#" x="{}" y="{}" width="{}" height="{}""#,
                num(r.x),
                num(r.y),
                num(r.width),
                num(r.height)
            );
            attr(s, "style", &r.style);
            s.push_str("/>");
        }
        Node::Text(t) => {
            s.push_str("<text");
            attr(s, "class", &t.class);
            attr(s, "text-anchor", t.anchor);
            let _ = write!(s, r#" x="{}" y="{}""#, num(t.x), num(t.y));
            if let Some(tr) = &t.transform {
                attr(s, "transform", tr);
            }
            s.push_str(r#" xml:space="preserve""#);
            let fill = color::fill(&t.fill);
            // `Drawing.font` order: family, size, fill, then weight and style.
            let mut style = format!(
                "font-family: {}; font-size: {}px; fill: {}; fill-opacity: {};",
                css_family(&t.font.family),
                js_string(t.font.size),
                fill.color,
                fill.opacity_text()
            );
            if t.font.weight != "normal" {
                let _ = write!(style, " font-weight: {};", t.font.weight);
            }
            if t.font.style != "normal" {
                let _ = write!(style, " font-style: {};", t.font.style);
            }
            style.push_str(" white-space: pre;");
            attr(s, "style", &style);
            s.push('>');
            match t.text.as_plain() {
                Some(plain) => s.push_str(&escape(plain)),
                None => t.text.write_svg(s, &num(t.x), &num(t.y), escape),
            }
            s.push_str("</text>");
        }
    }
}

/// A font-family list as the fallback's DOM shim serialises it in a style
/// (port of `normalizeFontFamily` in js/src/dom.js): names split at commas
/// outside quotes, whitespace collapsed, generic families lower-cased, and
/// names that are not one CSS identifier wrapped in single quotes.
fn css_family(f: &str) -> String {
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
    let mut names = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in f.chars() {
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
    names
        .iter()
        .filter_map(|n| {
            let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
            if n.is_empty() {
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
                format!("'{}'", n.replace('\\', "\\\\").replace('\'', "\\'"))
            })
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// XML escaping for text and attribute values. Characters XML 1.0 does not
/// allow are dropped, as the fallback's serialiser (`js/src/dom.js`
/// `xmlSafe`) drops them; the gate already refuses them in shown text.
pub fn escape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for c in v.chars() {
        match c {
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}
