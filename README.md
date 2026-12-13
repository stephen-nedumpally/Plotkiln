# Plotkiln

Render Plotly figures to SVG, PNG and PDF without a browser.

Plotkiln is one Rust binary (about 11 MB) that takes the figure JSON Plotly
already produces (`fig.to_json()`, `Plotly.newPlot`'s arguments, a Jupyter
MIME bundle) and writes an image. It is meant to replace Kaleido, Plotly's
official exporter, which drives a headless Chrome of about 370 MB, for static
export in scripts, servers, CI and AI agents.

**Status: week 1 of a 12-week plan.** Every figure goes through the fallback
path: plotly.js itself (4.3.1, the 31 SVG trace types) running in an embedded
QuickJS engine with our own DOM shim, and text measured in Rust with the same
fonts that draw the PNG. A native Rust renderer for the common chart types
starts in week 2. WebGL traces, maps and MathJax are not supported yet.

## Quick start

```sh
cargo build --release
target/release/plotkiln render figure.json -o figure.png
target/release/plotkiln render figure.json -o figure.svg
target/release/plotkiln render figure.json -o figure.pdf --width 900 --height 600
target/release/plotkiln batch figures/ --out-dir out --jobs 4 --report report.jsonl
target/release/plotkiln info
```

No Node, Python or Chrome is needed to build or run; the JavaScript bundle is
committed in `js/dist/` and embedded at build time.

From Rust:

```rust
use plotkiln::{Format, RenderOptions, Renderer, RendererConfig};

let mut r = Renderer::new(RendererConfig::default());
let out = r.render(figure_json, &RenderOptions { format: Format::Png, ..Default::default() })?;
std::fs::write("figure.png", &out.bytes)?;
```

## How it compares

Measured on 963 of plotly.js's own image-test figures on a 4-vCPU machine,
against Kaleido 1.5.2 running the same plotly.js build. The full table, the
method and what the numbers do and do not show are in
[docs/BENCHMARKS.md](docs/BENCHMARKS.md).

| (2026-12-13, week 1) | Plotkiln | Kaleido |
|---|---|---|
| Install size | 10.9 MB | 372.9 MB |
| Cold start + one figure | 266 ms | 1518 ms |
| Memory, one cold render | 33 MB | 535 MB |
| Warm, per figure (median / p90) | 73 / 207 ms | 118 / 175 ms |
| Within 1% of reference pixels | 97.1% | 99.0% |
| Within 0.1% of reference pixels | 81.0% | 98.4% |

Week 1 is plotly.js in an embedded JavaScript interpreter, so the slow tail
and fine text accuracy are behind Chrome; the native Rust route starting in
week 2 is aimed at both.

## Documentation

- [docs/index.html](docs/index.html): the documentation site (agent guide,
  architecture, CLI reference, plans, reviews, changelog). On GitHub Pages
  when enabled for `/docs`.
- [AGENTS.md](AGENTS.md): rules and workflow for anyone, human or agent,
  working on the code.
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): how a figure becomes an
  image.
- [docs/api/cli.json](docs/api/cli.json): the CLI reference, with JSON
  schemas for the batch report and `info` output.
- [docs/KNOWN_ISSUES.md](docs/KNOWN_ISSUES.md): what is known to differ or be
  missing.
- [CHANGELOG.md](CHANGELOG.md).

## License

MIT. The embedded plotly.js bundle is MIT, Copyright Plotly, Inc.; see
[THIRD_PARTY.md](THIRD_PARTY.md).
