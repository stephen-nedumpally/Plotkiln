//! The fallback renderer: plotly.js itself, running in embedded QuickJS.
//!
//! `js/dist/fallback.js` (built by `js/build.sh`) is compiled into the binary.
//! It holds our DOM and canvas shims, the pinned plotly.js bundle and the
//! entry points in `js/src/entry.js`. An [`Engine`] loads it once and then
//! renders figure after figure, which is what makes batch mode fast.
//!
//! QuickJS has no event loop, so [`Engine::render_svg`] drives one: it starts
//! `Plotly.toImage`, then alternates between QuickJS's pending promise jobs
//! and the shim's virtual-time timer queue until the promise settles. Timers
//! run in virtual time (no real sleeping), so plotly.js's own delays cost
//! nothing.
//!
//! An `Engine` is not `Send`: use one per thread.
//!
//! **Thread stack.** QuickJS checks its own stack limit ([`Limits::stack`],
//! 8 MiB by default) against the native stack of the thread it runs on. If
//! the thread's stack is smaller than that limit, deep JavaScript recursion
//! (a sunburst whose ids form a long chain, for example) overflows the native
//! stack and aborts the process before QuickJS can throw. Run renders on a
//! thread with a stack at least [`RECOMMENDED_THREAD_STACK`] bytes (the CLI
//! does), or lower `Limits::stack` to well below your thread's stack size.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use rquickjs::{Context, Ctx, Function, Object, Runtime, TypedArray, Value};

use crate::error::Error;
use crate::fonts::Fonts;

/// The JavaScript loaded into every engine.
pub const FALLBACK_JS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../js/dist/fallback.js"
));

/// Native stack size for threads that run an engine with default limits:
/// the 8 MiB QuickJS limit plus room for Rust frames and host calls.
pub const RECOMMENDED_THREAD_STACK: usize = 64 << 20;

/// Limits that keep a hostile or broken figure from hanging the process.
#[derive(Clone, Debug)]
pub struct Limits {
    /// Wall-clock time allowed for one render.
    pub timeout: Duration,
    /// QuickJS heap limit in bytes (0 = none).
    pub memory: usize,
    /// QuickJS stack limit in bytes. Must be well below the native stack of
    /// the thread that renders (see the module docs).
    pub stack: usize,
    /// Rounds of the event loop before giving up. Each round drains the
    /// promise jobs and then runs at most one due timer, as a browser runs
    /// microtasks after every task.
    pub max_rounds: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            timeout: Duration::from_secs(60),
            memory: 2 << 30,
            stack: 8 << 20,
            max_rounds: 1_000_000,
        }
    }
}

/// One QuickJS runtime with plotly.js loaded. Used through
/// [`crate::Renderer`], which validates sizes before calling it.
pub(crate) struct Engine {
    rt: Runtime,
    ctx: Context,
    deadline: Rc<Cell<Option<Instant>>>,
    limits: Limits,
    load_time: Duration,
    renders: u64,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("load_time", &self.load_time)
            .field("renders", &self.renders)
            .finish()
    }
}

/// Turns the pending JavaScript exception into an error with its stack.
fn js_error(ctx: &Ctx<'_>, err: rquickjs::Error, what: &str) -> Error {
    if matches!(err, rquickjs::Error::Exception) {
        let v = ctx.catch();
        return Error::Js(format!("{what}: {}", describe_exception(&v)));
    }
    Error::Js(format!("{what}: {err}"))
}

fn describe_exception(v: &Value<'_>) -> String {
    if let Some(ex) = v.as_exception() {
        let msg = ex.message().unwrap_or_default();
        match ex.stack() {
            Some(stack) if !stack.is_empty() => format!("{msg}\n{stack}"),
            _ => msg,
        }
    } else if let Some(s) = v.as_string() {
        s.to_string().unwrap_or_default()
    } else {
        format!("{v:?}")
    }
}

fn install_host_functions(ctx: &Ctx<'_>, fonts: Arc<Fonts>) -> rquickjs::Result<()> {
    let g: Object = ctx.globals();

    // __plotkiln_measure(text, family, sizePx, weight, style) -> [w, ascent, descent]
    let f = fonts.clone();
    g.set(
        "__plotkiln_measure",
        Function::new(
            ctx.clone(),
            move |text: String,
                  family: String,
                  size: f64,
                  weight: String,
                  style: String|
                  -> Vec<f64> {
                let m = f.measure(&text, &family, size, &weight, &style);
                vec![m.width, m.ascent, m.descent]
            },
        )?,
    )?;

    // __plotkiln_encode_png(w, h, Uint8Array rgba) -> base64
    g.set(
        "__plotkiln_encode_png",
        Function::new(
            ctx.clone(),
            |w: u32, h: u32, data: TypedArray<'_, u8>| -> rquickjs::Result<String> {
                // copy out before any further JavaScript runs (see as_slice docs)
                let bytes: Vec<u8> = unsafe { data.as_slice() }.to_vec();
                crate::output::encode_rgba_png(w, h, &bytes)
                    .map(|png| base64::engine::general_purpose::STANDARD.encode(png))
                    .map_err(|e| {
                        rquickjs::Error::new_from_js_message("canvas", "png", e.to_string())
                    })
            },
        )?,
    )?;

    // __plotkiln_decode_image(dataUri) -> [w, h, Uint8Array rgba] | null
    g.set(
        "__plotkiln_decode_image",
        Function::new(ctx.clone(), decode_image)?,
    )?;
    Ok(())
}

