//! The native renderer: plotly.js's own logic for the common chart types,
//! ported to Rust.
//!
//! Pipeline (see `docs/plan/week-02.md` and `docs/ARCHITECTURE.md`):
//!
//! ```text
//! figure JSON (serde_json::Value)
//!   -> defaults::supply      coerce() with templates; this is the gate
//!   -> calc / layout loop    autorange, ticks, margins (axes.rs, margins.rs)
//!   -> draw tree             draw.rs, built by layout.rs, scatter.rs, legend.rs
//!   -> svg::write            SVG text in plotly.js's structure
//! ```
//!
//! Porting rule: numbers and decisions come from plotly.js source at commit
//! `86000aab7b90ac1a6855ba09bbfe26551fc8c712` (v4.3.1). Each ported
//! function names its source file and function. JavaScript number
//! behaviour is reproduced by [`jsnum`].
//!
//! Every native entry point catches panics, so a bug in the native code can
//! never take down a render that `auto` would have sent to the fallback.

pub mod axes;
pub mod coerce;
pub mod color;
pub mod defaults;
pub mod draw;
pub mod geom;
pub mod jsnum;
pub mod legend;
pub mod margins;
pub mod model;
pub mod numfmt;
pub mod reason;
pub mod scatter;
pub mod schema;
pub mod svg;
pub mod text;
pub mod ticks;

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::error::Error;
use crate::fonts::Fonts;
pub use model::FullFigure;

/// Trace types the native renderer can draw (in some configurations).
pub const NATIVE_TRACES: &[&str] = &["scatter"];

/// Feature sets: named groups of figures the native renderer accepts.
/// `auto` turns them on one at a time (`router::AUTO_NATIVE_FEATURE_SETS`).
pub const FEATURE_SETS: &[&str] = &[model::FEATURE_SCATTER_LINEAR];

/// Why the native renderer will not draw a figure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotEligible {
    /// Stable code from [`reason`].
    pub reason: &'static str,
    /// The attribute path or value that triggered it.
    pub detail: String,
}

impl NotEligible {
    /// Builds a reason with a detail.
    pub fn new(reason: &'static str, detail: impl Into<String>) -> NotEligible {
        NotEligible {
            reason,
            detail: detail.into(),
        }
    }
}

/// Code used when native code panicked or failed on an accepted figure.
pub const NATIVE_BAILED: &str = crate::router::reason::NATIVE_BAILED;

/// A native render that did not produce an SVG.
#[derive(Debug)]
pub enum Failure {
    /// A gate reason found after the defaults pass (for example a legend
    /// taller than the plot, which is only known once text is measured).
    NotEligible(NotEligible),
    /// A bug or an internal limit.
    Error(Error),
}

impl Failure {
    /// The error `--route native` reports.
    pub fn into_error(self) -> Error {
        match self {
            Failure::NotEligible(ne) => Error::NotEligible {
                reason: ne.reason,
                detail: ne.detail,
            },
            Failure::Error(e) => e,
        }
    }

    /// The route reason and detail `auto` records when it falls back.
    pub fn reason_and_detail(&self) -> (&'static str, String) {
        match self {
            Failure::NotEligible(ne) => (ne.reason, ne.detail.clone()),
            Failure::Error(e) => (NATIVE_BAILED, e.to_string()),
        }
    }
}

/// Output of [`render`].
#[derive(Debug)]
pub struct NativeOutput {
    /// The SVG document.
    pub svg: String,
    /// Calc, margins, autorange, ticks and the draw tree.
    pub layout: Duration,
    /// Draw tree to SVG text.
    pub svg_write: Duration,
}

fn panic_message(p: Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<String>()
        .cloned()
        .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_else(|| "unknown panic".into())
}

/// The defaults pass and the gate: fills in every attribute the native
/// renderer reads (user value, then template, then default, as
/// `Lib.coerce` does) and rejects the figure at the first thing it cannot
/// draw. `width` and `height` are the figure size in CSS px.
pub fn supply_defaults(figure: &Value, width: f64, height: f64) -> Result<FullFigure, NotEligible> {
    match std::panic::catch_unwind(|| defaults::supply(figure, width, height)) {
        Ok(r) => r,
        Err(p) => Err(NotEligible::new(
            NATIVE_BAILED,
            format!("panic in defaults: {}", panic_message(p)),
        )),
    }
}

/// Draws a figure that passed [`supply_defaults`].
pub fn render(full: FullFigure, fonts: &Arc<Fonts>) -> Result<NativeOutput, Failure> {
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let t0 = Instant::now();
        let tree = layout_figure(full, fonts)?;
        let layout = t0.elapsed();
        let t1 = Instant::now();
        let svg = tree;
        Ok(NativeOutput {
            svg,
            layout,
            svg_write: t1.elapsed(),
        })
    }));
    match caught {
        Ok(r) => r,
        Err(p) => Err(Failure::Error(Error::Native(format!(
            "panic: {}",
            panic_message(p)
        )))),
    }
}

fn layout_figure(_full: FullFigure, _fonts: &Arc<Fonts>) -> Result<String, Failure> {
    Err(Failure::Error(Error::Native(
        "native drawing is not built yet".into(),
    )))
}
