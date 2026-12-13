# Phase 2 plan: the native lane, first slice

Status: reviewed, v2 (2026-12-13). Building.
v1 was reviewed by four agents (architecture, performance, fidelity, scope);
their 45 findings and what was decided about each are in
`docs/reviews/phase-02-plan.md`. This version replaces v1.

## Where phase 1 left us

From `bench/results/phase1-rerun` (details in `docs/BENCHMARKS.md`):

- The fallback renders 100% of the 963-figure corpus; 97.1% are within 1%
  of the baselines and 81.0% within 0.1% (Kaleido on this machine: 99.0%
  and 98.4%).
- Cold start, memory and size are far ahead of Kaleido; warm speed is not
  (median 72.5 ms against 117.8 ms, p90 207 against 175). Of our median,
  62.8 ms is plotly.js running in QuickJS. The speed goal can only come from
  the native lane.

## Goal

By the end of phase 2, a figure made of scatter traces on one pair of linear
axes, with the default look or plotly.py's default template, renders through
Rust alone when asked (`--route native`), and the benchmark says exactly
where it matches plotly.js and where it does not. `auto` routing does not
send anything to native this phase; that decision is made in phase 3 from the
phase-2 numbers.

The work is mostly shared machinery that bar, histogram, box, pie and
heatmap reuse in phases 3 to 8: defaults with templates, the margin and
autorange loop, ticks, number formatting, text, legend, a draw tree and its
SVG writer.

## How big the first slice really is

Counted by the scope reviewer on the 963 mocks: 146 are scatter-only on one
linear x/y pair; 71 of those use no feature excluded below (fills, text
mode, error bars, shapes, annotations, legend customisation); 27 pass a
strict reading of v1's supported list. The fallback already scores 71/71
within 1% and 66/71 within 0.1% on that set. Every plotly.py figure carries
a template that switches on axis automargin, so v1 would have given a 0%
native share on real figures. v2 therefore adds the margin solver and
template-aware defaults, and measures native share on a template proxy
corpus (D9).

## Pipeline

```
figure JSON (serde_json::Value, no re-serialisation on the native path)
  -> supply_defaults          coerce() with template lookup, ported *_defaults
       |  returns FullFigure or NotEligible(ReasonCode, path)   (this is the gate)
  -> calc                     per-trace calcdata, axis extremes (ppad)
  -> layout loop              solve margins -> autorange -> ticks -> labels
       |  repeat until margins are stable (plotly.js's cap), as doAutoMargin does
  -> draw tree                groups, paths, text with resolved fonts, clips
  -> svg writer               SVG text with plotly.js's anchors and classes
  -> output.rs                usvg parse -> resvg -> PNG | SVG | svg2pdf
```

Modules under `crates/plotkiln/src/native/`: `mod.rs` (entry,
`TraceModule` trait), `reason.rs`, `coerce.rs`, `schema.rs` (generated
static leaf defaults), `defaults/` (layout, axes, legend, scatter),
`color.rs`, `jsnum.rs`, `axes.rs` (`set_convert`, autorange, ticks),
`numfmt.rs`, `text.rs`, `margins.rs`, `legend.rs`, `scatter.rs`,
`draw.rs`, `svg.rs`. Each ported function names its plotly.js file and
function at commit `86000aab` in a doc comment, and each ported file starts
with the plotly.js MIT notice.

## Deliverables

