# Plotkiln architecture

Plotkiln turns a Plotly figure (the JSON that `fig.to_json()` or
`Plotly.newPlot` takes) into SVG, PNG or PDF without a browser. It is one
Rust binary of about 12 MB. Kaleido, Plotly's official exporter, drives a
headless Chrome of about 370 MB.

There are two render routes behind one router:

```
figure JSON
   │
   ▼
prepare  (lib.rs)          unwrap MIME bundles, decode typed arrays, effective size
   │
   ▼
native gate                native::supply_defaults: plotly.js's defaults pass, ported;
(native/defaults)          refuses anything the native route does not draw, with a reason
   │
   ▼
router   (router.rs)       --route native | fallback | auto. auto goes native when the
   │                       gate passed and every feature tag is approved
   ├─────────────► native   (native/)   plotly.js's layout and drawing for scatter, bar,
   │                                    histogram and box, ported to Rust → SVG text
   │
   └─────────────► fallback (fallback.rs) plotly.js 4.3.1, 31 SVG trace types, in QuickJS
                                         with our DOM, canvas and text-measure shims
   │
   ▼
SVG string
   │
   ▼
output   (output.rs)       SVG as is │ PNG via resvg (three compression levels) │ PDF via svg2pdf
```

The native path, the 12-phase plan and the landscape behind these choices are
in the design document "Native Plotly renderer in Rust: landscape and
architecture" (kept outside the repository). This file describes what is in
the code now. Development is paused after phase 4, so this is the code as
phase 4 left it; the later phases of that plan were not built.

## Repository layout

