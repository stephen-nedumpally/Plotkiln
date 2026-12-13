//! # plotkiln
//!
//! Renders Plotly figures (the JSON that plotly.py, plotly.js and Plotly.NET
//! produce) to SVG, PNG and PDF without a browser.
//!
//! Week 1 status: every figure is drawn by the *fallback* route, which runs
//! plotly.js itself inside embedded QuickJS with a purpose-built headless DOM.
//! A native Rust renderer for the most common chart types arrives from week
//! 2; the [`router`] already records which route drew each figure.
//!
//! ```no_run
//! use plotkiln::{Renderer, RendererConfig, RenderOptions, Format};
//!
//! let mut r = Renderer::new(RendererConfig::default());
//! let fig = r#"{"data":[{"type":"bar","y":[1,3,2]}]}"#;
//! let out = r.render(fig, &RenderOptions { format: Format::Png, ..Default::default() }).unwrap();
//! std::fs::write("bar.png", &out.bytes).unwrap();
//! ```
//!
//! A [`Renderer`] owns one JavaScript engine and is not `Send`; create one per
//! thread. Fonts ([`Fonts`]) are loaded once and can be shared between
//! renderers with [`Renderer::with_fonts`].

#![warn(missing_docs)]

pub mod error;
#[cfg(feature = "fallback")]
pub mod fallback;
pub mod fonts;
pub mod output;
pub mod router;
pub mod typed_arrays;

use std::sync::Arc;
use std::time::{Duration, Instant};

pub use error::Error;
pub use fonts::{FontConfig, Fonts, TextMetrics};
pub use output::Format;
pub use router::{Decision, Route};

/// How the renderer is set up. Built once, used for many figures.
#[derive(Clone, Debug, Default)]
pub struct RendererConfig {
    /// Font sources and generic-family defaults.
    pub fonts: FontConfig,
    /// Time and memory limits for the JavaScript engine.
    #[cfg(feature = "fallback")]
    pub limits: fallback::Limits,
}

/// Per-figure options.
#[derive(Clone, Debug)]
pub struct RenderOptions {
    /// Output format.
    pub format: Format,
    /// Width in CSS px. `None`: the figure's `layout.width` if `autosize` is
    /// off, else 700 (the rule plotly.js's own baseline images use).
    pub width: Option<f64>,
    /// Height in CSS px. `None`: as for width, default 500.
    pub height: Option<f64>,
    /// Pixel multiplier for PNG (2.0 doubles the resolution). Ignored for SVG
    /// and PDF, which are vector.
    pub scale: f32,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions {
            format: Format::Png,
            width: None,
            height: None,
            scale: 1.0,
        }
    }
}

/// Where the time went for one render.
#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct Timings {
    /// Parsing and normalising the figure JSON (typed arrays, routing).
    pub prepare: Duration,
    /// Producing the SVG (plotly.js in the fallback route).
    pub layout: Duration,
    /// SVG to PNG or PDF.
    pub encode: Duration,
}

/// The result of one render.
#[derive(Clone, Debug)]
pub struct Rendered {
    /// The file contents in the requested format.
    pub bytes: Vec<u8>,
    /// The format of `bytes`.
    pub format: Format,
    /// Which route drew the figure, and why.
    pub decision: Decision,
    /// Time spent in each stage.
    pub timings: Timings,
}

/// Renders figures. Holds the fonts and, lazily, the JavaScript engine.
pub struct Renderer {
    fonts: Arc<Fonts>,
    #[cfg(feature = "fallback")]
    limits: fallback::Limits,
    #[cfg(feature = "fallback")]
    engine: Option<fallback::Engine>,
}

impl std::fmt::Debug for Renderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Renderer")
            .field("fonts", &self.fonts)
            .finish()
    }
}

impl Renderer {
    /// Loads fonts. The JavaScript engine is created on the first render
    /// that needs it (see [`Renderer::warm_up`]).
    pub fn new(config: RendererConfig) -> Renderer {
        let fonts = Arc::new(Fonts::new(config.fonts.clone()));
        Renderer::with_fonts(fonts, config)
    }

    /// Like [`Renderer::new`] but shares an already-loaded font database,
    /// which is what batch mode does across its worker threads.
    pub fn with_fonts(fonts: Arc<Fonts>, config: RendererConfig) -> Renderer {
        #[cfg(not(feature = "fallback"))]
        let _ = config;
        Renderer {
            fonts,
            #[cfg(feature = "fallback")]
            limits: config.limits,
            #[cfg(feature = "fallback")]
            engine: None,
        }
    }

    /// The font database in use.
    pub fn fonts(&self) -> &Arc<Fonts> {
        &self.fonts
    }

    /// Creates the JavaScript engine now instead of on the first render.
    /// Returns how long loading plotly.js took.
    pub fn warm_up(&mut self) -> Result<Duration, Error> {
        #[cfg(feature = "fallback")]
        {
            Ok(self.engine()?.load_time())
        }
        #[cfg(not(feature = "fallback"))]
        {
            Err(Error::NotAvailable("fallback renderer"))
        }
    }

    #[cfg(feature = "fallback")]
    fn engine(&mut self) -> Result<&mut fallback::Engine, Error> {
        if self.engine.is_none() {
            self.engine = Some(fallback::Engine::new(
                self.fonts.clone(),
                self.limits.clone(),
            )?);
        }
        Ok(self.engine.as_mut().expect("engine was just created"))
    }

