# Changelog

All notable changes, newest first. Dates are UTC. The project follows
semantic versioning once it publishes a release; nothing is published yet.

## [Unreleased] - phase 4 (2026-12-14)

The native route now draws histograms, box plots, log axes, and colour
scales with colour bars, on a native core restructured for more trace
types, and `auto` uses it for six more feature tags: `marker_style`,
`log_axis`, `histogram`, `colorscale` and `colorbar` (approved as a pair)
and `box`, 13 in all. `auto` draws 140 of 200 realistic figures natively
(70.0%; phase 3 54.0%) and the gate admits 113 of 224 proxy figures
(50.4%; phase 3 44.6%). Every native figure in every corpus matches
plotly.js at every compared anchor and is pixel-identical to the fallback.
PNG encoding of opaque images is about 1.7 times as fast, which makes the
phase-3 native figures 21% faster at the median. The native route has a
time limit and work caps, each worst case measured under 1 s. Evidence
counting is stricter (twin rule, capped evidence set). A build review by
three agents (Rust code, parity, tools) found issues in each area; every
finding is fixed or documented (`docs/reviews/phase-04.md`). Numbers: `bench/results/phase4/README.md`.

Not built: violin (D5), bar text (D7) and D10's should parts (tall
legends, `xaxis.side` and `mirror`, minor ticks, legend group titles); not
built, development paused. `line_shape` is one evidence source short of
approval (9 of 10) and `margin_title` has evidence from the mocks only, so
`auto` sends both to the fallback.

**Development is paused after this phase** (owner's decision,
2026-12-14). Phase 4 is the last phase built; no phase 5 is planned. The
README, docs and `docs/plan/STATUS.md` describe the project as it stands.

### Added

- Phase-4 plan, reviewed v2 (`docs/plan/phase-04.md`): histogram, box, log
  axes, colour scales and colour bars on a reworked native core, stricter
  evidence counting, faster PNG encoding and native time and work limits.
  Its review by four agents (45 findings) is `docs/reviews/phase-04-plan.md`.
- **Evidence rules** (D6, review findings S1, S2, S8, S11). Kaleido
  references for the 224 proxy figures, so the proxy corpus counts as
  evidence; the twin rule in `bench/approve.py` (a proxy `tmpl_X` and mock
  `X` are one source, belonging to the mocks); a frozen evidence set of 45
  one-call plotly express figures (`bench/corpus/evidence/`, 5 per tag for
  nine tags, hashes in `bench/corpus/evidence.json`) that counts for at
  most 4 of a tag's 10 sources and is never one of the two corpora; 16
  tests in `bench/test_approve.py`. Result: `marker_style` is approved (8
  twin-free sources plus 4 from the set), `line_shape` has 9 of 10; the
  seven phase-3 tags still pass. `bench/results/phase4/README.md`.
- **Log axes on the native route** (D3 and its part of D11; review findings
  P2, P3, P8). `type: 'log'` for scatter and bar under the new tag
  `log_axis`, which is not approved for `auto` yet. Ports of the log parts
  of the axis defaults, `setConvert` (with the clip mode for non-positive
  values in scatter points, fill-to-zero paths and bar bases), autorange,
  `autoTicks` (`D1`, `D2`, integer decades, `L<f>`), `tickFirst`,
  `tickIncrement`, `calcTicks` and all of `formatLog`, with a port of V8's
  `toExponential`; each tick label's font size and offset is used in
  measurement, overlap thinning and automargin. `plotkiln inspect` now
  dumps each tick label's font size and `dx`/`dy` and `minorloglabels`
  (all goldens regenerated), and `native_diff.py` compares label font
  sizes. 38 new fixtures and the 5 evidence-set log figures are identical
  in `native_diff.py`; 48 log cases in `tools/tick_goldens.mjs` match
  plotly.js in V8 bit for bit; 6 corpus figures and 2 mocks become native,
  and the SVG of every figure that was native before is unchanged. Still
  refused on log axes: `minallowed`/`maxallowed` (`axis_range_explicit`),
  partial autorange and `autorangeoptions` (`axis_autorange_mode`),
  `stackgroup` on a log size axis (`trace_feature`), bars with a log
  position axis (`bar_feature`) and non-canonical string `dtick`s
  (`unsupported_value`).
- **Histograms on the native route** (D1, the histogram parts of D9 and
  D11; review findings P5, S7, F6). `type: 'histogram'` under the new tag
  `histogram` (with `bar`), not approved for `auto` yet: ports of
  histogram defaults, bin and cross-trace defaults (bin groups shared
  unless overlay), and calc (`calcAllAutoBins`, `autoBin` for linear, date
  with `M<n>` sizes and category, `handleSingleValueOverlays`, every
  `histfunc` on numeric and category bins, every `histnorm`, `cumulative`
  with `direction` and `currentbin`), with plotly.js's order-dependent
  traps kept; drawn by the bar module, vertical and horizontal, in every
  `barmode`, on a linear or log value axis. New gate reason
  `histogram_feature` (`histogram2d*`, error bars, text, calendars and the
  rest listed in `docs/api/cli.json`). `plotkiln inspect` dumps the bin
  groups and histogram calcdata. 66 new fixtures, the 5 evidence-set
  histograms and 26 corpus histograms are identical in `native_diff.py`;
  the SVG of every figure that was native before is unchanged.
- **Native limits** (D9, review findings A10, F6, F8). At most 5,000 bins
  per histogram (`MAX_HIST_BINS`) and 100,000 in all histograms of a
  figure, counted from start, end and size before binning
  (`histogram_feature`); worst cases measured at 0.1 s (one trace at the
  cap, 100,000 points) and 0.7 to 0.8 s (20 traces, 100,000 bins in all,
  PNG). A cooperative native deadline of 10 s, checked in the binning loops
  and before raster: past it, `auto` falls back with the new route reason
  `native_deadline`, and `--route native` fails with error kind `native`
  and `route_reason` `native_deadline` in the report.
- Public API: `native::NATIVE_TRACES` gains `histogram` (so does `info`'s
  `native_traces`); `native::Tag::Histogram`; `native::reason::HISTOGRAM_FEATURE`;
  `router::reason::NATIVE_DEADLINE`; `native::Failure::Deadline`.
  `docs/api/report-line.schema.json` gains `histogram_feature` and
  `native_deadline`.
