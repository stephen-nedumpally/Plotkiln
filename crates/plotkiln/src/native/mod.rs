//! The native renderer: plotly.js's own logic for the common chart types,
//! ported to Rust.
//!
//! Pipeline (see `docs/plan/phase-02.md` and `docs/ARCHITECTURE.md`):
//!
//! ```text
//! figure JSON (serde_json::Value)
//!   -> defaults::supply      coerce() with templates; this is the gate
//!   -> calc / layout loop    autorange, ticks, margins (axes.rs, margins.rs)
//!   -> draw tree             draw.rs, built by plot.rs from axes.rs, scatter.rs, legend.rs
//!   -> svg::write            SVG text in plotly.js's structure
//! ```
//!
//! Porting rule: numbers and decisions come from plotly.js source at commit
//! `86000aab7b90ac1a6855ba09bbfe26551fc8c712` (v4.3.1). Each ported
//! function names its source file and function. JavaScript number
//! behaviour is reproduced by [`jsnum`].
//!
//! The two entry points, [`supply_defaults`] and [`render`], catch panics,
//! so a bug in the native code cannot take down a render that `auto` would
//! have sent to the fallback (a panic still prints the default panic
//! message to stderr, and nothing is caught under `panic = "abort"`).
//!
//! Only [`supply_defaults`], [`supply_defaults_with`], [`render`],
//! [`NotEligible`], [`Failure`], [`NATIVE_TRACES`], [`Tag`], [`TagSet`],
//! [`TAGS`], [`reason`] and the deprecated [`FEATURE_SETS`] are the public
//! interface. The other submodules are public so that tests, tools and
//! benchmarks can reach the ports; they are hidden from the docs and may
//! change in any release.

#[doc(hidden)]
pub mod autorange;
#[doc(hidden)]
pub mod axes;
#[doc(hidden)]
pub mod bar;
/// Box traces (phase 4, D2).
#[doc(hidden)]
pub mod boxes;
#[doc(hidden)]
pub mod calc;
#[doc(hidden)]
pub mod coerce;
#[doc(hidden)]
pub mod color;
#[doc(hidden)]
pub mod components;
#[doc(hidden)]
pub mod convert;
#[doc(hidden)]
pub mod dates;
/// The cooperative native deadline (phase 4, D9).
#[doc(hidden)]
pub mod deadline;
#[doc(hidden)]
pub mod defaults;
#[doc(hidden)]
pub mod draw;
#[doc(hidden)]
pub mod geom;
/// Histogram calc (phase 4, D1).
#[doc(hidden)]
pub mod histogram;
#[doc(hidden)]
pub mod jsnum;
#[doc(hidden)]
pub mod legend;
#[doc(hidden)]
pub mod margins;
#[doc(hidden)]
pub mod model;
#[doc(hidden)]
pub mod numfmt;
#[doc(hidden)]
pub mod plot;
pub mod reason;
/// Rich text: the pseudo-HTML parser and text layout (phase 3, D3).
#[doc(hidden)]
pub mod rich;
#[doc(hidden)]
pub mod scatter;
#[doc(hidden)]
pub mod schema;
#[doc(hidden)]
pub mod svg;
/// Marker symbols (phase 3, D8).
#[doc(hidden)]
pub mod symbols;
pub mod tags;
#[doc(hidden)]
pub mod text;
#[doc(hidden)]
pub mod ticks;

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::error::Error;
use crate::fonts::Fonts;
pub use model::FullFigure;
pub use tags::{Tag, TagSet, TAGS};

/// Trace types the native renderer can draw (in some configurations).
pub const NATIVE_TRACES: &[&str] = &["bar", "box", "histogram", "scatter"];

