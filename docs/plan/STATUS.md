# Planned vs built

One section per phase: what the plan said, what was built, and where they
differ. The detailed plans are `docs/plan/phase-NN.md`; what reviewers found
is in `docs/reviews/`. Update this file when a phase closes.

## Twelve-phase outline

| Phase | Focus | Status |
|---|---|---|
| 1 | Benchmark harness and fallback renderer (plotly.js in QuickJS) | done 2026-12-13 |
| 2 | Native lane, first slice: scatter on linear axes, shared machinery | done 2026-12-13 |
| 3 | Native coverage on real figures: structure, tags and `auto`, realistic corpus, dates, categories, bar, scatter styles | done 2026-12-13 |
| 4 | Histogram, box, log axes, colour scales and colour bars; structure for more modules; stricter evidence; PNG speed; native limits | building (plan reviewed 2026-12-14) |
| 5 to 12 | Facets and subplots, pie, more native trace types, Python package, agent interfaces, release | not started |

The outline for phases 3 to 12 is in the renderer design document and is
refined one phase at a time; each phase's plan is reviewed before building
starts.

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

## Phase 4 (in progress)

Plan: [phase-04.md](phase-04.md), reviewed v2. Plan review:
[phase-04 plan review](../reviews/phase-04-plan.md) (45 findings). The
owner chose Kaleido over plotly-print for reference pictures (2026-12-14).

