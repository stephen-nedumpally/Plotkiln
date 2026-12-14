# Planned vs built

One section per phase: what the plan said, what was built, and where they
differ. The detailed plans are `docs/plan/phase-NN.md`; what reviewers found
is in `docs/reviews/`.

## Development paused

Development is paused after phase 4 of a planned 12 (owner's decision,
2026-12-14). Phase 4 was finished, reviewed and benchmarked, and the
project was wrapped up: README, docs, changelog and this page describe what
was built. No phase 5 is planned and no new work is in progress.

What was built works and is measured: the fallback route renders the 31
SVG trace types of plotly.js 4.3.1; the native route draws scatter, bar,
histogram and box figures on linear, log, date and category axes with
colour scales and colour bars, and `auto` uses it for 70.0% of the
realistic corpus (`bench/results/phase4/README.md`).

If someone picks the project up again, these are candidates to look at
first. They are notes from the phase-4 results and known issues, not a
plan; a new phase would start with its own plan and plan review, as
`AGENTS.md` describes.

- Approve `line_shape`: it draws identically on every carrier and is one
  evidence source short (9 of 10).
- Approve `margin_title`: its 12 sources are all from the mocks (its 8
  proxy figures are twins); evidence from a second corpus is missing.
- Facets and subplots (21 realistic figures refused with `subplot` after
  phase 4) and pie (8): the largest refusal groups on the realistic corpus.
- Violin (D5, 3 realistic figures) and bar text (D7, 3 realistic figures,
  plus histogram `texttemplate`), planned in phase 4 and not built.
- On the proxy corpus: scatter text mode (10 figures) and error bars (10),
  and the colour-bar options still refused (14, gate code `colorbar`).
- Weigh large scatter markers in the drawn-element budget, and decide
  whether the native deadline needs a CLI option (both in
  `docs/KNOWN_ISSUES.md`).
