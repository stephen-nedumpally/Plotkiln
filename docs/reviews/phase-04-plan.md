# Phase 4 plan review

Draft v1 of [the phase-4 plan](../plan/phase-04.md) was reviewed on
2026-12-14 by four agents, each working alone, from one angle:
architecture, parity, scope and measurement, performance. They read the
plan, the native code and the plotly.js source at commit `86000aab`, and
ran measurements in `/tmp` only. Nothing in the repository was changed by
the reviewers. This page lists every finding and what was decided; the
plan was rewritten as v2 with these decisions.

Totals: 45 findings (architecture 12, parity 12, scope 11, performance
10). All 45 were acted on. Four moved work to phase 5 or later (S6, and
with it D7 error bars, scatter text mode, the general number formatter and
scattergl drawing); none was rejected. Deliverable numbers in the
Decision columns are v2's (D0 structure, D1 histogram, D2 box, D3 log
axes, D4 colour, D5 violin, D6 evidence, D7 bar text, D8 PNG encoding, D9
limits, D10 small widenings).

## Architecture (A)

| # | Sev | Finding | Decision |
|---|---|---|---|
| A1 | high | No structure step: four modules and three components would land on a core built for scatter and bar on two linear axes. | Adopted. New D0 "structure", first, byte-identical on every phase-3 native figure (committed hash test). |
| A2 | high | Log axes break the assumption that calc and linear values are the same: `AxisGeom` has no type, `c2p` is `l2p`, `find_extremes` is linear-only with symmetric pads, `dtick` is a float with months bolted on, and `Tick` has no per-label font size or offsets (`formatLog`). | Adopted in D0: a scale with `c2l`, `l2c`, `c2p(clip)`; `Dtick` as an enum (number, months, log forms); `Tick` with font size and dx/dy. D3 (log) is then only the feature. |
| A3 | high | Calc state is private to bar: the minimum-dtick logic, `Cross::bar()` panics for other traces, no colour-axis gathering, no error-bar pass after cross-trace calc. | Adopted in D0: a shared `CalcState` (per-axis minimum dtick in module order, colour axes, box and violin counts). Histogram is a bar-like trace through bar's one cross-trace path, with `width1` and zero-height handling. |
| A4 | high | Defaults have no cross-trace stage; alignment groups are private to bar; autotype ignores box names and positions; the dispatcher is hard-wired to scatter and bar. | Adopted in D0: cross-trace defaults in module order with a shared alignment-group registry, module-aware autotype and category sources, one defaults file per module. |
| A5 | high | A colour bar needs an axis not tied to the subplot, gradient definitions in the draw tree, calc state in the margin pushers, and a stable id. | Adopted: axis instances built from a domain and free position, `defs` with gradients in the SVG writer, margin pushers and the legend take calc state (D0); a fixed colour-bar id in D4. `xref`/`yref: container` gated. |
| A6 | med | The legend is missing: box, violin and strip swatches, colour-scale swatch colour from calc. | Adopted: swatches and their goldens are part of "done when" for D2, D5, D4 and D7. |
| A7 | med | Order: bar text templates use the hover formatter, which needs final axis state; `draw_layers` has no tick state or measurer; histogram autobin calls tick functions on dummy axes, log included. | Adopted: order is D0, D3 log, D1 histogram, D2 box, D5 violin, D4 colour, D7 bar text ; `draw_layers` gets axis layouts and the measurer in D0. |
| A8 | med | Tags: `colorbar` mixes per-point colour and a layout part; histogram and violin escape `PLOTKILN_NATIVE_DENY=bar`/`box`; D9 tags undecided; narrowed codes change meaning. | Adopted: separate `colorscale` and `colorbar`; a histogram records `histogram` and `bar`, a violin `violin` and `box`; every tag named in the plan; each narrowed code recorded in `cli.json` and the changelog; colour bars leave `layout_component`. |
| A9 | med | `Tag` is an exhaustive public enum with `ALL: [Tag; 9]` and `TagSet(u32)`; schemas list `route_reason` values; scattergl is refused in `prepare` before routing. | Adopted: `#[non_exhaustive]` on `Tag`, `ALL` as a slice, `u64` storage, schema and `cli.json` edits listed in the API section. scattergl drawing moved out (S6), so `prepare` is unchanged. |
| A10 | med | The native time limit promised for phase 4 (phase-3 review R5) is missing. | Adopted with F8: new deliverable D9 "limits". |
| A11 | low | Ceiling counts first reasons only; `%{value}` missing from D6. | Adopted: per-deliverable gain table with all reasons; template variables listed in D7. |
| A12 | low | Histogram allows error bars; components belong together. | Adopted: histogram error bars gated (error bars moved out); colour scale and colour bar go under `native/components/`; box exports its position-offset step for violin. |

