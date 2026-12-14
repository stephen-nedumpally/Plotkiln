# Phase 4 plan: histograms, boxes, log axes and colour scales

Status: closed 2026-12-14. Reviewed v2, built, reviewed and benchmarked.
This is the last phase: development is paused after phase 4, and no
phase 5 is planned (see [STATUS](STATUS.md)). D5 violin, D7 bar text and
D10's should parts were not built; development paused.
D6 done (2026-12-14): proxy and evidence-set references, twin
rule, capped evidence set, `bench/test_approve.py`; results in
`bench/results/phase4/README.md` (`marker_style` approved, `line_shape` one
source short).
D8 done (2026-12-14): opaque PNGs written as RGB; `balanced` is level 5
with filter Up (level 2 was faster but grew some figures by up to 24%),
`fast` fdeflate with adaptive filters, `high` level 9 best of no filter and adaptive; pixels
unchanged, no stored PNG hashes to re-bless; numbers in
`bench/results/phase4/d8_png.md`.
D3 done for scatter and bar (2026-12-14): log axes under tag `log_axis`
(not approved for auto); 38 fixtures, the 5 evidence-set figures and 8
corpus log figures identical in `native_diff.py`; SVG of every figure that
was native before is byte-identical; histogram and box on log wait for
D1 and D2.
D1 done (2026-12-14): histograms under tags `histogram` and `bar` (not
approved for auto), drawn by the bar module, with D9's `MAX_HIST_BINS`
(5,000 per trace, 100,000 in all) and the native deadline; 66 fixtures, the
5 evidence-set figures and 26 corpus histograms identical in
`native_diff.py`; SVG of every figure that was native before is
byte-identical.
D4 done for scatter and bar (2026-12-14): colour scales and colour bars
under tags `colorscale` and `colorbar` (not approved for auto), gate code
`colorbar`; 31 fixtures, the 10 evidence-set figures and every
colour-scale figure the gate admits in the proxy and realistic corpora and
the plotly.js mocks (8 corpus, 4 mocks) identical in `native_diff.py` and
in pixels; SVG of every figure that was native before is byte-identical.
D1 and D4 merged (2026-12-14): histogram `marker.color` on a colour scale
admitted through the shared bar style defaults (the drawn bins index the
array after the end-bin trim; an array shorter than the drawn bins and a
scale on `marker.line.color` stay refused under `histogram_feature`); 3
fixtures identical in `native_diff.py` and in pixels.
D2 done (2026-12-14): box traces under tag `box` (not approved for auto),
gate code `box_feature`, with D9's weighted drawn-element budget and
deadline checks in the box loops; 45 fixtures, the 5 evidence-set figures,
6 realistic and 12 mock box figures identical in `native_diff.py`; SVG of
every figure that was native before is byte-identical.
D10 must parts done (2026-12-14): `margin.pad` and figure `title.automargin`
(paper and container, `title.pad`, multi-line) under the tag
`margin_title` (first put under `axis_range`; its own tag since the build
review, B2, not approved for `auto`); `margin_option` keeps only `margin.autoexpand: false`,
`automargin_would_push` is no longer given, a title with a subtitle stays
`layout_component`; 38 fixtures identical in `native_diff.py` and in
pixels; 8 of the 14 census figures native (proxy 113 of 224), SVG of every
figure that was native before is byte-identical. Should parts not built.
Build review fixes (2026-12-14): zero lines with bars and fills (Q1),
plotly.js's axis-scaling throw (R7), deadline coverage and `--timeout`
(R1, R6, R15), `work_limit` caps and one weighted drawn-element budget
(R2 to R5, R8, R9, R11 to R13), tag `margin_title` (B2), `native_diff.py`
colour checks and `--timeout` (Q3, Q5, B10); see CHANGELOG.
D12 done (2026-12-14, commit f4ee7f0): 13 tags approved and set in
`AUTO_NATIVE_TAGS` (new: `marker_style`, `log_axis`, `histogram`,
`colorscale` with `colorbar`, `box`; `line_shape` 9 of 10 sources,
`margin_title` one corpus); realistic `auto` 70.0%, proxy gate 50.4% (55%
target missed), A/B every tag faster than 9ff12b7, `rich_text` and
`legend_position` under 10 ms, D9 limits under 1 s (two `tag_bench.py`
limit rows fixed); numbers in `bench/results/phase4/README.md`.
D13 done (2026-12-14): README, STATUS, CHANGELOG, ARCHITECTURE,
KNOWN_ISSUES, CLI spec, THIRD_PARTY, build review log
([`docs/reviews/phase-04.md`](../reviews/phase-04.md)) and the site
updated; the project is wrapped up with development paused.
Not built: D5 violin, D7 bar text, D10's should parts (tall legends,
`xaxis.side` and `mirror`, minor ticks, legend group titles); not built,
development paused.
v1 was reviewed by four agents (architecture, parity, scope and
measurement, performance); their 45 findings and what was decided about
each are in [`docs/reviews/phase-04-plan.md`](../reviews/phase-04-plan.md).
This version replaces v1. Finding numbers (A1, P3, S5, F2 ...) refer to
that page.

