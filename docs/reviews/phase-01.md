# Phase 1 review: findings and fixes

Three reviewer agents checked the phase-1 work independently on 2026-12-13,
each with a role brief from `.agents/roles/`: Rust (`rust-reviewer.md`),
JavaScript shim (`js-reviewer.md`) and benchmark (`bench-reviewer.md`).
Each reproduced what it reported (scripts and outputs stayed in the
reviewers' scratch directories, not in the repository). Together they
reported 61 findings, 15 of them high severity.

This page lists every finding that changed code or docs, what was done, and
how it was checked. Status values: **fixed** (code changed and checked),
**documented** (behaviour kept, written down in `KNOWN_ISSUES.md` with the
reason), **deferred** (planned for a named phase).

## Rust (crates/plotkiln, crates/plotkiln-cli)

| ID | Sev. | Finding | Status | What was done |
|---|---|---|---|---|
| R1 | high | Deeply recursive figures overflowed the native stack and killed the process (QuickJS stack limit 8 MiB on a 2 MiB thread stack) | fixed | Every engine thread now has a 64 MiB stack (`fallback::RECOMMENDED_THREAD_STACK`). `render`, `info` and every `batch` worker run on such threads. Checked with 3,000 to 100,000-deep figures: timeouts and plotly errors, no crash |
| R2 | high | Typed-array `shape` could overflow when multiplied and had no depth limit | fixed | `checked_mul` over the shape, at most 4 dimensions (`typed_arrays::MAX_DIMS`); bad shapes are rejected and left as they were. Unit test `rejects_overflowing_and_deep_shapes` |
| R3 | high | A panic inside one batch figure ended the whole batch | fixed | `catch_unwind` around each figure; the worker builds a fresh renderer and the report line gets `error_kind: "panic"` |
| R4 | high | `--timeout inf` (or huge values) panicked when adding to `Instant` | fixed | CLI accepts finite values in (0, 86400]; the engine uses `Instant::checked_add` and treats overflow as no deadline |
| R5 | high | `layout.width`/`height` were not range-checked, so a figure could ask for a multi-gigapixel PNG | fixed | `effective_size()` computes the size in Rust and checks it against `SIZE_RANGE` (10..=20000 px); PNGs are also capped at `MAX_PNG_PIXELS` (2^28) before allocation |
| R6 | high | With no fonts at all, PNG/PDF came out silently without text | fixed | New error kind `fonts` when no face is loaded and the format needs glyphs |
| R7 | med | Two batch inputs with the same file stem overwrote each other's output | fixed | Duplicate output names are detected before any rendering and reported |
| R8 | med | `info` printed a garbled plotly.js version and panicked on a closed pipe | fixed | `Renderer::plotly_version()`; `BrokenPipe` ends quietly (`plotkiln info | head -1` exits 0) |
| R9 | med | Unknown output extension (`.jpg`) silently wrote PNG | fixed | Error unless `--format` is given |
| R10 | med | `scale` was checked only for PNG | fixed | `render()` checks width, height and scale for every format |
| R11 | med | Unreadable input files were reported as `figure` errors | fixed | New CLI kind `io` |
| R12 | med | The low-level engine API was public, so callers could skip validation | fixed | `Engine` and its methods are `pub(crate)`; `Limits` and `FALLBACK_JS` stay public |
| R13 | med | QuickJS out-of-memory was reported as a generic JS error | fixed | New kind `memory`; `classify()` maps "out of memory" text and heap use at 90% of the limit to it |
| R14 | med | An error while starting a render skipped the timeout check | fixed | Start errors go through `classify()` too |
| R15 | med | Font caches could grow without bound; fallback lookup re-read cmaps | fixed | Per-face coverage sets from the cmap; caches capped (`MAX_CACHED_TEXT`, `MAX_MEASURE_ENTRIES`, `MAX_FALLBACK_ENTRIES`) |
| R16 | low | Failed batch lines had no route or trace types | fixed | Filled from `prepare()` or `trace_types_of()` |
| R17 | low | Missing doc comments on public items; manual range check | fixed | Docs added; clippy clean with `-D warnings` |
| R18 | low | PDF page is 1 CSS px = 1 pt, not Chrome's 0.75 pt | documented | Kept (sizes match the PNG in points); in `KNOWN_ISSUES.md` |
| R19 | low | `--timeout` covers only the JavaScript layout, not prepare or encode | documented | In `KNOWN_ISSUES.md` and the CLI reference |
| R20 | info | Integration test "leak" between renders was plotly.js's random uid | fixed | Test strips the uid; since the JS fix J11 the SVG is byte-identical anyway (`same_figure_gives_identical_svg`) |

## JavaScript shim (js/src)

| ID | Sev. | Finding | Status | What was done |
|---|---|---|---|---|
| J1 | high | `a.protocol` was undefined, so plotly.js's `sanitizeHref` let `javascript:` links through into the SVG | fixed | `href` and `protocol` accessors that parse the scheme as a browser does (tabs and newlines removed, controls trimmed, lower-cased). Test `unsafe_link_protocols_are_removed` |
| J2 | high | `transform.baseVal.consolidate()` returned an identity matrix instead of `null` for elements without a transform, moving wrapped table cells by 8 px | fixed | Returns `null` when the list is empty |
| J3 | high | A late promise from an abandoned render could overwrite the next render's result | fixed | Generation counter in `entry.js`; stale settlements are ignored |
| J4 | high | Text measurement collapsed spaces even under `white-space: pre`, which plotly.js sets | fixed | `textForMeasure()` keeps spaces when white-space keeps them |
| J5 | high | Renderers outside a browser ignore CSS `white-space`, so spaces were lost in the PNG | fixed | `<text>` elements that keep spaces get `xml:space="preserve"` when serialised. Test `text_decoration_and_preserved_spaces_are_serialised` |
| J6 | high | usvg reads `text-decoration` but plotly.js >= 3 writes `text-decoration-line` (font `lineposition`) | fixed | The shorthand is added at serialisation when missing |
| J7 | high | QuickJS's `Array.prototype.sort` compares in a different order from V8; with sankey's inconsistent comparator the circular layout differed (`sankey_circular_large` 7.3% of pixels off) | fixed | `js/src/sort.js`: our implementation of V8's TimSort. Checked against Node: identical comparator call sequence on 300 arrays, including inconsistent comparators. `sankey_circular_large` now 0.15% off |
| J8 | med | `em`/`%` font sizes compounded through nested elements that only inherit them | fixed | `fontSizeOf()` resolves a relative size against the parent of the element that declares it |
| J9 | med | Characters not allowed in XML (C0 controls, lone surrogates) made the SVG unparseable | fixed | Dropped at serialisation (`xmlSafe`) |
| J10 | med | Promise jobs ran only after a batch of up to 1,000 timers | fixed | The Rust loop runs one timer per round and drains promise jobs in between, as browsers run microtasks after each task |
| J11 | med | `build.sh` reused a stale plotly.js bundle and moved the caller's own checkout | fixed | Stamp file with commit and trace list, `npm ci`, refuses a `PLOTLY_SRC` at another commit, writes `fallback.js` and `MANIFEST.txt` atomically |
| J12 | low | `getElementById` went through the selector engine | fixed | Tree walk |
| J13 | low | Selector cache unbounded and kept across figures | fixed | Capped at 2,000 and cleared per render |
| J14 | low | Virtual clock not reset between figures | fixed | Reset with the timers |
| J15 | low | `Math.random` made every SVG different | fixed | Seeded per render (mulberry32), so output is deterministic |
| J16 | low | `setInterval` fired once | fixed | Repeats until cleared |
| J17 | low | Arc flags written without separators (`A5 5 0 015 5`) parsed wrongly | fixed | `nextFlag()` reads single-digit flags |
| J18 | low | `getComputedTextLength` on a tspan laid out the whole text first | fixed | Only the tspan's own text |
| J19 | low | `insertBefore(node, node)` threw | fixed | Treated as insert before the next sibling |
| J20 | low | `tspan` bounding boxes approximate | deferred | Phase 2, with text layout work |
| J21 | info | Pixel losses in `font-weight-*`, `font-textshadow-*`, `font-variant-*` come mostly from this machine having Inter installed while upstream CI fell back to serif | documented | `KNOWN_ISSUES.md`; the accuracy setup should use CI's font set |

## Benchmark (bench/)

| ID | Sev. | Finding | Status | What was done |
|---|---|---|---|---|
| B1 | high | Kaleido used plotly.py's bundled plotly.js 3.x while plotkiln ran 4.3.1 | fixed | Kaleido gets the pinned commit's `dist/plotly.min.js`; the run stops if versions differ; versions and sha256 recorded |
| B2 | high | The summary's explanation of Kaleido's accuracy was wrong (baselines come from Kaleido 1.2, Chrome 154, MathJax v4 and CI fonts; here Chrome 142, no MathJax) | fixed | Text corrected in the summary and `BENCHMARKS.md`; phase-1 Kaleido accuracy numbers withdrawn |
| B3 | high | Memory was RSS summed over Chrome's processes, counting shared pages many times | fixed | PSS from `smaps_rollup` over the process tree; `memory_metric: "pss"` in the summary; phase-1 memory numbers withdrawn |
| B4 | high | An existing run directory reused stale PNGs | fixed | Existing run directory refused unless `--force`, which clears it |
| B5 | med | Polling `/proc` every 5 ms slowed the measured process (Kaleido about 9%) | fixed | Separate timing passes (no polling) and memory passes |
| B6 | med | No provenance | fixed | `provenance.json`: argv, start and end time, binary sha256, plotly.js file and sha256, tool versions |
| B7 | med | Warm memory grows with run length, so whole-corpus peaks are not comparable | fixed | Warm memory measured over the fixed sample |
| B8 | med | `--limit` took the first N mocks (alphabetical bias) | fixed | Evenly spaced sample |
| B9 | med | stderr kept in memory and mostly lost | fixed | `logs/<step>.stderr` |
| B10 | med | No warm-up for Kaleido | fixed | Both contenders render one untimed warm-up figure |
| B11 | low | p90 index off by one | fixed | Nearest rank, `ceil(0.9 n) - 1` |
| B12 | low | Cold failures not counted; parallel failures ignored | fixed | Both reported |
| B13 | low | Install size did not say what it counts | fixed | Per-part breakdown |
| B14 | low | `--sample 0` divided by zero | fixed | Rejected |
| B15 | low | Kaleido rows in `results.jsonl` lacked ok, ms and error | fixed | Added |
| B16 | info | Chrome tries to reach google.com during the run (blocked in the sandbox) | documented | `BENCHMARKS.md` |

## What the review changed in the numbers

See `docs/BENCHMARKS.md`: the phase-1 run (`bench/results/phase1`) is kept for
the record, but its Kaleido accuracy and all memory figures are withdrawn.
The rerun (`phase1-rerun`) uses the fixed harness and the fixed shim.

| Measure | phase1 (withdrawn in part) | phase1-rerun |
|---|---|---|
| Kaleido within 0.1% of baseline | 94.7% (different plotly.js) | 98.4% |
| Kaleido within 1% | 96.5% | 99.0% |
| Plotkiln within 0.1% | 80.8% | 81.0% |
| Plotkiln within 1% | 96.8% | 97.1% |
| Plotkiln cold, median | 303 ms | 266 ms |
| Plotkiln memory, cold | 61.8 MB (RSS) | 32.8 MB (PSS) |
| Kaleido memory, cold | 1078 MB (RSS, double-counted) | 535 MB (PSS) |
| `sankey_circular_large` difference | 7.26% | about 0.15% (spot check) |

The shim fixes moved Plotkiln's accuracy only a little overall; the large
change is that Kaleido, given the same plotly.js, is much closer to the
baselines than the first run said. That makes the text-rendering gap the
main accuracy work, not a side issue.

One more harness bug was found while reading the rerun: the Chrome version
was read with its build id on a second line, which broke the summary header.
It now keeps the first word only (`bench/run.py`); the rerun's summary files
were corrected by hand for that one field.