    /// The plotly.js version in the fallback engine (loads the engine if
    /// needed).
    pub fn plotly_version(&mut self) -> Result<String, Error> {
        #[cfg(feature = "fallback")]
        {
            Ok(self.engine()?.plotly_version())
        }
        #[cfg(not(feature = "fallback"))]
        {
            Err(Error::NotAvailable("fallback renderer"))
        }
    }

    /// Renders one figure given as JSON text.
    pub fn render(&mut self, figure_json: &str, opts: &RenderOptions) -> Result<Rendered, Error> {
        check_size("width", opts.width)?;
        check_size("height", opts.height)?;
        if !(opts.scale.is_finite() && opts.scale > 0.0) {
            return Err(Error::Options(format!(
                "scale must be a positive number, got {}",
                opts.scale
            )));
        }
        if opts.format != Format::Svg && self.fonts.face_count() == 0 {
            return Err(Error::Fonts(
                "no font files were found, so text would be missing; install fonts or pass --font-dir"
                    .into(),
            ));
        }
        let t0 = Instant::now();
        let (value, decision) = prepare_value(figure_json)?;
        let (width, height) = effective_size(&value, opts);
        check_size("width", Some(width))?;
        check_size("height", Some(height))?;
        let figure = value.to_string();
        drop(value);
        let prepare_time = t0.elapsed();

        let t1 = Instant::now();
        let svg = match decision.route {
            #[cfg(feature = "fallback")]
            Route::Fallback => self
                .engine()?
                .render_svg(&figure, Some(width), Some(height))?,
            #[cfg(not(feature = "fallback"))]
            Route::Fallback => return Err(Error::NotAvailable("fallback renderer")),
            Route::Native => return Err(Error::NotAvailable("native renderer")),
        };
        let layout_time = t1.elapsed();

        let t2 = Instant::now();
        let bytes = match opts.format {
            Format::Svg => svg.into_bytes(),
            Format::Png => output::svg_to_png(&svg, opts.scale, &self.fonts)?,
            Format::Pdf => output::svg_to_pdf(&svg, &self.fonts)?,
        };
        Ok(Rendered {
            bytes,
            format: opts.format,
            decision,
            timings: Timings {
                prepare: prepare_time,
                layout: layout_time,
                encode: t2.elapsed(),
            },
        })
    }
}

/// Smallest and largest accepted width or height, in CSS px.
pub const SIZE_RANGE: std::ops::RangeInclusive<f64> = 10.0..=20_000.0;

fn check_size(name: &str, v: Option<f64>) -> Result<(), Error> {
    match v {
        Some(v) if !(v.is_finite() && SIZE_RANGE.contains(&v)) => Err(Error::Options(format!(
            "{name} must be between 10 and 20000 px, got {v}"
        ))),
        _ => Ok(()),
    }
}

/// The size a figure is drawn at: the explicit option if given, else
/// plotly.js's baseline rule (`test/image/make_baseline.py`): 700 x 500,
/// unless `layout.autosize` is unset or false and `layout.width` /
/// `layout.height` are positive numbers.
pub fn effective_size(figure: &serde_json::Value, opts: &RenderOptions) -> (f64, f64) {
    let layout = figure.get("layout");
    let autosize = layout
        .and_then(|l| l.get("autosize"))
        .map(|a| match a {
            serde_json::Value::Null => false,
            serde_json::Value::Bool(b) => *b,
            serde_json::Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
            serde_json::Value::String(s) => !s.is_empty(),
            _ => true,
        })
        .unwrap_or(false);
    let from_layout = |key: &str, default: f64| {
        if autosize {
            return default;
        }
        layout
            .and_then(|l| l.get(key))
            .and_then(|v| v.as_f64())
            .filter(|v| *v > 0.0)
            .unwrap_or(default)
    };
    (
        opts.width.unwrap_or_else(|| from_layout("width", 700.0)),
        opts.height.unwrap_or_else(|| from_layout("height", 500.0)),
    )
}

/// Parses figure JSON, unwraps known envelopes, decodes typed arrays and
/// routes it. Returns the normalised JSON text for the engine.
pub fn prepare(figure_json: &str) -> Result<(String, Decision), Error> {
    let (v, decision) = prepare_value(figure_json)?;
    Ok((v.to_string(), decision))
}

/// Lists the trace types in a figure without rendering it (missing types
/// count as `scatter`). `None` if the text is not a figure. Used by reports
/// to describe failed renders.
pub fn trace_types_of(figure_json: &str) -> Option<Vec<String>> {
    let mut v: serde_json::Value = serde_json::from_str(figure_json).ok()?;
    if let Some(inner) = v.get_mut("application/vnd.plotly.v1+json") {
        v = inner.take();
    }
    v.is_object().then(|| router::trace_types(&v))
}

fn prepare_value(figure_json: &str) -> Result<(serde_json::Value, Decision), Error> {
    let mut v: serde_json::Value =
        serde_json::from_str(figure_json).map_err(|e| Error::Figure(e.to_string()))?;
    // Jupyter / plotly.io MIME bundle
    if let Some(inner) = v.get_mut("application/vnd.plotly.v1+json") {
        v = inner.take();
    }
    if !v.is_object() {
        return Err(Error::Figure(
            "expected a JSON object with \"data\" and/or \"layout\"".into(),
        ));
    }
    if let Some(d) = v.get("data") {
        if !d.is_array() {
            return Err(Error::Figure("\"data\" must be an array of traces".into()));
        }
    }
    typed_arrays::decode_in_place(&mut v);
    let decision = router::decide(&v).map_err(Error::Unsupported)?;
    Ok((v, decision))
}
