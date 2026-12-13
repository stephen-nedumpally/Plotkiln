# Phase 3 plan: native coverage on real figures, and bar

Status: reviewed, v2 (2026-12-13). Building.
v1 was reviewed by four agents (architecture, parity, scope, performance);
their 46 findings and what was decided about each are in
[`docs/reviews/phase-03-plan.md`](../reviews/phase-03-plan.md). This version
replaces v1. Finding numbers (A1, P3, S5, F1 ...) refer to that page.

## Where phase 2 left us

From `bench/results/phase2` (details in `docs/BENCHMARKS.md`):

- The native route draws scatter traces on one pair of linear axes. On the
  90 figures the gate accepts it matches plotly.js internals exactly
  (6,594 ticks, every plot rectangle and legend box) and is pixel-identical
  to the fallback on all of them.
- Speed: warm median 8.88 ms on the proxy corpus up to 1k points
  (26/43 under 10 ms); 7.37 ms against the fallback's 50.52 ms and
  Kaleido's 99.98 ms on the same set.
- Coverage is the problem. The proxy share is 47/224 (21%) and `auto`
  still sends every figure to the fallback.

Refusals on the proxy corpus (224 figures, first reason only):

| Reason | Count | What it is, by path |
|---|---|---|
| `trace_feature` | 65 | marker colour arrays 16 (14 need a colour bar), error bars 9, text mode 9, fill 9, symbols 11, line shapes 6, other 5 |
| `axis_type` | 28 | date and category data or `type` |
| `rich_text` | 20 | `<br>` and tags in titles (16 are the figure title) |
| `legend_layout` | 20 | horizontal 10, position 6, other 4 |
| `axis_range_explicit` | 17 | `layout.xaxis.range` |
| others | 27 | font variants, automargin titles, side, pad, scattermode, annotations |

Facts that shape this phase:

1. **The proxy corpus is mostly plotly.js test mocks** (188 of 224), so it
   over-counts rare features. Only 36 figures are shaped like plotly.express
   output, and 31 of them already go native. Real use is not measured.
2. **Real figures are not only scatter.** `px.bar` and `px.line` with dates
   are among the most common calls. px also switches scatter and line to
   `scattergl` above 1,000 points (S3), which neither route draws.
3. **plotly.express runs offline here** with no install: plotly.py 6.6.0
   and narwhals in `bench/.venv`, with the system pandas 3.0.5 on
   `PYTHONPATH` (S10).
4. **The phase-2 plan review adopted a trace-module structure and an axis
   type that were not built** (A1). Scatter is wired into the model,
   `plot.rs` and the legend. That has to change before bar or dates.
5. A reviewer's upper bound (S1): everything in v1 adds at most 74 proxy
   figures (to 54%). After this version's cuts the estimate is about 44%.

## Goal

By the end of phase 3:

- `auto` sends figures to native for the first time, approved one feature
  tag at a time under a rule that can be measured.
- A realistic corpus built by plotly.express, with frozen weights, measures
  what share of real figures goes native.
- The native route covers explicit ranges, simple rich text (including tick
  labels), date and category axes, bar, the common scatter styles and paper
  placed legends, on a structure that takes more trace types.

## Deliverables

