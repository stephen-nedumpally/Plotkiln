# Phase 1 plan: benchmark harness and fallback renderer

Status: done (2026-12-13). What was built against this plan: `docs/plan/STATUS.md`. Results: `docs/BENCHMARKS.md`.
Project name: Plotkiln (crate, CLI and package name `plotkiln`; see
`docs/NAMING.md`).

## Goal

By the end of phase 1 the project can turn any 2D Plotly figure (JSON) into
SVG, PNG or PDF from one command, with no browser and no Node, and a
repeatable benchmark says how fast and how accurate that is against Kaleido
(Plotly's official Chrome-based exporter).

Phase 1 builds only the **fallback path** from `docs/ARCHITECTURE.md`:
plotly.js itself, running inside an embedded QuickJS engine. The native Rust
path starts in phase 2. Everything phase 2 onward is measured with the harness
built here.

## Deliverables

| # | Deliverable | Where | Done when |
|---|---|---|---|
| D1 | Pinned 2D plotly.js bundle and its build script | `js/` | `js/build.sh` rebuilds `js/dist/fallback.js` byte for byte from the pinned commit |
| D2 | Headless DOM shim for plotly.js | `js/src/dom.js` | plotly.js `newPlot` runs to completion on the smoke figures |
| D3 | Canvas shim (heatmap, image traces) | `js/src/canvas.js` | heatmap mocks render with their colour bricks |
| D4 | Rust fallback engine (rquickjs) | `crates/plotkiln/src/fallback.rs` | one engine renders many figures without reloading plotly.js |
| D5 | Text measurement in Rust | `crates/plotkiln/src/fonts.rs` | widths come from the same font files that draw the PNG |
| D6 | Output: SVG, PNG (resvg), PDF (svg2pdf) | `crates/plotkiln/src/output.rs` | all three formats from one call |
| D7 | Router (records route; everything goes to fallback this phase) | `crates/plotkiln/src/router.rs` | each render reports `route: fallback` and why |
| D8 | CLI with batch mode and JSON-lines report | `crates/plotkiln-cli` | `plotkiln render` and `plotkiln batch` work |
| D9 | Benchmark harness | `bench/` | one command produces `bench/results/<run>/summary.md` |
| D10 | Docs and agent guidance | `README.md`, `docs/`, `AGENTS.md`, `CLAUDE.md`, `.agents/roles/` | a new agent can continue phase 2 from the files alone |

## Design decisions for phase 1

1. **Bundle.** Built with plotly.js's own `custom-bundle` task from tag-equivalent
   commit `86000aab` (package version 4.3.1), with the 31 SVG trace types:
   `bar barpolar box candlestick carpet contour contourcarpet funnel funnelarea
   heatmap histogram histogram2d histogram2dcontour icicle image indicator ohlc
   parcats pie quiver sankey scatter scattercarpet scatterpolar scattersmith
   scatterternary sunburst table treemap violin waterfall`.
   Left out: WebGL traces (`scattergl`, `splom`, `parcoords`, 3D), and map and
   geo traces (they need tiles or topojson over the network). Minified size:
   1.84 MB (measured).
2. **DOM shim is ours, written from scratch.** A general DOM library (jsdom,
   linkedom) does not do SVG geometry, which is what plotly.js depends on
   (`getBBox`, `getComputedTextLength`, `getBoundingClientRect` on text). A
   purpose-built shim is smaller and lets us route all text measurement to Rust.
3. **Text is measured in Rust.** The shim calls a host function
   `__plotkiln_measure(text, family, sizePx, weight, style)`. Rust resolves the
   CSS family list with fontdb (same database resvg draws with) and shapes with
   rustybuzz. This is the step that decides whether margins and legends line up.
4. **One QuickJS runtime per thread**, loaded once. Batch mode reuses it. The
   CLI's `--jobs N` runs N threads, each with its own runtime.
5. **Typed arrays** in figure JSON (`{"dtype","bdata"}`) are decoded in Rust
   before the figure reaches JavaScript.
6. **Fonts for accuracy checks** match plotly.js CI (`.github/scripts/env_image.sh`
   upstream): Liberation 2, Open Sans, Noto, plus the fonts in plotly.js
   `.github/fonts`. The renderer itself uses system fonts plus `--font-dir`.

## Benchmark (D9) in detail

- **Corpus:** plotly.js `test/image/mocks/*.json` at the pinned commit, filtered
  to figures whose trace types are all in the bundle and that are not on
  upstream's own `disallow` list. Reference images: upstream
  `test/image/baselines/*.png`, which plotly.js CI makes with Kaleido and Chrome.
- **Contenders this phase:** `plotkiln` (cold CLI per figure; warm batch) and
  Kaleido 1.5.2 with Chrome (cold and warm). plotly-print is compared on its
  published numbers until we have a yes to install it.
- **Metrics:** cold time, warm median time, batch throughput, peak RSS, install
  size, success rate, pixel match (share of mocks whose differing-pixel share
  is at most 1% against the baseline), native share (0% this phase by design).
- **Output:** `bench/results/<date>-<sha>/` with `results.jsonl`,
  `summary.md`, `summary.json` and the machine description.

## Work order

1. Plan, docs and agent guidance (this file, `ARCHITECTURE.md`, `AGENTS.md`).
2. Bundle build script (D1).
3. DOM and canvas shims (D2, D3), tested by running plotly.js on smoke figures.
4. Rust engine, text, output, router (D4 to D7).
5. CLI (D8).
6. Harness (D9) and the first full run.
7. Review: separate agents review Rust, JavaScript and benchmark code for bugs;
   fixes go in before the phase closes.
8. Final benchmark run, results recorded in `docs/BENCHMARKS.md`.

## Exit criteria

- At least 90% of corpus figures render without an error [target].
- The pixel-match share is measured and recorded (no target in phase 1).
- Cold and warm times are measured for us and for Kaleido on the same machine.
- `cargo fmt --check`, `cargo clippy -D warnings` and `cargo test` pass.
- Review findings are fixed or written down as known issues.

## Out of scope for phase 1

Native rendering, Python wheel, WASM, MCP server, MathJax, WebGL, maps.