- The fallback's cold start (plotly.js load, about 200 ms per engine) and
  slow tail (p90 207 ms against Kaleido's 175 ms in phase 1).

## Twelve-phase outline

| Phase | Focus | Status |
|---|---|---|
| 1 | Benchmark harness and fallback renderer (plotly.js in QuickJS) | done 2026-12-13 |
| 2 | Native lane, first slice: scatter on linear axes, shared machinery | done 2026-12-13 |
| 3 | Native coverage on real figures: structure, tags and `auto`, realistic corpus, dates, categories, bar, scatter styles | done 2026-12-13 |
| 4 | Histogram, box, log axes, colour scales and colour bars; structure for more modules; stricter evidence; PNG speed; native limits | done 2026-12-14 |
| 5 to 12 | Were to cover facets and subplots, pie, more native trace types, a Python package, agent interfaces and a release | not planned: development paused after phase 4 |

The outline for phases 5 to 12 came from the renderer design document and
was to be refined one phase at a time. None of it is planned now.

## Phase 1 (2026-12-13)

Plan: [phase-01.md](phase-01.md). Review: [phase-01 review](../reviews/phase-01.md).

### Deliverables

| # | Planned | Built | Notes |
|---|---|---|---|
| D1 | Pinned 2D plotly.js bundle and build script | yes | `js/build.sh` builds plotly.js 4.3.1 (commit `86000aab`) with 31 trace types. It refuses a checkout at another commit, rebuilds when the commit or trace list changes, and writes outputs atomically. Bundle with our shims: 1.94 MB. A second-machine byte-for-byte rebuild has not been tried yet. |
| D2 | Headless DOM shim | yes | `js/src/dom.js`. Review fixed 21 JavaScript findings (J1 to J21). |
| D3 | Canvas shim | yes | `js/src/canvas.js`; heatmap and image traces render. |
| D4 | Rust fallback engine | yes | rquickjs 0.15, one engine per thread, 64 MiB stack, reset between figures, seeded `Math.random`. |
| D5 | Text measured in Rust | yes | `fonts.rs` with fontdb and rustybuzz; same fonts as the PNG. |
| D6 | SVG, PNG, PDF output | yes | resvg 0.51 for PNG, svg2pdf 0.13 for PDF (text as outlines, 1 px = 1 pt). |
| D7 | Router | yes | Every figure goes to the fallback this phase; the report records the route. |
| D8 | CLI with batch and JSON-lines report | yes | `render`, `batch`, `info`; contract in `docs/api/cli.json`. |
| D9 | Benchmark harness | yes, rebuilt after review | The first version had four high-severity faults (B1 to B4); the rerun is the first valid comparison. |
| D10 | Docs and agent guidance | yes, expanded | Added the docs website, CLI spec and schemas, review log, changelog and this page, at the owner's request. |

### Not planned, but built

- `js/src/sort.js`: V8's sort algorithm, because QuickJS's sort calls the
  comparator in a different order and plotly.js output depended on it.
- `bench/by_trace.py`: per-trace-type scores, to choose native trace types.
- A one-timer-per-round event loop, so microtasks run between timers as in a
  browser. Together with the sort change it took `sankey_circular_large` from
  7.3% of pixels different to about 0.15%.

### Exit criteria

| Criterion | Result |
|---|---|
| At least 90% of corpus figures render without an error | met: 100% of 963 |
| Pixel-match share measured and recorded | met: 97.1% within 1%, 81.0% within 0.1% |
| Cold and warm times measured for both on one machine | met: see [Benchmarks](../BENCHMARKS.md) |
| `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` pass | met: 24 tests pass |
| Review findings fixed or written down | met: 57 findings, each fixed, documented or deferred with a reason |

### What phase 1 taught us (carried into phase 2)

1. **Plotly.js in QuickJS is the speed limit.** 63 of the 73 ms median is
   JavaScript layout, and the p90 is worse than Chrome's. Shim tuning will not
   close that; drawing common charts natively will.
2. **Text decides accuracy.** Kaleido with the same plotly.js reaches 98.4%
   within 0.1%; we reach 81.0%, and the gap is mostly glyph edges and
   sub-pixel widths. Native drawing does not fix this by itself; it needs its
   own text work.
3. **Benchmarks need review as much as code.** The first run's comparison
   was wrong in four ways. Every harness change is reviewed now, and runs
   record provenance.
4. **Long parallel runs use more memory than expected** (469 MB peak for 4
   workers over the corpus). Measure growth over a run before calling it a
   leak.

## Phase 2 (2026-12-13)

Plan: [phase-02.md](phase-02.md), v2 after review. Review and decisions:
[phase-02 plan review](../reviews/phase-02-plan.md).

The review changed the plan in five ways: defaults and the gate become one
ported pass with plotly.js's template rules; the margin solver comes in now
because the default legend needs it; tests compare against plotly.js's own
internal numbers; `auto` routing stays off until phase 3; the realistic
corpus waits for phase 3, with a template proxy corpus now.

Build review: [phase-02 review](../reviews/phase-02.md). Numbers:
[Benchmarks](../BENCHMARKS.md#native-route-phase-2).

### Deliverables

| # | Planned | Built | Notes |
|---|---|---|---|
| D1 | Typed route control and a lazy engine | yes | `--route auto\|native\|fallback`, `PLOTKILN_ROUTE` kill switch, route fields in the report, error kinds `not_eligible` and `native`, `native_bailed` retry in `auto`. The engine is created only for a fallback figure; a test checks a native render never creates it. `--no-default-features` builds and passes clippy |
| D2 | Defaults with templates, and the gate inside them | yes | `native/defaults/`, `coerce.rs`, `color.rs` (plotly.js 4.3.1 uses culori, not tinycolor, so that is what was ported). Defaults match plotly.js field by field on every eligible test figure |
| D3 | Static leaf defaults from the schema | yes | `tools/gen_schema.py` writes `native/schema.rs`; a test fails when it is stale |
| D4 | Axes, ticks and number formatting | yes | 498 tick goldens exact. Needed a port of V8's `Math.log` (fdlibm) and a table of `10**n` exceptions to match JavaScript to the digit. `tickformat` is a gate reason |
| D5 | Margins | yes | `margins.rs` ports `autoMargin` / `doAutoMargin`; legend and axis automargin (tick labels and titles) are push sources. Only `title.automargin` on the figure title is still a gate reason |
| D6 | Scatter | yes | All planned modes and styles, `connectgaps`, line simplification, and the NaN split under `line.backoff` (found by the review) |
| D7 | Layout and text | yes | Default look and plotly.py's template look; plain text only |
| D8 | Legend | yes, plus the should-have | Vertical legend, grouping, legend title and `itemsizing: constant` (pulled in mid-phase: they unlocked most plotly express figures) |
| D9 | Ground truth and comparison | yes | `plotkiln inspect`, 45 test figures with goldens, `bench/native_diff.py`: 90/90 eligible figures identical at every anchor |
| D10 | Benchmark for native | yes, reworked after review | Targets judged on the proxy corpus, not the test figures (review B1) |
| D11 | Template proxy corpus | yes | 224 figures: 188 from plotly.py templates over the mocks, 36 in plotly express's shape |
| D12 | PNG compression option | yes | `balanced` stays the default (numbers in Benchmarks) |
| D13 | Fallback memory over long runs | yes | `--engine-recycle-mb`, default 256. Native memory over three passes: 1.6% spread |
| D14 | Docs | yes | This page, Architecture, CLI reference and schemas, Known issues, Changelog, third-party notice, review log, site |

### Exit criteria

| Criterion | Result |
|---|---|
| `--route native` renders every eligible figure in the mocks and the proxy corpus without error | met: 16/1311 mocks and 47/224 proxy figures eligible, 0 errors |
| Ticks, labels, plot rectangle and legend box match plotly.js internals [target: no mismatches] | met: 90/90 figures, 0 mismatches |
| Pixel scores against the fallback and baselines [floor: native within 1% of the baseline on at least 90% of eligible figures] | met where baselines exist: 16/16 mocks within 0.1%, never worse than the fallback. The proxy corpus and test figures have no baselines; there, native is pixel-identical to the fallback |
| Native warm median at 700x500, scale 1, up to 1k points [target: under 10 ms] | met on the median (8.9 ms on the proxy corpus), not on every figure (26/43 under 10 ms; plotly express scatter is the slow part) |
| Native cold [target: under 25 ms] | met: median 15.2 ms, 28/30 under 25 ms |
| A native render never creates the engine; `--no-default-features` builds | met |
| Native batch memory over three passes within 10% | met: 1.6% |
| fmt, clippy and tests pass; review findings fixed or recorded | met: 77 tests; 34 findings, 32 fixed and 2 documented |

### Not planned, but built

- `bench/fallback_memory.py` and the `ms_start` report field, to see where
  memory grows during a run.
- `native_pixels.py --baselines`: both routes scored against plotly.js's
  own images.
- Gate limits for safety and speed: text length, point count, unsafe font
  names.

### What phase 2 taught us (carried into phase 3)

1. **Porting beats imitating.** Every number matched once the plotly.js
   function was ported line by line, including JavaScript's float
   printing. The bugs the review found were in places where the port had
   left out a branch.
2. **The test figures flatter the native route.** Figures written for the
   gate are smaller and faster than real ones; targets are judged on the
   proxy corpus from now on.
3. **Coverage is the limit now, not speed.** The native route is about 7x
   faster than the fallback and 14x faster than Kaleido on the same
   figures, but it accepts 21% of the proxy corpus against the 40% the
   phase-5 rule asks for. The refusal counts say where to widen first.
4. **Raster time dominates.** At scale 1, rasterising and PNG encoding are
   about 6 of the 7.4 ms; at many markers, SVG parsing joins them. A
   direct drawing backend would help large figures, not typical ones.

## Phase 3 (2026-12-13)

Plan: [phase-03.md](phase-03.md), reviewed v2. Plan review:
[phase-03 plan review](../reviews/phase-03-plan.md) (46 findings).

The review found one gap in phase 2's record: the phase-2 plan review had
adopted a trace-module structure and an axis-type enum (A5 in that
review), and neither was built; scatter is wired directly into the model,
`plot.rs` and the legend. Phase 2's section above says "built as planned";
that is corrected here, and phase 3's D0 builds the structure before any
new feature.

Build review: [phase-03 review](../reviews/phase-03.md) (28 findings).
Numbers: [phase-3 results](../../bench/results/phase3/README.md) and
[Benchmarks](../BENCHMARKS.md#native-route-phase-3).

### Deliverables

| # | Planned | Built | Notes |
|---|---|---|---|
| D0 | Trace and axis structure | yes | `model::Trace` with scatter and bar, `AxisType` on the model axis, calc as its own stage, `convert.rs`, `dates.rs`, `ticks.rs` and `autorange.rs` split out. SVG byte-identical on the 90 phase-2 figures, kept as the hash test `tests/data/native_svg_hashes.json`; tick goldens unchanged. This closes the gap found in phase 2's record |
| D1 | Feature tags and `auto` | yes | Nine tags in `native::TAGS`, report field `features`, `router::AUTO_NATIVE_TAGS`, reason `auto_native_off`, `PLOTKILN_NATIVE_DENY` |
| D2 | Realistic corpus | yes | 200 figures from plotly express datasets, frozen before any feature landed, with Kaleido PNG and SVG references. The phase-2 gate took 28 of them |
| D3 | Rich text | yes | Port of `svg_text_utils.js` parsing and the shim's text layout, for every text source. `<a>`, `<s>`, `<u>` and MathJax stay gated |
| D4 | Explicit ranges | yes | Both ends, one null end, reversed, `autorange` min/max and allowed bounds, per axis type |
| D5 | Category axes | yes | All planned orders and traps; by-value orders and `multicategory` gated (`category_feature`) |
| D6 | Date axes | yes | `lib/dates.js` ports, date ticks and labels, the d3-time-format subset, dates up to ±8.64e15 ms |
| D7 | Bar | yes | Group, overlay, stack and relative, alignment and offset groups, on linear, category and date axes |
| D8 | Scatter styles | yes | Every marker symbol, per-point arrays, fills and stack groups, all line shapes. Drawn identically to plotly.js; `marker_style` and `line_shape` not yet approved for `auto` (5 evidence figures each, 10 needed) |
| D9 | Legend placement | yes | Horizontal legends with wrapping inside the margin loop, paper positions and the box styles |
| D10 | Ground truth | yes | Layers, calcdata and drawn paths in `plotkiln inspect`; geometry, layer and Kaleido text checks in `native_diff.py`. The review added grid, zero-line and axis-line paths |
| D11 | Benchmark and parity | yes, reworked after review | `bench/approve.py`, `bench/tag_bench.py` and `bench/collect_approvals.sh`. The review found the approval and speed tools too lenient (B1 to B11); every number was measured again |
| D12 | SVG writer savings | yes | Shared styles on marker and bar groups; pixel-identical, anchors unchanged |
| D13 | Docs | yes | Review log, Architecture (structure, tags), CLI spec and schemas, Known issues, Benchmarks, this page, Changelog, site |

### Exit criteria

| Criterion | Result |
|---|---|
| `--route native` renders every gate-eligible figure in the mocks, proxy and realistic corpora without error | met: no native error on any corpus |
| Anchors and geometry match plotly.js on every native figure [target: none mismatched] | met: fixtures 249/249, mocks 79/79, proxy 349/349, realistic 362/362 compared figures identical; pixels identical to the fallback on mocks 79/79, proxy 100/100, realistic 113/113 |
| The 90 phase-2 figures render byte-identically after D0 | met (hash test) |
| Proxy eligible share [target: 40%]; realistic auto-routed share [target: 35%] | met: proxy 100 of 224 eligible (44.6%, phase 2: 21.0%); realistic 108 of 200 drawn natively by `auto` (54%, phase-2 gate: 13.5%) |
| `auto` sends only figures whose tags are all approved | met on all three corpora |
| Native warm median on the realistic corpus [target: under 10 ms] | met for the corpus (9.58 ms, p90 13.26 ms) and for six of nine tags; missed by `legend_position` (10.14 ms), `rich_text` (10.37 ms) and the two small unapproved tags. Synthetic baseline stored |
| fmt, clippy and tests pass; review findings fixed or recorded | met: 116 tests pass; 28 findings, each fixed or documented |

### Not planned, but built

- `bench/collect_approvals.sh`: one command that rebuilds every approval
  input and runs `approve.py`.
- JSON numbers read with serde_json's `float_roundtrip` (an existing
  dependency), so numbers match `JSON.parse` to the last digit.
- A gate cap of 20,000 points for the figures whose layout cost grows with
  the square of the point count (review R5).

### What phase 3 taught us (carried into phase 4)

1. **Checks need their own tests.** The review found that the approval
   tool would pass a tag whose figures were never compared, and that the
   anchors skipped grid lines. Each check now has a case that fails when
   the bug it guards against comes back.
2. **Reference pictures limit approval, not drawing.** `marker_style` and
   `line_shape` match plotly.js on every figure but lack reference
   pictures outside the fixtures. More Kaleido references, or plotly-print
   if the owner agrees to install it, would approve them.
3. **Raster and PNG encoding are still most of the time.** About 7.6 of
   the 9.6 ms median; `fast` compression takes the median to 5.8 ms.
4. **Linear-only rules hide in plotly.js.** `tozero` padding, fill
   direction and invisible bars changing the grid were all branches the
   first port left out; the review's fixtures now pin them.

## Phase 4 (2026-12-14)

Plan: [phase-04.md](phase-04.md), reviewed v2. Plan review:
[phase-04 plan review](../reviews/phase-04-plan.md) (45 findings). The
owner chose Kaleido over plotly-print for reference pictures (2026-12-14).

Build review: [phase-04 review](../reviews/phase-04.md) (three agents: Rust
code, parity, evidence and benchmark tools). Numbers:
[phase-4 results](../../bench/results/phase4/README.md) and
[Benchmarks](../BENCHMARKS.md#native-route-and-auto-phase-4). Phase 4 is
the last phase built; development is paused after it.

### Deliverables

| # | Planned | Built | Notes |
|---|---|---|---|
| D0 | Structure for more trace types | yes | Scale per axis with the log clip, `Dtick` and `Tick` with per-label style, full `findExtremes`, `CalcState` shared by modules, cross-trace defaults in `_modules` order with one alignment-group registry, `Document.defs`, `PlotCtx`, `native/components/`, fdlibm `exp` and `pow` as V8 runs them (checked against 7,763 Node values), `Tag` `#[non_exhaustive]` with a 64-bit `TagSet`. No output change: SVG hash test unchanged (commit 8b18481) |
| D1 | Histogram | yes | Every `histfunc`, `histnorm` and `cumulative` mode, linear, date (`M<n>`) and category bins, plotly.js's order-dependent traps kept; drawn by the bar module. Tags `histogram` and `bar`, gate code `histogram_feature`. 66 fixtures, later 3 more with colour scales |
| D2 | Box | yes | Three quartile methods, fences, notches, `boxmean` true and `sd`, every `boxpoints` value with the seeded jitter, group and overlay, on linear, category, date and log axes. Tag `box`, gate code `box_feature`. 45 fixtures |
| D3 | Log axes | yes | Scatter, bar, histogram and box on log axes; `autoTicks`, `tickIncrement` and all of `formatLog`, with V8's `toExponential`. Tag `log_axis`. 38 fixtures. Bars with a log position axis stay refused |
| D4 | Colour scales and colour bars | yes | Scatter `marker.color` and `marker.line.color`, bar and histogram `marker.color` on a scale or colour axis; colour bars in both orientations with the margin push. Tags `colorscale` and `colorbar`, gate code `colorbar`. 31 fixtures |
| D5 | Violin (should) | no | Not built; development paused. `violin_10k` in `tag_bench.py` stays "not native", and `MAX_KDE_EVALS` was not added |
| D6 | Evidence rules | yes | Kaleido references for the proxy corpus, the twin rule, a 45-figure evidence set capped at 4 of a tag's 10 sources, tests in `bench/test_approve.py` (31 after the review) |
| D7 | Bar text (should) | no | Not built; development paused. Bar and histogram text stay refused (`bar_feature`, `histogram_feature`), `layout.uniformtext` stays on the ignore list |
| D8 | PNG encoding | yes | Opaque images written as RGB; `balanced` PNG step 4.37 to 2.54 ms median, files 6% smaller at the median; pixels unchanged (`bench/results/phase4/d8_png.md`) |
| D9 | Limits | yes, without the violin cap | Native deadline (10 s, or `--timeout` when shorter), `MAX_HIST_BINS` 5,000 per trace and 100,000 in all, and one weighted drawn-element budget of 100,000 over every trace. Each built limit's worst case measured under 1 s |
| D10 | Small gate widenings | must parts only | `margin.pad` and figure `title.automargin` (tag `margin_title`, 38 fixtures). The should parts (tall legends, `xaxis.side` and `mirror`, minor ticks, legend group titles) were not built; development paused |
| D11 | Ground truth for the new parts | yes, for what was built | `plotkiln inspect` dumps histogram bins and calcdata, box calcdata with jittered points, per-trace extremes, resolved colour scales with each point's colour, colour bars, and each tick label's font size and offset; `native_diff.py` compares them. Violin density and bar text positions were not added (their modules were not built) |
| D12 | Benchmark and approvals | yes | 13 tags approved and set in `router::AUTO_NATIVE_TAGS` (commit f4ee7f0); A/B against 9ff12b7; tag speeds against their floor; synthetic rows and limit rows; new synthetic baseline |
| D13 | Docs | yes | This page, README, CHANGELOG, ARCHITECTURE, KNOWN_ISSUES, CLI spec, THIRD_PARTY, build review log, site |

### Not planned, but built

- Gate code `work_limit` and its caps (build review R2 to R5, R8): colour
  bars, colour-bar length, colour-scale stops, `tickvals`/`ticktext`,
  ticks per axis and on all colour bars.
- Router reason `plotly_throws` (R7): where plotly.js's `setScale` throws,
  the native route stops too, so `auto` returns plotly.js's own error.
- Joint approval in `bench/approve.py` (B1): `colorscale` and `colorbar`
  always occur together and could never pass one at a time.
- `bench/check_inputs.py` (B8, B9): one report line per figure, and the
  reference pictures checked against their committed manifests.
- `bench/test_tag_bench.py`, for `tag_bench.py`'s floor, judging and A/B
  logic.

### Exit criteria

From [`bench/results/phase4/README.md`](../../bench/results/phase4/README.md)
(D12, measured 2026-12-14).

| Criterion | Result |
|---|---|
| `--route native` renders every gate-eligible figure in the mocks, proxy, realistic and evidence sets without error | met: no carrier of any tag mismatched or failed (`approvals.md`) |
| Anchors, geometry and colours match plotly.js on every native figure [target: none mismatched]; pixel shares for both routes | met: compared entries identical in `native_diff` (fixtures 479/479, mocks 120/120, proxy 592/592, realistic 622/622, evidence 514/514); every native PNG identical to the fallback's (mocks 120/120, proxy 113/113, realistic 143/143, evidence 35/35); no native picture further from the reference than the fallback's |
| Phase-3 SVG hashes unchanged after D0; later SVG changes explained | met: D0 changed no hash, and each later deliverable left the SVG of every earlier native figure byte-identical. The zero-line fix (build review Q1) changed the reviewers' probe figures, not a hashed SVG; the hash file was re-blessed for tags only (B2) |
| Approvals: `histogram`, `box`, `log_axis`, `colorscale`, `colorbar`, `marker_style` [target]; `line_shape` approved or its shortfall counted | met: all six approved, `log_axis`, `marker_style`, `colorscale` and `colorbar` only with the evidence set, the last two only as a pair; `line_shape` 9 of 10 sources |
| Realistic `auto` share [target: at least 65%] | met: 70.0% (140/200; phase 3 54.0%) |
| Proxy gate share [must: at least 50%; target 55%] | must met by one figure: 50.4% (113/224; phase 3 44.6%); target missed by 10 figures |
| Proxy `auto` share reported | 46.0% (103/224; phase 3 41.1%) |
| `auto` sends only fully approved figures, on every corpus | met |
| No tag's median more than 15% slower than 9ff12b7 (A/B) | met: every tag 17% to 26% faster; all figures 9.99 to 7.88 ms median |
| `rich_text` and `legend_position` medians under 10 ms [target] | met: 8.03 and 7.79 ms |
| New tags with n of at least 5 against their floor | `histogram` 6.27 ms (floor 5.27), `box` 6.63 (5.46), `colorscale` and `colorbar` 8.55 (7.12); `log_axis` has 4 figures (10.82 ms), not judged |
| Each D9 limit's worst case under 1 s | met for the three built limits: 46, 319 and 165 ms; no violin limit |
| fmt, clippy and tests pass; review findings fixed or recorded | met: 153 tests pass (`cargo test --workspace --release`); review findings fixed or recorded in [phase-04 review](../reviews/phase-04.md) |

### What phase 4 taught us

1. **Evidence limits approval more than drawing does.** Every carrier of
   every tag draws identically to plotly.js, yet four of the six new
   approvals (`log_axis`, `marker_style`, `colorscale`, `colorbar`) pass
   only with the capped evidence set, `line_shape` is one source short and
   `margin_title` has evidence from one corpus. Real figures that use a
   feature are the scarce input.
2. **The speed gain was in the floor.** The A/B run is 21% faster over all
   figures, and native work above the floor stayed about 1.2 to 1.3 ms; the
   gain is PNG encoding (D8). Rasterising and encoding are still most of a
   native render.
3. **Limits interact.** After the review weighted the drawn-element budget
   (a histogram bin counts 2), the budget binds at 50,000 bins, so the
   100,000-bin total cap cannot be reached on the native route; two limit
   rows in `tag_bench.py` had to be rebuilt for D12. Each cap needs a test
   at the value where it binds.
4. **Generated probes find what corpora miss.** The parity review's 4,781
   probe figures found plotly.js's zero line with bars and fills (26
   figures), which no corpus figure showed; the Rust review's stress
   figures went from 208 s to 14 s in total after the deadline and caps.
5. **The last share points are spread thin.** The proxy gate share passed
   50% by one figure; the remaining refusals are many small groups
   (`trace_feature` 28, `colorbar` 14, `layout_component` 13,
   `axis_extra` 12, `date_feature` 11), not one missing feature.
