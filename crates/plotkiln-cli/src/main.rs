//! `plotkiln` command-line tool.
//!
//! ```text
//! plotkiln render fig.json -o fig.png            one figure
//! plotkiln batch figs/ --out-dir out --jobs 4    many figures, one engine per thread
//! plotkiln info                                  versions, fonts, supported traces
//! ```
//!
//! `batch` writes one JSON object per figure (JSON lines) to `--report`, or
//! to stdout when no report file is given; the benchmark harness reads it.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand};
use plotkiln::{
    FontConfig, Fonts, Format, PngCompression, RenderOptions, Renderer, RendererConfig,
    RouteRequest,
};

#[derive(Parser)]
#[command(
    name = "plotkiln",
    version,
    about = "Render Plotly figures to SVG, PNG and PDF without a browser"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Render one figure.
    Render(RenderArgs),
    /// Render many figures in parallel and write a JSON-lines report.
    Batch(BatchArgs),
    /// Print versions, font count and supported trace types.
    Info(CommonArgs),
    /// Print plotly.js's internal state after a fallback render, as JSON
    /// (ground truth for the native renderer; used by tools/make_goldens.py).
    #[command(hide = true)]
    Inspect(InspectArgs),
}

#[derive(Args)]
struct InspectArgs {
    /// Figure JSON file, or - for stdin.
    input: String,
    /// Width in CSS px (default: layout.width when autosize is off, else 700).
    #[arg(long)]
    width: Option<f64>,
    /// Height in CSS px (default: layout.height when autosize is off, else 500).
    #[arg(long)]
    height: Option<f64>,
    #[command(flatten)]
    common: CommonArgs,
}

fn cmd_inspect(a: InspectArgs) -> Result<()> {
    check_common(&a.common)?;
    std::thread::Builder::new()
        .name("inspect".into())
        .stack_size(ENGINE_STACK)
        .spawn(move || -> Result<()> {
            let input = if a.input == "-" {
                let mut s = String::new();
                std::io::stdin().read_to_string(&mut s)?;
                s
            } else {
                std::fs::read_to_string(&a.input).with_context(|| format!("reading {}", a.input))?
            };
            #[cfg(feature = "fallback")]
            {
                let opts = RenderOptions {
                    width: a.width,
                    height: a.height,
                    ..RenderOptions::default()
                };
                let mut r = Renderer::new(renderer_config(&a.common));
                let dump = r.inspect_fallback(&input, &opts)?;
                let mut out = std::io::stdout().lock();
                match writeln!(out, "{}", serde_json::to_string_pretty(&dump)?) {
                    Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
                    other => Ok(other?),
                }
            }
            #[cfg(not(feature = "fallback"))]
            {
                let _ = (input, a.width, a.height);
                bail!("inspect needs the fallback renderer, which this build leaves out")
            }
        })
        .context("starting the inspect thread")?
        .join()
        .map_err(|_| anyhow::anyhow!("inspect crashed (internal error)"))?
}

#[derive(Args, Clone)]
struct CommonArgs {
    /// Extra font directory (repeatable). Searched in addition to system fonts.
    #[arg(long = "font-dir", value_name = "DIR")]
    font_dirs: Vec<PathBuf>,
    /// Do not load system fonts (use only --font-dir).
    #[arg(long)]
    no_system_fonts: bool,
    /// Per-figure time limit in seconds.
    #[arg(long, default_value_t = 60.0)]
    timeout: f64,
}

#[derive(Args, Clone)]
struct SizeArgs {
    /// Output format. Default: from the output file's extension, else png.
    #[arg(short, long)]
    format: Option<Format>,
    /// Width in CSS px (default: layout.width when autosize is off, else 700).
    #[arg(long)]
    width: Option<f64>,
    /// Height in CSS px (default: layout.height when autosize is off, else 500).
    #[arg(long)]
    height: Option<f64>,
    /// PNG pixel multiplier.
    #[arg(long, default_value_t = 1.0)]
    scale: f32,
    /// Renderer: auto, native or fallback. `auto` can be fixed with the
    /// PLOTKILN_ROUTE environment variable (a kill switch).
    #[arg(long, default_value = "auto", value_parser = parse_route)]
    route: RouteRequest,
    /// PNG compression: fast, balanced or high.
    #[arg(long = "png-compression", default_value = "balanced", value_parser = parse_compression)]
    png_compression: PngCompression,
}

