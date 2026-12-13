# Plotkiln architecture

Plotkiln turns a Plotly figure (the JSON that `fig.to_json()` or
`Plotly.newPlot` takes) into SVG, PNG or PDF without a browser. It is one
Rust binary of about 11 MB. Kaleido, Plotly's official exporter, drives a
headless Chrome of about 370 MB.

The plan has two render paths behind one router:

```
figure JSON
   │
   ▼
prepare  (lib.rs)          unwrap MIME bundles, decode typed arrays, pick a route
   │
   ▼
router   (router.rs)       Native if every trace and layout feature is drawn in Rust,
   │                       otherwise Fallback. Week 1: always Fallback.
   ├──────────────► native renderer (week 2 onward, not built yet)
   │
   ▼
fallback (fallback.rs)     plotly.js 4.3.1, 31 SVG trace types, in QuickJS
   │                       with our DOM, canvas and text-measure shims
   ▼
SVG string
   │
   ▼
output   (output.rs)       SVG as is │ PNG via resvg │ PDF via svg2pdf
```

The native path, the 12-week plan and the landscape behind these choices are
in the design document "Native Plotly renderer in Rust: landscape and
architecture" (kept outside the repository). This file describes what is in
the code now.

## Repository layout

| Path | What it is |
|---|---|
| `crates/plotkiln/` | The library. Everything a caller needs: `Renderer`, `RenderOptions`, `Fonts`. |
| `crates/plotkiln/src/lib.rs` | Public API, `prepare`, size validation, timing. |
| `crates/plotkiln/src/fallback.rs` | QuickJS engine: loads `js/dist/fallback.js` once, runs renders, owns the event loop and limits. Behind the default `fallback` feature. |
| `crates/plotkiln/src/fonts.rs` | Font database, CSS family resolution, per-character fallback, text measurement (rustybuzz), and the `usvg::FontResolver` that resvg draws with. |
| `crates/plotkiln/src/router.rs` | Lists trace types per route and decides the route for a figure. |
| `crates/plotkiln/src/typed_arrays.rs` | Decodes plotly.py's `{"dtype","bdata","shape"}` arrays to plain JSON arrays. |
| `crates/plotkiln/src/output.rs` | SVG parsing, PNG and PDF encoding, PNG data-URI decoding for images. |
| `crates/plotkiln/src/error.rs` | `Error` with a stable `kind()` name for every variant (used in reports). |
| `crates/plotkiln-cli/` | The `plotkiln` binary: `render`, `batch`, `info`. |
| `js/src/sort.js` | `Array.prototype.sort` with V8's algorithm, so plotly.js sorts in the same order as in Chrome. |
| `js/src/dom.js` | Headless DOM and SVG geometry for plotly.js. Written from scratch. |
| `js/src/canvas.js` | Minimal 2D canvas (heatmap bricks, image traces) and a PNG encoder fallback. |
| `js/src/entry.js` | The functions Rust calls: `__plotkiln_start`, `__plotkiln_poll`, `__plotkiln_reset`, `__plotkiln_version`. |
| `js/build.sh` | Builds the pinned plotly.js bundle and concatenates `js/dist/fallback.js`. |
| `js/dist/` | Committed build output and `MANIFEST.txt` with SHA-256 hashes, so `cargo build` needs no Node. |
| `bench/` | Benchmark harness: `run.py`, `kaleido_worker.py`, `compare.mjs`. |
| `docs/` | This file, plans, reviews, benchmarks, naming, known issues, the CLI reference (`docs/api/`) and the HTML site (`docs/*.html`, built by `docs/site/build.py`). |
| `.agents/roles/` | Briefs for the agent roles that build and review the project. |

## The fallback path in detail

### Bundle