/// Deprecated since phase 3: feature-set names. A figure reports
/// `scatter_linear` when it has no feature tags and `tagged` otherwise;
/// routing now goes by [`Tag`] (see [`crate::router::AUTO_NATIVE_TAGS`]).
pub const FEATURE_SETS: &[&str] = &[model::FEATURE_SCATTER_LINEAR, model::FEATURE_TAGGED];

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
///
/// `#[non_exhaustive]` since the phase-4 review (R10): match it with a
/// wildcard arm, as new ways to stop may be added.
#[derive(Debug)]
#[non_exhaustive]
pub enum Failure {
    /// A gate reason found after the defaults pass (for example a legend
    /// taller than the plot, which is only known once text is measured).
    NotEligible(NotEligible),
    /// A bug or an internal limit.
    Error(Error),
    /// The native render ran past its deadline (phase 4, D9; see
    /// [`deadline`]): `auto` falls back with reason `native_deadline`.
    Deadline,
    /// plotly.js throws at this point for this figure (phase-4 review, R7
    /// and Q2: `setScale`'s "Something went wrong with axis scaling").
    /// `auto` falls back with route reason `plotly_throws`, and plotly.js
    /// then fails with the same message; `--route native` fails with error
    /// kind `plotly` and plotly.js's message.
    PlotlyError(String),
}

impl From<NotEligible> for Failure {
    fn from(ne: NotEligible) -> Failure {
        Failure::NotEligible(ne)
    }
}

impl From<deadline::Expired> for Failure {
    fn from(_: deadline::Expired) -> Failure {
        Failure::Deadline
    }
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
            Failure::Deadline => Error::Native(Failure::deadline_message()),
            Failure::PlotlyError(msg) => Error::Plotly(msg),
        }
    }

    /// The message of a [`Failure::Deadline`]: it starts with the code
    /// `native_deadline`.
    fn deadline_message() -> String {
        format!(
            "{}: the native render ran past its time limit",
            crate::router::reason::NATIVE_DEADLINE
        )
    }

    /// The route reason and detail `auto` records when it falls back.
    pub fn reason_and_detail(&self) -> (&'static str, String) {
        match self {
            Failure::NotEligible(ne) => (ne.reason, ne.detail.clone()),
            Failure::Error(e) => (NATIVE_BAILED, e.to_string()),
            Failure::Deadline => (
                crate::router::reason::NATIVE_DEADLINE,
                Failure::deadline_message(),
            ),
            Failure::PlotlyError(msg) => (crate::router::reason::PLOTLY_THROWS, msg.clone()),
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
/// draw. `width` and `height` are the figure size in CSS px. Every landed
/// feature tag is allowed.
pub fn supply_defaults(figure: &Value, width: f64, height: f64) -> Result<FullFigure, NotEligible> {
    supply_defaults_with(figure, width, height, TagSet::landed())
}

/// [`supply_defaults`] with only the tags in `allowed` admitted; a figure
/// that needs another tag is refused with [`reason::TAG_DENIED`].
pub fn supply_defaults_with(
    figure: &Value,
    width: f64,
    height: f64,
    allowed: TagSet,
) -> Result<FullFigure, NotEligible> {
    match std::panic::catch_unwind(|| defaults::supply(figure, width, height, allowed)) {
        Ok(r) => r,
        Err(p) => Err(NotEligible::new(
            NATIVE_BAILED,
            format!("panic in defaults: {}", panic_message(p)),
        )),
    }
}

/// Draws a figure that passed [`supply_defaults`].
///
/// Runs under the current thread's native deadline ([`deadline`]); with
/// none set it gives itself [`deadline::NATIVE_DEADLINE`] from now (phase-4
/// review, R15), and stops with [`Failure::Deadline`] past it.
pub fn render(full: FullFigure, fonts: &Arc<Fonts>) -> Result<NativeOutput, Failure> {
    let _default_deadline = (!deadline::is_set())
        .then(|| deadline::set(Instant::now().checked_add(deadline::NATIVE_DEADLINE)));
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let t0 = Instant::now();
        let tree = plot::layout_figure(&full, fonts)?;
        let layout = t0.elapsed();
        let t1 = Instant::now();
        let svg = svg::write(&tree);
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