fn parse_route(s: &str) -> Result<RouteRequest, String> {
    s.parse().map_err(|e: plotkiln::Error| e.to_string())
}

fn parse_compression(s: &str) -> Result<PngCompression, String> {
    s.parse().map_err(|e: plotkiln::Error| e.to_string())
}

#[derive(Args)]
struct RenderArgs {
    /// Figure JSON file, or - for stdin.
    input: String,
    /// Output file, or - for stdout.
    #[arg(short, long)]
    output: String,
    #[command(flatten)]
    size: SizeArgs,
    #[command(flatten)]
    common: CommonArgs,
    /// Print timings and route to stderr.
    #[arg(short, long)]
    verbose: bool,
}

#[derive(Args)]
struct BatchArgs {
    /// Figure files or directories (every *.json directly inside).
    inputs: Vec<PathBuf>,
    /// Read more input paths from this file, one per line.
    #[arg(long, value_name = "FILE")]
    list: Option<PathBuf>,
    /// Directory for the output files (named after each input).
    #[arg(long, value_name = "DIR")]
    out_dir: Option<PathBuf>,
    /// Render but do not write image files (for timing runs).
    #[arg(long)]
    no_write: bool,
    /// Worker threads, each with its own JavaScript engine.
    #[arg(short, long, default_value_t = 1)]
    jobs: usize,
    /// JSON-lines report file (default: stdout).
    #[arg(long, value_name = "FILE")]
    report: Option<PathBuf>,
    /// Memory budget per worker for the JavaScript engine, in MB (Linux).
    /// After a figure that did not go native, when the process's anonymous
    /// resident memory divided by the worker count is above this, the
    /// worker runs the engine's garbage collector and asks the allocator to
    /// return freed pages; if that is not enough it drops its engine and
    /// the next fallback figure starts a new one (about 180 ms). Bounds
    /// memory between figures, not inside one. 0 turns this off.
    #[arg(long, value_name = "MB", default_value_t = 256)]
    engine_recycle_mb: u64,
    #[command(flatten)]
    size: SizeArgs,
    #[command(flatten)]
    common: CommonArgs,
}

fn renderer_config(c: &CommonArgs) -> RendererConfig {
    // Without the fallback feature `fonts` is the only field, so the
    // struct update and the `mut` are unused there.
    #[allow(unused_mut, clippy::needless_update)]
    let mut cfg = RendererConfig {
        fonts: FontConfig {
            system_fonts: !c.no_system_fonts,
            dirs: c.font_dirs.clone(),
            ..FontConfig::default()
        },
        ..RendererConfig::default()
    };
    #[cfg(feature = "fallback")]
    {
        cfg.limits.timeout = Duration::from_secs_f64(c.timeout);
    }
    cfg
}

fn check_common(c: &CommonArgs) -> Result<()> {
    if !(c.timeout.is_finite() && c.timeout > 0.0 && c.timeout <= 86_400.0) {
        bail!(
            "--timeout must be a number of seconds between 0 and 86400, got {}",
            c.timeout
        );
    }
    Ok(())
}

/// Native stack for threads that may run the JavaScript engine (see
/// plotkiln::fallback docs: it must be larger than the QuickJS stack limit).
#[cfg(feature = "fallback")]
const ENGINE_STACK: usize = plotkiln::fallback::RECOMMENDED_THREAD_STACK;
#[cfg(not(feature = "fallback"))]
const ENGINE_STACK: usize = 8 << 20;