| # | Deliverable | Must or should | Done when |
|---|---|---|---|
| D1 | Typed route control and a lazy engine | must | `RenderOptions.route: Route {Auto, Native, Fallback}`; CLI `--route`; env `PLOTKILN_ROUTE` as a kill switch; report fields `route_requested`, `route`, `route_reason` (stable code), `route_detail`, `feature_set`; new error kind `not_eligible` for `--route native` on an ineligible figure; in `auto`, a native failure retries on the fallback with reason `native_bailed`; QuickJS is created only when a figure takes the fallback (a test proves a native render never builds the engine; `engine_load_ms` is null); `cargo build --no-default-features` compiles and runs native |
| D2 | Defaults with templates, and the gate inside them | must | Ports of `lib/coerce.js` `coerce` (template lookup, invalid value falls back to template then default), `plot_template.js` `traceTemplater` and `newContainer`, `plots.js` `supplyDefaults` order, `cleanLayout` aliases; hand-ported `scatter/defaults.js`, `marker_defaults.js`, `line_defaults.js`, `axis_defaults.js`, `line_grid_defaults.js`, `tick_*_defaults.js`, `range_defaults.js`, `type_defaults.js` with `axis_autotype.js`, `legend/defaults.js`, `layout_attributes` globals. Every user key consumed is recorded; a user key not consumed and not on an audited ignore list gives `unsupported_key`, a resolved value outside the supported set gives `unsupported_value`. Template keys are read only when coerced, so unused template sections do not block |
| D3 | Static leaf defaults generated from the schema | must | `tools/gen_schema.py` writes `native/schema.rs` (valType, `dflt`, enum values, min/max) from the pinned `plot-schema.json`; a test fails when stale. Computed defaults stay in D2's hand ports |
| D4 | Axes, ticks and number formatting | must | `set_convert` for linear axes behind an axis-type enum (date, log, category become later cases); `scatter/calc.js` axis expansion (`calcMarkerSize`, ppad = max(size/1.6, 3)); `autorange.js` `getAutoRange` with padding, rangemode, reversed; `prepTicks`/`autoTicks`/`tickFirst`/`calcTicks` for linear; `tickText`/`numFormat` with exponentformat, showexponent, separatethousands, U+2212 minus, `separators`; `fixLabelOverlaps` auto-angle for x; `jsnum.rs` helpers that reproduce JavaScript `Math.round`, `toFixed`, `String(number)` and `log(x)/LN10`. `tickformat` is a gate reason this phase |
| D5 | Margins | must | `margins.rs` ports `Plots.autoMargin` / `doAutoMargin` (push sources, pairwise solve, rounding, overflow revert, iteration cap); legend is a push source; axis automargin (tick labels and titles) is a push source as a should-have, otherwise `automargin_would_push` is a gate reason when it would change a margin |
| D6 | Scatter | must | modes lines, markers, lines+markers, none (default mode from point count); marker size (scalar and array via `makeBubbleSizeFn`), scalar colour, opacity, `circle` symbol; line colour, width, dash (scaled by max(width, 3)), linear shape, `connectgaps`, simplification as `line_points.js`; trace opacity as group opacity; `visible` incl. `legendonly`; colorway cycling as `supplyDataDefaults` counts; clip to the plot area |
| D7 | Layout and text | must | paper and plot backgrounds, axis lines, grid and zeroline with plotly.js's rules and layer order, ticks, tick labels, axis titles and standoff, figure title, fonts; the default look and plotly.py's `plotly` template look; text positioned with the same constants (MID_SHIFT, CAP_SHIFT, LINE_SPACING) and the same `fonts.rs` measurement as the shim; plain text only (any `<`, `&`, `$` or `%{` in shown text is a gate reason) |
| D8 | Legend | must | vertical legend at the default place, `traceorder` normal and grouped (plotly.express sets `legendgroup`), `tracegroupgap`, legend title as a should-have, swatches with plotly.js's clamps, item metrics from `legend/constants.js` and `style.js` |
| D9 | Ground truth and comparison | must | `__plotkiln_inspect` in `entry.js` dumps plotly.js internals after a fallback render (`_size`, per-axis range, dtick, tick0, tick values and labels, tick angle, legend box); `tools/make_goldens.py` writes them as JSON fixtures for unit tests; `bench/native_diff.py` compares native with fallback on every eligible figure: exact tick values and labels, plot rectangle and legend box within 0.5 px, pixel scores against the fallback and the baseline |
| D10 | Benchmark for native | must | Per-stage times in the report (`prepare`, `defaults`, `layout`, `svg_write`, `svg_parse`, `raster`, `png`); native rows for warm and cold at 700x500 scale 1; separate rows for scale 2 and for 150 / 1k / 5k / 20k markers; PNG bytes beside time; counts as k/n, not only percentages; gate reason histogram on the mocks and on the proxy corpus |
| D11 | Template proxy corpus | must | `bench/corpus/make_proxy.py` writes, with no pandas and no network: the eligible mocks with plotly.py's default template applied, and about 30 hand-built figures in the shape plotly.express produces (legend groups, `bdata` arrays, hovertemplates, legend titles); native share is reported on it |
| D12 | PNG compression option | should | `--png-compression fast\|balanced\|high`, default unchanged this phase (balanced); the benchmark reports both, and the default is decided with the numbers |
| D13 | Fallback memory over long runs | should | per-50-figure PSS series for one worker over the corpus; engine recycling at a PSS threshold (default 256 MB, option to change), after trying `malloc_trim`; the native batch over the corpus three times must stay within 10% |
| D14 | Docs | must | ARCHITECTURE native section, CLI spec and both schemas (new fields and error kind), KNOWN_ISSUES, STATUS, CHANGELOG, THIRD_PARTY (ported plotly.js code), review log, site rebuilt |