- **Colour scales and colour bars on the native route** (D4 and its part
  of D11; review findings P9, A6). Scatter `marker.color` and
  `marker.line.color` and bar `marker.color` arrays of numbers on a colour
  scale, under the new tag `colorscale`, and their colour bars under the
  new tag `colorbar`; neither is approved for `auto` yet. Ports of
  colorscale/defaults.js and calc.js (`cauto`, `cmin`/`cmax`/`cmid`, equal
  ends widened by 0.5, `autocolorscale` with `layout.colorscale`, named
  scales, `reversescale`, `layout.coloraxis*` shared across traces), the
  colour function (d3 linear interpolation with clamping), and
  colorbar/defaults.js and draw.js (placement in paper units, both
  orientations, title sides, ticks on a hidden axis, the gradient fill,
  outline and box, the margin push after the legend). As `Plotly.toImage`
  does, the colour bars are drawn once more after the margins settle, and
  a margin change there replots. Legend swatches take plotly.js's colours
  (the middle of the scale for a bar, black for a scatter marker on a
  colour axis). New gate code `colorbar` for what is not ported (see
  `docs/api/cli.json`); colour bars leave `layout_component`, scaled colour
  arrays leave `trace_feature` and `bar_feature`. A template's trace
  defaults no longer drop a trace's `marker.coloraxis` (the subplot-id
  coerce keeps a value that differs from the default, as plotly.js does).
  `plotkiln inspect` dumps the resolved colour scales with each point's
  colour and every colour bar (box, fill and gradient, outline, ticks,
  title, transform and bounding box); `native_diff.py` compares them
  (categories `colorbars` and `colors`). 31 new fixtures, the 10
  evidence-set figures, 3 proxy, 5 realistic and 4 mock figures become
  native and are identical in `native_diff.py` and in pixels; the SVG of
  every figure that was native before is unchanged. Still refused:
  colour-bar titles with markup, `ticklabelposition` other than
  `outside`, `'container'` placement and horizontal bars above the plot
  with a title or with a border or background (`colorbar`), a colour
  scale on bar `marker.line.color` (`bar_feature`) and on legend-only
  traces (`trace_feature`).
- **Histogram colours on a colour scale** (D1 with D4). A histogram's
  `marker.color` array of numbers on a scale or colour axis is drawn under
  the tags `histogram` and `colorscale` (and `colorbar` with a colour
  bar): the scale is calculated over the whole array, and the drawn bins
  take its colours by calcdata index after the empty end bins are
  trimmed, as plotly.js's `mergeArray` gives them. An array shorter than
  the drawn bins and a scale on `marker.line.color` stay refused
  (`histogram_feature`). 3 new fixtures, identical in `native_diff.py`
  (which now matches histogram traces for the `colors` category) and in
  pixels. The legend test now resolves colour scales as the layout does,
  and plotly.js's legend SVG is recorded for the four D4 fixtures with a
  legend (`colorbar_bar_legend`, `colorbar_coloraxis_shared`,
  `colorbar_two_bars`, `colorscale_scatter_legend`); all match.
- **Box traces on the native route** (D2, the box parts of D9 and D11;
  review finding P6). `type: 'box'` with sample data under the new tag
  `box`, not approved for `auto` yet: ports of box defaults (sample and
  point defaults, `boxmode`/`boxgap`/`boxgroupgap`, alignment and offset
  groups shared with bars, the autotype of boxes without position
  coordinates), calc (positions by `x0`, name or box count, binning with
  `findBin`, the `linear`, `exclusive` and `inclusive` quartile methods,
  fences, outlier bounds, notches, `boxmean` true and `'sd'` with
  `sdmultiple`), cross-trace calc (`boxmode` group and overlay, `width`,
  offset groups, the forced minimum dtick and the position extremes with
  point pads, including the pads plotly.js carries from one trace to the
  next), the drawing (box, notches, whiskers and caps, the median kept 1
  px inside the box, mean line and `sd` diamond, every `boxpoints` value
  with the seeded jitter, suspected outliers), style and the legend swatch
  (square, or the marker of a strip chart); vertical and horizontal, on
  linear, category, date and log axes. New gate reason `box_feature`
  (precomputed statistics, `sizemode: 'sd'`, selection styles,
  multicategory and the rest listed in `docs/api/cli.json`). D9: a
  weighted drawn-element budget of 100,000 for figures with boxes (a box
  2, a mean line 1, a drawn point 1; `trace_feature`), checked after box
  binning, with worst cases measured at 0.8 to 0.9 s to PNG (100,000
  boxes at distinct positions took 1.5 s before the budget), and deadline
  checks in the box binning, quartile and jitter loops. `plotkiln inspect`
  dumps box calcdata with the jittered point positions; `native_diff.py`
  compares box and mean paths. 45 new fixtures, the 5 evidence-set box
  figures, 6 realistic and 12 mock box figures are identical in
  `native_diff.py`; the SVG of every figure that was native before is
  unchanged. Public API: `native::Tag::Box`, `native::reason::BOX_FEATURE`,
  `native::NATIVE_TRACES` gains `box` (so does `info`'s `native_traces`);
  `docs/api/report-line.schema.json` gains `box_feature`.
- **`margin.pad` and figure title automargin on the native route** (D10,
  its two must parts). `margin.pad` is ported as plotly.js draws it
  (`_size.p = Math.round(margin.pad)` in `plots.js`; `lsInner`'s
  `getLinePosition`, the pad-extended axis line paths and the plot
  background rectangle), for linear, category, date and log axes, with and
  without automargin, with legends and colour bars. The figure title's
  `title.automargin` is ported from `titles`/`plot_api`'s `drawMainTitle`
  path: the `y`/`yanchor` defaults when automargin is on,
  `needsMarginPush`, `applyTitleAutoMargin` (a push for `yref: 'paper'`
  outside the container, a reserved margin for `yref: 'container'`, as
  `doAutoMargin` minimizes it), `title.pad`, the `dy` adjustment and the
  per-line shift of multi-line titles; axis titles now use the reserved
  margins in `scootTitle`'s paper box. Both are recorded under the new
  tag `margin_title` (not approved for `auto`; at first they were put
  under `axis_range`, see Changed). Gate reasons narrowed:
  `margin_option` keeps only `margin.autoexpand: false`;
  `automargin_would_push` is no longer given; a title automargin with a
  subtitle stays refused (`layout_component`). 38 new fixtures are
  identical in `native_diff.py` and in pixels; 8 of the 14 census proxy
  figures become native (proxy 105 to 113 of 224 at the gate) and 10 mocks
  become native, all identical; the SVG of every figure that was native
  before is byte-identical. The six census figures still refused wait on
  D10's should parts (`xaxis.mirror`, minor ticks) or a numeric date range
  (`date_feature`).

### Fixed (phase-4 build review)

- **Zero lines with bars or fills** (Q1). `shouldShowZeroLine` now ports
  plotly.js's `|| hasBarsOrFill(gd, ax)` (a visible bar or histogram
  whose value axis is this one, or a scatter `fill` ending in this axis's
  letter), with the grid line at zero removed as before. 26 reviewer
  figures that drew no zero line now draw it and match plotly.js in
  `native_diff.py` and at threshold 0 in `native_pixels.py`; 9 new
  `zeroline_*` fixtures (bars, horizontal bars, histograms, `tozeroy` and
  `tozerox` fills, with `margin.pad` and a `legendonly` bar). No figure
  that was native before changed otherwise.