fn options(size: &SizeArgs, output: Option<&str>) -> Result<RenderOptions> {
    let ext = output
        .filter(|o| *o != "-")
        .and_then(|o| Path::new(o).extension())
        .map(|e| e.to_string_lossy().into_owned());
    let format = match (size.format, ext) {
        (Some(f), _) => f,
        (None, Some(e)) => match Format::from_extension(&e) {
            Some(f) => f,
            None => bail!(
                "cannot tell the format from '.{e}'; use .svg, .png or .pdf, or pass --format"
            ),
        },
        (None, None) => Format::Png,
    };
    Ok(RenderOptions {
        format,
        width: size.width,
        height: size.height,
        scale: size.scale,
        route: size.route,
        png_compression: size.png_compression,
    })
}

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 1e6).round() / 1e3
}

fn cmd_render(a: RenderArgs) -> Result<()> {
    check_common(&a.common)?;
    std::thread::Builder::new()
        .name("render".into())
        .stack_size(ENGINE_STACK)
        .spawn(move || render_on_thread(a))
        .context("starting the render thread")?
        .join()
        .map_err(|_| anyhow::anyhow!("the renderer crashed (internal error)"))?
}

fn render_on_thread(a: RenderArgs) -> Result<()> {
    let t0 = Instant::now();
    let input = if a.input == "-" {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s)?;
        s
    } else {
        std::fs::read_to_string(&a.input).with_context(|| format!("reading {}", a.input))?
    };
    let opts = options(&a.size, Some(&a.output))?;
    let mut r = Renderer::new(renderer_config(&a.common));
    let fonts_time = t0.elapsed();
    let out = r.render(&input, &opts)?;
    if a.output == "-" {
        std::io::stdout().write_all(&out.bytes)?;
    } else {
        std::fs::write(&a.output, &out.bytes).with_context(|| format!("writing {}", a.output))?;
    }
    if a.verbose {
        let d = &out.decision;
        let t = &out.timings;
        let opt = |v: Option<Duration>| v.map_or("-".to_string(), |v| format!("{:.1}ms", ms(v)));
        eprintln!(
            "route={} requested={} reason={}{} features={} traces={}",
            d.route.as_str(),
            d.requested,
            d.reason,
            d.detail
                .as_deref()
                .map(|x| format!(" ({x})"))
                .unwrap_or_default(),
            d.features.map_or("-".to_string(), |f| {
                if f.is_empty() {
                    "base".to_string()
                } else {
                    f.names().join(",")
                }
            }),
            d.trace_types.join(","),
        );
        eprintln!(
            "fonts={:.1}ms engine_load={} prepare={:.1}ms defaults={} layout={:.1}ms native_layout={} svg_write={} encode={:.1}ms svg_parse={} raster={} png={} total={:.1}ms",
            ms(fonts_time),
            opt(t.engine_load),
            ms(t.prepare),
            opt(t.defaults),
            ms(t.layout),
            opt(t.native_layout),
            opt(t.svg_write),
            ms(t.encode),
            opt(t.svg_parse),
            opt(t.raster),
            opt(t.png),
            ms(t0.elapsed())
        );
    }
    Ok(())
}

fn collect_inputs(a: &BatchArgs) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut push = |p: PathBuf| -> Result<()> {
        if p.is_dir() {
            let mut entries: Vec<PathBuf> = std::fs::read_dir(&p)
                .with_context(|| format!("reading directory {}", p.display()))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|e| e == "json"))
                .collect();
            entries.sort();
            out.extend(entries);
        } else {
            out.push(p);
        }
        Ok(())
    };
    for p in &a.inputs {
        push(p.clone())?;
    }
    if let Some(list) = &a.list {
        let text =
            std::fs::read_to_string(list).with_context(|| format!("reading {}", list.display()))?;
        for line in text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            push(PathBuf::from(line))?;
        }
    }
    if out.is_empty() {
        bail!("no input figures (give files, directories or --list)");
    }
    Ok(out)
}

