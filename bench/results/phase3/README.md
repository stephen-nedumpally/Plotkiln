# Phase 3 results

Filled in as the deliverables of `docs/plan/phase-03.md` land; D11 adds the
benchmark run itself.

## Before any phase-3 feature (measured 2026-12-13, after D1)

The phase-2 gate on the realistic corpus (`bench/corpus/realistic/`, 200
figures, D2), with the corpus frozen before any feature landed:

- gate-eligible: **28 of 200 (14.0%)**; full census in
  `realistic_gate_phase2.txt` and per figure in `realistic_gate_phase2.tsv`.
- `auto` routed natively: **27 of 200 (13.5%)** (one eligible figure is
  refused after layout); `plotkiln batch --list bench/corpus/realistic.txt
  -j 4`.
- refusals: trace_type 91, axis_type 23, rich_text 20, trace_feature 15,
  subplot 9, axis_range_explicit 7, legend_layout 3, and 4 figures with
  trace types no route in this build draws (scattergl, splom, parcoords).

On the proxy corpus (224 figures) the same gate takes 47 (21.0%). Phase-3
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
- The 20 realistic figures phase 2 refused for `rich_text` mostly carry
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

## D7: bar charts

Bar traces are native under the tag `bar`: vertical and horizontal, the
four `barmode`s, `bargap`/`bargroupgap`, offset and alignment groups,
scalar `width` and `offset`, per-bar colours, marker lines and opacity,
legendonly bars, bars beside scatter traces, on linear, category and date
axes. Text on the bars, rounded corners, `barnorm`, `base`, array widths and
offsets, colour scales, patterns and error bars are refused with the new
reason `bar_feature`.

- Newly native: 76 figures, each identical to plotly.js at every anchor and
  pixel-identical to the fallback at pixelmatch threshold 0. Forty are
  `bar_*` figures of the realistic corpus; thirty-six are `bar_*` fixtures
  added for this deliverable.
  The proxy corpus has no bar figure that passes the rest of the gate.
- All native figures: default 169/170 (`huge_values` is refused after
  layout as before), proxy 239/239 (70 from the corpus), realistic 263/263
  (94 from the corpus) identical at every anchor;
  `native_diff_proxy_d7.md`, `native_diff_realistic_d7.md`. Pixels at
  threshold 0: proxy corpus 70/70, realistic corpus 94/94, fixtures
  169/169.
- Share of the realistic corpus drawn natively: 94 of 200 (47.0%, was
  27.0%). Proxy unchanged at 70 of 224.
- `trace_type` refusals in the realistic corpus: 102 to 51. Of the 51 bar
  figures, 40 are native, five stop at `bar_feature` (text on the bars in
  three, numbers for a colour scale in `marker.color` in
  `bar_gap_lifeexp_japan_color`, `base` in `other_timeline`), four at
  `subplot` (facets) and two at `legend_layout`.
- Native text against Chrome (Kaleido): 4712 anchors on 94 realistic
  figures, none over 2 px; 35 anchors on seven bar figures are 0.5 to
  1.02 px off (a legend one pixel narrower, a long category label, rotated
  labels whose margin pushes one pixel less). The fallback route is off by
  the same amounts on the same anchors: the gap is in shared text
  measurement, not in the bar port (KNOWN_ISSUES).
- Fallback self-check (`--candidate fallback --strict`): default 170/170,
  realistic 366/366 (the four WebGL and splom figures fail in the fallback
  as before).
- New unit tests compare the bar port with plotly.js directly: every bar's
  `p`, `s` and `b`, each trace's `poffset`, `barwidth` and `_extremes`
  against the goldens' calcdata (`bar::tests::calcdata_matches_plotly`),
  and the bar and scatter groups of the whole native layout against the
  text of plotly.js's SVG (`trace_groups_match_plotly_svg`, groups written
  by `tests/data/scatter/make_expected.py`). The defaults test now checks
  bar traces and `barmode`, `bargap`, `bargroupgap`.
- Found on the way: plotly.js turns grid lines and the zero line off by
  default on the position axis of every bar trace (`noGrids` in cartesian
  `layout_defaults.js`, also for an empty bar trace). The first native
  draft drew them; the defaults test caught it, while native_diff did not,
  because it compares no grid lines (pixels and the new tests do).