`js/build.sh` checks out plotly.js at commit
`86000aab7b90ac1a6855ba09bbfe26551fc8c712` (version 4.3.1) and runs its own
`npm run custom-bundle` with 31 trace types: every 2D SVG trace. Left out:
WebGL traces (`scattergl`, `splom`, `parcoords`, `scatter3d`, `surface`,
`mesh3d` and the rest of 3D) and map and geo traces, which need tiles or
topojson from the network. The bundle is 1.84 MB minified. `fallback.js` is
`sort.js + dom.js + canvas.js + bundle + entry.js`, 1.94 MB.

`build.sh` rebuilds the plotly.js bundle whenever the commit or trace list
differs from the stamp file next to it, never moves a checkout passed in
`PLOTLY_SRC`, and replaces `fallback.js` and `MANIFEST.txt` atomically.

### Engine (fallback.rs)

- One `rquickjs` runtime and context per `Renderer`. plotly.js loads once
  (about 200 ms) and every later render reuses it. Batch mode gives each
  worker thread its own renderer.
- Limits per render: 60 s wall time for the JavaScript part (interrupt
  handler with a deadline), 2 GiB QuickJS heap, 8 MiB QuickJS stack,
  1,000,000 event-loop rounds. The QuickJS stack limit only protects the
  process if the native thread has more room than that, so every thread that
  runs an engine needs `RECOMMENDED_THREAD_STACK` (64 MiB); the CLI does this
  for `render`, `info` and each `batch` worker.
- A render is `__plotkiln_start(figureJson, optionsJson)`, which calls
  `Plotly.toImage(fig, {format: 'svg', imageDataOnly: true, width, height, scale: 1})`.
  Rust then loops: run pending promise jobs (`ctx.drain_jobs()`), ask
  `__plotkiln_poll()` whether the promise settled, and if not, run the next
  due timer with `__plotkiln_runTimers(1)`. One timer per round means
  promise jobs run between timers, as microtasks do in a browser. If nothing
  is pending and the promise has not settled, the render stalled and fails
  with a clear error.
- Errors are classified once (`classify()`): past the deadline is `timeout`,
  "out of memory" or heap use at 90% of the limit is `memory`, anything else
  keeps its own kind.
- Each render has a generation number; a promise from an earlier render that
  settles late cannot change the current render's state.
- `Math.random` is re-seeded at the start of every render, so the same figure
  always gives the same SVG (plotly.js draws ids from it).
- After every render, success or not, `__plotkiln_reset()` clears timers, the
  virtual clock, the selector cache and the document body so the next figure
  starts clean.
- Host functions Rust registers before loading plotly.js:
  - `__plotkiln_measure(text, family, sizePx, weight, style)` returns
    `[width, ascent, descent]` in px.
  - `__plotkiln_encode_png(w, h, Uint8Array)` returns base64 PNG (canvas
    `toDataURL`).
  - `__plotkiln_decode_image(dataUri)` returns `[w, h, Uint8Array]` or `null`.
    PNG data URIs only in week 1.

### DOM shim (dom.js)

plotly.js needs far more than a node tree: it measures text, reads bounding
boxes of transformed groups, and walks paths. General DOM libraries such as
jsdom do not do SVG geometry, so the shim implements what plotly.js calls:

- Nodes, elements, attributes with namespaces, `classList`, `innerHTML`,
  `outerHTML`, a markup parser and an XML serializer.
- A selector engine for what d3 asks for: compound selectors, descendant and
  child combinators, attribute operators, `:not`, `:first-child`, `:last-child`.
- Inline styles through a `CSSStyleDeclaration` proxy. Font families are
  normalised the way Chrome's CSSOM does (`"Open Sans"` becomes
  `'Open Sans'`), because plotly.js's `toSVG` relies on that when it strips
  quotes.
- Geometry: transform parsing, path flattening (all SVG path commands, curves
  sampled), text layout (`text-anchor`, `x`/`y`/`dx`/`dy` in px and em,
  `baseline-shift`), `getBBox`, `getBoundingClientRect` through ancestor
  transforms, `getComputedTextLength`, `getTotalLength`, `getPointAtLength`,
  `getCTM`.
