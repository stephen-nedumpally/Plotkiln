//! Error type for every public plotkiln call.

use std::time::Duration;

/// Everything that can go wrong while rendering.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The input is not valid JSON or not a figure object.
    #[error("invalid figure: {0}")]
    Figure(String),
    /// The figure uses trace types this build cannot draw (WebGL, maps).
    #[error("unsupported trace type(s): {}", .0.join(", "))]
    Unsupported(Vec<String>),
    /// plotly.js reported an error while plotting.
    #[error("plotly.js error: {0}")]
    Plotly(String),
    /// The JavaScript engine failed (shim bug, out of memory, ...).
    #[error("javascript engine error: {0}")]
    Js(String),
    /// The JavaScript heap reached its limit.
    #[error("out of memory: {0}")]
    Memory(String),
    /// The render took longer than the configured limit.
    #[error("render timed out after {0:?}")]
    Timeout(Duration),
    /// The SVG could not be parsed, rasterised or converted.
    #[error("svg conversion error: {0}")]
    Svg(String),
    /// No fonts are available, so text cannot be drawn.
    #[error("no fonts: {0}")]
    Fonts(String),
    /// Bad options (size, scale, format).
    #[error("invalid options: {0}")]
    Options(String),
    /// This build was compiled without the needed feature.
    #[error("not available in this build: {0}")]
    NotAvailable(&'static str),
    /// The native route was requested, but the figure uses something the
    /// native renderer does not draw yet. `reason` is a stable code from
    /// [`crate::native::reason`]; `detail` names the attribute.
    #[error("not eligible for the native renderer: {reason} ({detail})")]
    NotEligible {
        /// Stable reason code, for example `trace_type` or `unsupported_key`.
        reason: &'static str,
        /// What triggered it, usually an attribute path such as
        /// `data[0].fill` or `layout.xaxis.type=log`.
        detail: String,
    },
    /// The native renderer failed on a figure it had accepted (a bug).
    #[error("native renderer error: {0}")]
    Native(String),
}

impl Error {
    /// A short stable name for reports and the benchmark ("plotly", "timeout", ...).
    pub fn kind(&self) -> &'static str {
        match self {
            Error::Figure(_) => "figure",
            Error::Unsupported(_) => "unsupported",
            Error::Plotly(_) => "plotly",
            Error::Js(_) => "js",
            Error::Timeout(_) => "timeout",
            Error::Memory(_) => "memory",
            Error::Fonts(_) => "fonts",
            Error::Svg(_) => "svg",
            Error::Options(_) => "options",
            Error::NotAvailable(_) => "not_available",
            Error::NotEligible { .. } => "not_eligible",
            Error::Native(_) => "native",
        }
    }
}