#[derive(serde::Serialize)]
struct ReportLine<'a> {
    input: String,
    output: Option<String>,
    ok: bool,
    error_kind: Option<&'static str>,
    error: Option<String>,
    route: Option<plotkiln::Route>,
    route_requested: RouteRequest,
    route_reason: Option<&'static str>,
    route_detail: Option<String>,
    /// Deprecated: `scatter_linear` or `tagged`; read `features`.
    feature_set: Option<&'static str>,
    /// The native feature tags when the figure passed the native gate (an
    /// empty list for the phase-2 base); null when the gate refused it or
    /// did not run.
    features: Option<plotkiln::native::TagSet>,
    trace_types: Vec<String>,
    /// When the figure started, in ms since the batch started (before the
    /// font database loaded); lets a memory sampler place its samples.
    ms_start: f64,
    ms_total: f64,
    ms_prepare: f64,
    ms_layout: f64,
    ms_encode: f64,
    ms_defaults: Option<f64>,
    ms_native_layout: Option<f64>,
    ms_svg_write: Option<f64>,
    ms_engine_load: Option<f64>,
    ms_svg_parse: Option<f64>,
    ms_raster: Option<f64>,
    ms_png: Option<f64>,
    bytes: usize,
    worker: usize,
    format: &'a str,
    /// MB on the worker's JavaScript heap, read only when the memory budget
    /// acts (reading it walks the heap); null otherwise.
    engine_heap_mb: Option<f64>,
    /// Anonymous resident memory of the process after the figure and any
    /// memory action, in MB (null when the budget is off, the figure was
    /// native, the worker has no engine, or not Linux).
    rss_mb: Option<f64>,
    /// What the memory budget did after this figure: `trim` (freed pages
    /// returned, engine kept) or `recycle` (engine dropped). Null: nothing.
    memory_action: Option<&'static str>,
}

impl ReportLine<'static> {
    fn new(path: &Path, worker: usize, opts: &RenderOptions) -> ReportLine<'static> {
        ReportLine {
            input: path.display().to_string(),
            output: None,
            ok: false,
            error_kind: None,
            error: None,
            route: None,
            route_requested: opts.route,
            route_reason: None,
            route_detail: None,
            feature_set: None,
            features: None,
            trace_types: Vec::new(),
            ms_start: 0.0,
            ms_total: 0.0,
            ms_prepare: 0.0,
            ms_layout: 0.0,
            ms_encode: 0.0,
            ms_defaults: None,
            ms_native_layout: None,
            ms_svg_write: None,
            ms_engine_load: None,
            ms_svg_parse: None,
            ms_raster: None,
            ms_png: None,
            bytes: 0,
            worker,
            format: opts.format.extension(),
            engine_heap_mb: None,
            rss_mb: None,
            memory_action: None,
        }
    }
}

/// The per-worker memory budget of `batch --engine-recycle-mb` (phase 2, D13).
///
/// A QuickJS engine that has rendered hundreds of figures holds more memory
/// than a new one: its own heap grows, and the C allocator keeps pages that
/// were freed. The measure is the process's anonymous resident memory
/// (`RssAnon` in /proc/self/status: heap and stacks, without the mapped
/// font files and the binary), shared out evenly between the workers that
/// can be running, because per-thread memory is not observable. It is read
/// after each figure that did not go native, including failed ones.
///
/// Over budget, the cheap step comes first: the engine's garbage collector
/// and `malloc_trim`. That step is not repeated until memory has grown by
/// another eighth of the budget (at least 16 MB), so memory held outside the engine cannot
/// make every figure pay for it. If the process is still over budget the
/// engine is dropped (the next fallback figure starts a new one), at most
/// once per `RECYCLE_GAP` such figures. The budget bounds memory between
/// figures, not the peak inside one figure.
struct MemoryBudget {
    limit_bytes: u64,
    workers: u64,
    since_recycle: u64,
    /// RSS after the last trim; no new trim until RSS passes this plus
    /// the trim step.
    after_trim: u64,
}

const RECYCLE_GAP: u64 = 50;
/// Least growth, in bytes, between two trims.
const TRIM_STEP_MIN: u64 = 16_000_000;

