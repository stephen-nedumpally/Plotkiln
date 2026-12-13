# Week 3 results

Filled in as the deliverables of `docs/plan/week-03.md` land; D11 adds the
benchmark run itself.

## Before any week-3 feature (measured 2026-12-13, after D1)

The week-2 gate on the realistic corpus (`bench/corpus/realistic/`, 200
figures, D2), with the corpus frozen before any feature landed:

- gate-eligible: **28 of 200 (14.0%)**; full census in
  `realistic_gate_week2.txt` and per figure in `realistic_gate_week2.tsv`.
- `auto` routed natively: **27 of 200 (13.5%)** (one eligible figure is
  refused after layout); `plotkiln batch --list bench/corpus/realistic.txt
  -j 4`.
- refusals: trace_type 91, axis_type 23, rich_text 20, trace_feature 15,
  subplot 9, axis_range_explicit 7, legend_layout 3, and 4 figures with
  trace types no route in this build draws (scattergl, splom, parcoords).

On the proxy corpus (224 figures) the same gate takes 47 (21.0%). Week-3
targets: proxy at least 40%, realistic auto-routed at least 35%.

## Ground truth for the new parts (D10, measured 2026-12-13)

`bench/native_diff.py` now also compares, per subplot, the trace layers in
drawing order (`layers`) and, per trace, every fill, line and point path
(`geometry`: commands exactly, numbers within 0.01 px). The expected side
comes from `plotkiln inspect`, whose dump (js/src/entry.js) gained
`calcdata`, `layers` and `drawn_traces[i].geometry`; the fallback SVG
output did not change. With `--kaleido bench/corpus/realistic_refs` it also
reads Kaleido's SVG and reports how far the native text anchors sit from
Chrome's (report only, never a failure).

- Self-check, `--candidate fallback --strict`: 196 of 196 compared figures
  identical at every anchor on the realistic corpus (the other 4 carry WebGL
  trace types the fallback bundle leaves out), and the default corpus clean.
- Native, before any feature: 27 of 27 eligible realistic figures identical
  at every anchor, geometry included (3226 path anchors).
- Native text against Chrome: 1279 anchors on 27 figures, largest delta
  0.485 px, none over 0.5 px.
  `native_diff_realistic_d10.md` / `.json`.

The slack at wrap and overlap decisions (flagged under 2 px) is measured
once those decisions exist natively: the legend wrap with D9 and title
wrapping with D3. Until then there is no native decision to measure.