- Links: `a.href` and `a.protocol` parsed the way a browser's URL parser
  does, so plotly.js's `sanitizeHref` removes `javascript:` and other unsafe
  links.
- Serialisation drops characters XML does not allow, adds
  `xml:space="preserve"` to text that keeps spaces (`white-space: pre`) and
  writes `text-decoration` when plotly.js set only `text-decoration-line`,
  because usvg reads only the shorthand.
- A virtual timer queue for `setTimeout`, `setInterval` and
  `requestAnimationFrame`.
- A `console` that keeps a bounded log Rust can read for error messages.

### Text and fonts (fonts.rs)

Text is measured with the same font files resvg later draws with, so layout
and pixels agree:

1. The CSS family list is parsed. Each name is matched case-insensitively.
2. A missing family is replaced by a metric-compatible font where one exists
   (Arial → Liberation Sans, Times → Liberation Serif, Courier → Liberation
   Mono, Verdana, Tahoma and Segoe UI → DejaVu Sans, Calibri → Carlito, Cambria →
   Caladea, Georgia → Gelasio if present), like fontconfig does.
3. Generic `sans-serif`, `serif` and `monospace` map to Liberation by default.
   If nothing in the list matches, the final fallback is serif, which is what
   Chrome does and therefore what the reference images show.
4. Text is split into runs by which face has each character (per-character
   fallback, scored by style and weight) and each run is shaped with rustybuzz.
5. Ascent and descent come from the face's own metrics.

Results are cached per (text, family, size, weight, style); text longer than
256 characters is not cached and the caches are cleared when they reach
their caps. Which characters a face has comes from its cmap, read once per
face.

### Output (output.rs)

- **SVG:** returned as plotly.js wrote it.
- **PNG:** usvg parses with our `Fonts` as its font resolver, resvg rasterises
  at `scale`.
- **PDF:** usvg 0.51 converts text to outlines, the tree is written back to
  SVG, and svg2pdf 0.13 makes the PDF. This avoids loading a second font
  database (svg2pdf uses an older usvg). Text in PDFs is therefore not
  selectable in week 1.

### Sizes

The same rule as plotly.js's own baseline script: 700 × 500 px unless
`layout.autosize` is false and `layout.width` and `layout.height` are set.
`--width` and `--height` override both. Rust computes this size
(`effective_size`) before JavaScript runs, checks it is between 10 and 20,000
px, and passes it to plotly.js explicitly. PNG output is also capped at 2^28
pixels after `scale`.

### Error kinds

Every failure has a stable kind, used in batch reports and tests:
`figure`, `unsupported`, `plotly`, `js`, `timeout`, `memory`, `fonts`, `svg`,
`options`, `not_available` from the library, plus `io` and `panic` from the
CLI. The CLI reference (`docs/api/`) describes each.

## Public API (Rust)

```rust
use plotkiln::{Renderer, RendererConfig, RenderOptions, Format};

let mut r = Renderer::new(RendererConfig::default());
let out = r.render(figure_json, &RenderOptions { format: Format::Png, scale: 2.0, ..Default::default() })?;
std::fs::write("fig.png", &out.bytes)?;
println!("{:?} via {:?}", out.timings, out.decision.route);
```

`Renderer` is not `Send` (QuickJS runtimes are single-threaded). Create one
per thread. `Fonts` is shared across threads through `Arc` with
`Renderer::with_fonts`.

## Design rules that keep the two paths honest

1. The fallback is plotly.js itself. We never patch the bundle; anything
   plotly.js needs from a browser goes in the shims.
2. Every render records its route and why, so the share of figures drawn
   natively is measured, not guessed.
3. Native rendering of a trace type ships only when its pixel score on the
   corpus is at least as good as the fallback's.
4. Benchmarks compare against plotly.js's own committed baselines and run
   Kaleido on the same machine in the same run.