## Where phase 3 left us

From `bench/results/phase3` and a `--route native` census of both corpora
on commit 9ff12b7 (2026-12-14):

- The native route draws bar and scatter on linear, category and date
  axes. Every figure it draws matches plotly.js internals at every anchor
  and is pixel-identical to the fallback. `auto` draws 108 of 200
  realistic figures natively (54%) with seven approved tags; the gate
  accepts 113 realistic and 100 of 224 proxy figures (44.6%).
- `marker_style` and `line_shape` draw identically but are not approved:
  5 evidence figures each, 10 needed.
- Warm native median on the realistic corpus 9.58 ms. `rich_text` (10.37)
  and `legend_position` (10.14) miss the 10 ms median. Native code is about
  0.3 ms above the floor set by SVG parsing, rasterising and PNG encoding
  (F1); PNG encoding alone is about 3.9 ms and can be about 1.7 ms faster
  (F2).
- The owner chose not to install plotly-print (2026-12-14). Reference
  pictures come from Kaleido, which `bench/kaleido_worker.py refs` already
  runs with the pinned plotly.js.

What each deliverable can add, counting every refusal reason a figure has
(S4, A11; gate-eligibility estimates from the scope review):

| Deliverable | Realistic | Proxy |
|---|---|---|
| D1 histogram | 15 to 16 | 0 |
| D2 box | 7 | 0 |
| D3 log axes | 4 | 2 |
| D4 colour scales and bars | 5 | 11 |
| D5 violin (should) | 3 | 0 |
| D7 bar text (should) | 3 | 0 |
| D10 `margin.pad`, figure `title.automargin` | 0 | 14 |
| D10 other widenings (should) | 3 | about 5 |

Must-only ceilings: realistic about 145 of 200 (72%), proxy about 127 of
224 (57%). With every should: about 153 and 132. These are ceilings for
the gate; `auto` also needs each tag approved.

Moved out of phase 4 (S6): error bars, scatter text mode, the general
d3-format port, and drawing `scattergl`. `scattergl` stays unsupported
(2 realistic figures; decision recorded, F10). Facets and subplots (15
realistic figures) and pie (8) were planned for phase 5, which is not
planned now: development is paused after phase 4.

## Goal

By the end of phase 4:

- The native route draws histograms, box plots, log axes and continuous
  colour (colour scales and colour bars), each ported from plotly.js and
  approved for `auto` tag by tag under the phase-3 rule.
- The native core takes more trace types and components without each one
  patching it (D0).
- Evidence counting is stricter (twins count once) and the evidence set
  is capped, so approvals lean on real figures.
- PNG encoding is faster for every figure on both routes, and the native
  route has a time limit and work caps.

## Deliverables