## Parity (P)

| # | Sev | Finding | Decision |
|---|---|---|---|
| P1 | high | `find_extremes` lacks asymmetric pads swapped by the axis direction, `vpad`, array pads, the log filter and clip; box and bar outside text need them. | Adopted: full port of `findExtremes` in D0, with `_extremes` per trace in the goldens. |
| P2 | high | Phase 4 adds non-integer `Math.pow` and `Math.exp` (KDE, autobin, log labels, contrast); about 10% of results differ in the last bit between V8 and libm, and goldens come from QuickJS (libm). | Adopted: native follows V8 (what Kaleido and browsers run) through a port of fdlibm `exp` and `pow` with a value table from Node as a test; fields that depend on them are compared within 4 ulp in `native_diff`, and the fallback's difference is a known issue. |
| P3 | high | Log axes clip non-positive values in bars, fills, box paths and bar text; D4 v1 said only "dropped". | Adopted: the clip mode is named in D3 with fixtures (log histogram with empty bins, bars on log, fill to zero on log). |
| P4 | high | Template values without a format go through the axis hover formatter; `%{value}`, `%{label}` and the `*Label` forms are missing; the minus sign differs from tick labels; numeric `text` is `String(number)`. | Adopted in D7 with the listed fixtures. |
| P5 | high | Histogram autobin traps: shared bins across bingroups when not overlay, missing values counted in one place and not another, several quirks to copy as written; the category `histfunc` gate refuses a common px figure. | Adopted: each trap listed in D1 with fixtures; the category `histfunc` gate removed (with S7). |
| P6 | high | Box jitter: one seed per trace, sequence continues across boxes, recursion skips values, default `boxpoints` outliers, `sd` NaN unless sd mode, group width rules, median clamp, fence rounding. | Adopted: each listed in D2 with the named goldens. |
| P7 | high | Bar text needs `_outmost`, the outside-to-inside rule, `estimateAxisPaddingForText`, WCAG contrast for inside colour, two-pass uniformtext, and the fit test with bounding boxes. | Adopted as must-haves of D7. |
| P8 | high | Log tick labels vary per label (`formatLog`: sizes 0.75 and 1.25, dx/dy, hover branch, `toExponential`). | Adopted: full `formatLog` port with `minorloglabels`; per-label size and offsets in the goldens. |
| P9 | med | Colour-scale interpolation and colour-bar layout details (d3 v3 clamp and bisect, `snap01`, coloraxis ranges, gradient stop format, title size, a fill-rect quirk, width from a group bounding box). | Adopted: listed in D4; the `~f` format is ported with it; the colour bar group box in the goldens. |
| P10 | med | Error bars: calc after cross-trace calc, histogram allowed, `tozero` opts, scatter x padding, date skips. | Error bars moved out (S6); these notes are kept in the plan's "later" section. |
| P11 | med | Violin: figure-wide scale groups, `stdev` quirk, `linearized` line points and smoothing, unrounded one-sided ends, reseeded jitter. | Adopted in D5 with goldens. |
| P12 | med | d3-format wrappers (`adjustFormat`, locale from `separators`, `toPrecision`). | The general formatter moved out (S6); kept in "later" with the differential-table test idea. |

## Scope and measurement (S)

