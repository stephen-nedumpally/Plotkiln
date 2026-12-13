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
            attr(s, "transform", &translate(p.translate));
            attr(s, "d", &p.d);
            attr(s, "style", &p.style);
            s.push_str("/>");
        }
        Node::Rect(r) => {
            s.push_str("<rect");
            attr(s, "class", &r.class);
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
            let mut style = format!(
                "font-family: {}; font-size: {}px;",
                css_family(&t.font.family),
                js_string(t.font.size)
            );
            if t.font.weight != "normal" {
                let _ = write!(style, " font-weight: {};", t.font.weight);
            }
            if t.font.style != "normal" {
                let _ = write!(style, " font-style: {};", t.font.style);
            }
            let _ = write!(
                style,
                " fill: {}; fill-opacity: {}; white-space: pre;",
                fill.color,
                fill.opacity_text()
            );
            attr(s, "style", &style);
            s.push('>');
            s.push_str(&escape(&t.text));
            s.push_str("</text>");
        }
    }
}

/// A font-family list as the browser serialises it in a style: double
/// quotes become single quotes (what plotly.js's SVG shows).
fn css_family(f: &str) -> String {
    f.replace('"', "'")
}

/// XML escaping for text and attribute values.
pub fn escape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for c in v.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}