| # | Deliverable | Must or should | Done when |
|---|---|---|---|
| D0 | Structure | must | No output change on any phase-3 native figure (committed hash test). (a) A scale per axis with `c2l`, `l2c`, `c2p` with plotly.js's log clip; `Dtick` as number, months or log form; `Tick` with value, text, font size, dx and dy (A2). (b) Full port of `findExtremes` in `autorange.rs` with `ppad`/`vpad` plus and minus, swapped by axis direction, array pads, `vpadLinearized`, log filter and clip, `tozero` on linear only; `Extremes` keep their `opts` (P1). (c) `CalcState` shared by modules: per-axis minimum dtick in module order, colour axes, box and violin counts; one bar cross-trace path that also takes histogram, with `width1` and zero-height handling (A3). (d) Cross-trace defaults in `_modules` order with one alignment-group registry for bar, histogram, box and violin; module-aware autotype and category sources (box names, `x0`/`y0`); one defaults file per module (A4). (e) Axis instances built from a domain and free position; `Document.defs` with gradients in the SVG writer; margin pushers, legend and `draw_layers` take calc state, final axis layouts and the measurer (A5, A7). (f) `native/components/` for colour scale and colour bar. (g) fdlibm `exp` and `pow` as V8 runs them, with a value table made by Node as a test (P2). (h) `Tag` `#[non_exhaustive]`, `ALL` a slice, `TagSet` 64 bits (A9) |
| D1 | Histogram | must | Ports of `histogram/defaults.js`, `bin_defaults.js`, `cross_trace_defaults.js`, `calc.js` (`calcAllAutoBins`, `Axes.autoBin` for linear, log in linear space, date with `M<n>` sizes and category), `bin_functions.js` count, sum, avg, min, max (all on category bins too: S7), `norm_functions.js` every `histnorm` (percent as `*= 100/total`), `cumulative` with `direction` and `currentbin`. Traps copied as written (P5): bins shared across `bingroup` when `barmode` is not overlay; missing values counted by the `Math.pow(len, 0.4)` step but not by `stdev`; `trace.visible` where `tracei` was meant; the cumulative step reading the last trace; the bin end written into `xbins.start`; `handleSingleValueOverlays`; `binEnd` shrunk by 1e-6 of a step; empty end bins trimmed (so colour arrays index trimmed calcdata); `width1` for one bin. Drawn by the bar module. Vertical and horizontal, every `barmode`. Tags `histogram` and `bar`. Gated (`histogram_feature`): `histogram2d*`, error bars, `text`/`texttemplate` unless D7 lands. Fixtures: stacked and overlay, nulls, cumulative across a bin group, date bins, log value axis with empty bins (P3) |
| D2 | Box | must | Ports of `box/defaults.js`, `layout_defaults.js`, `calc.js` (`quartilemethod` linear, exclusive, inclusive; fences with `findBin` and its spacing-scaled rounding; outliers; `boxmean` true and `sd` with `sd` NaN unless sd mode (P6); `notched`), `cross_trace_calc.js` (`setPositionOffset` with asymmetric pads, `boxmode` group and overlay, width divided by offset groups or figure-wide box count, `boxgap`, `boxgroupgap`), `plot.js` (median clamped 1 px inside the quartiles, whiskers, mean line, points for every `boxpoints` value with default `outliers`; `jitter` and `pointpos` through `Lib.pseudoRandom` seeded once per trace with the sequence continuing across that trace's boxes and the recursion's skipped values; jitter factors from the stable sort with the 5-point window), `style.js`, legend swatches including the strip case (A6). Vertical and horizontal on linear, category, date and log axes. Tag `box`. Gated (`box_feature`): precomputed `q1`/`median`/`q3`, `sizemode: sd`, selected/unselected styles. Goldens: px strip with four categories, ties, default outliers, `sd` null |
| D3 | Log axes | must | `type: log` in setConvert with the clip mode for non-positive values in bars, fills, box paths (P3); autorange through D0's `findExtremes`; `autoTicks` log branch (`D1`, `D2`, integer and `L<f>` `dtick`); `tickIncrement` for log; full `formatLog` (minor digits at 0.75 size, the power form at 1.25, `fakehover` number branch, D1 dx/dy, `minorloglabels`, a `toExponential` port) (P8); per-label size in measurement, overlap thinning and automargin. Bar, histogram, box and scatter on log axes. Tag `log_axis`. Fixtures: bars, `fill: tozeroy` and a histogram on log; ticks across many decades |
| D4 | Colour scales and colour bars | must | `components/colorscale`: `calc` with `cmin`/`cmax`/`cmid`/`cauto`, `min == max` giving ±0.5, `autocolorscale` picking the diverging scale, `layout.coloraxis` gathered across traces; named scales; `reversescale`; interpolation as d3 v3 `linear().clamp(true)` (bilinear for two stops, polylinear with right bisect otherwise, the zero-width segment for duplicate stops, channels ×255 then ÷255 and `snap01`) and plotly.js's colour strings (P9). `components/colorbar` (`draw.js`): length, thickness, `x`/`y`/anchors in paper units, `orientation` v and h, title sides with `parseInt` title size, ticks through a hidden linear axis on D0's axis instance, gradient stops formatted with `~f`, the fill-rect quirk as written, width from the bounding box of the axis group and title, margin push in the margin loop after the legend, a fixed id in place of the random uid, legend swatch colour from calc (A6). Applies to scatter `marker.color` and `marker.line.color` arrays and bar and histogram `marker.color`. Tags `colorscale` (any trace coloured by a scale) and `colorbar` (a bar is drawn). Gate reason `colorbar` added; colour bars leave `layout_component`. Gated: `xref`/`yref: container`, colour-bar `tickformat` and tick label styles not ported |
| D5 | Violin | should | Ports of `violin/calc.js` (figure-wide scale groups by `scalegroup`, `stdev` as written, Silverman and Scott bandwidth through D0's `pow`), `helpers.js` (Gaussian KDE through D0's `exp`), `cross_trace_calc.js`, `plot.js` (`linePoints` with `linearized`, `baseTolerance` 0.75 and simplify, then `smoothopen`; unrounded one-sided ends joined as written), inner box and mean line through D2, points as D2 with jitter reseeded per violin trace (P11). Tags `violin` and `box`. Goldens: one-sided, scale group, count mode |
| D6 | Evidence | must | (a) Kaleido PNG and SVG for the proxy corpus in `bench/corpus/proxy_refs/` (not committed) with a committed manifest, passed by `collect_approvals.sh` to `native_pixels.py`. (b) Twin rule in `approve.py`: a `tmpl_X` proxy figure and mock `X` are one source, for the 10-figure count and the two-corpus count; `px_` proxy figures count alone (S1). (c) Evidence set `bench/corpus/evidence/` built by `make_realistic.py --set evidence`: 5 figures for each of `marker_style`, `line_shape`, `log_axis`, `colorscale`, `colorbar` (vertical, as px draws it: S11), `box`, `histogram`, `violin`, `bar_text`; each a plotly express call over a bundled dataset with default arguments except the one that sets the tag, specs written by rule and file hashes committed before D1 starts; every generated figure is a carrier and is reported. The set is never one of the two corpora, and at most 4 of a tag's 10 evidence figures come from it (S2). `approvals.md` shows each decision with and without the set, and a twin-free count. (d) Tests for `approve.py` that fail if the twin rule, the cap or the two-corpus rule regresses (S8) |
| D7 | Bar text | should | Bar and histogram `text` (numeric arrays as `String(number)`), `texttemplate` with `%{x}`, `%{y}`, `%{text}`, `%{value}`, `%{label}` and the `*Label` forms through the axis hover formatter (with `hoverformat`, date and category forms, and the template minus sign `-` where ticks use U+2212); the histogram `pt` override (P4); `textposition` auto, inside, outside, none with `_outmost` per stack and outside-to-inside when not outmost; `estimateAxisPaddingForText` in autorange; `insidetextanchor`; `textangle`; inside text colour by WCAG contrast; `constraintext`; two-pass `layout.uniformtext` shared by bar and histogram (it leaves the ignore list); the fit test on bounding boxes (P7). Tag `bar_text`. Fixtures: px `text_auto` on histogram (`%{value}`, percent `histnorm`) and bar (`%{y}`) on linear, date and log value axes; outside text in a stack; a colour near the contrast threshold |
| D8 | PNG encoding | must | When every pixel is opaque, write RGB with filter Up at a level chosen by measurement (5 expected) and skip demultiplying; keep RGBA otherwise; same for both routes and every compression setting where it is faster. Pixels unchanged (pixel tests pass); PNG byte hashes change and are re-blessed with a note (F2) |
| D9 | Limits | must | A cooperative native deadline checked in calc loops (binning, quartiles, KDE) and before raster; on expiry the figure goes to the fallback under `auto` or fails with a stated reason under `--route native`, and the report line says so (A10, F8). Gate caps computed before work starts: `MAX_HIST_BINS` (about 5,000, from start, end and size, months counted for date sizes) (F6); `MAX_KDE_EVALS` (samples × density points summed over violins, about 1e8) (F5); a weighted drawn-element budget (marker 1, box point 1, bar 1) replacing the flat point count where it is the tighter limit (F7). Each limit's worst case measured under 1 s |
| D10 | Small gate widenings | must for the first two, should for the rest | `margin.pad` and figure `title.automargin` (14 proxy figures; tag `margin_title`, its own since the build review, B2, and not approved for `auto` until measured). Should: legends taller than the plot (as plotly.js clips them in a static export, tag `legend_position`), `xaxis.side` and `mirror` (tag `axis_range`), minor ticks (`minor.ticks`, `minor.showgrid`, tag `minor_ticks`), legend group titles (tag `legend_position`) |
| D11 | Ground truth for the new parts | must | `__plotkiln_inspect` adds: histogram bins and calcdata (`size`, `p`, `b`, `ph0`, `ph1`, `pts`); box calcdata (`q1`, `med`, `q3`, `lf`, `uf`, `lo`, `uo`, `mean`, `sd`, `ln`, `un`, point positions after jitter); violin density; per-trace `_extremes` with `opts`; resolved colour scale and each point's colour; colour-bar box, group bounding box and ticks; each tick label's font size and dx/dy; bar text positions and transforms. Goldens per module, made just before that module. `native_diff.py` compares geometry within 0.01 px, colours as strings, text anchors within 0.5 px, and fields that depend on `exp`/`pow` within 4 ulp (P2) |
| D12 | Benchmark and approvals | must | `collect_approvals.sh` over mocks, proxy with references, realistic and the evidence set. Speed (F1, F3, F4, F9, F10): a floor column (SVG parse, raster, PNG) beside each tag, new tags judged on native overhead and total against the floor; a tag's median judged only at n of at least 5, with the range over runs; regression check A/B against a scratch build of 9ff12b7 run interleaved in the same session, on the frozen phase-3 native set; synthetic rows each in at least 5 fresh processes with the median of medians and range; new rows with their own seeded generator, appended after the existing ones; "not in baseline" and "not native" rows reported, a baseline row that is no longer native counted as a failure; the new baseline under `bench/results/phase4/`. New synthetic rows: histogram 1k and 100k, date histogram 100k with `M1` bins, box 1k with all points, violin 10k, colour scale without a bar and with one at 1k points, log scatter across many decades, one row at each D9 limit |
| D13 | Docs | must | Review log, ARCHITECTURE (structure, new modules and components), CLI spec and both schemas, KNOWN_ISSUES, BENCHMARKS, STATUS, CHANGELOG (with every narrowed gate code), THIRD_PARTY, site rebuilt |

