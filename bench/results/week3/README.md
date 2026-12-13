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

## D5: category axes

`type: 'category'` and autotyped string columns are native on x and y under
the tag `category_axis`: `categoryorder` `trace`, `category ascending`,
`category descending` and `array`, `1` and `"1"` as one category, `null`
gaps, category `tickvals`, `dtick` rounding and label thinning by tick font
size. Multicategory, by-value orders, `tickson: 'boundaries'`, `x0`/`dx` on
a category axis and odd category values (booleans, objects,
`Object.prototype` names) are refused with the new reason
`category_feature`.

- Newly native: 37 figures, each identical to plotly.js at every anchor and
  pixel-identical to the fallback at pixelmatch threshold 0. Ten are from
  the corpora: nine proxy (`tmpl_automargin-zoom`,
  `tmpl_axes_category_ascending`, `tmpl_axes_category_categoryarray`,
  `tmpl_axes_category_categoryarray_truncated_tails`,
  `tmpl_axes_category_descending`,
  `tmpl_axes_category_descending_with_gaps`, `tmpl_axes_category_null`,
  `tmpl_category_dtick_3`, `tmpl_tick-datafn`) and one realistic
  (`scatter_wind_strength_frequency`). Twenty-seven are `category_*`
  fixtures added for this deliverable (two of them autotype linear and
  joined the untagged base list by hand).
- All native figures: default 98/99 (the 99th, `huge_values`, is refused
  after layout as before), proxy 164/164 (66 from the corpus), realistic
  134/134 (36 from the corpus) identical at every anchor;
  `native_diff_proxy_d5.md`, `native_diff_realistic_d5.md`. Pixels at
  threshold 0: proxy corpus 66/66, realistic corpus 36/36, fixtures 98/98.
- The defaults test now compares `type` and the full `_categories` list of
  every fixture against plotly.js; all 99 match.
- `axis_type` refusals: proxy 35 to 20, realistic 25 to 23. One proxy
  figure (`tmpl_multicategory2`) is refused with `category_feature`. The realistic figures that still
  stop at `axis_type` are date axes (D6); the rest of the old category
  refusals now stop at a later reason (legend layout, subplots, bar).
- Native text against Chrome (Kaleido): 1825 anchors on 36 realistic
  figures, largest 0.485 px, none over 0.5 px.
- Fallback self-check (`--candidate fallback --strict`): default 99/99,
  realistic 295/295 (the four WebGL and splom figures fail in the fallback
  as before).
- No hash of an earlier native figure changed; 37 entries were added to
  `tests/data/native_svg_hashes.json`.
- Found on the way, all in code the base already used: autotype skipped a
  trace that draws nothing (one column empty) whose other column plotly.js
  reads; autotype counted numbers with
  `isNumeric` instead of `cleanNumber`; the junk cleanup used Rust's
  whitespace set instead of JavaScript's. None changed an earlier figure.
- Checked against plotly.js before porting: a sorted category order with a
  trace that has no array on that axis (even a hidden one) makes plotly.js
  throw, so the gate refuses it; hidden and empty traces still add their
  values to a sorted order, while only drawn traces add values in calc.

## D6: date axes

`type: 'date'` and autotyped date-string columns are native on x and y
under the tag `date_axis`: automatic ticks from milliseconds to years,
`M<n>` and millisecond `dtick`s with plotly.js's `tick0` defaults, the
two-line labels with their `<br>` head, `tickformat` in the subset
plotly.js's d3-time-format build reads, date `tickvals`, date range strings
(equal ends split by one second) and `null` gaps. Non-gregorian calendars,
`ticklabelmode: 'period'`, `rangebreaks`, range selectors,
`tickformatstops`, numeric (millisecond) dates, two-digit years and odd
values are refused with the new reason `date_feature`.

- Newly native: 57 figures, each identical to plotly.js at every anchor and
  pixel-identical to the fallback at pixelmatch threshold 0. Twenty-two are
  from the corpora: four proxy (`px_line_dates_365`, `px_line_stocks_600`,
  `tmpl_automargin-large-margins-horizontal`,
  `tmpl_automargin-minreducedwidth`) and eighteen realistic (the
  `line_stocks_*`, `line_hourly_load*`, `line_daily_visits*`,
  `line_monthly_revenue*` and `line_go_*` figures). Thirty-five are `date_*`
  fixtures added for this deliverable.
- All native figures: default 133/134 (the 134th, `huge_values`, is refused
  after layout as before), proxy 203/203 (70 from the corpus), realistic
  187/187 (54 from the corpus) identical at every anchor;
  `native_diff_proxy_d6.md`, `native_diff_realistic_d6.md`. Pixels at
  threshold 0: proxy corpus 70/70, realistic corpus 54/54, fixtures
  133/133.
- Share of each corpus drawn natively: proxy 70 of 224 (31.3%, was 29.5%),
  realistic 54 of 200 (27.0%, was 18.0%).
- `axis_type` refusals: proxy 20 to 3, realistic 23 to 4; every one left
  is a log axis. In the proxy corpus, 10 figures now stop at `date_feature`
  (six `axes_breaks` figures for `rangebreaks`, `tmpl_32` and
  `tmpl_range_selector` for millisecond range ends, `tmpl_tickformatstops`,
  `tmpl_ticklabelposition-4` for `ticklabelmode: 'period'`) and three
  `automargin` figures at `rich_text`. One realistic figure
  (`line_go_stocks_two`) now stops at `legend_layout`.
- Native text against Chrome (Kaleido): 2676 anchors on 54 realistic
  figures, largest 0.485 px, none over 0.5 px.
- Fallback self-check (`--candidate fallback --strict`): default 134/134,
  realistic 330/330 (the four WebGL and splom figures fail in the fallback
  as before).
- The date library is checked against plotly.js 4.3.1's `lib/dates.js`
  run under Node on more than 4,400 cases (`dateTime2ms`, `ms2DateTime`,
  `isDateTime`, `incrementMonth`, `formatDate` and the d3 formats);
  `tests/data/dates/dates_golden.json`.
- No hash of an earlier native figure changed; 57 entries were added to
  `tests/data/native_svg_hashes.json`.
- Kept out on purpose: plotly.js reads dates given as numbers, and
  two-digit years, through the browser's clock and time zone, so the same
  figure draws differently on different machines. The fallback pins
  neither; until it does (a possible `js/src/utc.js` shim), the native
  route refuses them rather than pick one answer.