- **plotly.js's axis-scaling throw** (R7, Q2). `setScale` throws
  "Something went wrong with axis scaling" when an axis's `_m` or `_b` is
  not finite or its `_length` is negative; the native route now checks the
  same thing where plotly.js calls it (autorange, each axis draw, each
  colour bar's axis, before and after its title) and fails with
  `native::Failure::PlotlyError`, so `auto` runs the fallback and gets
  plotly.js's own error (kind `plotly`), and `--route native` fails with
  the same message and kind. Before, such figures (a tall automargin
  title on a short figure, among others) drew natively although plotly.js
  draws nothing.
- **Native deadline coverage** (R1, R6, R15). The deadline is now also
  checked in each layout round, each colour-bar draw, the tick loops
  (`calcTicks`, array ticks), tick-label measurement and colour-scale
  resolution; expiry there is a `native_deadline` failure from layout. The
  native deadline is the shorter of 10 s and the render's `--timeout`, and
  the fallback gets what is left of `--timeout` instead of a fresh one.
  `native::render` called with no deadline set now sets the 10 s default.
- **Work caps** (R2 to R5, R8, R9, R11 to R13), with the new gate code
  `work_limit` (32 codes): at most 20 colour bars, a colour bar at most
  20,000 px long, at most 256 colour-scale stops (trace, colour axis and
  `layout.colorscale`), at most 1,000 `tickvals` or `ticktext` on an axis
  or colour bar, at most 1,001 ticks on an axis or a colour bar (plotly.js's
  own cap on an axis up to 1,000 px) and 3,003 on all colour bars
  together. The drawn-element budget (100,000, `trace_feature`) now covers
  every trace with weights from measurement: a point 1, a bar or histogram
  bin 2, a box 10, a box mean line 4, a box point 1. A colour range or
  `cmid` that is not finite is refused (`unsupported_value`); a box mean
  that overflows is refused (`box_feature`); histogram colour arrays are
  resolved only up to the bin count; refusal details print huge counts
  compactly (`1e300`, not 301 digits). The domain of a colour scale is
  built once per scale. Worst cases at each cap take 0.4 to 1.0 s to PNG.
  No corpus figure, fixture or plotly.js mock is refused by them.
- **`bench/native_diff.py`** (Q3, B10, Q5). Point colours leave out the
  markers `Drawing.translatePoints` drops on a log axis (non-positive
  values); open symbols (symbol number % 200 >= 100) are compared on the
  stroke, where plotly.js draws their colour; colours that cannot be
  matched to their trace groups are reported as not compared
  (`colors_not_compared`) instead of passing silently; `--timeout` is
  passed on to every plotkiln run.

### Changed

- **PNG encoding of opaque images** (D8, review finding F2). When every
  pixel is opaque, the PNG is written as RGB instead of RGBA, without
  demultiplying; the opacity check is fused with the RGB copy. Settings
  per `--png-compression`, chosen by measurement on the realistic corpus:
  `balanced` zlib level 5 with filter Up, `fast` fdeflate with adaptive
  filters, `high` level 9
  with no filter and with adaptive filters, smaller kept. Images with
  transparency keep the old RGBA settings. On the 113 native realistic
  figures (median, 2026-12-14): `balanced` PNG step 4.37 to 2.54 ms and
  19,003 to 17,770 B; `fast` 1.17 to 0.76 ms and 31,830 to 29,719 B; `high` 9.40 to 15.39 ms and 19,336 to
  15,966 B. PNG bytes change; pixels do not (all 927 realistic outputs
  across routes and levels decode to identical RGBA; quick benchmark
  within 0.1% and within 1% unchanged at 80.0% and 96.7%). Numbers in
  `bench/results/phase4/d8_png.md`.

- **`margin.pad` and title automargin get their own tag** (B2):
  `margin_title`, not approved for `auto` (they had been recorded under
  `axis_range`, which `auto` draws). Figures with a non-zero `margin.pad`
  or a title automargin now go to the fallback under `auto` until the tag
  is approved; `--route native` draws them as before (SVG unchanged).
  Public API: `native::Tag::MarginTitle`.
- **`native::Failure` is `#[non_exhaustive]`** (R10) and gains
  `PlotlyError`; code outside the crate matches it with a wildcard arm.
  New router reason `plotly_throws` and gate reason `work_limit`
  (`docs/api/cli.json`, `report-line.schema.json`).
- The alignment-group registry drops the unused `group` accessor and the
  fields only it read (R14).
- `docs/KNOWN_ISSUES.md`: the QuickJS/V8 `Math.pow` entry now says it can
  change a visible label (Q4).
- **`auto` draws six more tags natively** (D12). `router::AUTO_NATIVE_TAGS`
  is the set `bench/approve.py` approved on the final build: `rich_text`,
  `axis_range`, `category_axis`, `date_axis`, `bar`, `marker_style`,
  `fill`, `legend_position`, `log_axis`, `histogram`, `colorscale`,
  `colorbar` and `box` (new: `marker_style`, `log_axis`, `histogram`,
  `colorscale`, `colorbar`, `box`). `log_axis`, `marker_style`,
  `colorscale` and `colorbar` pass only with the capped evidence set, the
  last two only together. Not approved: `line_shape` (9 of 10 sources) and
  `margin_title` (one corpus). Realistic `auto` 108 to 140 of 200, proxy
  `auto` 92 to 103 of 224, mocks 74 to 106 of 1,311. `plotkiln info`'s
  `auto_native_tags` changes accordingly. The test
  `auto_routes_by_approved_tags` uses `line_shape` as its unapproved tag.
- **Speed** (D12, measured 2026-12-14). Against 9ff12b7 in one session on
  the 113 phase-3 native figures: every tag 17% to 26% faster, all figures
  9.99 to 7.88 ms median; the gain is the PNG floor (D8). `rich_text` 8.03
  ms and `legend_position` 7.79 ms, both under 10 ms now. Realistic corpus
  with `auto`, one worker: 22.3 to 28.6 figures a second. `bench/results/phase4/`.
- `bench/tag_bench.py`: two D9 limit rows were over the weighted
  drawn-element budget after the review's weights and fell back; they sit
  exactly at the budget now (`limit_histograms_50000_bins`, 10 histograms
  of 5,000 bins; `limit_box_budget`, 10,000 boxes). New synthetic
  baseline `bench/results/phase4/synthetic_baseline.json`.
- **Docs for the end of phase 4 and the pause** (D13). README rewritten as
  the project's front page (status, quick start, benchmarks, what it
  renders, limits); `docs/plan/STATUS.md` gains the phase-4 section and a
  "Development paused" section with candidates for a future maintainer;
  `docs/plan/phase-04.md` is closed; the build review log
  `docs/reviews/phase-04.md`; ARCHITECTURE, KNOWN_ISSUES, THIRD_PARTY,
  AGENTS and the CLI spec (`status`, and the `margin_option`,
  `automargin_would_push` and `trace_feature` texts, which named the tag
  and budget weights from before the review) brought up to date; the site
  gains the phase-4 plan page and the phase-3 and phase-4 reviews.

