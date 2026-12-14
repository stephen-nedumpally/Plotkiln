# Plotkiln

Render Plotly figures to SVG, PNG and PDF without a browser.

Plotkiln is one Rust binary of about 12 MB that takes the figure JSON Plotly
already produces (`fig.to_json()`, `Plotly.newPlot`'s arguments, a Jupyter
MIME bundle) and writes an image. It was built as a replacement for Kaleido,
Plotly's official exporter, which drives a headless Chrome of about 370 MB,
for static export in scripts, servers, CI and agents.

It has two routes behind one router:

- **Fallback:** plotly.js 4.3.1 itself, unmodified, running in an embedded
  QuickJS engine with a headless DOM shim. Text is measured in Rust with the
  same fonts that draw the PNG. It draws the 31 SVG trace types of
  plotly.js.
- **Native:** plotly.js's layout and drawing code for common charts, ported
  to Rust function by function. A gate refuses anything it does not draw.

`--route auto` (the default) uses the native route for a figure only when
the gate accepts it and every feature the figure uses (its feature tags) is
approved by evidence: identical to plotly.js at every compared anchor and
as close to reference pictures as the fallback. Everything else goes to the
fallback. Each report line says which route drew the figure and why.

## Status

**Development is paused after phase 4 of a planned 12; the code,
benchmarks and docs are complete for what was built.** Phases 5 to 12
(facets and subplots, pie, more native trace types, a Python package, agent
interfaces, a release) are not planned. Nothing is published to a package
registry. What was planned and built, phase by phase, is in
[docs/plan/STATUS.md](docs/plan/STATUS.md).

## Quick start

```sh
cargo build --release      # Rust >= 1.80; no Node, Python or Chrome needed
target/release/plotkiln render figure.json -o figure.png
target/release/plotkiln render figure.json -o figure.svg
target/release/plotkiln render figure.json -o figure.pdf --width 900 --height 600
target/release/plotkiln batch figures/ --out-dir out --jobs 4 --report report.jsonl
target/release/plotkiln render figure.json -o figure.png --route native   # fails with not_eligible if the gate refuses it
target/release/plotkiln info     # versions, trace types per route, approved tags, gate reasons
```

The JavaScript bundle is committed in `js/dist/` and embedded at build
time. `tests/figures/` has a few figures to try. The CLI contract (every
option, exit code, error kind and report field) is
[docs/api/cli.json](docs/api/cli.json).

From Rust:

```rust
use plotkiln::{Format, RenderOptions, Renderer, RendererConfig};

let mut r = Renderer::new(RendererConfig::default());
let out = r.render(figure_json, &RenderOptions { format: Format::Png, ..Default::default() })?;
std::fs::write("figure.png", &out.bytes)?;
```

## Benchmarks

All on one Linux container with 4 vCPUs (Intel Xeon @ 2.30 GHz) and 16 GB,
release build. Method, every table and the commands to rerun them are in
[docs/BENCHMARKS.md](docs/BENCHMARKS.md).

**Against Kaleido, fallback route (2026-12-13, phase 1).** 963 of
plotly.js's own image-test figures, Kaleido 1.5.2 running the same
plotly.js build. Source: `bench/results/phase1-rerun/summary.md`.

| | Plotkiln | Kaleido |
|---|---|---|
| Install size | 10.9 MB | 372.9 MB |
| Cold start + one figure, median | 266 ms | 1518 ms |
| Memory, one cold render (PSS, median) | 33 MB | 535 MB |
| Warm, per figure (median / p90) | 73 / 207 ms | 118 / 175 ms |
| Within 1% of reference pixels | 97.1% | 99.0% |
| Within 0.1% of reference pixels | 81.0% | 98.4% |

These are the fallback route's numbers: plotly.js in an interpreter, so
the slow tail and fine text accuracy are behind Chrome. On the figures the
native route drew in phase 2 (2026-12-13), it took 7.4 ms at the median
against 50.5 ms for the fallback and 100.0 ms for Kaleido
(`bench/results/phase2/native-bench.md`).

**Native route and `auto` (2026-12-14, phase 4).** Source:
`bench/results/phase4/README.md` (D12), with `approvals.md`,
`ab_9ff12b7.md`, `tag_bench.md` and `d8_png.md` beside it.

| | Phase 3 | Phase 4 |
|---|---|---|
| Realistic corpus (200 plotly express figures): drawn natively by `auto` | 108 (54.0%) | 140 (70.0%) |
| Proxy corpus (224 template figures): accepted by the native gate | 100 (44.6%) | 113 (50.4%) |
| Realistic corpus through `auto`, one worker | 22.3 figures/s | 28.6 figures/s (fallback alone: 12.3) |
| Native warm median, all realistic native figures | 9.58 ms (113 figures) | 7.39 ms (143 figures) |

- **Same figures, old and new build:** on the 113 phase-3 native figures,
  run interleaved in one session, the median went from 9.99 to 7.88 ms;
  every tag was 17% to 26% faster. The gain is PNG encoding: opaque images
  are now written as RGB, and the default PNG step went from 4.37 to 2.54
  ms at the median with files 6% smaller (pixels unchanged).