fn decode_image<'js>(ctx: Ctx<'js>, uri: String) -> rquickjs::Result<Value<'js>> {
    match crate::output::decode_data_uri_rgba(&uri) {
        Some((w, h, rgba)) => {
            let arr = rquickjs::Array::new(ctx.clone())?;
            arr.set(0, w)?;
            arr.set(1, h)?;
            arr.set(2, TypedArray::<u8>::new(ctx.clone(), rgba)?)?;
            Ok(arr.into_value())
        }
        None => Ok(Value::new_null(ctx)),
    }
}

impl Engine {
    /// Creates a runtime and loads plotly.js. Takes a few hundred
    /// milliseconds; reuse the engine for many figures.
    pub(crate) fn new(fonts: Arc<Fonts>, limits: Limits) -> Result<Engine, Error> {
        let started = Instant::now();
        let rt = Runtime::new().map_err(|e| Error::Js(format!("runtime: {e}")))?;
        if limits.memory > 0 {
            rt.set_memory_limit(limits.memory);
        }
        rt.set_max_stack_size(limits.stack);
        let deadline: Rc<Cell<Option<Instant>>> = Rc::new(Cell::new(None));
        let d = deadline.clone();
        rt.set_interrupt_handler(Some(Box::new(move || {
            d.get().is_some_and(|t| Instant::now() > t)
        })));
        let ctx = Context::full(&rt).map_err(|e| Error::Js(format!("context: {e}")))?;
        ctx.with(|ctx| -> Result<(), Error> {
            install_host_functions(&ctx, fonts).map_err(|e| js_error(&ctx, e, "host functions"))?;
            ctx.eval::<(), _>(FALLBACK_JS)
                .map_err(|e| js_error(&ctx, e, "loading plotly.js"))?;
            Ok(())
        })?;
        Ok(Engine {
            rt,
            ctx,
            deadline,
            limits,
            load_time: started.elapsed(),
            renders: 0,
        })
    }

    /// Time spent creating the runtime and loading plotly.js.
    pub(crate) fn load_time(&self) -> Duration {
        self.load_time
    }

    /// The plotly.js version compiled in.
    pub(crate) fn plotly_version(&self) -> String {
        self.ctx.with(|ctx| {
            ctx.eval::<Option<String>, _>("__plotkiln_version()")
                .ok()
                .flatten()
                .unwrap_or_default()
        })
    }

    /// Renders a figure (already-normalised JSON text) to plotly.js's SVG.
    /// `width` and `height` override the figure's own size. `limit` is the
    /// time this render may take; `None` gives [`Limits::timeout`]. The
    /// router passes what is left of the timeout after the native route
    /// tried the figure (phase-4 review, R6).
    pub(crate) fn render_svg(
        &mut self,
        figure_json: &str,
        width: Option<f64>,
        height: Option<f64>,
        limit: Option<Duration>,
    ) -> Result<String, Error> {
        self.run(figure_json, width, height, false, limit)
            .map(|(svg, _)| svg)
    }

    /// Renders a figure like [`Engine::render_svg`] and returns plotly.js's
    /// internal state after the render (`__plotkiln_inspect` in
    /// `js/src/entry.js`): figure size and margins, every cartesian axis
    /// with its ticks and drawn labels, the legend box and the full traces.
    /// Ground truth for the native renderer.
    pub(crate) fn inspect(
        &mut self,
        figure_json: &str,
        width: Option<f64>,
        height: Option<f64>,
    ) -> Result<serde_json::Value, Error> {
        let (_, dump) = self.run(figure_json, width, height, true, None)?;
        let dump = dump.ok_or_else(|| {
            Error::Js("inspect: the render finished without recording plotly.js state".into())
        })?;
        let value: serde_json::Value =
            serde_json::from_str(&dump).map_err(|e| Error::Js(format!("inspect output: {e}")))?;
        if let Some(err) = value.get("error").and_then(|e| e.as_str()) {
            return Err(Error::Js(format!("inspect: {err}")));
        }
        Ok(value)
    }

