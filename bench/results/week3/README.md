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

## Rich text (D3, measured 2026-12-13)

The gate now admits the subset of plotly.js's pseudo-HTML that
`svg_text_utils.js` turns into plain `<tspan>`s (`<br>`, `<b>`, `<i>`, `<em>`,
`<sup>`, `<sub>`, `<span style>` with fill, font-size, font-weight,
font-style and font-family, and the named and numeric entities), under the
`rich_text` tag. Links, `<s>`, `<u>`, MathJax, templates and unknown tags
stay refused with reason `rich_text`. `exponentformat: 'power'` is admitted
under the same tag; `'B'` past 1e15 still writes `<sup>` labels the gate
cannot foresee, so those figures stay refused after layout
(`tick_label_style`).

- Newly native: 12 figures, each identical to plotly.js at every anchor and
  pixel-identical to the fallback at pixelmatch threshold 0. Four are from
  the corpora (`tmpl_automargin-multiline-titles`,
  `tmpl_legend_valign_middle`, `scatter_experiment_trendless_3`,
  `scatter_tips_color_time`), eight are fixtures added for this deliverable
  (`rich_*`, multi-line titles, axis titles with and without standoff,
  legend names and title, styles and entities, multi-line tick labels at
  0, ±45 and ±90 degrees) plus `exponent_power`.
- All native figures, three sets: default 51/51, proxy 100/100 (49 from the
  corpus), realistic 80/80 (29 from the corpus) identical at every anchor;
  `native_diff_proxy_d3.md`, `native_diff_realistic_d3.md`.
- Native text against Chrome (Kaleido): 1392 anchors on 29 realistic
  figures, largest 0.485 px, none over 0.5 px.
- No hash of an earlier native figure changed; 12 entries were added to
  `tests/data/native_svg_hashes.json`.
- The 20 realistic figures week 2 refused for `rich_text` mostly carry
  other refusals too (category or date axes, subplots, bar traces); they
  now stop at those, which D4 to D9 address.

## D4: explicit axis ranges

`range` (both ends, one end `null`, reversed), every `autorange` mode,
`minallowed`/`maxallowed` and `autorangeoptions` are native under the tag
`axis_range`. A range with fewer than two items, a non-number end and
`insiderange` stay refused with `axis_range_explicit`.

- Newly native: 34 figures, each identical to plotly.js at every anchor and
  pixel-identical to the fallback at pixelmatch threshold 0. Fourteen are
  from the corpora: eight proxy (`tmpl_30`, `tmpl_animation`,
  `tmpl_axes_range_manual`, `tmpl_bubble_markersize0`,
  `tmpl_gl2d_ultra_zoom`, `tmpl_line_grid_color`, `tmpl_line_grid_width`,
  `tmpl_tick_attributes`) and six realistic (`line_gap_pop_canada`,
  `line_gap_pop_japan`, `scatter_gap_1977`, the two
  `scatter_iris_sepal_width_sepal_length` figures,
  `scatter_tips_color_day`). Twenty are `range_*` fixtures added for this
  deliverable.
- All native figures: default 71/71, proxy 128/128 (57 from the corpus),
  realistic 106/106 (35 from the corpus) identical at every anchor;
  `native_diff_proxy_d4.md`, `native_diff_realistic_d4.md`. Pixels at
  threshold 0: proxy corpus 57/57, realistic corpus 35/35, fixtures 71/71.
- `axis_range_explicit` no longer refuses any corpus figure (18 proxy and
  7 realistic before). The other 11 of those 25 now stop at a later
  reason (layout components, legend layout, tick label style and others).
- Native text against Chrome (Kaleido): 1722 anchors on 35 realistic
  figures, largest 0.485 px, none over 0.5 px.
- Fallback self-check (`--candidate fallback --strict`): default 72/72,
  realistic 268/268 (the four WebGL and splom figures fail in the fallback
  as before).
- No hash of an earlier native figure changed; 34 entries were added to
  `tests/data/native_svg_hashes.json`.
- Found on the way: the `info_array` coerce dropped a trailing `null`
  item, so `range: [-3, null]` read as one item. plotly.js keeps an
  explicit `null` for an `any` item; the port now does too.
