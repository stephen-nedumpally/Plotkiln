# Phase 4 review: findings and fixes

Three reviewer agents checked the phase-4 build on 2026-12-14, after D10
and before D12 (commit `3afb98f`). As in phases 2 and 3, each had one area:
the Rust code (hostile and oversized figures, limits, public API), parity
with plotly.js (histograms, boxes, log axes, colour scales and colour bars,
`margin.pad` and title automargin), and the evidence and benchmark tools.
The fixes are in commit `470aed0`; D12 then measured the fixed build.

This log is written from that commit, the changelog and the code comments
that cite each finding. The reviewers' own reports and probe scripts stayed
in their scratch directories and were not kept in the repository, so
severities are not given here. B12 is listed from the session notes; B13
is not cited anywhere in the repository and is not listed.

Status values as in earlier phases: **fixed** (code changed and checked),
**documented** (kept, written down in `docs/KNOWN_ISSUES.md` with the
reason). Nothing was deferred to a later phase: development is paused
after phase 4.

## What the reviewers ran

- **Parity:** 4,781 generated probe figures against plotly.js through
  `bench/native_diff.py` and `bench/native_pixels.py`; 3,440 of the 3,496
  the gate admitted were identical before the fixes. The fixes below
  cover what they found.
- **Rust:** read the new modules and fed hostile and oversized figures.
  The reviewers' 290 stress figures took 208 s in total before the fixes
  and 14 s after, none over 1 s (six that had run 14 to 30 s are refused
  in under 0.2 s).
- **Benchmark:** tried to make `bench/approve.py` approve a tag it should
  not, and checked the inputs of `collect_approvals.sh` and the
  `tag_bench.py` rows that carry D12's numbers.

## Parity with plotly.js (native route)

| ID | Finding | Status | What was done |
|---|---|---|---|
| Q1 | The zero line was not drawn with bars or fills: plotly.js's `shouldShowZeroLine` has a `hasBarsOrFill` term that the port left out. Live under `auto` | fixed | Ported; 26 probe figures now match plotly.js in `native_diff.py` and in pixels; 9 `zeroline_*` fixtures. No hashed SVG changed |
| Q2 | Figures on which plotly.js throws in `setScale` ("Something went wrong with axis scaling") were drawn natively | fixed | With R7: the native route checks the same condition and stops with `Failure::PlotlyError` |
| Q3 | `native_diff.py` reported colour differences for markers plotly.js drops on a log axis and for open symbols | fixed | Those markers are left out; open symbols are compared on the stroke |
| Q4 | QuickJS's `Math.pow` can change a visible label (the fallback prints `9.999999999999999e+39` where V8 and the native route print `1e+40`) | documented | `docs/KNOWN_ISSUES.md` |
| Q5 | `native_pixels.py` and `native_diff.py` could wait on a stalled fallback render | fixed | `--timeout` passed to every plotkiln run, so such a figure fails as a fallback error |

## Rust (crates/plotkiln)