impl MemoryBudget {
    fn new(limit_mb: u64, workers: usize) -> MemoryBudget {
        MemoryBudget {
            limit_bytes: limit_mb.saturating_mul(1_000_000),
            workers: workers.max(1) as u64,
            since_recycle: RECYCLE_GAP,
            after_trim: 0,
        }
    }

    fn over(&self, rss: u64) -> bool {
        rss / self.workers > self.limit_bytes
    }

    fn after_figure(&mut self, r: &mut Renderer, line: &mut ReportLine) {
        self.since_recycle += 1;
        if self.limit_bytes == 0 || !r.engine_created() {
            return;
        }
        let Some(mut rss) = process_rss() else {
            return;
        };
        let step = (self.limit_bytes.saturating_mul(self.workers) / 8).max(TRIM_STEP_MIN);
        if self.over(rss) && rss > self.after_trim.saturating_add(step) {
            line.engine_heap_mb = r.engine_heap().map(|b| b as f64 / 1e6);
            r.collect_garbage();
            release_free_memory();
            line.memory_action = Some("trim");
            rss = process_rss().unwrap_or(rss);
            if self.over(rss) && self.since_recycle >= RECYCLE_GAP {
                r.recycle_engine();
                release_free_memory();
                line.memory_action = Some("recycle");
                self.since_recycle = 0;
                rss = process_rss().unwrap_or(rss);
            }
            self.after_trim = rss;
        }
        line.rss_mb = Some(rss as f64 / 1e6);
    }
}

/// Anonymous resident memory of this process in bytes (`RssAnon`, Linux;
/// `None` elsewhere).
fn process_rss() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("RssAnon:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

/// Asks glibc to return freed heap pages to the operating system
/// (`malloc_trim(0)`). Elsewhere it does nothing.
fn release_free_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        extern "C" {
            fn malloc_trim(pad: usize) -> std::os::raw::c_int;
        }
        // SAFETY: malloc_trim takes no pointers and may be called from any
        // thread at any time; glibc serialises it with its arena locks.
        unsafe {
            malloc_trim(0);
        }
    }
}

fn output_stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Renders one batch input and describes the outcome as a report line.
fn render_one(
    r: &mut Renderer,
    path: &Path,
    opts: &RenderOptions,
    out_dir: Option<&Path>,
    no_write: bool,
    worker: usize,
) -> ReportLine<'static> {
    let mut line = ReportLine::new(path, worker, opts);
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            line.error_kind = Some("io");
            line.error = Some(format!("reading {}: {e}", path.display()));
            return line;
        }
    };
    match r.render(&text, opts) {
        Ok(out) => {
            line.ok = true;
            let d = &out.decision;
            let t = &out.timings;
            line.route = Some(d.route);
            line.route_requested = d.requested;
            line.route_reason = Some(d.reason);
            line.route_detail = d.detail.clone();
            line.feature_set = d.feature_set;
            line.features = d.features;
            line.trace_types = d.trace_types.clone();
            line.ms_prepare = ms(t.prepare);
            line.ms_layout = ms(t.layout);
            line.ms_encode = ms(t.encode);
            line.ms_defaults = t.defaults.map(ms);
            line.ms_native_layout = t.native_layout.map(ms);
            line.ms_svg_write = t.svg_write.map(ms);
            line.ms_engine_load = t.engine_load.map(ms);
            line.ms_svg_parse = t.svg_parse.map(ms);
            line.ms_raster = t.raster.map(ms);
            line.ms_png = t.png.map(ms);
            line.bytes = out.bytes.len();
            if let (Some(dir), false) = (out_dir, no_write) {
                let dest = dir.join(format!("{}.{}", output_stem(path), out.format.extension()));
                match std::fs::write(&dest, &out.bytes) {
                    Ok(()) => line.output = Some(dest.display().to_string()),
                    Err(e) => {
                        line.ok = false;
                        line.error_kind = Some("io");
                        line.error = Some(format!("writing {}: {e}", dest.display()));
                    }
                }
            }
        }
        Err(e) => {
            line.error_kind = Some(e.kind());
            // the first lines only; full JavaScript stacks are long
            line.error = Some(
                e.to_string()
                    .lines()
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" | "),
            );
            match &e {
                plotkiln::Error::NotEligible { reason, detail } => {
                    line.route_reason = Some(reason);
                    line.route_detail = Some(detail.clone());
                }
                // `--route native` past the native deadline (phase 4, D9)
                plotkiln::Error::Native(msg)
                    if msg.starts_with(plotkiln::router::reason::NATIVE_DEADLINE) =>
                {
                    line.route_reason = Some(plotkiln::router::reason::NATIVE_DEADLINE);
                    line.route_detail = Some(msg.clone());
                }
                _ => {}
            }
            // describe the figure even though it failed, for per-trace statistics
            line.trace_types = plotkiln::trace_types_of(&text).unwrap_or_default();
        }
    }
    line
}

