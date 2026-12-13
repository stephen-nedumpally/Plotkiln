# Phase 3 review: findings and fixes

Three reviewer agents checked the phase-3 build independently on 2026-12-13,
after `auto` started drawing approved tags natively (D11, commit
`8106437`). As in phase 2, each had one area: the Rust code (safety, limits,
public API), parity with plotly.js (does the native route draw what
plotly.js draws, now with bars, fills, dates, categories, rich text and
legend positions), and the benchmark and approval tools (is each number and
each approval what it says it is). Each reproduced what it reported;
scripts and probe figures stayed in the reviewers' scratch directories.

Status values as in phases 1 and 2: **fixed** (code changed and checked),
**documented** (kept, written down in `docs/KNOWN_ISSUES.md` with the
reason), **deferred** (planned for a named phase). All fixes are in the
commit that closes phase 3.

## What the reviewers ran

- **Parity:** about 2,800 generated figures across the new tags (fills,
  stacks, bars on every axis type, dates, categories, gaps, hidden traces),
  then about 20 sets of hand-made probes at the edges the generator hit,
  each through `bench/native_diff.py` and `bench/native_pixels.py`. Four
  root causes drew differently from plotly.js (P1 to P4 below); every probe
  that showed them now draws the same pixels as the fallback or is refused.
- **Rust:** read the new modules and fed targeted inputs: very long and
  nested category names, 100,000 per-point symbols, 20,000-point stacks,
  `dtick` values at the edge of the date range, `PLOTKILN_NATIVE_DENY`
  against category names with entities.
- **Benchmark:** recomputed the D11 approvals from the raw inputs, then
  tried to make `bench/approve.py` approve a tag it should not, and reran
  the `bench/tag_bench.py` rows that carry headline numbers.

## Parity with plotly.js (native route)

| ID | Sev. | Finding | Status | What was done |
|---|---|---|---|---|
| P1 | high | `tozero` padding was applied on date and category axes. plotly.js's `findExtremes` honours it only on linear axes (`autorange.js`), so fills to zero, stacks and bars on a date or category size axis got a range that reached zero | fixed | `scatter::calc_axis_expansion`, `cross_trace_calc`, `stack_group` and `bar::set_base_and_top` / `stack_bars` take whether each axis is linear. New fixtures `fill_tozerox_date`, `fill_tozeroy_caty`, `stack_val_date`, `bar_date_size`, `bar_stack_date_size`, `bar_cat_size_h` |
| P2 | high | `tonextx` / `tonexty` across a gap closed the shape with `Z` where plotly.js joins with `L`: the fill direction came from the trace's own fill only for some fills | fixed | The fill direction is the last letter of `fill` for every fill, as in plotly.js. Fixtures `tonexty_gap`, `tonextx_gap`, `tonexty_gap_connect` (with legend SVGs) |
| P3 | high | A bar trace with `visible: false` still switches off grid lines and the zero line on its position axis in plotly.js (`noGrids`); native drew them | fixed | The defaults pass records the position axis of an invisible bar trace before it returns. Fixture `bar_visible_false_grid` |
| P4 | high | `bench/native_diff.py` did not compare grid lines, zero lines or axis lines, so P3 passed every anchor | fixed | New `axes` category: every `xgrid`, `ygrid`, `xzl`, `yzl`, `xlines-*` and `ylines-*` path (count and geometry) against the fallback's own SVG of the figure. Checked: with the P3 fix taken out, `bar_visible_false_grid` fails on `axes/xgrid`; with it, all 249 compared fixtures are identical |
| P5 | low | The figure title's `dy` was folded into `y`, so the title's markup differed from plotly.js's (same pixels) | fixed | `draw::Text` carries `dy`; the title writes `0em`, `0.35em` or `0.7em` as plotly.js does. The unit test now compares the element as written. 86 SVG hashes changed for this one attribute; pixels unchanged |
| P6 | low | `docs/KNOWN_ISSUES.md` still described phase 2 | fixed | Rewritten for phase 3 |

## Rust (crates/plotkiln)