| # | Deliverable | Must or should | Done when |
|---|---|---|---|
| D0 | Trace and axis structure (A1, A2, A7) | must | Closed `enum Trace { Scatter, Bar }` with exhaustive matches; calc as its own stage; pipeline order calc, cross-trace calc in module order, category sort and recalc, then extremes, then the layout loop; trace layers in plotly.js `traceLayerClasses` order. The model keeps raw x/y columns and `AxisType` lives on `model::Axis`. Move-only split of `axes.rs` into `convert.rs` (setConvert per type), `dates.rs` and a type-dispatched `ticks.rs`; drawing consumes ticks with rich labels. Exit: SVG byte-identical on the 90 phase-2 native figures, kept as a committed hash test, and the 498 tick goldens unchanged |
| D1 | Feature tags and `auto` (A4, A8, A9, A11, S4) | must | Every admission goes through one gate call that checks and records a `Tag` (enum, stable names, public `native::TAGS`). Tests: with no tags allowed the gate accepts phase 2's set exactly; each golden lists its expected tags; disallowing a tag refuses every figure carrying it. Report field `features` (required, array or null); `feature_set` kept and deprecated. `router::AUTO_NATIVE_TAGS`; `auto` routes native only when every tag of the figure is approved, otherwise reason `auto_native_off` with the unapproved tags in `route_detail`. The base (no tags) is approved from the phase-2 evidence at the start. `PLOTKILN_NATIVE_DENY=<tags>` as a should-have |
| D2 | Realistic corpus (S2, S3, S9, S10, S11) | must | `bench/corpus/make_px.py`, run with `bench/.venv/bin/python` and the system pandas on `PYTHONPATH`, builds about 200 figures from px's bundled datasets with real row counts and default `render_mode`. Weights committed before any phase-3 feature lands: scatter 50, line 40 (24 with dates), bar 50, histogram 20, box/violin/strip 10, pie 8, area 6, heatmap/imshow 6, other 10; across them about 10% facets, 30% non-default templates, 50% titles, 15% horizontal legends, 10% explicit ranges, 10% rich-text titles; about 20% written with go.Figure or make_subplots. Kaleido PNG and SVG references per figure, regenerated by one command. The phase-2 gate's share is measured on it before any phase-3 feature lands. Changes to the corpus after that go through review |
| D3 | Rich text (A3, A6, P6) | must | One parser, a port of `svg_text_utils.js` SPLIT_TAGS/ONE_TAG handling, shared by gate and drawing: `<br>`, `<b>`, `<i>`, `<em>`, `<sup>`, `<sub>`, `<span style>` (colour, weight, style, size, family as plotly.js allows), the 8 named entities and numeric ones, newlines to spaces, unmatched closers ignored, `<br/>` literal. Measurement ports the shim's `layoutText`/`textBox`. Covers titles, axis titles, tick labels (positionLabels, fixLabelOverlaps maxLines, tick angles, title depth), legend text and trace names. `<a>`, `<s>`, `<u>` and MathJax stay gated. Golden fixtures for each margin source multi-line text moves |
| D4 | Explicit ranges (A10) | must | `range` with both ends, one end null, reversed; `autorange: reversed`, `min`/`max`, `minallowed`/`maxallowed`; per axis type through `r2l`; `fixedrange` read and ignored as interaction-only |
| D5 | Category axes (P5) | must | setConvert for categories, autotype with `autotypenumbers` and bar orientation, `categoryorder` `trace`, `category ascending/descending` (JavaScript default sort), `array`; `1` and `"1"` one category; category ticks and thinning with `bigFont`; null categories as plotly.js. By-value orders and `multicategory` gated. A fixture for each trap |
| D6 | Date axes (P3, P4) | must | Ports of `lib/dates.js` (`dateTime2ms` with the regex as written, `ms2DateTime`, `dateTick0`, `formatDate`, `modDateFormat`, `formatTime`), date autotype, date `autoTicks`/`tickIncrement`/`M<n>` steps, Sunday `tick0` for day steps, `autoTickRound`, head suppression and two-line labels, the d3-time-format subset the default labels use, and date `tickformat` with that subset. The shim runs with the time zone pinned to UTC. Gated: world calendars, `rangebreaks`, `rangeslider`, `rangeselector`, period labels, two-digit years, numeric ms on date axes, `config.locale` |
| D7 | Bar (P1, P2, A5, A7) | must | Second trace module: ports of `bar/defaults.js`, `bar/calc.js`, `bar/cross_trace_calc.js` (`setGroupPositions` for group, overlay, stack, relative; `bargap`, `bargroupgap`; `alignmentgroup`/`offsetgroup` via `setOffsetAndWidth`; `minDtick`/`_forceTick0`), `bar/plot.js` paths without `fixpx` rounding (exports are static plots), `bar/style.js`; vertical and horizontal on linear, category and date axes; marker colour arrays, `marker.line`; bar layout defaults before legend defaults (reversed `traceorder` for stacks). Accepted: `textposition` with no text, empty `marker.pattern.shape`. Gated: text, `cornerradius` other than 0, `barnorm`, `base`, array `offset`/`width`. `barmode`, `bargap`, `bargroupgap`, `calendar` and `uniformtext` leave the ignore list and are coerced |
| D8 | Scatter styles, trimmed (P8, P10, S6) | must | All symbols from `drawing/symbol_defs.js` with `-open`, `-dot`, `-open-dot`, numeric and string forms (goldens generated from plotly.js path strings); per-point `marker.color`, `size`, `opacity`, `marker.line.color/width` arrays of plain colours (short arrays and colour scales gated); `fill` (`tozero*`, `tonext*`, `toself`) and `stackgroup` with fillcolor defaults and their autorange effect; `line.shape` `hv`, `vh`, `hvh`, `vhv`, `spline` with rounded paths; legend swatches for arrays and fills as `legend/style.js` |
| D9 | Legend placement, paper refs (P7) | must | `orientation: h` with wrapping solved inside the margin loop, title side left for horizontal, `x`, `y`, `xanchor`, `yanchor` in paper coordinates, `valign`, `itemwidth`, `entrywidth`, `bgcolor`, `bordercolor`, `borderwidth`; fixtures at the wrap thresholds |
| D10 | Ground truth for the new parts (A12, P1, P4, P8, P9, P11) | must | `__plotkiln_inspect` adds: layer order and resolved `traceorder`; per-axis categories; date `dtick`, `tick0`, `_tickround`, string range, `_rl`, `_tmin/_tmax`; `trace._extremes`; bar calcdata unrounded (`p, s, b, p0, p1, s0, s1, w, isBlank`) and `t.barwidth/poffset/bardelta`; marker calcdata fields; drawn `d` of bars, fills, lines and points. `native_diff.py` compares geometry to 0.01 px or as exact path strings, text anchors to 0.5 px, and reads anchors from Kaleido's SVG on the realistic corpus to report native-against-Chrome text deltas and slack at wrap and overlap decisions (flagged under 2 px) |
| D11 | Benchmark and parity (F1, F4, F7 to F10, S11) | must | `bench/results/phase3`: per corpus and per call type and tag, eligible, approved and auto-routed as k/n; native_diff on every native figure; pixel shares against baselines and Kaleido references for both routes; speed on the realistic corpus, median and p90 per tag; fixed synthetic rows (markers 200 and 1000, bars 20 and 100 with and without outline, fill, spline and dates at 1000, each marker style at 1000, a control row) with stage medians, stored as the phase-3 baseline with a 15% regression flag; `fast` compression per tag; `auto` batch rows at `--jobs 1` and `--jobs 4` with figures/s, peak PSS and engine loads |
| D12 | SVG writer savings (F5, F6) | should | Shared fill, stroke and stroke width on the parent group for markers and bars, no empty per-bar groups, fewer allocations in `svg.rs`; output pixel-identical to the fallback and anchors unchanged |
| D13 | Docs | must | Build review log, ARCHITECTURE (structure, tags, bar, axes, rich text), CLI spec and both schemas, KNOWN_ISSUES, BENCHMARKS, STATUS (including A1's gap), CHANGELOG (including the narrowed `axis_type` and `rich_text`), THIRD_PARTY, site rebuilt |

## Decisions

1. **`auto` is approved by tag** and evidence only counts from figures whose
   other tags are approved (A9, S4). A tag is approved when, on every figure
   carrying it, there are zero anchor and geometry mismatches against
   plotly.js internals; native's within-0.1% and within-1% shares against
   references (baselines for mocks, Kaleido for the realistic corpus) are
   each at least the fallback's, counted k/n; there are at least 10 such
   figures from at least two corpora; and for tags that move text (rich
   text, horizontal legend) the native-against-Chrome anchor deltas are
   reported. Approved tags get committed SVG hashes in `cargo test`.
2. **The realistic corpus is the main coverage measure**; its weights are
   frozen before any phase-3 feature lands. The proxy stays as a regression set.
3. **No installs.** pandas is used from the system install through
   `PYTHONPATH` for corpus generation only; nothing enters the crates or the
   shipped package (S10, AGENTS rule 9).
4. **Port, do not imitate**, as in phase 2, including plotly.js's text
   quirks (newlines become spaces, `<br/>` is literal).
5. **Structure first.** D0 lands with no change in output before any
   feature, so every later diff is a feature diff.
6. **Geometry is compared exactly** (0.01 px or path strings); 0.5 px only
   for text anchors (P11).
7. **scattergl counts as unsupported by both routes** this phase; whether to
   draw it as scatter is decided in phase 4 with Kaleido evidence (S3).

## Gate reason changes

New codes: `bar_feature` (text, cornerradius, barnorm, base, array
offset/width), `date_feature` (calendars, rangebreaks, rangeslider,
rangeselector, period labels, two-digit years, numeric ms, locale),
`category_feature` (multicategory, by-value orders), `colorbar` (a numeric
colour array that would draw a colour bar). Narrowed: `axis_type` (log and
other unported types), `rich_text` (links, MathJax, `<s>`, `<u>`, unknown
tags). Other codes keep their meaning.

## Public API changes (AGENTS rule 8)

- `RenderOptions` unchanged; report line gains `features`; `info` gains
  `native_tags` and `auto_native_tags`.
- `native::Tag`, `native::TAGS`, `router::AUTO_NATIVE_TAGS`,
  `router::ENV_NATIVE_DENY`; `native_features(json, opts)` beside
  `native_eligibility` (kept).
- `native::FEATURE_SETS` and `router::AUTO_NATIVE_FEATURE_SETS` kept and
  documented as deprecated.

## Work order

1. D0 (structure, byte-identical), then D1 (tags, `auto` for the base).
2. D2 corpus and Kaleido references; freeze the weights; measure the
   phase-2 gate on it.
3. D10 inspect extensions and goldens.
4. D3 rich text, D4 ranges, D5 categories, D6 dates.
5. D7 bar, then D8 scatter styles, then D9 legend.
6. D12 if time allows; D11 benchmark; approve tags that pass.
7. Build review by separate agents (Rust native code, parity, benchmark);
   fix; rerun; D13; commit and push.

## Exit criteria

- `--route native` renders every gate-eligible figure in the mocks, the
  proxy and the realistic corpus without error; counts k/n.
- On every native figure, anchors and geometry match plotly.js internals
  [target: none mismatched]; pixel shares reported for both routes.
- The 90 phase-2 figures render byte-identically after D0.
- Proxy eligible share [target: at least 40%]; realistic auto-routed share
  [target: at least 35%], with the phase-2 share on the frozen corpus shown
  beside it.
- `auto` sends only figures whose tags are all approved, measured on both
  corpora.
- Native warm median and p90 on the realistic corpus per tag [target:
  median under 10 ms]; synthetic rows stored as the phase-3 baseline.
- fmt, clippy and tests pass; review findings fixed or recorded.

## Phase-5 targets, restated

Native share at least 50% on the proxy and at least 50% auto-routed on the
realistic corpus (S1, S9); speed, Kaleido and plotly-print as in phase 2.

## Moved to phase 4 or later

Phase 4: scatter text mode with bar text, error bars, numeric `tickformat`
(d3-format), legend group titles and container-placed legends, histogram
and box, colour scales and colour bars, log axes, the scattergl decision,
and asking the owner about installing plotly-print. Phase 5: facets and
subplots, pie. Later: annotations and shapes, heatmap, the text-accuracy
study beyond D10's anchor deltas, profiling the slowest fallback figures, a
direct usvg backend, a shared CJK and emoji font index.
