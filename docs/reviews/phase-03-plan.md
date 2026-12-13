# Phase 3 plan review

Draft v1 of [the phase-3 plan](../plan/phase-03.md) was reviewed on
2026-12-13 by four agents, each working alone, from one angle. They read
the plan, the native code and the plotly.js source at commit `86000aab`,
and ran measurements in `/tmp` only. Nothing in the repository was changed
by the reviewers. This page lists every finding and what was decided; the
plan was rewritten as v2 with these decisions.

Totals: 46 findings (architecture 12, parity 12, scope 12, performance 10).
All 46 were acted on. One suggestion inside A6 was rejected because the
plotly.js source contradicts it; two (F2, F3) were settled by moving their
features to phase 4.

## Architecture (A)

| # | Sev | Finding | Decision |
|---|---|---|---|
| A1 | high | The `TraceModule` trait and axis-type enum adopted in the phase-2 plan review were never built. Scatter is wired into `FullFigure.traces: Vec<Scatter>` (model.rs:324), `plot.rs` (calls `scatter::calc`/`draw` directly) and the legend swatches (`&Scatter`). STATUS says "built as planned". | Adopted. New D0: a closed `enum Trace { Scatter, Bar }`, calc as its own stage, trace layers in `traceLayerClasses` order. Exit: byte-identical SVG on the 90 phase-2 native figures, kept as a committed hash test. STATUS records the gap. |
| A2 | high | x and y become `f64` inside the gate (`numeric_column`, defaults/scatter.rs:499); plotly.js converts in calc after category setup and recalcs after category sorting (plots.js:2765-2795). | Adopted. Model keeps raw columns; `AxisType` on `model::Axis`; move-only split of axes.rs into `convert.rs` (setConvert per type), `dates.rs`, type-dispatched `ticks.rs`, checked against the 498 tick goldens. `categoryorder` by value (total, sum, min, max, mean, median) stays gated. autotype handles bar orientation. |
| A3 | high | Date ticks are two-line but D7 left out tick labels; axes.rs assumes one line (positionLabels, fixLabelOverlaps maxLines, tick angles, title depth). | Adopted. D7 covers tick labels and comes before D4. |
| A4 | high | Nothing stops a feature being admitted without a tag. | Adopted. Every admission goes through one call that checks and records a `Tag`; three tests (no tags allowed gives phase 2's set exactly; goldens list expected tags; disallowing a tag refuses every figure that carries it). |
| A5 | high | `IGNORED_KEYS` matches any path component and includes `barmode`, `bargap`, `calendar`, `uniformtext`; a non-gregorian calendar would draw as gregorian. | Adopted. D4 and D9 remove those keys and coerce them; a test checks no ignored key is read by an admitted feature. |
| A6 | medium | Plain text is enforced by one check; `draw::Text` holds one string; measurement is one string in one font. | Adopted in part. One parser shared by gate and drawing, `RichText` in the model, tspans in `Text`, measurement ported from the shim's `layoutText`/`textBox`. The suggestion to admit `\n` as `<br>` is rejected: `buildSVGText` replaces newlines with a space (svg_text_utils.js:628), so native does the same (see P6). Golden fixtures for each margin source that multi-line text moves. |
| A7 | medium | Bar extremes are set in cross-trace calc; legend `traceorder` defaults to reversed for stacked bars and `fill: tonext*`. | Adopted. Pipeline: calc all, cross-trace calc in module order, category sort and recalc, then extremes. Bar layout defaults run before legend defaults; fixtures for the reversed order. |
| A8 | medium | Schemas have `additionalProperties: false`; `native_eligibility` returns a feature set; no public API section. | Adopted. `features` is a required `array\|null`; `feature_set` kept, deprecated (`scatter_linear` or `tagged`); `info` gains `native_tags` and `auto_native_tags`; unapproved tags in `route_detail`; `native_features()` added; plan gets a public API section; CHANGELOG records that `axis_type` and `rich_text` narrow. |
| A9 | medium | Per-tag approval lets untested combinations into `auto`. | Adopted with S4: a figure is evidence for a tag only if its other tags are approved; approved tags get committed SVG hashes in `cargo test`. |
| A10 | low-med | Explicit ranges on date and category axes use `r2l` per type; D6 before D4/D5 means writing range cleaning twice. | Adopted. D6 comes after D0's convert split. |
| A11 | low | `PLOTKILN_ROUTE=fallback` is all or nothing. | Adopted as a should-have: `PLOTKILN_NATIVE_DENY=<tags>`. |
| A12 | low | plotly.js creates trace layers only for types present, in a fixed order. | Adopted. D10 dumps layer order and the resolved legend `traceorder`. |

## Parity with plotly.js (P)

| # | Sev | Finding | Decision |
|---|---|---|---|
| P1 | high | Exported bars are never rounded: `toImage` sets `staticPlot`, and bar/plot.js skips `fixpx` then (plot.js:231). Only `cornerradius` rounds always. | Adopted. No rounding; `cornerradius` other than 0 is gated; D10 dumps unrounded calcdata (`p, s, b, p0, p1, s0, s1, w, isBlank`), `t.barwidth/poffset/bardelta` and path `d`; compared to 0.01 px. |
| P2 | high | px.bar sets `textposition:"auto"`, `marker.pattern.shape:""`, barmode `relative`, and in group mode `alignmentgroup`/`offsetgroup`; bar forces the position axis `dtick` via `minDtick`. | Adopted. offsetgroup/alignmentgroup and `_minDtick`/`_forceTick0` are must-haves; `textposition` without text and an empty pattern are accepted; `barnorm`, `base` and array `offset`/`width` are gated. |
| P3 | high | Date parsing ignores `Z`/offsets, numbers go through the host time zone, 2020 parses as a year, two-digit years depend on the current year. | Adopted. The shim runs with UTC pinned; numeric ms on date axes is gated until proven; two-digit years gated; the regex ported as written with offset fixtures. |
| P4 | high | Default date labels need the d3-time-format subset, `modDateFormat`, `formatTime`, `autoTickRound` reading the length of `tick0`, head suppression, Sunday `tick0`. | Adopted. That subset is part of D4. `config.locale` gated. D10 dumps `dtick`, `tick0`, `_tickround`, string range, `_rl`, `_tmin/_tmax`, labels with `<br>`. |
| P5 | medium | Category and multi-line label traps: JavaScript default sort, `1` and `"1"` one category, `bigFont` in thinning, names through `convertToTspans`. | Adopted. A fixture for each. |
| P6 | medium | The tag parser must copy SPLIT_TAGS/ONE_TAG, not parse HTML: `<br/>` is literal text, unmatched closers are ignored, newlines become spaces, 8 named entities, `<s>`/`<u>` are tags, sup/sub use 70% size and zero-width-space resets. | Adopted. `<s>`, `<u>`, `<a>` gated; tests for U+200B measuring 0 and drawing nothing. |
| P7 | medium | Legends placed by container need `_reservedMargin`; `_maxWidth` depends on the plot width so wrapping is solved in the margin loop; horizontal legend title side defaults to left; wrap thresholds use `<` and `>=`. | Adopted. Container refs move to phase 4; paper refs stay; fixtures at the wrap thresholds. |
| P8 | medium | Fills, error bars and text change autorange; legend swatches from arrays use first values and clamped means; short colour arrays leak. | Adopted. D10 dumps `trace._extremes`, marker calcdata fields and drawn `d` of fills and error bars; short colour arrays gated. |
| P9 | medium | Native and fallback share the same text measurement, so "at least the fallback's score" cannot find text error against Chrome. | Adopted. Anchors read from Kaleido's SVG on the realistic corpus give native-against-Chrome deltas; slack at each wrap and overlap decision is reported; rich text and horizontal legend tags are approved only on that measure. |
| P10 | low | Step and spline paths round with `d3.round(·,2)`; step shapes skip simplification. | Adopted; path strings compared exactly. |
| P11 | low | Phase 2's exactness came from exact comparison. | Adopted. 0.5 px only for text anchors; geometry to 0.01 px or exact strings. |
| P12 | — | Cost: move D11 numeric, container legends, group titles, `barnorm`/`base`; cover symbol_defs with generated goldens. | Adopted. |

## Scope and measurement (S)

| # | Sev | Finding | Decision |
|---|---|---|---|
| S1 | high | D3 to D11 add at most 74 proxy figures (to 54%); D3 with D6 alone reach 37.5%. The 35% target is too low. | Adopted. Phase-3 proxy target at least 40% after the cuts below (estimate about 44%); phase-5 target raised to 50%. |
| S2 | high | The realistic corpus has no weights and can be tuned to what is easy. | Adopted. The generator and a weights table are committed and the phase-2 gate's share measured before D3 starts; changes after that go through review. Mix as proposed, with a go.Figure and make_subplots slice of about 20%. |
| S3 | high | px uses `scattergl` above 1,000 points; neither route draws it. | Adopted. Real row counts and default `render_mode`; scattergl counted as unsupported by both routes. Whether to draw it as scatter is decided in phase 4 with Kaleido evidence. |
| S4 | high | The turn-on rule cannot be measured as written. | Adopted. Zero anchor mismatches on every figure carrying the tag; native's within-0.1% and within-1% shares at least the fallback's against references, k/n; at least 10 figures per tag from at least two corpora; evidence only from figures whose other tags are approved. |
| S5 | high | The phase is too big. | Adopted. Moved to phase 4: D11 numeric format, legend group titles, scatter text mode (with bar text), error bars, container-placed legends. |
| S6 | medium | px.area emits `stackgroup` and `fillpattern`; px.histogram `bingroup`; ecdf needs `hv`. | Adopted. `stackgroup` joins fills; empty `fillpattern`, `alignmentgroup`, `offsetgroup`, `bingroup` are read, not ignored blindly. |
| S7 | medium | D4 hides part of D11. | Adopted (same as P4). |
| S8 | medium | Bar comes too late in the work order. | Adopted. Order: D0, D1, D2, D10, D7, D6, D5, D4, D9, trimmed D3, D8. |
| S9 | medium | The realistic target needs an anchor. | Adopted. Target set on the auto-routed share: at least 35% in phase 3 and 50% in phase 5, confirmed against the measured phase-2 share once the corpus is frozen. |
| S10 | medium | Installing pandas needs the owner's agreement (AGENTS rule 9); none is needed. | Adopted. The generator runs `bench/.venv/bin/python` with the system pandas on `PYTHONPATH`; versions go in provenance. Nothing is installed. |
| S11 | low | "Native share" is ambiguous. | Adopted. Three columns per corpus: eligible, approved, auto-routed, per call type and per tag. |
| S12 | low | Facets have no phase. | Adopted. Facets and subplots named for phase 5 in the outline. |

## Performance and memory (F)

| # | Sev | Finding | Decision |
|---|---|---|---|
| F1 | high | Under 10 ms at up to 1k points already fails for scatter (1000 markers 18 ms); 200 bars cost 11.5 ms, 1000 bars 26 ms (48 with outlines). | Adopted. The 10 ms target is judged on the realistic corpus, median and p90 per tag; bar rows bounded at 100 bars; larger sizes reported as rows. |
| F2 | high | Text mode costs 20 ms at 200 labels. | Moved with text mode to phase 4; rows added then. |
| F3 | medium | Error bars cost 14 ms at 200 points. | Moved with error bars to phase 4. |
| F4 | medium | Raster costs per marker style (opacity, line, spline, fill). | Adopted: one row per style at 1000 points. |
| F5 | medium | Shared style on the parent group is pixel-identical and halves parse time; per-point opacity must stay. | Adopted as a should-have, for markers and bars. |
| F6 | medium | `svg_write` allocates per attribute and per point. | Adopted as a should-have. |
| F7 | medium | `auto` is safe but does not lower batch peak memory; single renders skip the engine. | Adopted: `auto` batch rows at `--jobs 1` and `--jobs 4` with figures/s, peak PSS and engine loads. |
| F8 | low | Date strings parsed per point in defaults. | Adopted: a 1000-point date row; watch `defaults`. |
| F9 | low | PNG share grows with busy images. | Adopted: `fast` reported per tag. |
| F10 | medium | 10% run-to-run noise. | Adopted: fixed synthetic rows per tag, a control row, stage medians, stored as the phase-3 baseline with a 15% flag. |
