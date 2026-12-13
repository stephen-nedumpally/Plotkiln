# Known issues

Status at the end of phase 2 (after the review fixes, 2026-12-13). Each entry says what is wrong, which corpus
figures show it, and where the fix belongs. Numbers come from
`docs/BENCHMARKS.md`.

## Not supported by design (phase 1)

| Area | Effect | Plan |
|---|---|---|
| WebGL traces (`scattergl`, `splom`, `parcoords`, all 3D) | Rejected with `unsupported` before rendering | Native 2D drawing of `scattergl`/`splom` as their SVG twins later; 3D out of scope |
| Map and geo traces (`scattergeo`, `choropleth`, `scattermap`, `choroplethmap`, `densitymap`, `*mapbox`) | Rejected with `unsupported` | Geo needs bundled topojson; tile maps need the network. Not before phase 8 |
| MathJax (`$...$` in text) | LaTeX is drawn as plain text | Optional feature later; Kaleido also needs MathJax from a CDN |

## Rendering differences on the fallback path

| Issue | Example mocks | Cause | Fix belongs in |
|---|---|---|---|
| `textfont.shadow` and `textfont.variant` look different | `font-textshadow-scatter`, `font-variant-bar` | resvg ignores `text-shadow` and `font-variant: small-caps`. Part of the difference is the font set: this machine has Inter installed, and upstream CI fell back to serif for some of these mocks | A pre-pass that draws shadows as offset copies; small caps by synthesis. Accuracy runs should use CI's font set |
| `textfont.textcase` widths | `font-textcase-scatter` | The shim measures the text before `text-transform` is applied | `js/src/dom.js` (apply the transform before measuring) |
| Image traces and `layout.images` from URLs are blank | `layout_image` | No network access by design | Accept data URIs only; document |
| Table cells with wrapped text still differ by about 2% | `table_wrapped_birds` | The 8 px offset (review J2) is fixed; what is left is word-wrap decisions from fractional width differences against Chrome | `fonts.rs` rounding, compared with Chrome's `getComputedTextLength` |
| Japanese text uses a different CJK face from Chrome | `japanese` | Font fallback order for CJK differs | Fonts config; Noto CJK in the test environment |
| PDF text is outlines, not selectable | all PDFs | svg2pdf 0.13 uses its own text path; text is flattened first so one font database is used | Move to a svg2pdf release that shares usvg 0.51 text |
| PDF page size is 1 CSS px = 1 pt | all PDFs | Chrome prints at 0.75 pt per px. Kept so PDF and PNG have the same numbers; scaling is a one-line change if users want Chrome's size | `output.rs` (option later) |

Fixed by the phase-1 review and no longer issues: large circular sankey
(QuickJS's sort order, now V8's; `sankey_circular_large` from 7.3% to 0.15%
of pixels off), the 8 px table cell offset, `text-decoration-line`, spaces
under `white-space: pre`. See `docs/reviews/phase-01.md`.

## Native route (phase 2)

| Issue | Effect | Plan |
|---|---|---|
| The native route draws 100 of the 224 proxy corpus figures (44.6%) and 113 of the 200 realistic ones (56.5%) after phase 3, D9 (phase 2: 47 proxy) | The rest go to the fallback | Phase 3 widened the gate (dates, categories, rich text, ranges, bars, scatter styles and fills, legend placement); the remaining refusal counts are in `bench/results/phase3/native_diff_*_d9.md` |
| Legends that plotly.js would scroll (taller than the plot), `legend.maxheight`, `itemheight`, `indentation`, `xref`/`yref: "container"`, legend group titles and a second legend are refused (phase 3, D9) | Those figures go to the fallback (6 proxy, 3 realistic) | Port the scroll bar and group titles when the counts justify it |
| `auto` does not yet draw `marker_style` or `line_shape` figures natively (phase 3, D11) | Those figures go to the fallback under `auto` (`auto_native_off`); `--route native` draws them, matching plotly.js at every anchor | Each tag has 5 evidence figures with reference pictures; the rule asks for 10. Add reference pictures (plotly-print or more Kaleido figures) and rerun `bench/approve.py` |
| `auto` runs the gate on every figure (about 0.3 ms), also those the fallback then draws | A small cost on every fallback figure | Kept on purpose: the report says why a figure went to the fallback (`auto_native_off`, gate reasons) |
| A panic in the defaults pass is reported as `not_eligible` with reason `native_bailed`, not as kind `native` | Under `--route native` the error kind is less precise; under `auto` the fallback draws the figure as intended | Change the kind if callers need it |
| No time limit inside the native route | Bounded instead by the gate limits (1,000 characters of text, 100,000 points, the size limits) | A time limit if a slow case turns up |
| Large point counts | Warm render grows about linearly: 1k markers about 19 ms, 5k about 49 ms, 20k about 158 ms, mostly SVG parse and rasterisation | A direct drawing backend that skips SVG text, when figures over about 1k markers become common (plan decision 4) |
| Three tick sets differ from plotly.js by one unit in the last place of a float | Not visible: labels and positions are identical | Recorded; `serde_json`'s `float_roundtrip` would remove the related golden noise |
| A fill path's style says `stroke-width: 0`, as the fallback writes it; plotly.js in a browser writes `0px` (phase 3, D8) | None in pixels; the native route follows the fallback, which is the test reference | Change both if a test against browser SVG text is added |
| Cosmetic SVG differences from plotly.js (trace `uid` values, an empty `d=""` on some paths, text `dy`/opacity attributes) | None in pixels | Not planned |

## Limits

| Limit | Value | Where |
|---|---|---|
| Figure size | 10 to 20,000 CSS px per side | `lib.rs::SIZE_RANGE` |
| PNG pixels after scale | 2^28 (268 million) | `output.rs::MAX_PNG_PIXELS` |
| Typed-array shape | at most 4 dimensions, no overflow | `typed_arrays.rs::MAX_DIMS` |
| QuickJS heap / stack | 2 GiB / 8 MiB, on a 64 MiB native thread stack | `fallback.rs::Limits` |
| `--timeout` | covers the JavaScript layout only, not JSON preparation, the native route or PNG/PDF encoding (bounded by the size and gate limits) | `fallback.rs` |
| Native gate | text over 1,000 characters, more than 100,000 points in total | `native/defaults/mod.rs` (`MAX_TEXT_CHARS`, `MAX_POINTS`) |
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
