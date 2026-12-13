# Phase 2 review: findings and fixes

Three reviewer agents checked the phase-2 build independently on 2026-12-13,
after the native route, the benchmark and the memory budget were committed
(`3ec835d`). Each had one area: the Rust code (safety, error handling,
public API), parity with plotly.js (does the native route draw what
plotly.js draws), and the benchmark (is each number what it says it is).
Each reproduced what it reported; scripts stayed in the reviewers' scratch
directories.

Status values as in phase 1: **fixed** (code changed and checked),
**documented** (kept, written down in `docs/KNOWN_ISSUES.md` with the
reason), **deferred** (planned for a named phase). Code fixes are in commit
"Fix the phase-2 review findings in the native route and the memory budget";
benchmark fixes and docs are in the commit that closes phase 2.

## What the reviewers ran

- **Rust:** a fuzzer over 9,000 generated and mutated scatter figures
  through `--route native` and `auto`: no panic, no hang, no crash. The
  findings below came from reading the code and from targeted inputs.
- **Parity:** 1,000 random gate-eligible figures rendered by both routes:
  872 identical, the rest refused by the gate. Then 139 hand-made probes at
  the gate's edges; six drew differently from plotly.js. After the fixes,
  all 139 match or are refused.
- **Benchmark:** reran `bench/native_bench.py` and `bench/fallback_memory.py`,
  and recomputed the headline numbers from the raw reports.

## Rust (crates/plotkiln, crates/plotkiln-cli)