| Path | What it is |
|---|---|
| `crates/plotkiln/` | The library. Everything a caller needs: `Renderer`, `RenderOptions`, `Fonts`. |
| `crates/plotkiln/src/lib.rs` | Public API, `prepare`, size validation, timing. |
| `crates/plotkiln/src/fallback.rs` | QuickJS engine: loads `js/dist/fallback.js` once, runs renders, owns the event loop and limits. Behind the default `fallback` feature. |
| `crates/plotkiln/src/fonts.rs` | Font database, CSS family resolution, per-character fallback, text measurement (rustybuzz), and the `usvg::FontResolver` that resvg draws with. |
| `crates/plotkiln/src/router.rs` | Trace types per route, `RouteRequest` (`auto`, `native`, `fallback`), the `PLOTKILN_ROUTE` kill switch, route reason codes, and the decision for a figure. |
| `crates/plotkiln/src/native/` | The native renderer (phases 2 to 4). See "The native route in detail" below. |
| `crates/plotkiln/tests/figures/native/` | 480 test figures (fixtures) for the native route, each with a `.golden.json` (plotly.js's internal state from `plotkiln inspect`). |
| `crates/plotkiln/tests/data/scatter/` | Expected scatter SVG paths from plotly.js, per test figure (`make_expected.py`). |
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
| `bench/` | Benchmark harness: `run.py`, `kaleido_worker.py`, `compare.mjs`; phase 2 adds `native_bench.py`, `native_diff.py`, `native_pixels.py`, `fallback_memory.py` and the proxy corpus `bench/corpus/`. Phase 3 adds the realistic corpus, `approve.py` (the `auto` approval rule) and `tag_bench.py` (speed by tag). Phase 4 adds the evidence set (`bench/corpus/evidence/`), `check_inputs.py`, and the tests `test_approve.py` and `test_tag_bench.py`. Results per phase in `bench/results/`. |
| `tools/` | `make_goldens.py` (goldens from `plotkiln inspect`), golden generators for ticks and colours, `gen_schema.py`. |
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
    PNG data URIs only in phase 1.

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
  at `scale`. Since phase 4 (D8) an image whose pixels are all opaque is
  written as RGB with settings measured per `--png-compression` level
  (`balanced`: zlib level 5, filter Up); other images keep RGBA. Pixels are
  the same either way (`bench/results/phase4/d8_png.md`).
- **PDF:** usvg 0.51 converts text to outlines, the tree is written back to
  SVG, and svg2pdf 0.13 makes the PDF. This avoids loading a second font
  database (svg2pdf uses an older usvg). Text in PDFs is therefore not
  selectable in phase 1.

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
`options`, `not_available`, and from phase 2 `not_eligible` (the gate refused
a figure under `--route native`) and `native` (the native renderer failed)
from the library, plus `io` and `panic` from the CLI. The CLI reference (`docs/api/`) describes each.

## The native route in detail

Phase 2 built the first slice: `scatter` traces on one pair of linear axes,
with titles, tick labels, the legend and automargin. Phase 3 added `bar`
traces, date and category axes, explicit ranges, rich text (`<br>`, `<b>`,
`<i>`, `<sup>`, `<sub>`, `<span style>`, entities), legend placement, line
shapes, marker styles, fills and stack groups. Phase 4 added log axes
(D3), histograms (D1), box traces (D2), colour scales and colour bars (D4),
`margin.pad` and the figure title's automargin (D10), and time and work
limits (D9). Violin (D5), bar text (D7) and D10's other items were not
built; development is paused. Everything is ported from
plotly.js 4.3.1 at commit `86000aab`, function by function, and each ported
function names its source file and function in a comment.

### Feature tags

What a figure uses beyond the phase-2 base is recorded as feature tags
(`native/tags.rs`): `rich_text`, `axis_range`, `category_axis`,
`date_axis`, `bar`, `fill`, `legend_position`, `line_shape`,
`marker_style`, and in phase 4 `log_axis`, `histogram`, `colorscale`,
`colorbar`, `box` and `margin_title`. Thirteen are approved for `auto`
(phase 4, D12); `line_shape` and `margin_title` are not. `Tag` is `#[non_exhaustive]`, `Tag::ALL` is a slice, and a
`TagSet` holds up to 64 tags. The gate sets a tag when it admits an attribute that needs
it; report lines list them (`features`), and `PLOTKILN_NATIVE_DENY` refuses
figures that carry the named tags on every route. `margin_title` covers a non-zero `margin.pad` and the figure title's automargin (phase 4, D10). `auto` draws a figure
natively only when every one of its tags is in `router::AUTO_NATIVE_TAGS`,
the tags `bench/approve.py` approved (see Routing).

### Pipeline

| Stage | Files | What it does |
|---|---|---|
| Defaults and gate | `native/defaults/` (`mod.rs`, `layout.rs`, `axis.rs`, `legend.rs`, `trace.rs`, `scatter.rs`, `bar.rs`, `histogram.rs`, `boxes.rs`, `grouping.rs`), `schema.rs`, `coerce.rs`, `color.rs`, `tags.rs` | plotly.js's `supplyDefaults`: every attribute is coerced against the plotly.js schema with template rules (`coerce.rs`). The same pass is the gate: an attribute the user set that is not coerced, or a value the native route does not draw, refuses the figure with a stable reason (`reason.rs`) and the attribute path. `trace.rs` is the dispatcher (`supplyDataDefaults`, `supplyTraceDefaults`) that hands each trace to its module's file, and the crossTraceDefaults stage, which runs each visible module in `_modules` order after the layout module defaults; `grouping.rs` is the one alignment-group registry (`grouping_defaults.js`) every grouping module uses. Axis autotype and category collection read each trace through `TraceOut::autotype_sample` and `TraceOut::coords`, where a module with other position sources (box names, `x0`/`y0`) adds its case. Output: `model::FullFigure`. |
| Calc | `calc.rs`, `scatter.rs`, `bar.rs`, `histogram.rs`, `boxes.rs`, `convert.rs`, `dates.rs`, `autorange.rs` | plotly.js's `doCalcdata`: each trace's calc in data order (data to numbers through the axis's `d2c`, so dates and categories convert as plotly.js does), then each module's cross-trace calc in `_modules` order (bar groups and stacks, box widths and offsets, scatter stack groups), then axis extremes. `calc::CalcState` is what the modules share: each axis's `_minDtick` (accumulated in module order, `Axes.minDtick`), the colour axes, and box and violin counts. `autorange.rs` holds the full `findExtremes` (one-sided and array pads, `vpadLinearized`, the log filter, `tozero` on linear axes only), and every module's extremes go through it. |
| Layout loop | `plot.rs`, `margins.rs`, `axes.rs`, `ticks.rs`, `numfmt.rs`, `legend.rs`, `text.rs` | The `_doPlot` loop: autorange, ticks and tick labels, legend size, then the margin solver (`autoMargin` / `doAutoMargin`) pushes margins until they settle, as plotly.js does; since phase 4 it applies `margin.pad` (`_size.p`) and the figure title's automargin, a push for `yref: 'paper'` and a reserved margin (`_reservedMargin`) for `yref: 'container'`, which the axis titles' paper box also uses. Margin pushers, the legend and the trace layers get a `plot::PlotCtx` (figure, calc data, `CalcState`, text measurer) and the axis layouts `drawAxes` left. Text is measured with the same fonts as the PNG (`fonts.rs`). |
| Draw tree | `draw.rs`, `plot.rs`, `axes.rs`, `scatter.rs`, `bar.rs`, `boxes.rs`, `symbols.rs`, `legend.rs`, `rich.rs`, `components/` | A small tree of groups, paths and text in plotly.js's SVG structure and class names; `Document.defs` holds clip paths and linear gradients. `rich.rs` is the port of `svg_text_utils.js` used by the gate and by every text the native route draws. `components/` holds plotly.js's shared components: `colorscale.rs` (colour scale calc and the point colours) and `colorbar.rs` (the colour bar draw). |
| SVG writer | `svg.rs` | The only place that writes SVG text. Escapes text and font names. `write` moves the fill and stroke that every point of a trace repeats onto its `g.points` group (same pixels, about a third less text); `write_plotly_text` writes every style in full, as plotly.js does, for the tests (phase 3, D12). |
| Numbers | `jsnum.rs`, `geom.rs`, `ticks.rs` | JavaScript number behaviour reproduced: `Number.prototype.toString`, V8's `Math.log`, `Math.exp` and `Math.pow` (fdlibm ports as V8 runs them, checked bit for bit against a Node 22 table from `tools/fdlibm_values.mjs`), `toFixed`, `toPrecision`, so ticks and labels match to the digit. `geom::AxisGeom` is the axis scale (`setScale`, `c2l`/`l2c`/`c2p` with the log clip), built from a domain and an optional free position; `ticks::Dtick` is the dtick in all its forms (number, months, log `L<f>`/`D1`/`D2`), and each `Tick` carries its text, font size and offset. |

**Log axes (phase 4, D3).** A log axis holds its range in log units
(`geom::AxisGeom`, `c2l` = `toLog`). `defaults/axis.rs` admits `type: log`
under the `log_axis` tag (plotly.js's autotype never gives log, so only an
explicit type does), coerces `minorloglabels`, cleans a log `dtick` (a
number of decades, or the canonical strings `D1`, `D2`, `L<f>`; other
spellings are refused) and refuses what is not ported on log axes:
`minallowed`/`maxallowed`, partial autorange and `autorangeoptions`,
`stackgroup` on a log size axis and bars whose position axis is log.
`ticks.rs` ports the log parts of `autoTicks`, `tickFirst`,
`tickIncrement` and `calcTicks` (simple labels between decades);
`numfmt.rs` ports all of `formatLog` (every `exponentformat`, the power
form at 1.25 times the font size, minor digits at 0.75 with their `dx`/`dy`,
the `fakehover` branch, `minorloglabels`) and returns a
`numfmt::TickText` with each label's size and offset, which `axes.rs` uses
in measurement, overlap thinning, auto-angle (skipped for `D1`/`D2`) and
automargin. `jsnum::to_exponential` is V8's `toExponential`. Scatter
points (`LOG_CLIP_PLUS`/`LOG_CLIP_MINUS`), fill-to-zero ends and bar
bases go through `c2p(v, true)`, the clip mode for non-positive values;
histograms and boxes use the same calls. Log tick values, dticks and
labels are checked bit for bit against plotly.js in V8 (log cases in
`tools/tick_goldens.mjs`); the QuickJS goldens differ from V8 in the last
bits of `log`/`pow`, which the axes tests allow (4 ulp, finding P2) and
which `native_diff.py`'s pixel tolerances absorb.

**Histograms (phase 4, D1).** `defaults/histogram.rs` ports
histogram/defaults.js (the `len` trap, `histfunc` only with an aggregation
array, style through the bar style defaults) and, in the crossTraceDefaults
stage, `cross_trace_defaults.js`: bin groups (shared unless overlay, by
`alignmentgroup` in group mode, a named `bingroup`, or one generated group
per trace) and the bin attributes, which `FullFigure::bin_groups` holds
(`_histogramBinOpts`). Bar layout defaults count histograms as bar-like
(`bargap` 0 for a histogram on a non-category axis). `histogram.rs` is the
calc: `calcAllAutoBins` and `autoBin` (linear, date with `M<n>` sizes and
the month and numeric edge shifts, category), `handleSingleValueOverlays`,
per-trace start/end reconciliation, binning with `findBin`, every
`histfunc` and `histnorm`, `cumulative` and the end-bin trim. It keeps
plotly.js's order-dependent traps (calc runs in `data` order with the
group state between traces; cumulative is read from the group's last
trace). The result is bar calcdata (`p`, `s`, `b`, and `width1` for a
single bin, which the bar sieve reads), so cross-trace calc, autorange and
drawing are the bar module's; histograms differ in drawing only in leaving
zero-height bars blank (`shouldDisplayZeros`). Auto bin sizes go through
V8's `Math.pow` (`jsnum`), so a figure like `hist_tiny` has bin sizes one
ulp from the QuickJS goldens (listed in the axes test's `KNOWN`).

**Box traces (phase 4, D2).** `defaults/boxes.rs` ports box/defaults.js
(`handleSampleDefaults` for sample data, `handlePointsDefaults`, the line
colour taken unvalidated from `marker.color`), layout_defaults.js
(`boxmode`, `boxgap`, `boxgroupgap`, coerced when any box trace is there,
hidden ones included) and, in the crossTraceDefaults stage, the alignment
groups of `boxmode: 'group'` through `grouping.rs`, shared with bars. The
axis autotype reads a box without a position array as plotly.js's
`isBoxWithoutPositionCoords` does (each box trace's first position or its
name). Once the axis types are known, `boxes::positions` settles calc.js
`getPosArrays` for a box without a position array (`x0`, the name where
the axis reads it, else the box count) and writes the one position into
the position column, so the category and column checks see what calc
will. `boxes.rs` holds the rest: calc (positions binned with `findBin`
around `distinctVals`, the three quartile methods, fences, outlier
bounds, notches, mean and `sd`, the points `pts2`; `fullLayout._numBoxes`
in `CalcState`), cross-trace calc (`setPositionOffset` for each
orientation: group and overlay widths, `width`, `Axes.minDtick` on the
position axis, the position extremes with point pads, including
plotly.js's pixel pads that carry over from an earlier trace because
`var` is function scoped), the point positions (`plotPoints`: the
seeded `pseudoRandom` sequence per trace and the dynamic jitter, in data
units, found at the end of the calc stage), the drawing (`plotBoxAndWhiskers`
with notches, whisker caps and the median kept 1 px inside the box,
`plotBoxMean` with the `sd` diamond, BADNUM printed as `undefined` as
plotly.js's path strings do), style.js and the legend swatch of
`styleBoxes` (the square, or the marker of a strip chart). A box trace
with no sample still makes `boxlayer` (plotly.js removes only its group).
What is not ported is refused with `box_feature`.

**Colour scales and colour bars (phase 4, D4).** `defaults/colorscale.rs`
ports colorscale/defaults.js (`cauto`, `cmin`/`cmax`/`cmid`,
`autocolorscale`, named scales, `reversescale`, `showscale`, `coloraxis`)
and colorbar/defaults.js, and gates what is not ported (reason `colorbar`).
A scatter `marker.color` or `marker.line.color` and a bar `marker.color`
that is an array of numbers (and nulls) on a scale is kept as numbers
(`model::Scaled`, under the `colorscale` tag); the layout part coerces
`layout.colorscale` and each `layout.coloraxis*` a trace names, shared in
the order the traces first name them. In `plot::layout_figure`,
`components/colorscale.rs` runs colorscale/calc.js (`calc_figure`) and
turns each scaled array into the colours plotly.js draws (`resolve`:
`makeColorScaleFunc`, d3 linear interpolation in RGB with clamping,
`Color.defaultLine` for nulls and short arrays); the legend draws a bar on
a scale in the colour at the middle of the scale and a scatter marker on a
colour axis in black, as plotly.js does. `components/colorbar.rs` ports
colorbar/draw.js (`drawColorBar` with its mock axis, title placement, fill
gradient and outline, `positionCB` with the margin push); colour bars are
margin pushers drawn after the legend, under the `colorbar` tag. As
`Plotly.toImage` does, `plot::run` draws the colour bars once more after
the margins settle (the snapshot's redraw function), and a margin change
there replots. Histograms (D1) take a scale on `marker.color` through the
same bar style defaults; `resolve` colours the whole array, the drawn bins
take it by calcdata index after the end-bin trim (`mergeArray`), and an
array shorter than the drawn bins is refused, as colour strings are.

The two public entry points, `native::supply_defaults` and `native::render`,
catch panics. Under `auto`, a native failure makes the fallback draw the
figure (`native_bailed`); under `--route native` it is error kind `native`.

### Gate limits

The gate also refuses figures that would be slow or unsafe to draw, not
only unported features: text over 1,000 characters, more than 100,000
points in total, more than 20,000 points in stacked scatter traces plus
traces with per-point marker sizes (steps that are quadratic in plotly.js's
algorithm), XML-invalid characters, and font family names with `\`, `;` or
control characters. Category names go through the same text checks as
other text. The fallback still draws those (with its time limit).

Phase 4 (D9) adds limits counted before the work they bound, and a time
limit for what cannot be counted up front. Histograms may have at most
5,000 bins per trace (`histogram::MAX_HIST_BINS`) and 100,000 in all
histograms of the figure (`MAX_HIST_BINS_TOTAL`), counted from each
trace's start, end and size just before its binning loop (for month sizes,
every month the span touches); past either, calc refuses the figure with
`histogram_feature`. The total cannot be reached on the native route: a
bin weighs 2 in the drawn-element budget below, so the budget refuses a
figure at 50,000 drawn bins first (found in D12; kept as a second guard). Every trace counts
against one weighted drawn-element budget of 100,000
(`boxes::check_budget`, since the phase-4 review, R9: a scatter point 1,
a bar or histogram bin 2, a box 10, a box mean line 4, each drawn box
point 1), checked once calc has binned the samples; over it, calc
refuses the figure with `trace_feature`. The weights follow raster cost,
which is mostly area: at the budget, 10,000 notched boxes spanning the
plot take 0.86 s to PNG, 50,000 full-height bars 0.85 s and 100,000
scatter markers about 1.0 s (large markers are not weighted; see
KNOWN_ISSUES).

The phase-4 review adds caps with the gate code `work_limit` (constants
in `native/defaults/mod.rs`): at most 20 colour bars, a colour bar at
most 20,000 px long, 256 colour-scale stops, 1,000 `tickvals` or
`ticktext` on an axis or colour bar, checked in the defaults pass; and,
found once `calcTicks` has run, 1,001 ticks on an axis or a colour bar
(plotly.js's own cap on an axis up to 1,000 px) and 3,003 on the figure's
colour bars together. The worst cases measured at these caps take 0.4 to
0.6 s to PNG. A colour range or `cmid` that is not finite is refused
before layout (`unsupported_value`), and a box mean that overflows in
calc (`box_feature`).

The native deadline (`native/deadline.rs`) is 10 s from the gate to
raster, or the render's `--timeout` when that is shorter; the fallback
then gets what is left of `--timeout`. It is cooperative: the renderer
sets it for its thread (`native::render` sets the 10 s default when no
deadline is set), long loops check it through a `Ticker` (every 4,096
steps; the histogram binning loops, the box binning, quartile and jitter
loops, `calcTicks` and array ticks, colour-scale resolution) or directly
(each layout round, each colour-bar draw, each tick label measured), and
`Renderer::render` checks it again once the native SVG is written, before
raster. The library sets it with `Renderer::set_native_deadline`; the CLI
has no option for it, only `--timeout`, which can shorten it. On expiry
the native route stops with `Failure::Deadline`: `auto`
draws the figure with the fallback (`route_reason` `native_deadline`) and
`--route native` fails with error kind `native` and a message that starts
with `native_deadline`, which the report line also gives as
`route_reason`.

Where plotly.js itself throws, the native route throws too: `setScale`'s
"Something went wrong with axis scaling" (a non-finite `_m` or `_b`, or a
negative `_length`) is checked where plotly.js calls it (autorange, each
axis draw, each colour bar's axis) and ends the native route with
`Failure::PlotlyError`. Under `auto` the fallback then runs and fails with
plotly.js's own error (kind `plotly`); under `--route native` the render
fails with the same message and kind. `Failure` is `#[non_exhaustive]`.

### How it is tested

1. **Against plotly.js's internal numbers.** `plotkiln inspect` renders a
   figure with the fallback and dumps plotly.js's state: subplot
   rectangles, axis ranges, tick values and label positions, titles, the
   legend box, full traces. `tools/make_goldens.py` stores these as
   `.golden.json` beside each test figure; the library tests compare the
   native model with them field by field.
2. **At SVG anchors.** `bench/native_diff.py` compares native SVG with
   plotly.js's internal state at the plot rectangle, every tick label, the
   titles, the legend and the trace groups (tolerance 0.5 px), and since
   phase 3 the trace layers and every fill, line, bar and point path
   (0.01 px). Grid lines, zero lines and axis lines are compared with the
   fallback's own SVG (added in the phase-3 review, after a hidden bar
   trace drew grid lines plotly.js leaves out). Phase 2: 90/90 eligible
   figures identical at every anchor.
3. **In pixels.** `bench/native_pixels.py` renders both routes and compares
   PNGs with pixelmatch; with `--baselines` it also scores both against
   plotly.js's own baseline images. Phase 2: every eligible figure is
   pixel-identical to the fallback.

### Routing

`RouteRequest::Auto` runs the gate on every figure. A figure the gate
accepts is drawn natively (`auto_native`) when all of its feature tags are
in `router::AUTO_NATIVE_TAGS`; otherwise the fallback draws it and the
report says which tags are not approved (`auto_native_off`). A tag is
approved by the rule in `docs/plan/phase-03.md` (Decisions 1): every figure
carrying it matches plotly.js at every anchor, and on at least 10 figures
with reference pictures from two corpora the native route is as close to
the reference as the fallback. Phase 4 (D6 and its build review) made the
count stricter: a proxy `tmpl_X` and mock `X` are one source, at most 4 of
the 10 may come from the evidence set, which is never one of the two
corpora, and tags that always occur together (`colorscale`, `colorbar`)
are approved as a group. `bench/approve.py` applies the rule and
`bench/collect_approvals.sh` rebuilds its inputs. Since D12,
`AUTO_NATIVE_TAGS` holds 13 tags (`bench/results/phase4/approvals.md`). If the native route
refuses a figure after the gate, `auto` falls back (`native_bailed` or the
gate reason) and the report's `features` is null.
`PLOTKILN_ROUTE=fallback` (or `native`) fixes what `auto` means without
overriding an explicit `--route`.

### Fallback memory budget

A QuickJS engine that has drawn hundreds of figures holds more memory than
a new one. `plotkiln batch --engine-recycle-mb` (default 256) reads the
process's anonymous resident memory after each figure that did not go
native. Over budget per worker, the worker runs the engine's garbage
collector and `malloc_trim`; if that is not enough it drops the engine and
the next fallback figure loads a new one (about 180 ms). This bounds memory
between figures, not the peak inside one. Measured over the 963-figure
corpus in `bench/results/phase2/fallback-memory.md`.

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

Phase 2 added `RenderOptions::route` and `png_compression`, per-stage
`Timings`, `Decision::{requested, reason, detail, feature_set}`, and these
functions:

| Item | What it does |
|---|---|
| `Renderer::engine_created()` | Whether this renderer has a QuickJS engine (the engine is created lazily; a native render never creates one). |
| `Renderer::engine_heap()` | Bytes on the engine's heap, or `None` without an engine. Walks the heap, so it is not free. |
| `Renderer::collect_garbage()` | Runs the engine's garbage collector. |
| `Renderer::recycle_engine()` | Drops the engine; the next fallback render loads a new one. |
| `Renderer::inspect_fallback()` | plotly.js's internal state after a fallback render (what `plotkiln inspect` prints). |
| `native_eligibility(json, opts)` | Runs the gate only: the feature set, or `Error::NotEligible` with the reason. |
| `prepare(json)` | Now returns the prepared JSON and the trace types. |
| `native::{supply_defaults, render, NotEligible, Failure, NATIVE_TRACES, FEATURE_SETS, reason}` | The native route itself. The other `native::` submodules are public for tests and tools only and may change. |

Phase 4 made `native::Tag` and
`native::Failure` `#[non_exhaustive]` (match them with a wildcard arm),
added the tags of its new modules, `Failure::Deadline` and
`Failure::PlotlyError`, the gate reasons `histogram_feature`,
`box_feature`, `colorbar` and `work_limit`, the router reasons
`native_deadline` and `plotly_throws`, `Renderer::set_native_deadline`, and
`histogram` and `box` in `NATIVE_TRACES`. `RenderOptions` and the CLI
flags did not change.

## Design rules that keep the two paths honest

1. The fallback is plotly.js itself. We never patch the bundle; anything
   plotly.js needs from a browser goes in the shims.
2. Every render records its route and why, so the share of figures drawn
   natively is measured, not guessed.
3. Native rendering of a trace type ships only when its pixel score on the
   corpus is at least as good as the fallback's.
4. Benchmarks compare against plotly.js's own committed baselines and run
   Kaleido on the same machine in the same run.