| # | Sev | Finding | Decision |
|---|---|---|---|
| S1 | high | A `tmpl_X` proxy figure is mock `X` with a template, so proxy references double-count mocks; native is pixel-identical to the fallback everywhere, so the evidence count is the only rule that can stop a tag. | Adopted: a proxy `tmpl_` figure and its mock count as one source for the 10-figure count and for the two-corpus count; `px_` proxy figures count normally. Targets stated with and without twins. |
| S2 | high | The evidence set as written can be one of the two corpora, has no cap, picks its tags after the fact, and `approve.py` would need a rule change. | Adopted: the set is never one of the two corpora; at most 4 of the 10 evidence figures; tags named now; specs by rule; hashes committed before D1; every generated figure is a carrier; approvals shown with and without the set; tests in `approve.py`. |
| S3 | high | The phase-5 note is wrong: the proxy gate share (44.6%) has not met 50%. | Adopted: corrected. |
| S4 | med | Ceiling table: one figure counted twice, `other_timeline` placed in phase 4 though no deliverable covers it. | Adopted: per-deliverable gain table; `other_timeline` later. |
| S5 | med | Targets hinge on histogram and box; proxy has no histogram or box figures. | Adopted: explicit "histogram approved" and "box approved" targets; a failing sub-feature may be gated instead of losing the tag; proxy gate at least 50% (must); proxy `auto` share reported. |
| S6 | med | Too much scope for the value: error bars and scatter text add 1 realistic figure, the general formatter 0, scattergl drawing 2 with a default of no. | Adopted: those move out; bar text, violin and the small widenings are should. |
| S7 | med | Gating category `histfunc` refuses `px.histogram(x=cat, y=num)`. | Adopted (with P5). |
| S8 | med | Tool changes for D0 and D12 are unlisted and untested. | Adopted: listed, each with a test that fails without it. |
| S9 | low | Per-tag 10 ms medians on 1 to 5 figures are noise. | Adopted with F10: judged only at n of at least 5, with the range over runs. |
| S10 | low | Exit criteria do not track approvals per tag. | Adopted: per-tag table with evidence-set share and twin-free count. |
| S11 | low | `colorbar` mock evidence is mostly the horizontal `h-colorbar` family; real figures use px's vertical bar. | Adopted: at least 3 independent vertical colour-bar figures required. |

## Performance (F)

| # | Sev | Finding | Decision |
|---|---|---|---|
| F1 | high | Several new tags cannot meet 10 ms whatever the native code does: their floor (SVG parse, raster, PNG) is already above it. | Adopted: results get a floor column; new tags are judged on native overhead and total against the floor. |
| F2 | high | All realistic PNGs are opaque but encoded as RGBA with adaptive filters; RGB with filter Up at level 5 is about 1.7 ms faster and 6% smaller, enough for both phase-3 misses. | Adopted as new deliverable D8 "PNG encoding" (must). Pixels unchanged; PNG byte hashes change, recorded. |
| F3 | high | Single-process synthetic rows vary up to 40% between processes; numbers drift between sessions. | Adopted: each synthetic row in at least 5 fresh processes; regression checks are A/B against a scratch build of 9ff12b7 in the same session. |
| F4 | high | The baseline comparison silently skips new and refused rows, new rows would change the data of existing ones, and `--write-baseline` would overwrite phase 3's file. | Adopted: own seeded generator per new row, explicit "not in baseline" and "not native" rows (the latter a failure), new baseline under `bench/results/phase4/`, per-tag comparison on the frozen phase-3 set. |
| F5 | high | Violin KDE cost is samples times density points; the minimum bandwidth makes it seconds. | Adopted: `MAX_KDE_EVALS` in the gate, before any KDE, with a row at the limit. |
| F6 | high | Histograms can draw up to 1e6 bins. | Adopted: `MAX_HIST_BINS` estimated from start, end and size before edges are built. |
| F7 | med | Text costs about 3 times a marker; `MAX_POINTS` assumes markers. | Adopted: a weighted drawn-element budget. |
| F8 | med | The wall-clock limit fell out of the plan. | Adopted with A10 in D9. |
| F9 | med | Synthetic rows miss the expensive paths; the log row adds nothing. | Adopted: rows for violin 10k, date histogram 100k with month bins, colour scale with and without a bar, box with all points, log across many decades, one per gate limit. Text and error-bar rows moved out with their features. |
| F10 | low | Small-n tags would pass or fail on noise; scattergl speed not recorded. | Adopted with S9; scattergl recorded as unsupported with its count. |