## [Unreleased] - phase 3 (2026-12-13)

The native route now draws bar charts, category and date axes, explicit
axis ranges, fills and stack groups, line shapes, marker symbols, rich
text and legend placement, and `auto` uses it for the first time: seven
feature tags passed the approval rule (every carrier figure identical to
plotly.js at every anchor, and as close to the reference pictures as the
fallback), so `auto` draws 108 of 200 realistic figures natively and
renders that corpus 1.8 times as fast as the fallback alone. `line_shape`
and `marker_style` are drawn identically too but wait for more reference
pictures. A review by separate agents found 28 issues in the parity
checks, the Rust code and the benchmarks; all are fixed or written down
(`docs/reviews/phase-03.md`, section "Fixed (phase-3 review)" below).

### Fixed

- **JSON numbers are read to the nearest double**, as `JSON.parse` does:
  serde_json now builds with its `float_roundtrip` feature (an existing
  dependency; no new crate). The default parser can be one unit in the
  last place off (for example `3e+100` read as 3.0000000000000002e100,
  `0.9411764705882353` as `0.9411764705882352`). One corpus figure
  changes: `proxy/tmpl_axes_range_manual` (a `3e+100` range end) still
  draws identically to plotly.js, with its SVG hash re-blessed. The
  `plotkiln inspect` dump went through the same parser, so the goldens
  under `tests/goldens`, `tests/data/axes` and `tests/data/scatter` were
  written again; the `tests/data/axes` goldens also gained the keys the
  dump has carried since phase 2 (`_categories`, `_r`, `autotypenumbers`
  and others). The rewrite showed that three small `dtick`s differ from
  the goldens in the last digit (`1.9999999999999998e-5` against `2e-5`):
  the native route takes `Math.pow(10, k)` as V8 computes it, and the
  goldens come from QuickJS, whose `Math.pow` is correctly rounded. The
  axes test lists them as known; labels and pixels agree.

### Fixed (phase-3 review)

Three reviewer agents checked the build after D11; every finding and its
status is in `docs/reviews/phase-03.md`. Where the entries below under
"Changed" say figures draw "identically to plotly.js", that holds for the
figures measured then (the fixtures and the two corpora); the reviewers'
generated figures found the three drawing differences listed first here,
none of which a corpus figure had.

- **Fills, stacks and bars on date and category axes** (P1): the native
  route padded these axes to include zero, as it does on linear axes;
  plotly.js's `findExtremes` does that on linear axes only. Fill to zero,
  stack groups and bars whose size axis is a date or category axis now
  get plotly.js's range.
- **`tonextx` / `tonexty` across a gap** (P2) join the two traces with a
  line, as plotly.js does, instead of closing the shape.
- **A hidden bar trace** (`visible: false`, P3) still turns off grid lines
  and the zero line on its position axis, as in plotly.js.
- **Category names go through the gate's text checks** (R1): length,
  nesting and characters, and a name with markup or entities carries the
  `rich_text` tag, so `PLOTKILN_NATIVE_DENY=rich_text` refuses it. Plain
  `<` in a label (`a < b`) still draws natively (R7).
- **Per-point marker symbols** are resolved once, not once per point (R2):
  100,000 points went from over 300 s to 1.0 s.
- **New gate limits** (R3, R4): `autorangeoptions`, `minallowed`,
  `maxallowed` and `include` on category axes are refused
  (`category_feature`); a figure whose stacked scatter points plus
  per-point-size points exceed 20,000 is refused (`trace_feature`).
- **Dates past plotly.js's range** (R6): `increment_month` returns NaN past
  ±8.64e15 ms and for huge month steps, as plotly.js does.
- **Report lines under `auto`** (R8): a figure refused after the gate has
  `features: null` and `feature_set: null`, like any refused figure.
- **The figure title writes `dy`** (`0em`, `0.35em`, `0.7em`) as plotly.js
  does, instead of moving `y` by the same amount (P5; same pixels, 86 SVG
  hashes re-blessed for the attribute).
- **Public API** (R9): `axes`, `bar`, `calc`, `convert`, `dates` and
  `rich` are hidden from the docs; `NATIVE_TRACES` lists `bar`.
- 11 new fixtures pin the fixes: `fill_tozerox_date`, `fill_tozeroy_caty`,
  `stack_val_date`, `bar_date_size`, `bar_stack_date_size`,
  `bar_cat_size_h`, `tonexty_gap`, `tonextx_gap`, `tonexty_gap_connect`,
  `bar_visible_false_grid`, `cat_entities`.
- **`bench/native_diff.py` compares grid, zero and axis lines** (P4): a new
  `axes` category checks every such path against the fallback's own SVG.
  The hidden-bar case above passed every earlier anchor.
- **`bench/approve.py` enforces its rule** (B1 to B5): a carrier that was
  not compared fails the tag; a native picture that cannot be compared
  with the reference counts against native instead of dropping out; native
  errors are read from every input (an error with unknown tags fails every
  tag); the loop is bounded; only the mocks, proxy and realistic corpora
  count; `auto` rows are grouped by route reason.
- **`bench/tag_bench.py` repeats what it reports** (B6 to B9): each
  whole-corpus batch row runs 3 times (median, range and load average);
  the baseline records its arguments, commit, date and load, and
  `--baseline` refuses a run with fewer repeats; small rows are marked and
  each row states the 10 ms target as met or not; per-figure medians are
  kept; PSS is described as a sampled lower bound.
- **`bench/collect_approvals.sh`** rebuilds the approval inputs and runs
  `approve.py` (B10).

### Changed

