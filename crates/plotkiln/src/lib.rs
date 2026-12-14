//! # plotkiln
//!
//! Renders Plotly figures (the JSON that plotly.py, plotly.js and Plotly.NET
//! produce) to SVG, PNG and PDF without a browser.
//!
//! Two routes draw figures. The *fallback* runs plotly.js itself inside
//! embedded QuickJS with a purpose-built headless DOM and draws every 2D
//! trace type. The *native* route ([`native`]) is plotly.js's logic ported
//! to Rust for the common cases; from phase 2 it draws scatter traces on one
//! pair of linear axes when asked (`route: RouteRequest::Native`). The
//! [`router`] records which route drew each figure and why.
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
//! A [`Renderer`] owns at most one JavaScript engine, created on the first
//! figure that takes the fallback, and is not `Send`; create one per thread. Fonts ([`Fonts`]) are loaded once and can be shared between
//! renderers with [`Renderer::with_fonts`].

#![warn(missing_docs)]

pub mod error;
#[cfg(feature = "fallback")]
pub mod fallback;
pub mod fonts;
pub mod native;
pub mod output;
pub mod router;
pub mod typed_arrays;

use std::sync::Arc;
use std::time::{Duration, Instant};

pub use error::Error;
pub use fonts::{FontConfig, Fonts, TextMetrics};
pub use output::{Format, PngCompression};
pub use router::{Decision, Route, RouteRequest};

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
    /// Which renderer to use. `Auto` is resolved by `PLOTKILN_ROUTE` when
    /// that is set, else by the router.
    pub route: RouteRequest,
    /// zlib effort for PNG output.
    pub png_compression: PngCompression,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions {
            format: Format::Png,
            width: None,
            height: None,
            scale: 1.0,
            route: RouteRequest::Auto,
            png_compression: PngCompression::default(),
        }
    }
}

