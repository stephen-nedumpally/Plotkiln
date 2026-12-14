//! Writes a [`Document`] as SVG text.

use std::fmt::Write as _;

use crate::native::color;
use crate::native::draw::{num, Document, Group, LinearGradient, Node};
use crate::native::jsnum::js_string;

/// The SVG text of `doc`. Points of one trace that repeat the same fill
/// and stroke get them once on their group (see [`shared_point_style`]);
/// the pixels are the same as [`write_plotly_text`]'s.
pub fn write(doc: &Document) -> String {
    write_doc(doc, true)
}

/// The SVG text of `doc` with every element's style written in full, as
/// plotly.js writes it: the text the tests compare with plotly.js's SVG.
pub fn write_plotly_text(doc: &Document) -> String {
    write_doc(doc, false)
}

fn write_doc(doc: &Document, share: bool) -> String {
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
    if !doc.defs.is_empty() {
        s.push_str("<defs>");
        for c in &doc.defs.clips {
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
        for g in &doc.defs.gradients {
            linear_gradient(&mut s, g);
        }
        s.push_str("</defs>");
    }
    let top = Hoist {
        share,
        ..Hoist::default()
    };
    for n in &doc.children {
        node_shared(&mut s, n, &top);
    }
    s.push_str("</svg>");
    s
}

/// `<linearGradient>` with its stops, attributes in the order
/// `gradientWithBounds` sets them.
fn linear_gradient(s: &mut String, g: &LinearGradient) {
    s.push_str("<linearGradient");
    attr(s, "x1", &g.x1);
    attr(s, "y1", &g.y1);
    attr(s, "x2", &g.x2);
    attr(s, "y2", &g.y2);
    let units = if g.user_space {
        "userSpaceOnUse"
    } else {
        "objectBoundingBox"
    };
    attr(s, "gradientUnits", units);
    attr(s, "id", &g.id);
    s.push('>');
    for st in &g.stops {
        s.push_str("<stop");
        attr(s, "offset", &st.offset);
        attr(s, "stop-color", &st.color);
        attr(s, "stop-opacity", &js_string(st.opacity));
        s.push_str("/>");
    }
    s.push_str("</linearGradient>");
}

fn attr(s: &mut String, name: &str, value: &str) {
    if value.is_empty() {
        return;
    }
    s.push(' ');
    s.push_str(name);
    s.push_str("=\"");
    escape_into(s, value);
    s.push('"');
}

/// ` transform="translate(x,y)"`, written straight into `s`.
fn translate_attr(s: &mut String, t: Option<(f64, f64)>) {
    if let Some((x, y)) = t {
        s.push_str(" transform=\"translate(");
        s.push_str(&num(x));
        s.push(',');
        s.push_str(&num(y));
        s.push_str(")\"");
    }
}

/// Style properties that SVG children inherit from their group. `opacity`
/// and `vector-effect` are not inherited, so they stay on each element.
const INHERITED: &[&str] = &[
    "fill",
    "fill-opacity",
    "stroke",
    "stroke-opacity",
    "stroke-width",
    "stroke-dasharray",
];

/// The `name: value` declarations of a style text, in order.
fn declarations(style: &str) -> impl Iterator<Item = (&str, &str)> {
    style.split(';').filter_map(|d| {
        let (k, v) = d.split_once(':')?;
        Some((k.trim(), v.trim()))
    })
}

/// The path that stands for one point of a `g.points` group: a point path,
/// or a bar's `g.point` holding one path and nothing else.
fn point_path(n: &Node) -> Option<&crate::native::draw::Path> {
    match n {
        Node::Path(p) => Some(p),
        Node::Group(g)
            if g.style.is_empty()
                && g.translate.is_none()
                && g.clip.is_none()
                && !g.crisp
                && g.children.len() == 1 =>
        {
            match &g.children[0] {
                Node::Path(p) => Some(p),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Style that a `g.points` group declares once for all its points
/// (phase 3, D12).
#[derive(Default)]
struct Hoist<'a> {
    /// Whether groups below may share point styles at all.
    share: bool,
    /// Inherited declarations every point repeats with the same value.
    shared: Vec<(&'a str, &'a str)>,
    /// The style text most points carry, and what is left of it once the
    /// shared declarations move to the group (written once, reused).
    common: Option<(&'a str, String)>,
}

/// Inherited declarations that every point of a `g.points` group repeats
/// with the same value (phase 3, D12). Writing them once on the group
/// draws the same pixels, since each point then inherits exactly the
/// value it declared, and saves the SVG parser most of the style text.
/// Empty unless the group has at least two points, every child is a
/// point, the group sets no style of its own and each point declares each
/// shared property once.
fn shared_point_style(g: &Group) -> Hoist<'_> {
    if g.class != "points" || !g.style.is_empty() || g.children.len() < 2 {
        return Hoist::default();
    }
    let mut paths = Vec::with_capacity(g.children.len());
    for c in &g.children {
        match point_path(c) {
            Some(p) => paths.push(p.style.as_str()),
            None => return Hoist::default(),
        }
    }
    let first = paths[0];
    let mut shared: Vec<(&str, &str)> = declarations(first)
        .filter(|(k, _)| INHERITED.contains(k))
        .collect();
    // a property declared twice on one point is left alone
    shared.retain(|(k, _)| declarations(first).filter(|(k2, _)| k2 == k).count() == 1);
    for style in &paths[1..] {
        if shared.is_empty() {
            return Hoist::default();
        }
        if *style == first {
            continue;
        }
        shared.retain(|(k, v)| {
            let mut found = declarations(style).filter(|(k2, _)| k2 == k);
            matches!((found.next(), found.next()), (Some((_, v2)), None) if v2 == *v)
        });
    }
    if shared.is_empty() {
        return Hoist::default();
    }
    let mut rest = String::new();
    style_without(&mut rest, first, &shared);
    Hoist {
        share: true,
        shared,
        common: Some((first, rest)),
    }
}

/// Declarations a point path can leave out once its group carries the
/// shared style: the initial values of two properties that are not
/// inherited, which every point would otherwise repeat.
const POINT_DEFAULTS: &[(&str, &str)] = &[("vector-effect", "none"), ("opacity", "1")];

/// A point's `style` with the `shared` properties (and the
/// [`POINT_DEFAULTS`]) left out, written straight into `s` as an
/// attribute; nothing when no declaration is left.
fn style_without(s: &mut String, style: &str, shared: &[(&str, &str)]) {
    if shared.is_empty() {
        attr(s, "style", style);
        return;
    }
    let mut open = false;
    for (k, v) in declarations(style) {
        if shared.iter().any(|(k2, _)| *k2 == k) || POINT_DEFAULTS.contains(&(k, v)) {
            continue;
        }
        s.push_str(if open { " " } else { " style=\"" });
        open = true;
        escape_into(s, k);
        s.push_str(": ");
        escape_into(s, v);
        s.push(';');
    }
    if open {
        s.push('"');
    }
}

/// Writes `n`; `shared` lists style properties its parent group already
/// declares for it (see [`shared_point_style`]).
fn node_shared(s: &mut String, n: &Node, shared: &Hoist) {
    match n {
        Node::Group(g) => {
            s.push_str("<g");
            attr(s, "class", &g.class);
            translate_attr(s, g.translate);
            if let Some(c) = &g.clip {
                s.push_str(" clip-path=\"url(#");
                escape_into(s, c);
                s.push_str(")\"");
            }
            if g.crisp {
                attr(s, "shape-rendering", "crispEdges");
            }
            let hoisted = if shared.share {
                shared_point_style(g)
            } else {
                Hoist::default()
            };
            if hoisted.shared.is_empty() {
                attr(s, "style", &g.style);
            } else {
                s.push_str(" style=\"");
                for (i, (k, v)) in hoisted.shared.iter().enumerate() {
                    if i > 0 {
                        s.push(' ');
                    }
                    escape_into(s, k);
                    s.push_str(": ");
                    escape_into(s, v);
                    s.push(';');
                }
                s.push('"');
            }
            if g.children.is_empty() {
                s.push_str("/>");
                return;
            }
            s.push('>');
            // a bar's `g.point` passes the shared properties on to its path
            let inner = if hoisted.shared.is_empty() {
                shared
            } else {
                &hoisted
            };
            for c in &g.children {
                node_shared(s, c, inner);
            }
            s.push_str("</g>");
        }
        Node::Path(p) => {
            s.push_str("<path");
            attr(s, "class", &p.class);
            if p.transform_last {
                attr(s, "d", &p.d);
                translate_attr(s, p.translate);
            } else {
                translate_attr(s, p.translate);
                attr(s, "d", &p.d);
            }
            match &shared.common {
                Some((style, rest)) if *style == p.style => s.push_str(rest),
                _ => style_without(s, &p.style, &shared.shared),
            }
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
            if let Some(dy) = t.dy {
                attr(s, "dy", dy);
            }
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
    escape_into(&mut out, v);
    out
}

/// [`escape`], appended to `out` (no allocation when nothing needs it).
fn escape_into(out: &mut String, v: &str) {
    let plain = |c: char| {
        !matches!(c, '&' | '<' | '>' | '"' | '\u{FFFE}' | '\u{FFFF}')
            && ((c as u32) >= 0x20 || matches!(c, '\t' | '\n' | '\r'))
    };
    if v.chars().all(plain) {
        out.push_str(v);
        return;
    }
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::draw::{Defs, GradientStop, Path};

    #[test]
    fn defs_hold_gradients_and_vanish_when_empty() {
        let mut doc = Document {
            width: 10.0,
            height: 10.0,
            paper_bgcolor: "#fff".into(),
            defs: Defs::default(),
            children: Vec::new(),
        };
        assert!(!write(&doc).contains("<defs>"));
        doc.defs.gradients.push(LinearGradient {
            id: "g1-cb".into(),
            x1: "0%".into(),
            y1: "100%".into(),
            x2: "0%".into(),
            y2: "0%".into(),
            user_space: false,
            stops: vec![
                GradientStop {
                    offset: "0%".into(),
                    color: "rgb(0, 0, 255)".into(),
                    opacity: 1.0,
                },
                GradientStop {
                    offset: "100%".into(),
                    color: "rgb(255, 0, 0)".into(),
                    opacity: 0.5,
                },
            ],
        });
        let svg = write(&doc);
        assert!(svg.contains(concat!(
            r#"<defs><linearGradient x1="0%" y1="100%" x2="0%" y2="0%" gradientUnits="objectBoundingBox" id="g1-cb">"#,
            r#"<stop offset="0%" stop-color="rgb(0, 0, 255)" stop-opacity="1"/>"#,
            r#"<stop offset="100%" stop-color="rgb(255, 0, 0)" stop-opacity="0.5"/>"#,
            "</linearGradient></defs>"
        )));
    }

    fn point(style: &str) -> Node {
        Node::Path(Path {
            class: "point".into(),
            d: "M0,0Z".into(),
            style: style.into(),
            ..Path::default()
        })
    }

    fn written(children: Vec<Node>) -> String {
        let mut s = String::new();
        let top = Hoist {
            share: true,
            ..Hoist::default()
        };
        node_shared(&mut s, &Node::Group(Group::new("points", children)), &top);
        s
    }

    #[test]
    fn points_share_the_inherited_style_they_all_repeat() {
        let st = "vector-effect: none; opacity: 0.5; stroke-width: 0px; fill: rgb(1, 2, 3); fill-opacity: 1;";
        let out = written(vec![point(st), point(st)]);
        assert_eq!(
            out,
            r#"<g class="points" style="stroke-width: 0px; fill: rgb(1, 2, 3); fill-opacity: 1;"><path class="point" d="M0,0Z" style="opacity: 0.5;"/><path class="point" d="M0,0Z" style="opacity: 0.5;"/></g>"#
        );
    }

    #[test]
    fn a_property_that_differs_stays_on_each_point() {
        let out = written(vec![
            point("opacity: 1; stroke-width: 0px; fill: red;"),
            point("opacity: 1; stroke-width: 0px; fill: blue;"),
        ]);
        assert_eq!(
            out,
            r#"<g class="points" style="stroke-width: 0px;"><path class="point" d="M0,0Z" style="fill: red;"/><path class="point" d="M0,0Z" style="fill: blue;"/></g>"#
        );
    }

    #[test]
    fn nothing_moves_when_a_point_lacks_the_property_or_repeats_it() {
        let plain = |a: &str, b: &str| {
            format!(
                r#"<g class="points"><path class="point" d="M0,0Z" style="{a}"/><path class="point" d="M0,0Z" style="{b}"/></g>"#
            )
        };
        let (a, b) = ("fill: red;", "opacity: 1;");
        assert_eq!(written(vec![point(a), point(b)]), plain(a, b));
        let (a, b) = ("fill: red; fill: red;", "fill: red;");
        assert_eq!(written(vec![point(a), point(b)]), plain(a, b));
    }

    #[test]
    fn bars_pass_the_shared_style_through_their_point_group() {
        let bar = |st: &str| Node::Group(Group::new("point", vec![point(st)]));
        let st = "vector-effect: none; opacity: 1; stroke-width: 0px; fill: red;";
        assert_eq!(
            written(vec![bar(st), bar(st)]),
            r#"<g class="points" style="stroke-width: 0px; fill: red;"><g class="point"><path class="point" d="M0,0Z"/></g><g class="point"><path class="point" d="M0,0Z"/></g></g>"#
        );
    }

    #[test]
    fn escaping_matches_the_allocating_version() {
        let mut s = String::from("x");
        escape_into(&mut s, "a<b & \"c\"\u{1}\n");
        assert_eq!(s, "xa&lt;b &amp; &quot;c&quot;\n");
    }
}
