# D12: SVG writer savings

Native route, `--route native`, one worker (`-j 1`), every figure the gate
accepts, five runs each, median per figure, summed. Before: commit
`fd5380d`; after: the D12 commit. Same machine, same session.

| Corpus | Figures | SVG bytes | `svg_write` ms | `svg_parse` ms | Total ms (PNG) |
|---|---|---|---|---|---|
| realistic | 113 | 2,534,516 to 1,827,679 (-27.9%) | 18.0 to 14.7 (-18.5%) | 84.4 to 76.7 (-9.0%) | 1150.0 to 1144.4 (-0.5%) |
| proxy | 100 | 4,049,611 to 2,691,202 (-33.5%) | 31.1 to 25.5 (-18.2%) | 94.4 to 84.2 (-10.8%) | 1045.8 to 1031.2 (-1.4%) |

Synthetic rows (one batch process each: 20 runs of the marker figure and
40 of the bar figure, the first 3 dropped, medians of the other 17 and 37;
ms; the phase-3 review found this line had said "20 runs each"):

| Figure | SVG bytes | `svg_write` | `svg_parse` | Total (PNG) |
|---|---|---|---|---|
| 5,000 markers, one colour | 892,925 to 487,994 (-45%) | 7.0 to 5.4 | 13.4 to 10.3 | 70.5 to 67.0 |
| 100 bars with outline | 25,332 to 11,142 (-56%) | 0.09 to 0.05 | 0.69 to 0.53 | 12.85 to 11.84 |

Pixels: fixtures 238/238 identical PNG bytes (`native_parity`), proxy
100/100 and realistic 113/113 pixel-identical to the fallback at
pixelmatch threshold 0. Anchors: proxy 338/338 and realistic 351/351
identical to plotly.js (Kaleido text deltas unchanged: 41 over 0.5 px,
largest 1.02 px).

The planning review (F5) expected parse time to halve. It fell by about a
quarter on the marker row and by 9 to 11% on the corpora: marker paths
still repeat the symbol's `d` and a `transform` for every point, and that,
not the style, is most of their text. Rasterising and PNG encoding are
most of the total, so whole-figure time moves by 0.5 to 8%.
