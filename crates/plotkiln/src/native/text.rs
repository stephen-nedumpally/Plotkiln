//! Text measurement for the native layout, matching what plotly.js sees
//! through the DOM shim (`js/src/dom.js`) on the fallback route.
//!
//! plotly.js measures text with `Drawing.bBox`, which asks the DOM for the
//! box of a `<text>` element. In our shim that box is built from
//! [`Fonts::measure`]: a run is `width` wide and spans from `ascent` above
//! the baseline to `descent` below it. The native route measures with the
//! same function and the same font description (`fontOf` in dom.js: weight
//! `400` or `700`, the family list as written in the style), so both routes
//! lay text out from the same numbers.

use std::sync::Arc;

use crate::fonts::{Fonts, TextMetrics};
use crate::native::model::Font;

/// `alignment.MID_SHIFT` (src/constants/alignment.js): baseline shift that
/// centres a line on a point, in em.
pub const MID_SHIFT: f64 = 0.35;
/// `alignment.CAP_SHIFT`: cap height, in em.
pub const CAP_SHIFT: f64 = 0.70;
/// `alignment.LINE_SPACING`: line height, in em.
pub const LINE_SPACING: f64 = 1.3;
/// `alignment.FROM_BL`: fraction of the text height between the baseline
/// and the anchor, per vertical anchor.
pub fn from_bl(anchor: &str) -> f64 {
    match anchor {
        "top" => 1.0,
        "middle" | "center" => 0.5,
        _ => 0.0,
    }
}

/// A text box in the text element's user space, as the shim's `getBBox`
/// returns it for one line drawn at `(x, y)` (baseline) with anchor `start`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox {
    /// Advance width.
    pub width: f64,
    /// `ascent + descent`.
    pub height: f64,
    /// Left edge (`x`, shifted by the anchor).
    pub left: f64,
    /// Right edge.
    pub right: f64,
    /// Top edge (`y - ascent`).
    pub top: f64,
    /// Bottom edge (`y + descent`).
    pub bottom: f64,
}

/// Measures text the way the shim does.
#[derive(Clone)]
pub struct Measurer {
    fonts: Arc<Fonts>,
}

impl Measurer {
    /// Wraps the shared font database.
    pub fn new(fonts: Arc<Fonts>) -> Measurer {
        Measurer { fonts }
    }

    /// The font database (for drawing).
    pub fn fonts(&self) -> &Arc<Fonts> {
        &self.fonts
    }

    /// Metrics of one line in `font`. White space is measured as plotly.js
    /// draws it (`white-space: pre`: tabs and newlines become spaces).
    pub fn metrics(&self, text: &str, font: &Font) -> TextMetrics {
        let text: String = text
            .chars()
            .map(|c| {
                if matches!(c, '\t' | '\n' | '\r') {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        self.fonts.measure(
            &text,
            &font.family,
            font.size,
            css_weight(&font.weight),
            &font.style,
        )
    }

    /// `Drawing.bBox` of a one-line `<text>` with baseline at `y` and
    /// `text-anchor` `anchor` (`start`, `middle` or `end`) at `x`.
    pub fn bbox(&self, text: &str, font: &Font, x: f64, y: f64, anchor: &str) -> BBox {
        let m = self.metrics(text, font);
        if text.is_empty() {
            return BBox {
                width: 0.0,
                height: 0.0,
                left: 0.0,
                right: 0.0,
                top: 0.0,
                bottom: 0.0,
            };
        }
        let left = match anchor {
            "middle" => x - m.width / 2.0,
            "end" => x - m.width,
            _ => x,
        };
        BBox {
            width: m.width,
            height: m.ascent + m.descent,
            left,
            right: left + m.width,
            top: y - m.ascent,
            bottom: y + m.descent,
        }
    }
}

/// The weight as the shim passes it to `__plotkiln_measure` (`fontOf`):
/// `normal` is 400, `bold` 700, numbers as written.
pub fn css_weight(w: &str) -> &str {
    match w {
        "normal" => "400",
        "bold" => "700",
        other => other,
    }
}