/// Where the time went for one render. `prepare`, `layout` and `encode`
/// always add up to about the whole render; the `Option` fields split them
/// further where the stage ran.
#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct Timings {
    /// Parsing and normalising the figure JSON (typed arrays, routing).
    pub prepare: Duration,
    /// Producing the SVG: plotly.js in the fallback route; defaults, layout
    /// and the SVG writer in the native route. Includes `defaults`,
    /// `native_layout`, `svg_write` and `engine_load`.
    pub layout: Duration,
    /// SVG to PNG or PDF. Includes `svg_parse`, `raster` and `png`.
    pub encode: Duration,
    /// The native defaults pass, which is also the gate. Runs in `auto` too,
    /// so reports can say which figures would go native.
    pub defaults: Option<Duration>,
    /// Native calc, margins, autorange, ticks and the draw tree.
    pub native_layout: Option<Duration>,
    /// Native draw tree to SVG text.
    pub svg_write: Option<Duration>,
    /// Creating the QuickJS engine and loading plotly.js, when this render
    /// did it (the first fallback figure on a renderer).
    pub engine_load: Option<Duration>,
    /// usvg parse of the SVG (PNG and PDF).
    pub svg_parse: Option<Duration>,
    /// resvg rasterisation (PNG).
    pub raster: Option<Duration>,
    /// PNG encoding, including un-premultiplying the pixels.
    pub png: Option<Duration>,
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
    native_deadline: Duration,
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
            native_deadline: native::deadline::NATIVE_DEADLINE,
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

    /// Sets the native deadline (phase 4, D9) for tests; the default is
    /// [`native::deadline::NATIVE_DEADLINE`]. Not part of the stable API.
    #[doc(hidden)]
    pub fn set_native_deadline(&mut self, limit: Duration) {
        self.native_deadline = limit;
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

    /// Whether this renderer has created its JavaScript engine. A renderer
    /// that has drawn only native figures has not.
    pub fn engine_created(&self) -> bool {
        #[cfg(feature = "fallback")]
        {
            self.engine.is_some()
        }
        #[cfg(not(feature = "fallback"))]
        {
            false
        }
    }

    /// Bytes on the JavaScript engine's heap, or `None` when this renderer
    /// has not created its engine (or the build has no fallback).
    pub fn engine_heap(&self) -> Option<u64> {
        #[cfg(feature = "fallback")]
        {
            self.engine.as_ref().map(|e| e.memory_used())
        }
        #[cfg(not(feature = "fallback"))]
        {
            None
        }
    }

    /// Runs the JavaScript engine's garbage collector, if there is an engine.
    pub fn collect_garbage(&mut self) {
        #[cfg(feature = "fallback")]
        if let Some(e) = &self.engine {
            e.collect_garbage();
        }
    }

    /// Drops the JavaScript engine, returning its memory to the allocator.
    /// The next fallback figure creates a new one (about 180 ms).
    pub fn recycle_engine(&mut self) {
        #[cfg(feature = "fallback")]
        {
            self.engine = None;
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
    ///
    /// Routing: `opts.route` (or, for `Auto`, `PLOTKILN_ROUTE`) picks the
    /// renderer. The native gate runs for `Auto` and `Native`. `Native` on
    /// a figure the gate rejects returns [`Error::NotEligible`]. `Auto`
    /// retries on the fallback when the native renderer fails
    /// (`native_bailed`).
    pub fn render(&mut self, figure_json: &str, opts: &RenderOptions) -> Result<Rendered, Error> {
        check_size("width", opts.width)?;
        check_size("height", opts.height)?;
        if !(opts.scale.is_finite() && opts.scale > 0.0) {
            return Err(Error::Options(format!(
                "scale must be a positive number, got {}",
                opts.scale
            )));
        }
        let t0 = Instant::now();
        let (value, trace_types) = prepare_value(figure_json)?;
        let (width, height) = effective_size(&value, opts);
        check_size("width", Some(width))?;
        check_size("height", Some(height))?;

        // what the caller asked for, with PLOTKILN_ROUTE resolving auto
        let (requested, env_route) = match opts.route {
            RouteRequest::Auto => match RouteRequest::from_env()? {
                Some(r) => (RouteRequest::Auto, Some(r)),
                None => (RouteRequest::Auto, None),
            },
            r => (r, None),
        };
        let wants = env_route.unwrap_or(requested);
        let mut decision = Decision {
            route: Route::Fallback,
            requested,
            trace_types,
            reason: router::reason::REQUESTED,
            detail: None,
            feature_set: None,
            features: None,
        };
        let prepare_time = t0.elapsed();
        let mut timings = Timings {
            prepare: prepare_time,
            ..Default::default()
        };

        let t1 = Instant::now();
        // the native deadline (phase 4, D9) runs from the gate to raster;
        // long native loops check it, and so does the code below once the
        // native SVG is written. It is never longer than the render's own
        // time limit, and a figure that falls back gets what is left of
        // that limit (phase-4 review, R6), so a figure takes at most about
        // the limit from the gate on, whichever route draws it.
        #[cfg(feature = "fallback")]
        let render_limit = Some(self.limits.timeout);
        #[cfg(not(feature = "fallback"))]
        let render_limit: Option<Duration> = None;
        let native_limit =
            render_limit.map_or(self.native_deadline, |t| t.min(self.native_deadline));
        let _deadline = native::deadline::set(t1.checked_add(native_limit));
        // the gate is the native defaults pass
        let gated = if wants == RouteRequest::Fallback {
            None
        } else {
            let allowed = router::allowed_tags()?;
            let td = Instant::now();
            let g = native::supply_defaults_with(&value, width, height, allowed);
            timings.defaults = Some(td.elapsed());
            Some(g)
        };
        let native_first = match (&gated, wants) {
            (None, _) => false,
            (Some(Err(ne)), RouteRequest::Native) => {
                return Err(Error::NotEligible {
                    reason: ne.reason,
                    detail: ne.detail.clone(),
                })
            }
            (Some(Err(ne)), _) => {
                if !cfg!(feature = "fallback") {
                    return Err(Error::NotEligible {
                        reason: ne.reason,
                        detail: ne.detail.clone(),
                    });
                }
                decision.reason = ne.reason;
                decision.detail = Some(ne.detail.clone());
                false
            }
            (Some(Ok(full)), RouteRequest::Native) => {
                decision.feature_set = Some(full.feature_set());
                decision.features = Some(full.features);
                true
            }
            (Some(Ok(full)), _) => {
                decision.feature_set = Some(full.feature_set());
                decision.features = Some(full.features);
                let off = router::unapproved(full.features);
                if !cfg!(feature = "fallback") {
                    decision.reason = router::reason::NO_FALLBACK;
                    true
                } else if off.is_empty() {
                    decision.reason = router::reason::AUTO_NATIVE;
                    true
                } else {
                    decision.reason = router::reason::AUTO_NATIVE_OFF;
                    decision.detail = Some(off.names().join(","));
                    false
                }
            }
        };
        if env_route.is_some() && wants != RouteRequest::Auto {
            decision.reason = router::reason::ENV;
        }

        if opts.format != Format::Svg || native_first {
            // native measures text itself, so it needs fonts even for SVG
            if self.fonts.face_count() == 0 {
                return Err(Error::Fonts(
                    "no font files were found, so text would be missing; install fonts or pass --font-dir"
                        .into(),
                ));
            }
        }

        let mut svg = None;
        if native_first {
            let full = match gated {
                Some(Ok(full)) => full,
                _ => unreachable!("native_first implies an eligible figure"),
            };
            let rendered = native::render(full, &self.fonts).and_then(|out| {
                // checked before raster
                match native::deadline::check() {
                    Ok(()) => Ok(out),
                    Err(_) => Err(native::Failure::Deadline),
                }
            });
            match rendered {
                Ok(out) => {
                    timings.native_layout = Some(out.layout);
                    timings.svg_write = Some(out.svg_write);
                    decision.route = Route::Native;
                    svg = Some(out.svg);
                }
                Err(e) if wants == RouteRequest::Native || !cfg!(feature = "fallback") => {
                    return Err(e.into_error())
                }
                Err(e) => {
                    let (code, detail) = e.reason_and_detail();
                    // A gate reason found after layout is a refusal: the
                    // report says `features: null`, as `--route native`
                    // does for the same figure.
                    if matches!(e, native::Failure::NotEligible(_)) {
                        decision.features = None;
                        decision.feature_set = None;
                    }
                    decision.reason = code;
                    decision.detail = Some(detail);
                }
            }
        }
        let svg = match svg {
            Some(s) => s,
            None => {
                #[cfg(feature = "fallback")]
                {
                    let figure = value.to_string();
                    drop(value);
                    // what is left of the time limit (engine creation not
                    // counted, as before)
                    let left = render_limit.map(|t| t.saturating_sub(t1.elapsed()));
                    let fresh = self.engine.is_none();
                    let tl = Instant::now();
                    self.engine()?;
                    if fresh {
                        timings.engine_load = Some(tl.elapsed());
                    }
                    decision.route = Route::Fallback;
                    self.engine()?
                        .render_svg(&figure, Some(width), Some(height), left)?
                }
                #[cfg(not(feature = "fallback"))]
                {
                    return Err(Error::NotAvailable("fallback renderer"));
                }
            }
        };
        timings.layout = t1.elapsed();

        let t2 = Instant::now();
        let bytes = match opts.format {
            Format::Svg => svg.into_bytes(),
            Format::Png => {
                let (bytes, st) =
                    output::svg_to_png_timed(&svg, opts.scale, &self.fonts, opts.png_compression)?;
                timings.svg_parse = Some(st.parse);
                timings.raster = Some(st.raster);
                timings.png = Some(st.png);
                bytes
            }
            Format::Pdf => output::svg_to_pdf(&svg, &self.fonts)?,
        };
        timings.encode = t2.elapsed();
        Ok(Rendered {
            bytes,
            format: opts.format,
            decision,
            timings,
        })
    }

    /// Renders a figure through the fallback (plotly.js) and returns
    /// plotly.js's internal state after the render, as JSON: figure size and
    /// margins (`figure._size`), every cartesian axis (range, `_m`/`_b`,
    /// dtick, tick0, tick values and labels, the tick angle used, drawn
    /// label and title positions), the legend settings and drawn box, and
    /// each full trace. This is the ground truth the native renderer is
    /// tested against (phase-2 plan, D9); the shape is defined by
    /// `__plotkiln_inspect` in `js/src/entry.js`.
    ///
    /// Uses the same size rule as [`Renderer::render`]; `opts.format`,
    /// `opts.scale`, `opts.route` and `opts.png_compression` are ignored.
    #[cfg(feature = "fallback")]
    pub fn inspect_fallback(
        &mut self,
        figure_json: &str,
        opts: &RenderOptions,
    ) -> Result<serde_json::Value, Error> {
        check_size("width", opts.width)?;
        check_size("height", opts.height)?;
        let (value, _) = prepare_value(figure_json)?;
        let (width, height) = effective_size(&value, opts);
        check_size("width", Some(width))?;
        check_size("height", Some(height))?;
        let figure = value.to_string();
        drop(value);
        self.engine()?.inspect(&figure, Some(width), Some(height))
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

/// Parses figure JSON, unwraps known envelopes and decodes typed arrays.
/// Returns the normalised JSON text (what the fallback engine receives) and
/// the trace types. Fails with [`Error::Unsupported`] when a trace type has
/// no route in this build.
pub fn prepare(figure_json: &str) -> Result<(String, Vec<String>), Error> {
    let (v, types) = prepare_value(figure_json)?;
    Ok((v.to_string(), types))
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

/// Runs only the native gate (the defaults pass) on a figure and says
/// whether `--route native` would accept it: `Ok(feature_set)` or the
/// `not_eligible` error. Deprecated since phase 3 in favour of
/// [`native_features`]; the feature set is `scatter_linear` for a figure
/// with no tags and `tagged` otherwise.
pub fn native_eligibility(figure_json: &str, opts: &RenderOptions) -> Result<&'static str, Error> {
    gate_only(figure_json, opts).map(|full| full.feature_set())
}

/// Runs only the native gate (the defaults pass) on a figure and says
/// whether `--route native` would accept it: `Ok` with the figure's feature
/// tags (empty for the phase-2 base), or the `not_eligible` error. Uses the
/// same size rule as [`Renderer::render`] and honours
/// [`router::ENV_NATIVE_DENY`]. Whether `auto` would draw it natively is
/// `router::unapproved(tags).is_empty()`.
pub fn native_features(figure_json: &str, opts: &RenderOptions) -> Result<native::TagSet, Error> {
    gate_only(figure_json, opts).map(|full| full.features)
}

/// [`native_features`] with the allowed tags given instead of read from
/// [`router::ENV_NATIVE_DENY`]: a figure that needs a tag outside `allowed`
/// is refused with reason `tag_denied`. Tests and tools use it to measure
/// what each tag admits.
pub fn native_features_with(
    figure_json: &str,
    opts: &RenderOptions,
    allowed: native::TagSet,
) -> Result<native::TagSet, Error> {
    gate_allowing(figure_json, opts, allowed).map(|full| full.features)
}

fn gate_only(figure_json: &str, opts: &RenderOptions) -> Result<native::FullFigure, Error> {
    let allowed = router::allowed_tags()?;
    gate_allowing(figure_json, opts, allowed)
}

fn gate_allowing(
    figure_json: &str,
    opts: &RenderOptions,
    allowed: native::TagSet,
) -> Result<native::FullFigure, Error> {
    check_size("width", opts.width)?;
    check_size("height", opts.height)?;
    let (value, _) = prepare_value(figure_json)?;
    let (w, h) = effective_size(&value, opts);
    check_size("width", Some(w))?;
    check_size("height", Some(h))?;
    native::supply_defaults_with(&value, w, h, allowed).map_err(|ne| Error::NotEligible {
        reason: ne.reason,
        detail: ne.detail,
    })
}

fn prepare_value(figure_json: &str) -> Result<(serde_json::Value, Vec<String>), Error> {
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
    let types = router::trace_types(&v);
    let missing = router::undrawable(&types);
    if !missing.is_empty() {
        return Err(Error::Unsupported(missing));
    }
    Ok((v, types))
}
