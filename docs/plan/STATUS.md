# Planned vs built

One section per week: what the plan said, what was built, and where they
differ. The detailed plans are `docs/plan/week-NN.md`; what reviewers found
is in `docs/reviews/`. Update this file when a week closes.

## Twelve-week outline

| Week | Focus | Status |
|---|---|---|
| 1 | Benchmark harness and fallback renderer (plotly.js in QuickJS) | done 2026-12-13 |
| 2 | Native lane, first slice: scatter on linear axes, shared machinery | plan reviewed, building |
| 3 to 12 | More native trace types, Python package, agent interfaces, release | not started |

The outline for weeks 3 to 12 is in the renderer design document and is
refined one week at a time; each week's plan is reviewed before building
starts.

## Week 1 (2026-12-13)

Plan: [week-01.md](week-01.md). Review: [week-01 review](../reviews/week-01.md).

### Deliverables

| # | Planned | Built | Notes |
|---|---|---|---|
| D1 | Pinned 2D plotly.js bundle and build script | yes | `js/build.sh` builds plotly.js 4.3.1 (commit `86000aab`) with 31 trace types. It refuses a checkout at another commit, rebuilds when the commit or trace list changes, and writes outputs atomically. Bundle with our shims: 1.94 MB. A second-machine byte-for-byte rebuild has not been tried yet. |
| D2 | Headless DOM shim | yes | `js/src/dom.js`. Review fixed 21 JavaScript findings (J1 to J21). |
| D3 | Canvas shim | yes | `js/src/canvas.js`; heatmap and image traces render. |
| D4 | Rust fallback engine | yes | rquickjs 0.15, one engine per thread, 64 MiB stack, reset between figures, seeded `Math.random`. |
| D5 | Text measured in Rust | yes | `fonts.rs` with fontdb and rustybuzz; same fonts as the PNG. |
| D6 | SVG, PNG, PDF output | yes | resvg 0.51 for PNG, svg2pdf 0.13 for PDF (text as outlines, 1 px = 1 pt). |
| D7 | Router | yes | Every figure goes to the fallback this week; the report records the route. |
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

### What week 1 taught us (carried into week 2)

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

## Week 2 (started 2026-12-13)

Plan: [week-02.md](week-02.md), v2 after review. Review and decisions:
[week-02 plan review](../reviews/week-02-plan.md).

The review changed the plan in five ways: defaults and the gate become one
ported pass with plotly.js's template rules; the margin solver comes in now
because the default legend needs it; tests compare against plotly.js's own
internal numbers; `auto` routing stays off until week 3; the realistic
corpus waits for week 3, with a template proxy corpus now.

What was built is recorded here when the week closes.
