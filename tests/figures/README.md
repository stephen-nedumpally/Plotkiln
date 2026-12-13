# Test figures

Small figures used by `crates/plotkiln/tests/render.rs` and handy for manual
checks (`plotkiln render tests/figures/bar.json -o /tmp/bar.png`).

| File | Checks |
|---|---|
| `scatter.json` | lines, markers, axis titles, legend; default 700 x 500 |
| `bar.json` | category axis, bar text; `autosize: false` with 400 x 300 |
| `pie.json` | pie layout and legend |
| `heatmap.json` | canvas shim (heatmap bricks) and colour bar |
| `typed_array.json` | plotly.py 6 `{"dtype","bdata"}` arrays (`i1`, `f8`) |
| `mime_bundle.json` | Jupyter MIME-bundle envelope |
| `unsupported_gl.json` | `scattergl`, must fail with kind `unsupported` |

For accuracy work use plotly.js's own mocks and baselines through `bench/run.py`.