- **By feature tag** (warm median, 700x500): `histogram` 6.27 ms, `box`
  6.63, `bar` 6.59, `legend_position` 7.79, `rich_text` 8.03,
  `colorscale` and `colorbar` 8.55; `log_axis` 10.82 ms on 4 figures. About
  6 ms of a typical render is SVG parsing, rasterising and PNG encoding.
- **Accuracy:** every figure the native route draws in the test fixtures,
  plotly.js mocks, proxy, realistic and evidence sets matches plotly.js's
  internal numbers at every compared anchor, and its PNG is identical to
  the fallback's (mocks 120/120, proxy 113/113, realistic 143/143, evidence
  35/35). Against Chrome, text positions differ by at most 1.02 px.

## What it renders

**Native route** (`--route native`, and `auto` where the tags are
approved):

- Traces: `scatter` (lines, markers, all 55 marker symbols, line shapes and
  splines, fills and stack groups), `bar` (group, overlay, stack,
  relative), `histogram` (every `histfunc`, `histnorm` and `cumulative`
  mode, linear, date and category bins) and `box` (three quartile methods,
  notches, means, every `boxpoints` mode with plotly.js's seeded jitter).
- Axes: linear, log, date and category, with explicit and reversed ranges.
- Colour scales on markers, marker lines and bars, colour axes, and colour
  bars in both orientations.
- Legends: vertical and horizontal, grouped, placed anywhere in paper
  coordinates; rich text (`<br>`, `<b>`, `<i>`, `<sup>`, `<sub>`,
  `<span style>`, entities); automargin, `margin.pad` and the figure
  title's automargin.

Approved for `auto` (13 tags): `rich_text`, `axis_range`,
`category_axis`, `date_axis`, `bar`, `marker_style`, `fill`,
`legend_position`, `log_axis`, `histogram`, `colorscale`, `colorbar`,
`box`. Not approved, so `auto` sends them to the fallback: `line_shape`
(9 of the 10 evidence sources the rule asks for) and `margin_title`
(evidence from one corpus only).

**Fallback route:** the 31 SVG trace types of plotly.js 4.3.1: `bar`,
`barpolar`, `box`, `candlestick`, `carpet`, `contour`, `contourcarpet`,
`funnel`, `funnelarea`, `heatmap`, `histogram`, `histogram2d`,
`histogram2dcontour`, `icicle`, `image`, `indicator`, `ohlc`, `parcats`,
`pie`, `quiver`, `sankey`, `scatter`, `scattercarpet`, `scatterpolar`,
`scattersmith`, `scatterternary`, `sunburst`, `table`, `treemap`,
`violin`, `waterfall`.

## Limits

- **Not supported on either route:** WebGL traces (`scattergl`, `splom`,
  `parcoords`, 3D) and maps are rejected with error kind `unsupported`.
  MathJax is not run (no network at render time), so LaTeX is drawn as
  plain text.
- **Not on the native route** (these figures go to the fallback): facets
  and subplots, pie, heatmap and the other trace types above, violin, bar
  and histogram text, error bars, scatter text mode, annotations and
  shapes, some colour-bar options. Violin and bar text were planned in
  phase 4 and not built; development paused.
- **Native coverage:** the gate accepts 50.4% of the proxy corpus (113 of
  224), short of the 55% phase 4 aimed for, and 71.5% of the realistic
  corpus.
- **Fallback accuracy and speed:** within 0.1% of the reference pixels on
  81.0% of figures against Kaleido's 98.4%, mostly glyph edges and
  sub-pixel text widths. Its slow tail is behind Chrome (p90 207 ms
  against 175 ms; the slowest mock took 3.9 s). A cold start with one
  fallback figure takes about 0.27 s, most of it loading plotly.js; a cold
  native render took 15.2 ms at the median in phase 2.
- **Native limits** (phase 4): a 10 s deadline per figure (or `--timeout`
  when shorter; no option of its own), after which `auto` falls back; at
  most 5,000 bins per histogram; a weighted budget of 100,000 drawn
  elements (a point 1, a bar or bin 2, a box 10); caps on colour bars,
  scale stops and ticks. Each limit's worst case was measured under 1 s.
  Large scatter markers are not weighted by size, so 100,000 markers of
  size 200 take about 6 s.
- **Output:** PDF text is drawn as outlines (not selectable), at 1 CSS px
  per pt. Images loaded from URLs are blank (no network).

The full list, with the corpus figures that show each issue, is
[docs/KNOWN_ISSUES.md](docs/KNOWN_ISSUES.md).

## Documentation

- [docs/index.html](docs/index.html): the documentation site, generated
  from the Markdown in the repository (agent guide, architecture, CLI
  reference, plans, reviews, benchmarks, changelog).
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): how a figure becomes an
  image, on both routes.
- [docs/BENCHMARKS.md](docs/BENCHMARKS.md): method and every measured
  number, with dates.
- [docs/plan/STATUS.md](docs/plan/STATUS.md): planned against built, phase
  by phase, and where development stopped.
- [docs/KNOWN_ISSUES.md](docs/KNOWN_ISSUES.md): what is known to differ or
  be missing.
- [AGENTS.md](AGENTS.md): rules and workflow for anyone, human or agent,
  working on the code.
- [CHANGELOG.md](CHANGELOG.md).

## License

MIT. The embedded plotly.js bundle and the plotly.js code ported to Rust
are MIT, Copyright Plotly, Inc.; see [THIRD_PARTY.md](THIRD_PARTY.md).
