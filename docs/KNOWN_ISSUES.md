# Known issues

Status at the end of week 1 (after the review fixes, 2026-12-13). Each entry says what is wrong, which corpus
figures show it, and where the fix belongs. Numbers come from
`docs/BENCHMARKS.md`.

## Not supported by design (week 1)

| Area | Effect | Plan |
|---|---|---|
| WebGL traces (`scattergl`, `splom`, `parcoords`, all 3D) | Rejected with `unsupported` before rendering | Native 2D drawing of `scattergl`/`splom` as their SVG twins later; 3D out of scope |
| Map and geo traces (`scattergeo`, `choropleth`, `scattermap`, `choroplethmap`, `densitymap`, `*mapbox`) | Rejected with `unsupported` | Geo needs bundled topojson; tile maps need the network. Not before week 8 |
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

Fixed by the week-1 review and no longer issues: large circular sankey
(QuickJS's sort order, now V8's; `sankey_circular_large` from 7.3% to 0.15%
of pixels off), the 8 px table cell offset, `text-decoration-line`, spaces
under `white-space: pre`. See `docs/reviews/week-01.md`.

## Limits

| Limit | Value | Where |
|---|---|---|
| Figure size | 10 to 20,000 CSS px per side | `lib.rs::SIZE_RANGE` |
| PNG pixels after scale | 2^28 (268 million) | `output.rs::MAX_PNG_PIXELS` |
| Typed-array shape | at most 4 dimensions, no overflow | `typed_arrays.rs::MAX_DIMS` |
| QuickJS heap / stack | 2 GiB / 8 MiB, on a 64 MiB native thread stack | `fallback.rs::Limits` |
| `--timeout` | covers the JavaScript layout only, not JSON preparation or PNG/PDF encoding (both are bounded by the size limits) | `fallback.rs` |
| Deep recursion | figures that recurse past the QuickJS stack fail with a plotly.js "Maximum call stack size exceeded" error, not a crash | review R1 |

## Performance

| Issue | Effect | Plan |
|---|---|---|
| plotly.js load is about 200 ms per engine | Cold start about 0.4 s | QuickJS bytecode snapshot of the bundle |
| QuickJS is an interpreter | Warm render of heavy figures is slower than Chrome's JIT (see p90 in `docs/BENCHMARKS.md`) | The native path from week 2 removes JavaScript for the common chart types |

## Accuracy measurement

- The reference images are plotly.js's committed baselines, made in
  plotly.js CI with Kaleido 1.2, Chrome 154, MathJax v4 and CI's fonts. The
  benchmark machine has Chrome 142 (from Kaleido 1.5.2), no MathJax and other
  fonts, so neither contender is pixel-exact against them and "exact match"
  is not a useful bar. The useful bars are the shares within 0.1% and 1% of
  pixels, read side by side with Kaleido's score on the same machine.
