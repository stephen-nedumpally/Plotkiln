## Native route benchmark

Machine: Intel(R) Xeon(R) Processor @ 2.30GHz, 4 CPUs. One worker, PNG, `--no-write` for warm rows. Native set: 87/266 figures; native errors: 0.

| Row | Figures | Median ms | p90 ms | Max ms | Within target | PNG bytes (median) |
|---|---|---|---|---|---|---|
| Warm 700x500 scale 1, balanced | 87 | 7.77 | 12.92 | 48.23 | 66/87 under 10 ms | 16303 |
| Cold 700x500 scale 1 (new process) | 15 | 14.09 | 24.79 | 53.99 | 14/15 under 25 ms |  |
| Warm 700x500 scale 2 | 87 | 24.16 | 32.41 | 116.07 | 0/87 under 10 ms | 40895 |
| Warm 150 markers | 1 | 7.99 | 7.99 | 7.99 | 1/1 under 10 ms | 20531 |
| Warm 1000 markers | 1 | 17.22 | 17.22 | 17.22 | 0/1 under 10 ms | 59239 |
| Warm 5000 markers | 1 | 45.61 | 45.61 | 45.61 | 0/1 under 10 ms | 76416 |
| Warm 20000 markers | 1 | 146.42 | 146.42 | 146.42 | 0/1 under 10 ms | 53174 |

### Warm stage medians (ms)

| Stage | prepare | defaults | native_layout | svg_write | svg_parse | raster | png |
|---|---|---|---|---|---|---|---|
| scale 1 | 0.05 | 0.283 | 0.119 | 0.076 | 0.473 | 2.768 | 3.932 |
| scale 2 | 0.052 | 0.298 | 0.119 | 0.075 | 0.507 | 9.821 | 13.066 |
| 150 markers | 0.014 | 0.259 | 0.128 | 0.25 | 0.763 | 2.329 | 4.164 |
| 1000 markers | 0.052 | 0.741 | 0.43 | 1.38 | 2.745 | 4.261 | 7.374 |
| 5000 markers | 0.248 | 0.972 | 1.834 | 6.481 | 12.629 | 13.162 | 8.226 |
| 20000 markers | 1.066 | 1.77 | 7.736 | 26.65 | 50.282 | 45.972 | 6.767 |

### Same set at each figure's own size, warm (native set)

| Renderer | Figures | Median ms | p90 ms | Native speed-up (median) |
|---|---|---|---|---|
| plotkiln native | 87 | 7.46 | 13.15 | 1.0x |
| plotkiln fallback (QuickJS + plotly.js) | 87 | 48.42 | 110.23 | 6.5x |
| Kaleido (Chrome) | 87 | 103.35 | 135.38 | 13.9x |

plotly-print is not installed (the owner is asked by week 4); its published warm time is 50 to 140 ms, which is 6.7x to 18.8x the native median above.

### Slowest warm figures, scale 1

| Figure | ms | svg_parse | raster | png |
|---|---|---|---|---|
| bench/corpus/proxy/px_scatter_clusters_5000.json | 48.23 | 13.47 | 14.69 | 8.2 |
| bench/corpus/proxy/px_scatter_size_int_800.json | 46.17 | 2.98 | 17.94 | 21.86 |
| bench/corpus/proxy/px_scatter_5000.json | 44.27 | 12.94 | 13.68 | 6.36 |
| bench/corpus/proxy/px_scatter_1000.json | 17.69 | 2.8 | 4.67 | 6.95 |
| bench/corpus/proxy/px_scatter_clusters_1000.json | 17.67 | 2.98 | 4.83 | 6.87 |

### PNG compression (D12), warm, native set

| Level | Median ms | p90 ms | png stage ms | PNG bytes (median) |
|---|---|---|---|---|
| fast | 4.26 | 8.29 | 0.911 | 30371 |
| balanced | 7.49 | 13.35 | 3.828 | 16303 |
| high | 11.34 | 20.82 | 7.549 | 16549 |

### Memory (D13): native batch over all 266 input figures, three runs

| Run | Peak RSS MB | Peak PSS MB |
|---|---|---|
| 1 | 20.3 | 18.5 |
| 2 | 20.3 | 18.5 |
| 3 | 20.2 | 18.4 |

Spread of peak RSS between runs: 0.5% (target: within 10%).

### Gate refusals in the input set

| Reason | Figures |
|---|---|
| trace_feature | 65 |
| axis_type | 28 |
| rich_text | 20 |
| legend_layout | 20 |
| axis_range_explicit | 17 |
| font_feature | 5 |
| tick_label_style | 4 |
| automargin_would_push | 4 |
| axis_position | 4 |
| layout_component | 4 |
| margin_option | 3 |
| axis_extra | 2 |
| scattermode | 2 |
| axis_domain | 1 |
