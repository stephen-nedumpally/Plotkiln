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
use plotkiln::{FontConfig, Fonts, Format, RenderOptions, Renderer, RendererConfig};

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
    #[command(flatten)]
    size: SizeArgs,
    #[command(flatten)]
    common: CommonArgs,
}

fn renderer_config(c: &CommonArgs) -> RendererConfig {
    let mut cfg = RendererConfig {
        fonts: FontConfig {
            system_fonts: !c.no_system_fonts,
            dirs: c.font_dirs.clone(),
            ..FontConfig::default()
        },
        ..RendererConfig::default()
    };
    cfg.limits.timeout = Duration::from_secs_f64(c.timeout);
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

/// Native stack for threads that run the JavaScript engine (see
/// plotkiln::fallback docs: it must be larger than the QuickJS stack limit).
const ENGINE_STACK: usize = plotkiln::fallback::RECOMMENDED_THREAD_STACK;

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
    let load = r.warm_up()?;
    let out = r.render(&input, &opts)?;
    if a.output == "-" {
        std::io::stdout().write_all(&out.bytes)?;
    } else {
        std::fs::write(&a.output, &out.bytes).with_context(|| format!("writing {}", a.output))?;
    }
    if a.verbose {
        eprintln!(
            "route={:?} traces={} fonts={:.1}ms load={:.1}ms prepare={:.1}ms layout={:.1}ms encode={:.1}ms total={:.1}ms",
            out.decision.route,
            out.decision.trace_types.join(","),
            ms(fonts_time),
            ms(load),
            ms(out.timings.prepare),
            ms(out.timings.layout),
            ms(out.timings.encode),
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
    trace_types: Vec<String>,
    ms_total: f64,
    ms_prepare: f64,
    ms_layout: f64,
    ms_encode: f64,
    bytes: usize,
    worker: usize,
    format: &'a str,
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
            trace_types: Vec::new(),
            ms_total: 0.0,
            ms_prepare: 0.0,
            ms_layout: 0.0,
            ms_encode: 0.0,
            bytes: 0,
            worker,
            format: opts.format.extension(),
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
            line.route = Some(out.decision.route);
            line.trace_types = out.decision.trace_types.clone();
            line.ms_prepare = ms(out.timings.prepare);
            line.ms_layout = ms(out.timings.layout);
            line.ms_encode = ms(out.timings.encode);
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
            // describe the figure even though it failed, for per-trace statistics
            match plotkiln::prepare(&text) {
                Ok((_, d)) => {
                    line.route = Some(d.route);
                    line.trace_types = d.trace_types;
                }
                Err(_) => line.trace_types = plotkiln::trace_types_of(&text).unwrap_or_default(),
            }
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
            std::thread::Builder::new()
                .name(format!("worker-{worker}"))
                .stack_size(ENGINE_STACK)
                .spawn_scoped(s, move || {
                    let new_renderer = || {
                        let mut r = Renderer::with_fonts(fonts.clone(), cfg.clone());
                        match r.warm_up() {
                            Ok(d) => load_times.lock().unwrap().push(d),
                            Err(e) => eprintln!("worker {worker}: engine failed to start: {e}"),
                        }
                        r
                    };
                    let mut r = new_renderer();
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
                        line.ms_total = ms(t.elapsed());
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
    let mean_load = if loads.is_empty() {
        0.0
    } else {
        loads.iter().map(|d| ms(*d)).sum::<f64>() / loads.len() as f64
    };
    eprintln!(
        "plotkiln batch: {} of {total} ok, {failed} failed, {jobs} worker(s), {:.2}s total, {:.1} figures/s, fonts {:.0}ms, engine load {:.0}ms",
        total - failed,
        elapsed.as_secs_f64(),
        total as f64 / elapsed.as_secs_f64(),
        ms(fonts_time),
        mean_load
    );
    Ok(if failed > 0 { 2 } else { 0 })
}

fn cmd_info(c: CommonArgs) -> Result<()> {
    check_common(&c)?;
    std::thread::Builder::new()
        .stack_size(ENGINE_STACK)
        .spawn(move || -> Result<()> {
            let mut r = Renderer::new(renderer_config(&c));
            let load = r.warm_up()?;
            let info = serde_json::json!({
                "plotkiln": env!("CARGO_PKG_VERSION"),
                "plotly_js": r.plotly_version()?,
                "font_faces": r.fonts().face_count(),
                "engine_load_ms": ms(load),
                "fallback_traces": plotkiln::router::FALLBACK_TRACES,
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
    };
    match code {
        Ok(c) => std::process::exit(c),
        Err(e) => {
            eprintln!("plotkiln: {e:#}");
            std::process::exit(1);
        }
    }
}