- **Scatter line shapes, marker symbols, fills and stack groups are
  native** (D8), under three new feature tags:
  - `line_shape`: every `line.shape` (linear, the four steps `hv`, `vh`,
    `hvh`, `vhv`, and `spline` with `line.smoothing`) and
    `line.simplify: false`. Ported from `line_shape_defaults.js`,
    `line_points.js` (the clip-box edge intersections per shape, the
    #3147 rule that keeps the ends of a filled trace) and the step and
    spline paths of `drawing/index.js`.
  - `marker_style`: all 55 marker symbols of `symbol_defs.js` with
    `-open` and `-dot`, as names or numbers, scalar or per point, and
    per-point `marker.color`, `marker.opacity`, `marker.line.color` and
    `marker.line.width`, in the plot and in the legend swatch. Arrow
    symbols that back off a line are still refused (`applyBackoff` is
    not ported).
  - Fills and stacks (tag `fill`): every `fill` (`tozerox`, `tozeroy`,
    `tonextx`, `tonexty`, `tonext`, `toself`) with `fillcolor`, and
    `stackgroup` with `orientation`, `groupnorm` (`fraction`, `percent`)
    and `stackgaps`. Ported from `link_traces.js`, `stack_defaults.js`,
    `fillcolor_defaults.js`, `cross_trace_calc.js`,
    `cross_trace_defaults.js`, the fill paths of `scatter/plot.js` and
    the fill swatch of `legend/style.js`. `fillgradient` and
    `fillpattern` with a fill stay refused.
  - 34 new fixtures and 24 corpus figures are newly native (proxy 70 to
    83 of 224, realistic 94 to 105 of 200), each identical to plotly.js
    at every anchor and pixel-identical to the fallback.
- **Legend placement and horizontal legends are native** (D9), under the
  new feature tag `legend_position`. It covers `orientation: "h"` with
  row wrapping, grouped horizontal legends (`traceorder: "grouped"`),
  any `x`, `y`, `xanchor` and `yanchor` in paper coordinates (inside the
  plot area, left of it, below it, centred), `itemwidth`, `entrywidth`
  and `entrywidthmode` (pixels or a fraction of the plot width), a
  trace's `legendwidth`, and every `title.side` (`top`, `left`,
  `top center`, `top right`, `top left`). Ported from `legend/draw.js`
  (`computeLegendDimensions`, `getTraceWidth`, `horizontalAlignTitle`,
  `getTitleSize`) and `legend/defaults.js`. The tag is recorded only when
  a shown legend differs from the phase-2 one (vertical at x 1.02, y 1,
  `itemwidth` 30, title on top), so figures native before keep no tag.
  Still refused: legends taller than the plot (plotly.js would scroll),
  `maxheight`, `itemheight`, `indentation`, `xref`/`yref: "container"`,
  group titles and a second legend.
  - 35 new fixtures, including pairs one pixel either side of each wrap
    point for plain and grouped rows. 17 proxy and 8 realistic corpus
    figures are newly native (proxy 83 to 100 of 224, realistic 105 to
    113 of 200), each identical to plotly.js at every anchor and
    pixel-identical to the fallback.
  - New tool `tools/legend_svg.py` writes plotly.js's legend SVG for a
    figure into `tests/data/legend/svg/` (and `--check` compares them),
    which the legend test reads.
- **`auto` draws approved tags natively** (D11). Seven of the nine tags
  meet the approval rule of `docs/plan/phase-03.md` (Decisions 1) and are
  in `router::AUTO_NATIVE_TAGS`: `axis_range`, `bar`, `category_axis`,
  `date_axis`, `fill`, `legend_position` and `rich_text`. Every figure
  carrying one of them matched plotly.js at every compared anchor (79
  mocks, 113 realistic, 100 proxy), and on 12 to 56 evidence figures per
  tag from at least two corpora the native route is as close to the
  reference pictures as the fallback (same within-0.1% and within-1%
  counts). `marker_style` and `line_shape` wait: 5 evidence figures each,
  the rule asks for 10. `auto` now draws 108 of 200 realistic figures
  natively (54%; target 35%), 92 of 224 proxy and 74 of 1,311 mocks, and
  renders the realistic corpus 1.8 times as fast as the fallback alone
  (22.3 against 12.6 figures a second with one worker, 80 against 47
  with four). Numbers: `bench/results/phase3/approvals.md` and
  `tag_bench.md`. New test `auto_routes_by_approved_tags`.
- `bench/approve.py` applies the approval rule to batch reports,
  `native_diff` and `native_pixels` output and iterates until the
  approved set stops changing; `bench/tag_bench.py` measures the native
  route per tag, a fixed set of synthetic figures (stored as
  `bench/results/phase3/synthetic_baseline.json`; `--baseline` flags a
  row more than 15% slower), `fast` PNG compression per tag, and whole
  `auto` and fallback batches at one and four workers.
- `bench/native_pixels.py` resolves `--baselines` to an absolute path. A
  relative one was read from `bench/`, where the comparison runs, so
  every reference showed as missing.
- **Smaller, faster native SVG** (D12). The points of one trace that
  repeat the same fill and stroke now get them once on their
  `g.points` group, and drop `vector-effect: none` and `opacity: 1`,
  which are the initial values; a point keeps whatever differs (per-point
  colour or opacity). The writer also escapes and writes transforms
  without a string per attribute. Pixels are unchanged on every native
  figure; SVG text is 28% smaller on the realistic corpus (34% on proxy),
  writing it 18% faster and parsing it 9 to 11% faster
  (`bench/results/phase3/d12_svg_writer.md`). `svg::write_plotly_text`
  still writes every style in full, as plotly.js does, for the tests that
  compare the native SVG with plotly.js's text. Every native hash in
  `tests/data/native_svg_hashes.json` changed.
- A filled scatter trace, and the trace a `tonext` fill reaches, have no
  `opacity` on their group or legend layer, as plotly.js's
  `crossTraceDefaults` removes it.
- A shown scatter trace on an axis now cancels the forced minimum `dtick`
  that bars put there (plotly.js sets `_minDtick = 0` for every scatter
  trace). New fixture `bar_line_min_dtick`: plotly.js gives `dtick` 5 for
  its bars alone and 2 with the line, and so does the native route now.
- The line backoff split runs only when `line.backoff` is in force; before,
  it ran for every linear and spline trace, with no visible effect on any
  figure.

- **Bar charts are native** (D7) under the new tag `bar`: vertical and
  horizontal bars (`orientation`, or `x` given without `y`), all four
  `barmode`s (group, overlay, stack, relative), `bargap` and
  `bargroupgap`, `offsetgroup` and `alignmentgroup`, scalar `width` and
  `offset`, a colour per bar in `marker.color`, `marker.line`,
  `marker.opacity` and trace `opacity`, legendonly bars, bars beside
  scatter traces, and bars on linear, category and date axes. Ported from
  plotly.js 4.3.1: the bar defaults (with `handleGroupingDefaults`), calc,
  cross-trace calc (`Sieve`, `setOffsetAndWidth`, `setBaseAndTop`,
  `stackBars`, `unhideBarsWithinTrace`), the forced minimum `dtick` that
  regular bar positions put on their axis (`Axes.minDtick`, read by
  `prepTicks`), the static drawing of `bar/plot.js` (including
  `shape-rendering: crispEdges` on gapless and stacked groups) and the
  legend swatch. 40 realistic corpus figures and 36 new `bar_*` fixtures
  now draw natively, each identical to plotly.js at every anchor and
  pixel-identical to the fallback.
- New gate reason `bar_feature` (28 codes in all): text drawn on the bars,
  rounded corners, `barnorm`, `base`, array `offset`, `width` or
  `textposition`, colour scales, per-bar line colours, line widths and
  opacities, a `marker.color` array that is short or holds a non-colour,
  patterns and error bars.
- The legend's default `traceorder` is `reversed` when stacked bars are
  drawn, as plotly.js sets it; it was refused before. The template's
  `data` lists are now read per trace type.