## Decisions

1. **The approval rule stays as in phase 3** (Decisions 1, as enforced by
   `bench/approve.py` after the phase-3 review), with three additions in
   D6: proxy references, the twin rule, and the capped evidence set that
   never counts as one of the two corpora.
2. **Reference pictures come from Kaleido** run with the pinned plotly.js
   (owner's choice on 2026-12-14; no plotly-print). Nothing new is
   installed.
3. **Port, do not imitate**, including floating-point order in bin edges,
   quartiles and KDE, plotly.js's colour strings and its quirks named in
   D1 to D7. Where plotly.js uses `Lib.pseudoRandom`, port it with its
   seeding and call order.
4. **Native follows V8 for `exp` and `pow`** (P2), because Kaleido and
   browsers run V8. The fallback runs QuickJS with the C library, so a few
   fields can differ in the last bit between the two routes; `native_diff`
   allows 4 ulp on those fields only, and the difference is a known issue.
5. **Histogram is a bar-like trace** through bar's single cross-trace
   path; **violin uses box** for its inner box, points and position
   offsets, as in plotly.js.
6. **Tags follow drawing code** (A8): a histogram records `histogram` and
   `bar`; a violin records `violin` and `box`; `colorscale` and
   `colorbar` are separate. `PLOTKILN_NATIVE_DENY=bar` therefore also
   refuses histograms.
7. **A failing sub-feature is gated, not the tag** (S5): if one histogram
   option mismatches plotly.js, it gets a `histogram_feature` refusal and
   the rest of the tag can still be approved.
8. **scattergl stays unsupported** on both routes (F10, S6), with its
   count recorded.
9. **New tags this phase**: `histogram`, `box`, `violin`, `log_axis`,
   `colorscale`, `colorbar`, `bar_text`, `minor_ticks`, and (build review,
   B2) `margin_title` for D10's must parts. D10's other items
   join existing tags: tall legends and group titles `legend_position`,
   axis `side` and `mirror` `axis_range`. Tag names are stable once
   published (A8).

## Gate reason changes

New codes: `histogram_feature`, `box_feature` (also violin),
`colorbar` (planned in phase 3, not added then). Narrowed (each recorded
in `cli.json` and the changelog): `axis_type` (log leaves it),
`trace_feature` (colour arrays leave it), `bar_feature` (colour arrays and,
with D7, text leave it), `layout_component` (colour bars leave it),
`margin_option` and `automargin_would_push` (D10). A new reason for the
D9 deadline under `--route native` (`native_deadline`, error kind
`native`). Other codes keep their meaning.

## Public API changes (AGENTS rule 8)

- `native::Tag` becomes `#[non_exhaustive]`; `Tag::ALL` becomes a slice;
  `TagSet` storage grows to 64 bits. New tags as in Decisions 9.
- `NATIVE_TRACES` gains `histogram`, `box` and, with D5, `violin`; `info`'s
  `native_traces` and `native_tags` change accordingly.
- `docs/api/report-line.schema.json` and `docs/api/cli.json` gain the new
  gate reason codes and the deadline reason.
- PNG bytes change for opaque figures (D8); pixels do not.
- No change to `RenderOptions` or the CLI flags.

## Work order

1. D0 structure (byte-identical), then D6 (a) to (d): references, twin
   rule, evidence-set specs and hashes, `approve.py` tests.
2. D8 PNG encoding (one change, re-bless hashes).
3. D3 log axes, with D11 goldens for it first.
4. D1 histogram, then D2 box, each with its goldens first.
5. D4 colour scales and colour bars.
6. D9 limits as each module lands its loops; the caps with their module.
7. D5 violin, D7 bar text, D10 items, in that order, as time allows.
8. D12 benchmark and approvals.
9. Build review by separate agents (Rust native code, parity, benchmark);
   fix; rerun; D13; commit and push.

## Exit criteria

- `--route native` renders every gate-eligible figure in the mocks, proxy,
  realistic and evidence sets without error; counts k/n.
- On every native figure, anchors, geometry and colours match plotly.js
  internals [target: none mismatched]; pixel shares reported for both
  routes against baselines and Kaleido references.
- Every phase-3 native figure's SVG hash is unchanged after D0; each
  later SVG change is explained.
- Per-tag approval table with evidence count, twin-free count and
  evidence-set share. [Targets: `histogram`, `box`, `log_axis`,
  `colorscale`, `colorbar` and `marker_style` approved; `line_shape`
  approved or its shortfall counted.]
- Realistic `auto` share [target: at least 65%], proxy gate share [must:
  at least 50%, the phase-5 target; target 55%], proxy `auto` share
  reported; phase-3 numbers beside each.
- `auto` sends only figures whose tags are all approved, on every corpus.
- Speed: on the frozen phase-3 set, no tag's median more than 15% slower
  than 9ff12b7 in the A/B run; `rich_text` and `legend_position` medians
  under 10 ms [target, from D8]; new tags with n of at least 5 reported
  against their floor.
- Each D9 limit's worst case under 1 s.
- fmt, clippy and tests pass; review findings fixed or recorded.

## Phase-5 targets, restated

Native share at least 50% on the proxy and at least 50% `auto` on the
realistic corpus (phase-3 plan review S1, S9). Realistic `auto` (54%) has
met it; the proxy gate share (44.6%) has not, and phase 4 aims to (S3).
Facets and subplots and pie were meant for phase 5. That work is not
planned: development is paused after phase 4. Phase 4 ended with the
realistic `auto` share at 70.0% and the proxy gate share at 50.4%
(`bench/results/phase4/README.md`).

## Not planned (development paused), with notes kept from the review

- Error bars (P10): their calc runs after cross-trace calc and category
  sorting; histogram allows them; extremes carry `tozero` opts; scatter
  keeps x padding when `error_y` is visible; date axes skip `percent` and
  `sqrt`. Evidence is proxy-only today.
- Scatter text mode: about 3 times a marker's cost (F7); 1 realistic
  figure.
- The general number formatter (P12): d3-format 1.4.5 behind
  `Lib.adjustFormat` and the `separators` locale; test with a differential
  table made by Node from `node_modules/d3-format`.
- `scattergl` drawing, with Kaleido-only evidence and speed at 1k, 5k and
  20k points.
- Heatmap and 2D histograms, contour, annotations and shapes, rangebreaks
  and rangeslider, `other_timeline` (durations on a date axis), MathJax, a
  direct rasterising backend, the CJK and emoji font index.

## Known issues this phase closes

From `docs/KNOWN_ISSUES.md`: `colorbar` gate code not added (D4); `auto`
not drawing `marker_style` and `line_shape` (D6, D12); no time limit
inside the native route (D9); legends taller than the plot (D10, if it
lands); `layout.uniformtext` on the ignore list (D7, if it lands).