fn cmd_batch(a: BatchArgs) -> Result<i32> {
    let t0 = Instant::now();
    check_common(&a.common)?;
    let inputs = collect_inputs(&a)?;
    let total = inputs.len();
    let opts = options(&a.size, None)?;
    if a.out_dir.is_some() && !a.no_write {
        let mut seen = std::collections::HashMap::new();
        for p in &inputs {
            let stem = output_stem(p);
            if let Some(prev) = seen.insert(stem.clone(), p.clone()) {
                bail!(
                    "{} and {} would both be written as {stem}.{}; rename one or render them separately",
                    prev.display(),
                    p.display(),
                    opts.format.extension()
                );
            }
        }
    }
    if let Some(dir) = &a.out_dir {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let cfg = renderer_config(&a.common);
    let fonts = Arc::new(Fonts::new(cfg.fonts.clone()));
    let fonts_time = t0.elapsed();

    let queue = Arc::new(Mutex::new(inputs.into_iter().collect::<VecDeque<_>>()));
    let report: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(match &a.report {
        Some(p) => Box::new(std::io::BufWriter::new(
            std::fs::File::create(p).with_context(|| format!("creating {}", p.display()))?,
        )),
        None => Box::new(std::io::stdout()),
    }));
    let failed = Arc::new(AtomicUsize::new(0));
    let jobs = a.jobs.clamp(1, 256);
    // workers that can be running at once, for the memory budget's share
    let workers = jobs.min(total.max(1));
    let load_times = Arc::new(Mutex::new(Vec::new()));

    std::thread::scope(|s| {
        for worker in 0..jobs {
            let queue = queue.clone();
            let report = report.clone();
            let failed = failed.clone();
            let fonts = fonts.clone();
            let cfg = cfg.clone();
            let opts = opts.clone();
            let load_times = load_times.clone();
            let out_dir = a.out_dir.clone();
            let no_write = a.no_write;
            let recycle_mb = a.engine_recycle_mb;
            std::thread::Builder::new()
                .name(format!("worker-{worker}"))
                .stack_size(ENGINE_STACK)
                .spawn_scoped(s, move || {
                    // the JavaScript engine is created by the first figure that
                    // takes the fallback, so native-only batches never load it
                    let new_renderer = || Renderer::with_fonts(fonts.clone(), cfg.clone());
                    let mut r = new_renderer();
                    let mut budget = MemoryBudget::new(recycle_mb, workers);
                    loop {
                        let Some(path) = queue.lock().unwrap().pop_front() else {
                            break;
                        };
                        let t = Instant::now();
                        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            render_one(&mut r, &path, &opts, out_dir.as_deref(), no_write, worker)
                        }));
                        let mut line = match caught {
                            Ok(line) => line,
                            Err(panic) => {
                                // the engine may be in a bad state: start a new one
                                r = new_renderer();
                                let msg = panic
                                    .downcast_ref::<String>()
                                    .cloned()
                                    .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                                    .unwrap_or_else(|| "unknown panic".into());
                                let mut line = ReportLine::new(&path, worker, &opts);
                                line.error_kind = Some("panic");
                                line.error = Some(format!("internal error (please report): {msg}"));
                                line
                            }
                        };
                        line.ms_start = ms(t.duration_since(t0));
                        line.ms_total = ms(t.elapsed());
                        // after ms_total, so the budget's own cost is not
                        // counted as the figure's
                        if line.route != Some(plotkiln::Route::Native) {
                            budget.after_figure(&mut r, &mut line);
                        }
                        if let Some(l) = line.ms_engine_load {
                            load_times.lock().unwrap().push(l);
                        }
                        if !line.ok {
                            failed.fetch_add(1, Ordering::Relaxed);
                        }
                        let json = serde_json::to_string(&line).expect("report line serialises");
                        let mut w = report.lock().unwrap();
                        let _ = writeln!(w, "{json}");
                    }
                })
                .expect("starting a worker thread");
        }
    });
    report.lock().unwrap().flush()?;

    let elapsed = t0.elapsed();
    let failed = failed.load(Ordering::Relaxed);
    let loads = load_times.lock().unwrap();
    let load = if loads.is_empty() {
        "not loaded".to_string()
    } else {
        format!(
            "{:.0}ms x{}",
            loads.iter().sum::<f64>() / loads.len() as f64,
            loads.len()
        )
    };
    eprintln!(
        "plotkiln batch: {} of {total} ok, {failed} failed, {jobs} worker(s), {:.2}s total, {:.1} figures/s, fonts {:.0}ms, engine load {load}",
        total - failed,
        elapsed.as_secs_f64(),
        total as f64 / elapsed.as_secs_f64(),
        ms(fonts_time),
    );
    Ok(if failed > 0 { 2 } else { 0 })
}

