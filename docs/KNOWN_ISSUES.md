# Known issues

Status at the end of phase 4 (2026-12-14). Development is paused after
phase 4, so nothing here is scheduled; where an entry names a fix, it is
where the fix would belong. Each entry says what is wrong and which corpus
figures show it. Numbers come from
`docs/BENCHMARKS.md`.

## Not supported by design (phase 1)

| Area | Effect | Plan |
|---|---|---|
| WebGL traces (`scattergl`, `splom`, `parcoords`, all 3D) | Rejected with `unsupported` before rendering (4 realistic figures) | Not planned (development paused). Native 2D drawing of `scattergl`/`splom` as their SVG twins would be the route; 3D out of scope |
| Map and geo traces (`scattergeo`, `choropleth`, `scattermap`, `choroplethmap`, `densitymap`, `*mapbox`) | Rejected with `unsupported` | Not planned (development paused). Geo would need bundled topojson; tile maps need the network |
| MathJax (`$...$` in text) | LaTeX is drawn as plain text by the fallback; the native gate refuses it | Not planned (development paused); Kaleido also needs MathJax from a CDN |

## Rendering differences on the fallback path

| Issue | Example mocks | Cause | Fix belongs in |
|---|---|---|---|
| `textfont.shadow` and `textfont.variant` look different | `font-textshadow-scatter`, `font-variant-bar` | resvg ignores `text-shadow` and `font-variant: small-caps`. Part of the difference is the font set: this machine has Inter installed, and upstream CI fell back to serif for some of these mocks | A pre-pass that draws shadows as offset copies; small caps by synthesis. Accuracy runs should use CI's font set |
| `textfont.textcase` widths | `font-textcase-scatter` | The shim measures the text before `text-transform` is applied | `js/src/dom.js` (apply the transform before measuring) |
| Image traces and `layout.images` from URLs are blank | `layout_image` | No network access by design | Accept data URIs only; document |
| Table cells with wrapped text still differ by about 2% | `table_wrapped_birds` | The 8 px offset (review J2) is fixed; what is left is word-wrap decisions from fractional width differences against Chrome | `fonts.rs` rounding, compared with Chrome's `getComputedTextLength` |
| Japanese text uses a different CJK face from Chrome | `japanese` | Font fallback order for CJK differs | Fonts config; Noto CJK in the test environment |
| PDF text is outlines, not selectable | all PDFs | svg2pdf 0.13 uses its own text path; text is flattened first so one font database is used | Move to a svg2pdf release that shares usvg 0.51 text |
| PDF page size is 1 CSS px = 1 pt | all PDFs | Chrome prints at 0.75 pt per px. Kept so PDF and PNG have the same numbers; scaling is a one-line change if users want Chrome's size | `output.rs` (an option; not planned, development paused) |

Fixed by the phase-1 review and no longer issues: large circular sankey
(QuickJS's sort order, now V8's; `sankey_circular_large` from 7.3% to 0.15%
of pixels off), the 8 px table cell offset, `text-decoration-line`, spaces
under `white-space: pre`. See `docs/reviews/phase-01.md`.

## Native route (phases 2 to 4)