## Decisions

1. **Port, do not imitate.** Numbers and rules come from plotly.js source at
   the pinned commit, cited per function. JavaScript number behaviour is
   reproduced, not approximated (`jsnum.rs`).
2. **The gate is the defaults pass.** One registry of supported attributes
   drives both; a key is supported only when it is coerced. Unknown user
   keys fail; unused template keys do not.
3. **Ground truth is plotly.js's own internal state**, dumped from our
   fallback, compared as numbers; SVG is compared only at a few anchors
   (tick text, plot clip rect, trace groups, legend). The baseline and
   Kaleido comparisons stay, because they catch errors the fallback and
   native share (fonts, text measurement).
4. **SVG text out, through a draw tree.** Trace modules emit a small draw
   tree; only `svg.rs` serialises. Parse costs about 0.5 ms on typical
   figures (measured); a direct usvg backend is added when figures with more
   than about 1k markers become common.
5. **`auto` stays on the fallback all phase.** Phase 3 turns on native for a
   feature set only when, on that set, native has zero tick, label, plot
   rectangle or legend mismatches against plotly.js internals and a pixel
   score against the baselines at least equal to the fallback's (both
   shares, counted k/n).
6. **No new runtime dependencies.** No pandas this phase.

## Gate reasons (stable codes; `route_detail` carries the path)

`trace_type`, `subplot`, `axis_type`, `unsupported_key`, `unsupported_value`,
`axis_range_explicit`, `axis_autorange_mode`, `axis_constraint`
(constrain, scaleanchor, matches), `axis_domain`, `axis_position` (side,
anchor, position, overlaying, mirror), `axis_extra` (rangeslider,
rangebreaks, minor, tickson, griddash, labelalias, layer), `tick_label_style`
(position, overflow, step, index, shift, standoff), `tickformat`,
`margin_option` (pad, autoexpand false), `automargin_would_push`,
`legend_layout` (orientation, position, anchors, entrywidth, itemsizing,
group titles, second legend, taller than the plot), `rich_text`,
`font_feature` (variant, shadow, textcase, weight other than normal and
bold), `trace_feature` (fill, stackgroup, error bars, text mode,
non-linear shape, simplify false, backoff, marker line, gradient, angle,
standoff, colour arrays, colour scales, symbols other than circle,
`cliponaxis` false, zorder, selectedpoints, maxdisplayed, periods,
calendars), `scattermode`, `autotypenumbers`, `separators`, `no_visible_data`.
Harmless and ignored: hover attributes, `uirevision`, `ids`, `uid`, `meta`
when not referenced, `config`, `frames`.

## Work order

1. D1 and D2 with D3: route control, lazy engine, defaults and gate. Run the
   gate over the mocks and the proxy corpus and record the reason counts.
   **Checkpoint:** if a should-have (legend title, colour arrays) decides
   more eligibility than a must-have, swap them and note it here.