| ID | Sev. | Finding | Status | What was done |
|---|---|---|---|---|
| R1 | high | `svg::escape` let XML-invalid characters (C0 controls, U+FFFE, U+FFFF) through, so a title with such a character made an SVG that usvg refuses | fixed | `escape` drops them (tab, newline and carriage return stay). The gate also refuses text with them (`unsupported_value`), so native never draws something plotly.js would draw differently. Test `gate_closes_what_the_phase_2_review_found` |
| R2 | high | A font family containing a backslash broke out of the CSS string in `font-family` (native `css_family` and the fallback's `normalizeFontFamily` in `js/src/dom.js`) | fixed | Native escapes `\` before `'` and the gate refuses families with `\`, `;` or control characters (`font_feature`). The fallback drops such family names. Escaping alone was not enough: usvg splits the style attribute at every `;`, even inside quotes |
| R3 | high | plotly.js's `linePoints` splits a line at a NaN point when `line.backoff` is set; the port did not, so the line was drawn through the gap | fixed | `scatter::backoff_split` ports the split; new test figure `line_nan_pixels.json` |
| R4 | high | No limit on text length or point count in the gate, so a figure could make usvg's text layout (superlinear in length) or the node count very slow | fixed | Gate limits: text over 1,000 characters is `unsupported_value`; over 100,000 points in total is `trace_feature`. The fallback still draws such figures, with its `--timeout` |
| R5 | med | The memory budget skipped figures whose fallback render failed, so a run of failures could grow memory unchecked | fixed | The budget runs after every figure that did not go native, failed or not |
| R6 | med | Over budget, the trim ran after every figure, costing time on each | fixed | A trim runs again only after memory has grown by another eighth of the budget (at least 16 MB). Checked with `--engine-recycle-mb 1`: 5 trims and 2 recycles over 45 figures, not 45 trims |
| R7 | med | `--engine-recycle-mb` times the worker count could overflow | fixed | `saturating_mul` |
| R8 | med | The budget divided by `--jobs` even when fewer workers could run (fewer figures than jobs) | fixed | Divides by `min(jobs, figures)` |
| R9 | med | `native_eligibility` did not check the size, so it could call a figure eligible that `render` then refuses | fixed | It checks the options and the effective size, as `render` does |
| R10 | med | Reading the engine heap after every fallback figure cost about 4 ms a figure (it walks the heap) | fixed | Read only when the budget acts |
| R11 | med | Every native submodule was public API | fixed | Hidden from the docs (`#[doc(hidden)]`); the module doc lists the public interface: `supply_defaults`, `render`, `NotEligible`, `Failure`, `NATIVE_TRACES`, `FEATURE_SETS`, `reason` |
| R12 | med | `docs/api/report-line.schema.json` and `docs/api/cli.json` still described phase 1 (no route fields, no stage times, no `not_eligible`) | fixed | Both schemas, `info.schema.json` and the CLI spec now list every phase-2 field, option, error kind, gate reason and route reason; checked against real report lines from all three routes |
| R13 | low | New public API (`engine_created`, `engine_heap`, `collect_garbage`, `recycle_engine`, `inspect_fallback`, `native_eligibility`, the `prepare` signature) was not recorded | fixed | `CHANGELOG.md` and `docs/plan/phase-02.md` |
| R14 | low | A panic in the defaults pass is reported as `not_eligible` with reason `native_bailed`, not as error kind `native` | documented | Under `auto` the fallback draws the figure, which is the point. Under `--route native` the kind is less precise than it could be |
| R15 | low | `auto` runs the gate on every figure although no feature set is on for `auto` yet, costing about 0.3 ms a figure | documented | Kept on purpose: reports say which figures would qualify, which is how phase 3 picks what to switch on |
| R16 | low | Dead fields and parameters (`Pass.xl`/`yl` in `plot.rs`, unused parameters in `axes.rs`) | fixed | Removed |

## Parity with plotly.js (native route)

| ID | Sev. | Finding | Status | What was done |
|---|---|---|---|---|
| P1 | high | An axis title of `""` with automargin: plotly.js still reserves room for it; native did not | fixed | `Axis.title_given` records whether a title was given at all; automargin uses it |
| P2 | high | Named items in a template's `layout.annotations` or `layout.shapes` are drawn by plotly.js; the gate only looked at the figure's own layout | fixed | The gate refuses named items in template arrays of layout components (`layout_component`) |
| P3 | med | Duplicate `tickvals` are drawn once by plotly.js and twice by native | fixed | Refused (`unsupported_value`) |
| P4 | med | `marker.size` strings like `"$60"`: plotly.js's `cleanNumber` turns them into numbers for autorange padding | fixed | Strings that are numbers only after `cleanNumber`'s cleanup are refused (`trace_feature`); plain non-numeric strings still pass, as plotly.js ignores them too |
| P5 | med | `marker.size` entries `true` or `[25]` are cast to numbers by plotly.js (`+v`) | fixed | Booleans, arrays and objects in `marker.size` are refused (`trace_feature`) |
| P6 | low | A `null` entry in `ticktext` is drawn as `null` by plotly.js and as an empty label by native | fixed | Native draws `null`; new test figure `ticktext_null.json` |

## Benchmark (bench/)

| ID | Sev. | Finding | Status | What was done |
|---|---|---|---|---|
| B1 | high | The headline warm median (7.6 ms) mixed 40 test figures written for the gate with the corpus; on the proxy corpus alone it was 9.3 ms, on plotly express figures 10.7 ms | fixed | `native_bench.py` reports the test figures, the template figures and the plotly express figures as separate rows, and judges the targets on the proxy corpus only |
| B2 | high | The pixel floor against upstream baselines and the native_diff results were not published | fixed | `native_pixels.py --baselines` scores both routes against plotly.js's baselines (`pixels-mocks.md`); `native-diff.md` is published |
| B3 | med | The target is "up to 1k points", but the target row counted every figure | fixed | The target rows use proxy figures with at most 1,000 points (typed arrays counted too) |
| B4 | med | `native_diff.py` reported false tick-count failures for axes with no tick labels, and read `*.golden.json` files as figures | fixed | An axis with no labels counts as 0; golden files are skipped |
| B5 | med | `fallback_memory.py` placed PSS samples by adding up figure times, which left the gaps between figures unaccounted | fixed | New report field `ms_start`; samples are placed by it. Trims and recycles are counted per block |
| B6 | med | D13 measured native memory as three separate processes, which cannot show growth across passes | fixed | One process over the list three times, peaks per pass |
| B7 | med | The cold sample (15 figures, every nth) was biased toward small figures and its p90 noisy | fixed | 30 figures spread evenly over the native set ordered by warm time; the report says the page cache is warm |
| B8 | low | The p90 used a rounding rule that differs from the usual nearest rank | fixed | Nearest rank (ceil(q n)) |
| B9 | low | `pixels-test-figures.md` was stale (116 figures) and the reports had no provenance | fixed | All pixel reports regenerated; `bench/results/phase2/provenance.json` records the commit, binary hash and commands |
| B10 | low | Edge cases: an empty native set, no Kaleido, a failing cold render or batch aborted the run with a traceback | fixed | Each is reported in the output instead |
| B11 | low | The pixel reports use different denominators (1,311 mock files versus the 963-figure corpus) without saying so | fixed | `bench/results/phase2/README.md` explains each denominator |
| B12 | low | No noise statement: run-to-run differences of up to about 10% were read as changes | fixed | Each report says so |

## Not changed

- The proxy corpus share (47/224, 21%) is below the 40% the phase-5 rule
  asks for. This is a planning fact, not a bug: phase 3 widens the gate
  (explicit axis ranges, `<br>` in titles, horizontal legends, marker
  symbols), chosen from the refusal counts.