- No hash of an earlier native figure changed; 76 entries were added to
  `tests/data/native_svg_hashes.json`.

## D8: line shapes, marker symbols, fills and stack groups

Landed in three parts. Part 1 (`line_shape`): steps, splines and
`line.simplify: false`. Part 2 (`marker_style`): all 55 marker symbols and
per-point marker arrays. Part 3 (`fill`): every `fill` mode with
`fillcolor`, stack groups with `orientation`, `groupnorm` and `stackgaps`,
and the fill swatch in the legend.

- Newly native: 58 figures, each identical to plotly.js at every anchor and
  pixel-identical to the fallback at pixelmatch threshold 0.
  - Part 1: four fixtures, two realistic figures, one proxy figure.
  - Part 2: five fixtures, two realistic figures, six proxy figures.
  - Part 3: 25 fixtures, seven realistic figures (`area_gap_oceania`,
    `area_go_stackgroup`, `area_go_tonexty`, `area_monthly`,
    `area_stocks_wide`, `area_gap_continent_pop`, `line_go_daily_fill`),
    six proxy figures (`tmpl_basic_area`, `tmpl_scatter_fill_no_opacity`,
    `tmpl_scatter_fill_self_opacity`, `tmpl_scatter_fill_self_next`,
    `tmpl_stacked_area_groups`, `tmpl_ultra_zoom_fill`).
- All native figures: default 203/204 (`huge_values` refused after layout
  as before), proxy 286/286 (83 from the corpus), realistic 308/308 (105
  from the corpus) identical at every anchor; `native_diff_proxy_d8.md`,
  `native_diff_realistic_d8.md`. Pixels at threshold 0: fixtures 203/203,
  proxy corpus 83/83, realistic corpus 105/105.
- Share drawn natively: realistic 105 of 200 (52.5%, was 47.0%), proxy 83
  of 224 (37.1%, was 31.3%).
- Native text against Chrome (Kaleido): 5271 anchors on 105 realistic
  figures, none over 2 px, 35 between 0.5 and 1.02 px (the same shared
  text-measurement gap as in D7).
- Fallback self-check (`--candidate fallback --strict`): default 204/204,
  realistic 400/400 (the four WebGL and splom figures fail in the fallback
  as before).
- The scatter SVG comparison (`trace_groups_match_plotly_svg`) now covers
  fill paths and their styles, stack groups, and the order in which
  plotly.js draws linked traces.
- Found on the way:
  - plotly.js's `crossTraceDefaults` removes `opacity` from a filled
    trace and from the trace its `tonext` fill reaches, so neither group
    nor legend layer carries an `opacity` style.
  - Every shown scatter trace sets the axis `_minDtick` to 0, which
    cancels the forced minimum `dtick` from bars. Fixture
    `bar_line_min_dtick`: plotly.js gives `dtick` 5 for the bars alone
    and 2 with the line, and the native route now does the same.
  - The fallback writes a fill's `stroke-width: 0` without a unit (its
    DOM shim), while a browser writes `0px`. The native route follows the
    fallback, the test reference (KNOWN_ISSUES).
- No hash of an earlier native figure changed; the 58 new figures were
  added to `tests/data/native_svg_hashes.json`.

## D9: legend placement and horizontal legends

One commit, tag `legend_position`: horizontal legends with row wrapping
(plain and grouped), any paper-coordinate `x`, `y` and anchors,
`itemwidth`, `entrywidth` (pixels or fraction), trace `legendwidth` and
every `title.side`.