| Issue | Effect | Plan |
|---|---|---|
| The native gate admits 113 of the 224 proxy figures (50.4%) and 143 of the 200 realistic ones (71.5%) after phase 4; `auto` draws 103 proxy and 140 realistic figures natively (phase 3: 100 and 113 at the gate) | The rest go to the fallback | The largest refusal groups: realistic `subplot` 21, pie 8, heatmap 4, violin 3; proxy `trace_feature` 28 (scatter text mode 10, error bars 10), `colorbar` 14, `layout_component` 13. Counts in `bench/results/phase4/README.md` |
| Legends that plotly.js would scroll (taller than the plot), `legend.maxheight`, `itemheight`, `indentation`, `xref`/`yref: "container"`, legend group titles and a second legend are refused (phase 3, D9) | Those figures go to the fallback (`legend_layout`: 6 proxy, 3 realistic) | Tall legends and group titles were phase 4's D10 should parts; not built, development paused |
| `auto` does not draw `line_shape` or `margin_title` figures natively (phase 4, D12) | Those figures go to the fallback under `auto` (`auto_native_off`: 3 realistic, 10 proxy); `--route native` draws them, matching plotly.js at every anchor | `line_shape` has 9 of the 10 evidence sources the rule asks for; `margin_title` has 12 sources, all from the mocks (its proxy figures are twins), so it fails the two-corpus rule. More real figures with reference pictures, then `bench/collect_approvals.sh` |
| `auto` runs the gate on every figure (about 0.3 ms), also those the fallback then draws | A small cost on every fallback figure | Kept on purpose: the report says why a figure went to the fallback (`auto_native_off`, gate reasons) |
| A panic in the defaults pass is reported as `not_eligible` with reason `native_bailed`, not as kind `native` | Under `--route native` the error kind is less precise; under `auto` the fallback draws the figure as intended | Change the kind if callers need it |
| The native route's time is bounded by a cooperative deadline (phase 4, D9; at most the render's `--timeout`, review R6) and by gate caps (phase-4 review: 20 colour bars, 20,000 px of colour bar, 256 colour-scale stops, 1,000 `tickvals`/`ticktext`, 1,001 ticks on an axis or a colour bar and 3,003 on all colour bars together, a weighted drawn-element budget of 100,000) | Within the caps the worst cases measured take about 1 s to PNG. One case is still over: scatter markers are counted 1 each whatever their size, and 100,000 markers of size 50 take about 2 s, of size 200 about 6 s (the same before the review); the deadline still ends such a render | Weight markers by size in the budget if large-marker figures turn up |
| Weighted drawn-element budget and histogram bin caps (phase 4, D9 and its review) | `MAX_HIST_BINS_TOTAL` (100,000 bins in all histograms) cannot be reached on the native route: a bin weighs 2 in the drawn-element budget of 100,000, which refuses a figure at 50,000 bins first (found in D12; the cap stays as a second guard). Scatter markers weigh 1 whatever their size (see the row above) | Weigh markers by size if large-marker figures turn up |
| The native deadline has no CLI option | The CLI uses 10 s, or `--timeout` when that is shorter; the library can set it (`Renderer::set_native_deadline`) | Add an option if callers need another value |
| Large point counts | Warm render grows about linearly: 1k markers about 19 ms, 5k about 49 ms, 20k about 158 ms, mostly SVG parse and rasterisation | A direct drawing backend that skips SVG text, when figures over about 1k markers become common (plan decision 4) |
| `Math.pow` differs between QuickJS and V8 in the last place for some arguments, and the native route takes V8's result (phase-4 review, Q4) | Usually invisible: three `dtick` values differ from the goldens by one unit in the last place (`1.9999999999999998e-5` against `2e-5`) with identical labels and positions, and the axes test lists them as known. It can change a visible label when the number is printed in full: a log axis up to 1e44 with `exponentformat: 'none'` (for example `y` from 1e10 to 1e44, `range` [4.4561, 44.4561], `nticks` 2) gets the label `9.999999999999999e+39` from the fallback and `1e+40` from the native route and from plotly.js under V8 (Chrome, Kaleido). Here the native route is the one that matches a browser | Leave the native route on V8's values; a fallback-side fix would need QuickJS's `Math.pow` to round as V8 does. `float_roundtrip` is on since phase 3, so parsing is not the cause |
| A fill path's style says `stroke-width: 0`, as the fallback writes it; plotly.js in a browser writes `0px` (phase 3, D8) | None in pixels; the native route follows the fallback, which is the test reference | Change both if a test against browser SVG text is added |
| Cosmetic SVG differences from plotly.js (trace `uid` values, an empty `d=""` on some paths, text opacity attributes; the figure title's `dy` was fixed in the phase-3 review) | None in pixels | Not planned |
| Text positions against Chrome differ by up to 1.02 px on some figures (legend widths, rotated tick labels) | Visible only side by side with a Kaleido picture; the fallback has the same deltas, because both routes share the text measurement | Font measurement against Chrome's `getComputedTextLength` (`fonts.rs`) |
| Colour bars with a multi-line or styled title, labels inside the bar (`ticklabelposition`), `'container'` placement, and horizontal bars above the plot with a title or with a border or background are refused with gate code `colorbar` (phase 4, D4) | Those figures go to the fallback (14 proxy figures in D12) | Port multi-line titles, inside labels and `_hColorbarMoveTitle`; not planned, development paused |
| `layout.uniformtext` is still on the gate's ignore list | None: it only affects bar text, which the gate refuses | Coerce it with bar text (phase-3 review R11); bar text (phase 4, D7) was not built, development paused |
| Violin (D5) and bar and histogram text (D7) are not drawn natively; nor are `xaxis.side`/`mirror` and minor ticks (D10's should parts) | Violin is refused with `trace_type`, bar text with `bar_feature` and `histogram_feature` (`texttemplate`); these figures go to the fallback, which draws them | Planned in phase 4 as should items; not built, development paused |

## Limits

| Limit | Value | Where |
|---|---|---|
| Figure size | 10 to 20,000 CSS px per side | `lib.rs::SIZE_RANGE` |
| PNG pixels after scale | 2^28 (268 million) | `output.rs::MAX_PNG_PIXELS` |
| Typed-array shape | at most 4 dimensions, no overflow | `typed_arrays.rs::MAX_DIMS` |
| QuickJS heap / stack | 2 GiB / 8 MiB, on a 64 MiB native thread stack | `fallback.rs::Limits` |
| `--timeout` | covers the JavaScript layout and, since phase 4, caps the native deadline; not JSON preparation or PNG/PDF encoding (bounded by the size and gate limits) | `fallback.rs`, `lib.rs` |
| Native deadline | 10 s from the gate to raster, or `--timeout` when shorter; past it `auto` falls back (`native_deadline`) | `native/deadline.rs` |
| Native gate | text (category names included) over 1,000 characters, more than 100,000 points in total, more than 20,000 points in stacked scatter traces plus traces with per-point sizes; since phase 4 a weighted drawn-element budget of 100,000, 5,000 bins per histogram (100,000 in all), and the `work_limit` caps (20 colour bars, 20,000 px of colour bar, 256 scale stops, 1,000 `tickvals`, 1,001 ticks per axis or colour bar, 3,003 on all colour bars) | `native/defaults/mod.rs` (`MAX_TEXT_CHARS`, `MAX_POINTS`, `MAX_QUADRATIC_POINTS` and the `work_limit` constants), `native/histogram.rs`, `native/boxes.rs` |
| Fallback memory budget | 256 MB per worker by default, between figures only; a single figure can go above it | `plotkiln-cli` `MemoryBudget`, `--engine-recycle-mb` |
| Deep recursion | figures that recurse past the QuickJS stack fail with a plotly.js "Maximum call stack size exceeded" error, not a crash | review R1 |

## Performance

| Issue | Effect | Plan |
|---|---|---|
| plotly.js load is about 200 ms per engine | Cold start about 0.4 s | QuickJS bytecode snapshot of the bundle |
| QuickJS is an interpreter | Warm render of heavy figures is slower than Chrome's JIT (see p90 in `docs/BENCHMARKS.md`) | The native route removes JavaScript for the figures it accepts: about 7x faster than the fallback on the same set in phase 2 |
| Fallback memory grows over long runs | One worker went from 73 to 345 MB PSS over the 963-figure corpus with no budget | `--engine-recycle-mb` (default 256) keeps the end of the run near the budget; peaks inside one figure remain |

## Accuracy measurement

- The reference images are plotly.js's committed baselines, made in
  plotly.js CI with Kaleido 1.2, Chrome 154, MathJax v4 and CI's fonts. The
  benchmark machine has Chrome 142 (from Kaleido 1.5.2), no MathJax and other
  fonts, so neither contender is pixel-exact against them and "exact match"
  is not a useful bar. The useful bars are the shares within 0.1% and 1% of
  pixels, read side by side with Kaleido's score on the same machine.