- The position axis of a bar trace has no grid lines or zero line by
  default (plotly.js's `noGrids`, for `'oriented'` traces); scatter-only
  figures are unchanged.
- `tests/figures/bar.json` is no longer refused for its trace type, so the
  two router tests that need a refused figure use `heatmap.json`.
- **Date axes are native** (D6) under the new tag `date_axis`, on x and y:
  `type: 'date'` and autotyped date-string columns, date `range` strings,
  automatic ticks from milliseconds to years (day, week, month and year
  steps, `M<n>` month `dtick`s, millisecond `dtick`s, `tick0` defaults of
  2000-01-01 or the Sunday 2000-01-02 for week steps), the two-line date
  labels with their `<br>` head (year or date changes), `tickformat` in the
  d3-time-format subset plotly.js uses (`%Y %b %d %H:%M:%S`, `%L` and
  plotly.js's own `%f`, `%<n>f` and `%h`, among others), `tickvals`/`ticktext` as date strings,
  reversed and explicit ranges, equal range ends (split by one second, as
  `_cleanRange` does), `null` gaps, years before 1970 and negative years,
  prefix and suffix, rotated labels. 22 corpus figures (4 proxy, 18
  realistic) and 35 new `date_*` fixtures now draw natively, each identical
  to plotly.js at every anchor and pixel-identical to the fallback.
- New gate reason `date_feature` (27 codes in all): non-gregorian
  calendars (on the axis or `layout.calendar`), `ticklabelmode: 'period'`,
  `rangebreaks`, a range selector, `tickformatstops`, a `tickformat`
  outside the ported subset, `minallowed`/`maxallowed`, `autorangeoptions`
  and the partial autorange modes on a date axis; dates given as numbers
  (range ends, `tick0`, `tickvals`, data), because plotly.js reads those in
  the browser's local time zone; two-digit years, whose century plotly.js
  takes from the clock; strings that are not dates; implicit `x0`/`dx`
  steps on a date axis. `axis_type` now means log and other unported
  types, or a value the axis type cannot draw.
- `layout.calendar` is read (it was ignored before) and the zero line is
  drawn on linear axes only, as plotly.js does; neither changes an earlier
  native figure.

- **Category axes are native** (D5) under the new tag `category_axis`, on
  x and y: `type: 'category'` and autotyped string columns,
  `categoryorder` `trace`, `category ascending`/`category descending`
  (JavaScript's default UTF-16 sort over every trace on the axis, hidden
  and empty ones included) and `array` (with the fallback to `trace` for an
  empty array, and `categoryarray` alone selecting `array`); `1` and `"1"`
  are one category; `null` values leave gaps; `tickvals` may name
  categories; category ticks with `dtick` rounding and thinning by
  `1.2 x tickfont.size` (15 px without labels); `ticklabeloverflow`
  defaults to `allow`; no zero line; prefix and suffix on category labels.
  10 corpus figures (9 proxy, 1 realistic) and 27 new fixtures now draw
  natively, each identical to plotly.js.
- New gate reason `category_feature` (26 codes in all): multicategory,
  by-value `categoryorder`, `tickson: 'boundaries'`, `x0`/`dx` steps on a
  category axis, booleans, objects or `Object.prototype` names as
  category values, and a sorted order with a trace that has no array on
  that axis (plotly.js throws there). `axis_type` now means log, date and
  other unported types, or a value the axis type cannot draw.
- Parity fixes found while porting (they change no earlier native
  figure): autotype now reads the first trace whose column is non-empty
  even when the trace draws nothing (its other column is empty), as
  `getFirstNonEmptyTrace` does; a 2D (multicategory) column is refused
  with `category_feature` instead of `axis_type`; autotype's number
  count uses `cleanNumber` (`"$5"` counts as a number unless
  `autotypenumbers: 'strict'`); the junk cleanup strips JavaScript's
  whitespace set (line terminators and U+FEFF) rather than Rust's.
- `rangemode` is read only on linear axes, `ticklabelindex` only on linear
  (and later date) axes, and the six number-format attributes
  (`tickformat`, `tickformatstops`, `showexponent`, `exponentformat`,
  `minexponent`, `separatethousands`) are not read on category axes, all
  as in plotly.js.
- **Explicit axis ranges are native** (D4) under the new tag `axis_range`:
  `range` with both ends, either end `null` (autorange `min`/`max`), a
  reversed range, the reversed modes `min reversed`/`max reversed`,
  `autorange: false`, `minallowed`/`maxallowed` and
  `autorangeoptions` (`include`, `clipmin`, `clipmax`, `minallowed`,
  `maxallowed`). `autorange: true` or `'reversed'` alone stays in the base
  (no tag). Still refused with `axis_range_explicit`: a range with fewer
  than two items, a non-number end (strings included), and `insiderange`.
  `fixedrange` was already read and ignored. 14 corpus figures and 20 new
  fixtures now draw natively, each identical to plotly.js.
- `Axis.reversed` is gone; axes carry `autorange` (`native::model::AutoRange`,
  all seven modes), the cleaned `range`, the allowed bounds and
  `autorangeoptions`.
- The `info_array` coerce keeps an explicit `null` given for an `any` item
  (`range: [2, null]` keeps both items, as plotly.js does); only missing
  trailing items are dropped.
- **`rich_text` narrowed** (D3): the gate admits `<br>`, `<b>`, `<i>`,
  `<em>`, `<sup>`, `<sub>`, `<span style>` (fill or color, font-size in px,
  % or em, font-weight, font-style, font-family) and entities in titles,
  axis titles, tick labels (`ticktext`, prefix and suffix), legend names and
  the legend title, under the new tag `rich_text`. Links, `<s>`, `<u>`,
  MathJax, `%{}` templates, unknown tags, other style properties and
  control characters are still refused with reason `rich_text`. An axis
  title whose `<br>` count differs from the drawn line count (a `<br>`
  inside an open tag's attribute) is refused too.
- `exponentformat: 'power'` is native under `rich_text`; it was refused with
  `tick_label_style`.
- **`auto` now draws the phase-2 base natively** (D1): a figure that passes
  the native gate with no feature tags goes native with reason
  `auto_native`. Every such figure was checked identical to plotly.js in
  phase 2. `PLOTKILN_ROUTE=fallback` still sends everything to the fallback.
- **Routing is by feature tag** (D1). Each feature beyond the base is a
  `native::Tag` with a stable name, recorded by the one gate call that
  admits it. `auto` goes native only when every tag of the figure is in
  `router::AUTO_NATIVE_TAGS`; otherwise `auto_native_off` with the
  unapproved tags in `route_detail`.
- Internal structure (D0): traces are `native::model::Trace`, axes carry
  `AxisType`, columns stay raw until calc (`convert.rs`, `calc.rs`,
  `autorange.rs`). Native SVG output is byte-identical to phase 2 on all 90
  native figures, pinned by `tests/native_svg_hashes.rs`.

### Added

- Date axes (D6): `native/dates.rs` ports plotly.js's `lib/dates.js`
  (`dateTime2ms`, `ms2DateTime`, `isDateTime`, `dateTick0`, `dfltRange`,
  `incrementMonth`, `formatDate`) and the parts of d3-time-format that
  plotly.js's date labels use; `ticks.rs` gains the date branches of
  `autoTicks`, `tickFirst`, `tickIncrement`, `calcTicks` and
  `formatDate` (with the `<br>` head); the date paths of
  `cleanTicks.dtick`/`tick0`, `_cleanRange`, `getAutoRange` and `d2c` are
  in `defaults/axis.rs`, `convert.rs` and `autorange.rs`. The date library
  is pinned by `tests/data/dates/dates_golden.json`, more than 4,400 cases
  written by plotly.js 4.3.1's own `lib/dates.js` under Node
  (`tests/data/dates/make_golden.cjs`).
- Category axes (D5): ports of `setCategoryIndex`, `getCategoryPosition`
  (`d2l_noadd`), `category_order_defaults.js`, the category branches of
  `autoType` (`category()`, `moreDates`, sampling), `prepTicks`,
  `autoTicks`, `tickFirst`, `calcTicks` and `formatCategory`;
  `native::model::Categories` on every axis. `native/dates.rs` holds a
  deterministic port of plotly.js's `isDateTime` (the date regexp and
  calendar validity) for autotype; date axes themselves are D6.
  `native::TAGS` is `[rich_text, axis_range, category_axis]`.
- 27 `category_*` fixtures with goldens and scatter paths, one per trap:
  trace order, `1` and `"1"`, nulls, both sorted orders, arrays (extra,
  missing, empty, implied), autotype of strings, mixed and numeric
  strings, `autotypenumbers: 'strict'`, thinning with 120 labels, a large
  and a hidden tick font, string `tickvals` with `ticktext`, `dtick`
  rounding, reversed and explicit ranges, a legend-only trace, an empty
  first trace, prefix and suffix, overflowing labels, zero line, y and
  both axes, grid with `tickson: 'labels'`. The defaults test now checks
  `type` and the whole `_categories` list against plotly.js.
- `docs/api/report-line.schema.json` lists `category_feature` and the
  `tag_denied` code D1 added but left out of the enum.
- Explicit ranges (D4): ports of `range_defaults.js`,
  `autorange_options_defaults.js`, `getAutorangeDflt`, `_cleanRange`,
  `limitRange` (set_convert.js) and `applyAutorangeOptions` (autorange.js);
  `getAutoRange` now starts from the previous pass's range, keeps it when
  no trace has extremes and reverses when that range is reversed, as
  plotly.js does. `native::TAGS` is `[rich_text, axis_range]`.
- Twenty `range_*` fixtures with goldens and scatter paths: both ends,
  reversed, one end null, the min/max reversed modes, partial-mode resets,
  `autorange: false` without a range, allowed bounds (with a collapsed
  range), autorange options, points outside the range, ticks at the ends,
  zero lines, rangemode with a range, equal ends and a tiny span.
- Rich text (D3): `native/rich.rs`, a port of `svg_text_utils.js`
  `buildSVGText` (SPLIT_TAGS, ONE_TAG, styles, entities, line breaks and
  the sup/sub zero-width-space resetters) and of the fallback shim's
  `layoutText` measurement, shared by the gate and every text the native
  route draws. Multi-line text moves layout as in plotly.js: tick labels
  (`positionLabels` anchor height, `fixLabelOverlaps` line count), axis
  titles (`approxTitleDepth`, standoff), the figure title and legend items
  and title (`computeTextDimensions`). `native::TAGS` is `[rich_text]`.
- Eight `rich_*` fixtures with goldens, scatter paths and a legend SVG;
  `exponent_power` is now checked like every other native fixture. All
  goldens were regenerated and now carry the D10 dump keys (`calcdata`,
  `layers`, `geometry`); `make_goldens.py --check` had gone stale at D10.
- Report lines: `features` (array of tag names, `[]` for the base, null when
  the gate refused the figure). `info`: `native_tags`, `auto_native_tags`.
- `PLOTKILN_NATIVE_DENY=<tag,...>`: refuses the listed tags on every route
  (gate reason `tag_denied`, the 25th code); an unknown name is an options
  error.
- Library: `native::{Tag, TagSet, TAGS}`, `native::supply_defaults_with`,
  `router::{AUTO_NATIVE_TAGS, ENV_NATIVE_DENY, allowed_tags, unapproved}`,
  `native_features`, `native_features_with`, `Decision::features`.
- Tests: the tags of every native golden are pinned; with no tags allowed
  the gate accepts exactly the 92 phase-2 gate figures
  (`tests/data/native_base_set.json`); disallowing a landed tag refuses
  every figure carrying it.
- Realistic corpus (D2): 200 plotly.py figures in `bench/corpus/realistic/`
  built by `bench/corpus/make_realistic.py` (px, go and make_subplots, with a
  frozen mix of kinds, templates, titles, legends and ranges), Kaleido
  references through `bench/kaleido_worker.py refs` with plotly.js's random
  ids renamed (`bench/corpus/realistic_refs.json`), and the 27 figures the
  base already draws natively pinned in the hash test.
- Ground truth for the new parts (D10): `plotkiln inspect` dumps `calcdata`
  (bar and scatter point fields, capped at 2000 points), the trace layers of
  each subplot and every drawn fill, line and point path; fallback SVG
  output is unchanged. `bench/native_diff.py` compares `layers` and
  `geometry` (path commands exactly, numbers within `--geom-tol`, default
  0.01 px), skips polar tick labels the dump does not cover, and with
  `--kaleido DIR` reports native text anchors against Chrome's (report
  only). Its `--strict` self-check no longer fails on WebGL trace types the
  fallback bundle leaves out.

### Deprecated

- `feature_set` (report line, `Decision`), `native::FEATURE_SETS`,
  `router::AUTO_NATIVE_FEATURE_SETS`, `native_eligibility` and `info`'s
  `native_feature_sets` / `auto_native_feature_sets`. They stay until a
  release says otherwise; `feature_set` is now `scatter_linear` (no tags) or
  `tagged`.

## [Unreleased] - phase 2 (2026-12-13)

A native renderer for scatter figures on linear axes: plotly.js's own
defaults, layout and drawing ported to Rust, behind a gate that refuses
anything it does not draw. About 7x faster than the fallback and 14x faster
than Kaleido on the same figures, and identical to plotly.js at every
checked anchor and pixel. `auto` still uses the fallback this phase.

### Added

- **Native route** (`crates/plotkiln/src/native/`)
  - Defaults pass with templates (`defaults/`, `coerce.rs`, `schema.rs`
    generated by `tools/gen_schema.py`, `color.rs`), which is also the
    gate: stable gate reasons in `native::reason` (24 codes).
  - Linear axes, autorange, ticks and tick labels (`axes.rs`, `ticks.rs`,
    `numfmt.rs`, `jsnum.rs` with JavaScript number printing and V8's
    `Math.log`), the margin solver (`margins.rs`), the `_doPlot` loop
    (`plot.rs`), scatter (`scatter.rs`), the legend with title and
    `itemsizing` (`legend.rs`), text placement (`text.rs`), a draw tree
    (`draw.rs`) and the SVG writer (`svg.rs`).
  - Gate limits: text over 1,000 characters, more than 100,000 points,
    XML-invalid characters, unsafe font family names.
- **Library API**
  - `RenderOptions::route` (`RouteRequest::{Auto, Native, Fallback}`) and
    `RenderOptions::png_compression` (`PngCompression::{Fast, Balanced, High}`).
  - `Decision::{requested, reason, detail, feature_set}`; router reason
    codes in `router::reason`; `router::AUTO_NATIVE_FEATURE_SETS` (empty);
    `PLOTKILN_ROUTE` environment variable.
  - `Timings` split by stage: `defaults`, `native_layout`, `svg_write`,
    `engine_load`, `svg_parse`, `raster`, `png`.
  - `Renderer::engine_created`, `engine_heap`, `collect_garbage`,
    `recycle_engine`, `inspect_fallback`; `native_eligibility`.
  - Error kinds `not_eligible` and `native`.
- **CLI**
  - `--route`, `--png-compression` on `render` and `batch`.
  - `batch --engine-recycle-mb` (default 256): a per-worker memory budget
    for the JavaScript engine (Linux).
  - `plotkiln inspect`: plotly.js's internal state after a fallback render.
  - Report fields `route_requested`, `route_reason`, `route_detail`,
    `feature_set`, `ms_start`, per-stage times, `engine_heap_mb`, `rss_mb`,
    `memory_action`. `info` lists native trace types, feature sets and
    gate reasons.
- **Tests and tools**: 45 native test figures with goldens from
  `plotkiln inspect` (`tools/make_goldens.py`), expected scatter paths,
  tick and colour goldens, a parity test that renders every native test
  figure both ways (`tests/native_parity.rs`).
- **Benchmark**: `bench/native_bench.py`, `native_diff.py`,
  `native_pixels.py` (with `--baselines`), `fallback_memory.py`, and the
  224-figure proxy corpus (`bench/corpus/`). Results in
  `bench/results/phase2/` with provenance.
- **Docs**: native section in the architecture page, CLI reference and
  schemas for every new field, phase-2 review log, benchmarks, status.

### Changed

- `prepare` returns the prepared JSON and the figure's trace types.
- The QuickJS engine is created on the first fallback render, not with the
  renderer.
- `js/src/dom.js`: font family names with `;`, `\` or control characters
  are dropped (they could break out of the CSS string).

### Fixed (phase-2 review)

- 16 Rust findings, 6 parity gaps and 12 benchmark findings; each is listed
  with what was done in `docs/reviews/phase-02.md`.

## [Unreleased] - phase 1 (2026-12-13)

First working version: the fallback path (plotly.js inside QuickJS) behind a
router, a CLI, a benchmark against Kaleido, and the project's docs.

### Added

- **Library `plotkiln`** (`crates/plotkiln`)
  - `Renderer`, `RendererConfig`, `RenderOptions`, `Format` (SVG, PNG, PDF),
    `Output` with timings and the routing decision.
  - `prepare` / `prepare_value`: MIME-bundle unwrap, plotly.py typed-array
    decoding (`typed_arrays.rs`), routing (`router.rs`).
  - `effective_size`, `check_size`, `SIZE_RANGE`: the plotly.js baseline
    size rule, computed and checked in Rust.
  - Fallback engine (`fallback.rs`): one QuickJS runtime per renderer,
    plotly.js loaded once, virtual-time event loop, limits (time, heap,
    stack, rounds), stable error classification.
  - Fonts (`fonts.rs`): fontdb database, CSS family resolution with
    metric-compatible aliases, per-character fallback from each face's cmap,
    rustybuzz shaping, the same fonts for measuring and drawing.
  - Output (`output.rs`): PNG with resvg, PDF with svg2pdf (text as
    outlines), PNG data-URI decoding for image traces.
  - Error kinds: `figure`, `unsupported`, `plotly`, `js`, `timeout`,
    `memory`, `fonts`, `svg`, `options`, `not_available`.
- **CLI `plotkiln`** (`crates/plotkiln-cli`): `render`, `batch` (parallel
  workers, JSON-lines report, `io` and `panic` kinds), `info`.
- **JavaScript** (`js/`): pinned plotly.js 4.3.1 custom bundle with the 31
  SVG trace types; our DOM shim (`dom.js`), canvas shim (`canvas.js`),
  V8-order sort (`sort.js`) and entry points (`entry.js`); `build.sh` with a
  manifest of hashes.
- **Benchmark** (`bench/`): corpus from plotly.js's image mocks and
  baselines, warm, parallel and cold runs for plotkiln and Kaleido, separate
  memory passes (PSS), pixelmatch comparison, provenance.
- **Tests**: unit tests in the library, nine end-to-end tests
  (`crates/plotkiln/tests/render.rs`) over the figures in `tests/figures/`.
- **Docs**: `AGENTS.md`, `CLAUDE.md`, `.agents/roles/`, architecture,
  phase-1 plan, review log, known issues, benchmarks, naming, CLI reference
  with JSON schemas (`docs/api/`), and the HTML site (`docs/index.html`).

### Fixed during the phase-1 review

Details and checks for each item are in `docs/reviews/phase-01.md`.

- Process crash on deeply recursive figures (64 MiB engine thread stacks).
- `javascript:` links passing plotly.js's link filter (shim had no
  `a.protocol`).
- Large circular sankey layout differing from Chrome (QuickJS sort order;
  now V8's TimSort): 7.3% to 0.15% of pixels off.
- Table cells with wrapped text 8 px off (`consolidate()` returned an
  identity matrix instead of `null`).
- Lost spaces and missing underlines in PNG output (`xml:space`,
  `text-decoration` shorthand).
- Typed-array shape overflow; unchecked layout size; huge PNG allocation;
  `--timeout inf` panic; silent output with no fonts; duplicate batch
  outputs; batch-wide failure on one panicking figure; garbled `info`.
- Benchmark: Kaleido ran a different plotly.js (3.x); memory was RSS counted
  several times over Chrome's processes; stale PNGs reused; polling slowed
  the timed process.

### Added after the rerun

- `docs/BENCHMARKS.md` with the first valid comparison against Kaleido and
  the method behind it.
- `bench/by_trace.py`: accuracy and speed per trace type for any run.
- A static documentation site in `docs/` (agent guide, architecture, CLI
  reference from `docs/api/cli.json`, planned vs built, reviews, benchmarks,
  known issues, changelog, agent roles), generated by `docs/site/build.py`
  with the Python standard library and servable by GitHub Pages.
- `docs/plan/STATUS.md`: planned versus built, phase by phase.

### Withdrawn numbers

- The first benchmark run (`bench/results/phase1`) is kept for the record,
  but its Kaleido accuracy figures and all its memory figures are wrong for
  the reasons above. Use `bench/results/phase1-rerun` (see
  `docs/BENCHMARKS.md`).