- Newly native: 60 figures, each identical to plotly.js at every anchor and
  pixel-identical to the fallback at pixelmatch threshold 0.
  - 35 fixtures (`legend_h_*`, `legend_v_*`). The wrap fixtures come in
    pairs one pixel apart (`legend_h_wrap_589`/`590`, `_409`/`_410`,
    `legend_h_grouped_398`/`399`, `_519`/`_520`), so a wrap decided one
    pixel early or late shows as a different height.
  - 17 proxy figures, all plotly.js legend mocks
    (`tmpl_legend-row-group-height`, `tmpl_legend_horizontal_bg_fit`,
    `tmpl_legend_horizontal_one_row`, `tmpl_legend_horizontal_testwrap`,
    `tmpl_legend_horizontal_wrap-alll-lines`, `tmpl_legend_inside`,
    `tmpl_legend_itemwidth_dashline`, `tmpl_legend_large_margin`,
    `tmpl_legend_negative_x`, `tmpl_legend_negative_x2`,
    `tmpl_legend_negative_y`, `tmpl_legend_outside`, `tmpl_legend_style`,
    `tmpl_legend_x_push_margin_constrained`,
    `tmpl_legendgroup_horizontal_bg_fit`,
    `tmpl_legendgroup_horizontal_wrapping`,
    `tmpl_wrap_legend_horizontal_first-column`).
  - 8 realistic figures (`scatter_iris_sepal_width_petal_width_species`,
    `scatter_gap_1952`, `scatter_gap_2007`, `scatter_go_iris_by_species`,
    `line_go_stocks_two`, `line_gap_continent_means`,
    `bar_go_bar_and_line`, `other_tips_ecdf`).
- All native figures: default 238/239 (`huge_values` refused after layout
  as before), proxy 338/338 (100 from the corpus), realistic 351/351 (113
  from the corpus) identical at every anchor; `native_diff_proxy_d9.md`,
  `native_diff_realistic_d9.md`. Pixels at threshold 0: fixtures 238/238,
  proxy corpus 100/100, realistic corpus 113/113.
- Share drawn natively: proxy 100 of 224 (44.6%, was 37.1%; the phase-3
  target is 40%), realistic 113 of 200 (56.5%, was 52.5%).
- `legend_layout` refusals: proxy 23 to 6 (three legends taller than the
  plot, two with group titles, one with a second legend), realistic 11 to
  3 (all taller than the plot).
- Native text against Chrome (Kaleido): 5747 anchors on 113 realistic
  figures, none over 2 px, 41 between 0.5 and 1.02 px. The six new ones
  are in `scatter_iris_sepal_width_petal_width_species` and
  `other_tips_ecdf`, where the fallback is off by the same amounts: the
  shared text-measurement gap of D7, not the legend layout.
- Fallback self-check (`--candidate fallback --strict`): default 239/239.
- No hash of an earlier native figure changed; the new figures were added
  to `tests/data/native_svg_hashes.json`.

## D12: SVG writer savings

Points that repeat the same inherited style share it on their group;
details and numbers in `d12_svg_writer.md`.

- SVG text: realistic -27.9%, proxy -33.5%; 5,000 markers -45%, 100 bars
  -56%.
- `svg_write` about -18%, `svg_parse` -9 to -11% on the corpora (-23% on
  5,000 markers), whole-figure time -0.5% to -8%: rasterising and PNG
  encoding dominate.
- Every native figure is unchanged in pixels (fixtures by PNG bytes,
  corpora by pixelmatch at threshold 0) and in anchors.
- Not done: dropping the empty `g.point` of a blank bar. plotly.js writes
  it (with `d="M0,0Z"`), and the anchor comparison counts bar points
  against plotly.js's, so it stays.

## D11: `auto` approvals and speed by tag

Approvals: `approvals.md` and `approvals.json`, written by
`bench/approve.py`. Speed: `tag_bench.md` and `tag_bench.json`, written by
`bench/tag_bench.py`; the synthetic rows are also stored as
`synthetic_baseline.json`, the reference a later phase compares with
(`--baseline`, 15% flag).

- Approved for `auto`: `axis_range`, `bar`, `category_axis`, `date_axis`,
  `fill`, `legend_position`, `rich_text`. Every carrier figure matched
  plotly.js at every anchor (0 mismatches), and on the evidence figures
  the native route's within-0.1% and within-1% counts equal the
  fallback's for every tag.
- Not yet: `marker_style` and `line_shape`, with 5 evidence figures each
  (the rule asks for 10 from 2 corpora). Their 17 and 13 carriers all
  match plotly.js, but most are test fixtures, which never count: outside
  the fixtures there are 11 and 7, and the proxy corpus has no reference
  pictures, so its figures cannot be evidence either (corrected in the
  phase-3 review; this line had said only that pictures were missing).
- Text against Chrome (Kaleido SVG): `rich_text` 508 anchors, 15 over
  0.5 px, largest 1.00 px; `legend_position` 476 anchors, 6 over 0.5 px.
- `auto` draws 108/200 realistic figures natively (54%), 92/224 proxy and
  74/1311 mocks. No figure went native with an unapproved tag.