fn cmd_info(c: CommonArgs) -> Result<()> {
    check_common(&c)?;
    std::thread::Builder::new()
        .stack_size(ENGINE_STACK)
        .spawn(move || -> Result<()> {
            let mut r = Renderer::new(renderer_config(&c));
            // info is the one command that loads the engine on purpose
            let (plotly, load) = match r.warm_up() {
                Ok(load) => (Some(r.plotly_version()?), Some(ms(load))),
                Err(plotkiln::Error::NotAvailable(_)) => (None, None),
                Err(e) => return Err(e.into()),
            };
            let info = serde_json::json!({
                "plotkiln": env!("CARGO_PKG_VERSION"),
                "plotly_js": plotly,
                "font_faces": r.fonts().face_count(),
                "engine_load_ms": load,
                "fallback_traces": plotkiln::router::FALLBACK_TRACES,
                "native_traces": plotkiln::native::NATIVE_TRACES,
                "native_tags": plotkiln::native::TAGS,
                "auto_native_tags": plotkiln::router::AUTO_NATIVE_TAGS,
                "native_feature_sets": plotkiln::native::FEATURE_SETS,
                "auto_native_feature_sets": plotkiln::router::AUTO_NATIVE_FEATURE_SETS,
                "gate_reasons": plotkiln::native::reason::ALL,
            });
            let mut out = std::io::stdout().lock();
            match writeln!(out, "{}", serde_json::to_string_pretty(&info)?) {
                Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
                other => Ok(other?),
            }
        })?
        .join()
        .map_err(|_| anyhow::anyhow!("info crashed (internal error)"))?
}

fn main() {
    let cli = Cli::parse();
    let code = match cli.command {
        Command::Render(a) => cmd_render(a).map(|_| 0),
        Command::Batch(a) => cmd_batch(a),
        Command::Info(c) => cmd_info(c).map(|_| 0),
        Command::Inspect(a) => cmd_inspect(a).map(|_| 0),
    };
    match code {
        Ok(c) => std::process::exit(c),
        Err(e) => {
            eprintln!("plotkiln: {e:#}");
            std::process::exit(1);
        }
    }
}