2. D9's inspect function and goldens, so every later step is tested against
   plotly.js numbers.
3. D4 (axes, ticks, formatting) and D5 (margins).
4. D7, D6, D8 (layout, scatter, legend) through the draw tree and writer.
5. D10 and D11 (benchmark and proxy corpus), then D12 and D13.
6. Review by separate agents (Rust native code, numerical parity with
   plotly.js, benchmark changes); fix; rerun the benchmark; D14; commit and
   push.

## Exit criteria

- `--route native` renders every gate-eligible figure in the mocks and the
  proxy corpus without error; counts reported as k/n.
- On those figures, tick values, labels, plot rectangle and legend box are
  compared with plotly.js internals; mismatches are listed by figure
  [target: none]. Pixel scores against the fallback and the baselines are
  reported [floor: native within 1% of the baseline on at least 90% of
  eligible figures].
- Native warm median at 700x500, scale 1, up to 1k points [target: under
  10 ms including PNG at the default compression], cold [target: under
  25 ms], each the median of at least 5 runs; scale 2 and the point series
  shown separately.
- A native render never creates the QuickJS engine; `--no-default-features`
  builds.
- Native batch memory over the corpus three times stays within 10%.
- fmt, clippy and tests pass; review findings fixed or recorded.

## The phase-5 rule, written so it can be measured

On this machine, on the native-eligible set: native warm median at most
10 ms including PNG; Kaleido warm on the same set as the same-machine
comparison; plotly-print compared on its published 50 to 140 ms unless the
owner agrees to install it (to be asked by phase 4); native within 1% of the
baselines on at least the fallback's share; and a coverage floor, native
share on the proxy corpus [target: at least 40% by phase 5].

## Moved to phase 3 or later

Bar (phase 3, on the same base), the d3-format subset and `tickformat`, the
realistic corpus from plotly.express with pandas and Kaleido references,
full SVG structure parity, turning on `auto`, the text-accuracy study and
profiling the slowest fallback figures, a direct usvg backend, a shared
CJK and emoji font index for cold starts.

## Outcome (recorded when the phase closed)

Built as planned; the deliverable-by-deliverable record and the exit
criteria are in [STATUS.md](STATUS.md#phase-2-2026-12-13), the numbers in
[Benchmarks](../BENCHMARKS.md#native-route-phase-2) and the build review in
[phase-02 review](../reviews/phase-02.md).

### Public API added this phase

Recorded here because the plan did not name every item (review R13):

- `RenderOptions::route`, `RenderOptions::png_compression`;
  `RouteRequest`, `PngCompression`, `router::reason`,
  `router::AUTO_NATIVE_FEATURE_SETS`, `router::ENV_ROUTE`.
- `Decision::{requested, reason, detail, feature_set}`; `Timings` stage
  fields.
- `Renderer::engine_created`, `engine_heap`, `collect_garbage`,
  `recycle_engine`, `inspect_fallback`.
- `native_eligibility(json, opts)`; `prepare` now returns the trace types
  too.
- `Error::NotEligible { reason, detail }` (kind `not_eligible`) and
  `Error::Native` (kind `native`).
- `native::{supply_defaults, render, NotEligible, Failure, NATIVE_TRACES,
  FEATURE_SETS, reason}`. Other `native::` modules are public for tests and
  tools only.

### Decisions taken with the numbers

- **D12:** `balanced` stays the default PNG compression. `fast` saves about
  2.5 ms a figure but the files are about 80% larger; `high` is about 4 ms
  slower and no smaller.
- **D13:** the fallback memory budget is on by default at 256 MB per
  worker. It costs no measurable time; over the 963-figure corpus it ends a
  run at 165 MB instead of 345 MB, though a single heavy figure can still
  peak above it.
- **Phase 3 starts from coverage.** The proxy share is 47/224 (21%) against
  the 40% target for phase 5; the refusal counts (scatter features 65,
  axis types 28, rich text 20, legend layouts 20, explicit ranges 17) set
  the order.