    /// One render, then (when `inspect` is set) the inspect dump, then the
    /// reset that leaves the document clean for the next figure.
    fn run(
        &mut self,
        figure_json: &str,
        width: Option<f64>,
        height: Option<f64>,
        inspect: bool,
        limit: Option<Duration>,
    ) -> Result<(String, Option<String>), Error> {
        self.renders += 1;
        // a timeout too large to represent means "no deadline"
        self.deadline
            .set(Instant::now().checked_add(limit.unwrap_or(self.limits.timeout)));
        let result = self
            .render_inner(figure_json, width, height, inspect)
            .and_then(|svg| {
                if !inspect {
                    return Ok((svg, None));
                }
                let dump = self.ctx.with(|ctx| {
                    ctx.eval::<Option<String>, _>("__plotkiln_inspect()")
                        .map_err(|e| js_error(&ctx, e, "inspect"))
                });
                dump.map(|d| (svg, d)).map_err(|e| self.classify(e))
            });
        self.deadline.set(None);
        // always leave the document clean for the next figure
        let reset = self.ctx.with(|ctx| {
            ctx.eval::<(), _>("__plotkiln_reset()")
                .map_err(|e| js_error(&ctx, e, "reset"))
        });
        match (result, reset) {
            (Ok(out), Ok(())) => Ok(out),
            (Err(e), _) => Err(e),
            (Ok(_), Err(e)) => Err(e),
        }
    }

    fn render_inner(
        &mut self,
        figure_json: &str,
        width: Option<f64>,
        height: Option<f64>,
        inspect: bool,
    ) -> Result<String, Error> {
        let mut opts = serde_json::json!({ "width": width, "height": height });
        if inspect {
            opts["inspect"] = serde_json::Value::Bool(true);
        }
        let opts = opts.to_string();
        self.ctx
            .with(|ctx| -> Result<(), Error> {
                let start: Function = ctx
                    .globals()
                    .get("__plotkiln_start")
                    .map_err(|e| js_error(&ctx, e, "entry"))?;
                start
                    .call::<_, ()>((figure_json, opts.as_str()))
                    .map_err(|e| js_error(&ctx, e, "starting render"))
            })
            .map_err(|e| self.classify(e))?;

        for _ in 0..self.limits.max_rounds {
            let step = self.ctx.with(|ctx| -> Result<Step, Error> {
                // 1. run promise jobs until none are left
                if let Err(job_err) = ctx.drain_jobs() {
                    let msg = match job_err.into_value(&ctx) {
                        Ok(v) => describe_exception(&v),
                        Err(e) => e.to_string(),
                    };
                    return Err(Error::Js(format!("promise job: {msg}")));
                }
                // 2. finished?
                let state: String = ctx
                    .eval::<String, _>("__plotkiln_poll()")
                    .map_err(|e| js_error(&ctx, e, "poll"))?;
                let st: PollState = serde_json::from_str(&state)
                    .map_err(|e| Error::Js(format!("poll state: {e}")))?;
                if st.done {
                    return Ok(Step::Done(st));
                }
                // 3. advance virtual time by one timer; its promise jobs run
                //    at the top of the next round, before the next timer
                let ran: i32 = ctx
                    .eval::<i32, _>("__plotkiln_runTimers(1)")
                    .map_err(|e| js_error(&ctx, e, "timers"))?;
                Ok(Step::Continue { ran })
            });
            match step.map_err(|e| self.classify(e))? {
                Step::Done(st) => {
                    return match (st.svg, st.error) {
                        (Some(svg), None) => Ok(svg),
                        (_, Some(err)) => Err(self.classify(Error::Plotly(err))),
                        (None, None) => Err(Error::Plotly("render finished without output".into())),
                    };
                }
                Step::Continue { ran } => {
                    if ran == 0 && !self.rt.is_job_pending() {
                        return Err(Error::Plotly(
                            "render stalled: no pending work but the promise never settled".into(),
                        ));
                    }
                }
            }
            if self.deadline.get().is_some_and(|t| Instant::now() > t) {
                return Err(Error::Timeout(self.limits.timeout));
            }
        }
        Err(Error::Plotly(format!(
            "render did not finish after {} event-loop rounds",
            self.limits.max_rounds
        )))
    }

    /// An interrupted script or an allocation failure surfaces as a generic
    /// JavaScript error. Report it as a timeout when the deadline has passed,
    /// and as out-of-memory when QuickJS says so or the heap is at its limit
    /// (plotly.js sometimes swallows the original error as "unknown error").
    fn classify(&self, e: Error) -> Error {
        if self.deadline.get().is_some_and(|t| Instant::now() > t) {
            return Error::Timeout(self.limits.timeout);
        }
        let text = e.to_string();
        let near_limit =
            self.limits.memory > 0 && self.memory_used() as f64 >= 0.9 * self.limits.memory as f64;
        if matches!(e, Error::Js(_) | Error::Plotly(_))
            && (text.contains("out of memory") || near_limit)
        {
            return Error::Memory(text);
        }
        e
    }

    /// Number of figures rendered by this engine.
    #[allow(dead_code)]
    pub(crate) fn renders(&self) -> u64 {
        self.renders
    }

    /// QuickJS heap usage in bytes.
    pub(crate) fn memory_used(&self) -> u64 {
        self.rt.memory_usage().memory_used_size as u64
    }

    /// Runs QuickJS's cycle collector now.
    pub(crate) fn collect_garbage(&self) {
        self.rt.run_gc();
    }
}

enum Step {
    Done(PollState),
    Continue { ran: i32 },
}

#[derive(serde::Deserialize)]
struct PollState {
    done: bool,
    svg: Option<String>,
    error: Option<String>,
}
