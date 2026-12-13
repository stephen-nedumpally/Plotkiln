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