| ID | Sev. | Finding | Status | What was done |
|---|---|---|---|---|
| R1 | high | Category names skipped the gate's text checks: no length or nesting limit (a 100,000-character name made the text layout very slow), and a name with entities or markup did not carry the `rich_text` tag, so `PLOTKILN_NATIVE_DENY=rich_text` did not refuse it | fixed | `finish_categories` runs `check_text` on every category name. A name like `a < b`, which is not markup, still draws natively; a 100,000-character name is refused in about 10 ms. Fixture `cat_entities` |
| R2 | high | Per-point marker symbols joined the whole array for every point, quadratic in the point count (100,000 points took over 300 s) | fixed | An array of two or more symbols is resolved once. The same figure now takes 1.0 s |
| R3 | med | `autorangeoptions`, `minallowed`, `maxallowed` and `include` on a category axis were accepted but not ported for categories | fixed | Refused (`category_feature`) |
| R4 | med | Stacked scatter traces and per-point marker sizes go through quadratic steps (`Vec::insert`, array padding) | fixed | The gate refuses a figure whose stacked points plus per-point-size points exceed 20,000 (`trace_feature`); at the limit it renders in 0.3 to 0.8 s |
| R5 | med | There is still no time limit on a native render | documented | The gate's limits (text length, total points, the 20,000-point cap above) keep the measured worst cases near 1 s. A wall-clock limit is planned with the phase-4 work on large figures |
| R6 | med | `increment_month` overflowed for huge `dtick` values and did not return NaN outside plotly.js's date range (±8.64e15 ms) | fixed | Ported the limits; figures with such `dtick` values now draw the same as the fallback |
| R7 | low | Found while fixing R1: the drawing step refused any tick label containing `<`, even plain text such as `a < b` | fixed | The check parses the label and refuses only real markup the gate did not admit; the refusal says so |
| R8 | low | Under `auto`, a figure refused late (after the gate) kept the tags of the gate's pass in its report line | fixed | `features` and `feature_set` are null on a late refusal, as for any refusal |
| R9 | low | `axes`, `bar`, `calc`, `convert`, `dates` and `rich` were public API; `NATIVE_TRACES` did not list `bar`; dead code (`DateRound::as_js`, `type_name`, `as_bar`) | fixed | Hidden from the docs, `bar` added, dead code removed |
| R10 | low | The plan named a gate code `colorbar` for numeric colour arrays; it was not added | documented | Those figures are refused under the existing codes (`trace_feature`, `bar_feature`), which name the attribute in the detail. A separate code would change no routing |
| R11 | low | `uniformtext` stayed on the ignore list although the plan said it would be coerced | documented | It only affects bar text, which the gate refuses (`bar_feature`), so ignoring it cannot change a native drawing. It is coerced when bar text is ported |

## Benchmark and approvals (bench/)

| ID | Sev. | Finding | Status | What was done |
|---|---|---|---|---|
| B1 | high | `approve.py` passed a carrier that native_diff never compared, so a missing diff run looked like zero mismatches | fixed | Every carrier must be compared; one that was not fails the tag ("not compared") |
| B2 | high | A native picture that could not be compared with the reference (size mismatch, missing, error) dropped out of the evidence instead of counting against native | fixed | It counts as outside both limits. Carriers without a reference picture are counted per tag in a new column |
| B3 | high | Native errors were only seen when native_diff reported them | fixed | Errors are read from the batch report, native_diff and native_pixels; an error whose tags are unknown fails every tag |
| B4 | med | The repeat-until-settled loop had no bound; figures outside the known corpora could count as a corpus | fixed | At most 20 rounds (an unsettled rule is an error); only mocks, proxy and realistic count as corpora |
| B5 | med | The per-tag `auto` rows grouped figures by whether `features` was null, which a late refusal made ambiguous | fixed | Grouped by route reason (`auto_native` or `auto_native_off`) |
| B6 | high | The `--jobs 4` rows and the synthetic baseline were single runs; reruns of the `--jobs 4` rows did not reproduce the published rates | fixed | `tag_bench.py` runs each whole-corpus row 3 times (`--batch-repeats`) and reports the median with the range and the load average before each run |
| B7 | med | The stored baseline did not say how it was made | fixed | It records the arguments, commit, date and load average; `--baseline` refuses a run with fewer synthetic repeats than the baseline used |
| B8 | low | Rows of a few figures showed a p90 that is only the largest time; the per-tag target was not stated; per-figure times were not kept | fixed | Rows under 10 figures are marked and show the largest time; each row says whether its median meets the 10 ms target; the JSON keeps every figure's median |
| B9 | low | Peak PSS is sampled every 5 ms and shares pages between processes; the reports read it as exact | fixed | The docstring and the results README say it is a close lower bound |
| B10 | low | The D11 inputs could not be rebuilt from the repository | fixed | `bench/collect_approvals.sh` rebuilds them and runs `approve.py` |
| B11 | low | The D11 README overstated two things: `line_shape` has 7 carriers outside the fixtures, not 13, and the proxy corpus has no reference pictures; `d12_svg_writer.md` said 20 runs where 17 were made | fixed | Reworded |

The reviewer's own recomputation agreed with the D11 approvals: all 530
carrier figures were compared, with zero mismatches. The approvals were
rerun with the fixed tools after the code fixes; see
`bench/results/phase3/approvals.md`.