| ID | Finding | Status | What was done |
|---|---|---|---|
| R1 | The native deadline was not checked in layout: tick loops, label measurement, colour-bar draws and colour resolution could run past it | fixed | Checked in each layout round, each colour-bar draw, the tick loops, tick-label measurement and colour-scale resolution |
| R2 | The colour-bar count was unbounded, and each bar is a margin pusher drawn every round | fixed | At most 20 colour bars (`work_limit`) and 3,003 colour-bar ticks in all |
| R3 | A colour bar could be far longer than the figure, and the tick count was unbounded | fixed | A colour bar at most 20,000 px; at most 1,001 ticks on an axis or a colour bar (`work_limit`) |
| R4 | Colour scales with very many stops, and a scale domain rebuilt per point | fixed | At most 256 stops (`work_limit`); the domain is built once per scale |
| R5 | `tickvals` and `ticktext` arrays were unbounded | fixed | At most 1,000 on an axis or a colour bar (`work_limit`) |
| R6 | The native deadline did not respect the render's `--timeout`, and the fallback got a fresh timeout after a native attempt | fixed | The native deadline is the shorter of 10 s and `--timeout`; the fallback gets what is left |
| R7 | plotly.js's axis-scaling throw (see Q2) | fixed | `AxisGeom::check_scale` where plotly.js calls `setScale`; router reason `plotly_throws` |
| R8 | A colour range or `cmid` that is not finite was accepted | fixed | Refused (`unsupported_value`) |
| R9 | The drawn-element budget covered box figures only, with weights not taken from measurement | fixed | One weighted budget of 100,000 over every trace: a point 1, a bar or histogram bin 2, a box 10, a box mean line 4, a box point 1 |
| R10 | `native::Failure` could not gain variants without a breaking change | fixed | `#[non_exhaustive]` |
| R11 | Histogram colour arrays were resolved to their full length, past any bin that can be drawn | fixed | Resolved only up to twice `MAX_HIST_BINS` |
| R12 | A box mean that overflows would draw `undefined` into plotly.js's path, which the port does not write | fixed | Refused (`box_feature`) |
| R13 | Refusal details printed huge counts in full (301 digits) | fixed | Compact form (`1e300`) |
| R14 | Dead code in the alignment-group registry | fixed | The unused `group` accessor and its fields removed |
| R15 | `native::render` called without a deadline ran with none | fixed | It sets the 10 s default |

## Evidence and benchmark tools (bench/)

| ID | Finding | Status | What was done |
|---|---|---|---|
| B1 | `colorscale` and `colorbar` always occur together, so neither could ever pass alone | fixed | `approve.py` approves co-occurring tags as a group and shows them as approved jointly |
| B2 | `margin.pad` and title automargin were recorded under the approved `axis_range`, so `auto` drew them unmeasured | fixed | Own tag `margin_title`, not approved until measured (D12: not approved, evidence from the mocks only) |
| B3 | Which trace types each tag's evidence covers was not visible | fixed | Reported per tag (not gating) |
| B4 | The pixel check over the approved set could oscillate between runs of the fixpoint | fixed | Checked per figure over every carrier, independent of the set |
| B5 | A figure whose fallback picture could not be compared still counted as evidence | fixed | It is no evidence |
| B6 | Figures with identical `data` counted separately | documented | A twin- and duplicate-free count is reported; it does not gate (decision recorded here) |
| B7 | A native error whose report line had no tags was not tied to any tag | fixed | Its tags come from the `auto` report of the same figure |
| B8 | A batch report missing figures went unnoticed | fixed | `bench/check_inputs.py reports`: one line per figure, or the run stops |
| B9 | Reference pictures and evidence-set files were not checked against their manifests | fixed | `check_inputs.py refs` and a hash check in `approve.py`; a changed or missing set figure is a carrier that was not compared |
| B10 | Cited with Q3 and Q5 for the `native_diff.py` changes; colours that could not be matched to their trace passed silently | fixed | Reported as not compared (`colors_not_compared`), never as matching |
| B11 | `auto` report lines past the gate were not checked for tags | fixed | Every such line must have them |
| B12 | The native deadline has no CLI option | documented | `Renderer::set_native_deadline` exists in the library; the CLI uses min(10 s, `--timeout`). In `docs/KNOWN_ISSUES.md` |
| B14 | `plotkiln info`'s approved list was not compared with `approve.py`'s result | fixed | One line in the run; D12 shows them equal |

Also from this review, in `bench/tag_bench.py` (plan findings F1, F3, F4):
floor and native-overhead columns, tag medians judged only at n of at
least 5, synthetic rows in at least 5 fresh processes, A/B mode, and
`bench/test_tag_bench.py`.

## Checks after the fixes

From commit `470aed0`: `cargo test` (release) passes; fmt and clippy clean
with default features and with `--no-default-features`; `make_goldens.py
--check` 480/480; `gen_schema.py --check`; `legend_svg.py --check`; the
site `--check`; `test_approve.py` (31 tests) and `test_tag_bench.py` pass;
`native_diff.py` on the default fixtures 479/479 identical.