- Whole realistic corpus, one batch process: `auto` 22.5 figures/s with
  one worker and 80.3 with four; fallback alone 12.7 and 45.9. Peak PSS
  is about the same (38 against 43 MB with one worker), because the
  engine still loads for the figures that need it.
- Warm native time on the realistic corpus: median 9.2 ms, p90 12.8 ms,
  73/113 under 10 ms. Bars are the fastest tag (median 7.8 ms); fills
  have the longest tail (p90 36 ms, one large area chart).
- `--png-compression fast` takes the median to 5.7 ms (-37%) for PNGs
  67% larger.
- Synthetic rows: 1,000 markers 23 ms; open stars at 1,000 points 35 ms
  (path building and PNG size); per-point sizes 39 ms (rasterising);
  a 1,000-point spline 28 ms.

Inputs (not committed, 3.3 MB; since the phase-3 review
`bench/collect_approvals.sh` rebuilds them and runs `approve.py`): batch
reports with `--route native` and `--route auto` over the mocks, fixtures,
proxy and realistic corpora; `bench/native_diff.py` over mocks, proxy and
realistic; `bench/native_pixels.py` over mocks (plotly.js baselines),
proxy and realistic (Kaleido PNGs).

    python3 bench/approve.py --report native_<corpus>.jsonl ... \
        --diff nd_<corpus>.json ... --pixels px_<corpus>.json ... \
        --auto auto_<corpus>.jsonl ... \
        --md bench/results/phase3/approvals.md --json bench/results/phase3/approvals.json
    python3 bench/tag_bench.py --md bench/results/phase3/tag_bench.md \
        --json bench/results/phase3/tag_bench.json \
        --write-baseline bench/results/phase3/synthetic_baseline.json

## Phase-3 review (measured 2026-12-13, after the review fixes)

The review (`docs/reviews/phase-03.md`) changed the measuring tools, so
every number above that came from them was measured again. Inputs:
`bench/collect_approvals.sh /tmp/approvals` with the release build.

- Approvals unchanged: the same seven tags. `approve.py` now also fails a
  tag when a carrier figure was not compared, counts native errors that
  carry no feature tags against every tag, and lists evidence figures with
  no reference picture separately (none of the seven needed one).
  Carriers: `axis_range` 79, `bar` 99, `category_axis` 116, `date_axis`
  75, `fill` 51, `legend_position` 80, `rich_text` 31, all compared, 0
  mismatched. `line_shape` (13) and `marker_style` (17) still have 5
  evidence figures each.
- New anchors: `native_diff` now compares the grid, zero-line and axis
  line paths of the native SVG with the fallback's SVG for the same
  figure. Fixtures 249/249 identical (4,061 axis anchors), mocks 79/79,
  proxy 349/349, realistic 362/362. Before the fix for review item P3,
  `bar_visible_false_grid` fails here on `axes/xgrid/0`, so the check
  catches that bug.
- Pixels: mocks 79/79, proxy 100/100 and realistic 113/113 identical to
  the fallback's PNG.
- `auto` routing unchanged: 108/200 realistic, 92/224 proxy, 74/1311
  mocks drawn natively.
- Whole realistic corpus, one batch process, each row run three times
  (median, with the range): `auto` 22.34 figures/s with one worker
  (22.21 to 22.44) and 79.87 with four (79.63 to 80.89); fallback 12.60
  and 46.63. The earlier 80.3 was a single run. Peak PSS 38.1 against
  41.9 MB with one worker, 120.0 against 119.7 MB with four.
- Warm native time on the realistic corpus: median 9.58 ms, p90 13.26 ms,
  69/113 under 10 ms (73 before; the review added a load column, and the
  per-tag medians move by up to 0.4 ms between runs). The 10 ms median
  target is met for all figures, the base set, `axis_range`, `bar` (8.25
  ms), `category_axis`, `date_axis` and `fill`, and missed by
  `legend_position` (10.14 ms), `rich_text` (10.37 ms), and `line_shape`
  and `marker_style` (3 and 2 figures, shown with their maximum).
- `--png-compression fast`: median 5.79 ms, PNGs 67% larger.
- Synthetic rows: 0 of 17 more than 15% slower than the stored baseline,
  which was then rewritten with its machine, arguments, commit and date.
