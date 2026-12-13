## Native route benchmark

Machine: Intel(R) Xeon(R) Processor @ 2.30GHz, 4 CPUs. One worker, PNG, `--no-write` for warm rows. Native set: 90/269 figures; native errors: 0.

Share of the proxy corpus the gate accepts: 47/224 (21%). The phase-5 target is 40%.

### Targets (judged on the proxy corpus)

| Target | Figures | Median ms | p90 ms | Max ms | Within target |
|---|---|---|---|---|---|
| Warm, up to 1k points, under 10 ms | 43 | 8.88 | 15.73 | 49.12 | 26/43 under 10 ms |
| Cold, up to 1k points, under 25 ms | 30 | 15.16 | 22.55 | 55.20 | 28/30 under 25 ms |

### Warm rows

| Row | Figures | Median ms | p90 ms | Max ms | PNG bytes (median) |
|---|---|---|---|---|---|
| Warm 700x500 scale 1, whole native set | 90 | 7.92 | 13.32 | 49.30 | 16239 |
| Warm scale 1, native test figures | 43 | 7.53 | 8.50 | 9.47 |  |
| Warm scale 1, proxy corpus, templates | 16 | 7.01 | 8.53 | 12.00 |  |
| Warm scale 1, proxy corpus, plotly express | 31 | 10.80 | 18.34 | 49.30 |  |
| Cold 700x500 scale 1 (new process), sample | 30 | 13.26 | 21.24 | 58.93 |  |
| Warm 700x500 scale 2, whole native set | 90 | 24.43 | 34.79 | 122.52 | 39253 |
| Warm 150 markers | 1 | 8.26 | 8.26 | 8.26 | 20531 |
| Warm 1000 markers | 1 | 18.34 | 18.34 | 18.34 | 59239 |
| Warm 5000 markers | 1 | 46.86 | 46.86 | 46.86 | 76416 |
| Warm 20000 markers | 1 | 156.78 | 156.78 | 156.78 | 53174 |

The cold sample is spread evenly over the native set ordered by warm time. The page cache is warm, so cold here means a new process, not a cold disk. Run-to-run noise is up to about 10%.

### Warm stage medians (ms)

| Stage | prepare | defaults | native_layout | svg_write | svg_parse | raster | png |
|---|---|---|---|---|---|---|---|
| scale 1 | 0.05 | 0.277 | 0.122 | 0.077 | 0.487 | 2.795 | 3.942 |
| scale 2 | 0.054 | 0.327 | 0.13 | 0.079 | 0.557 | 10.107 | 12.816 |
| 150 markers | 0.014 | 0.253 | 0.131 | 0.277 | 0.782 | 2.483 | 4.202 |
| 1000 markers | 0.054 | 0.803 | 0.454 | 1.431 | 2.919 | 4.539 | 7.809 |
| 5000 markers | 0.265 | 1.034 | 1.887 | 6.725 | 13.119 | 13.639 | 8.443 |
| 20000 markers | 1.169 | 1.994 | 8.299 | 26.536 | 54.165 | 49.109 | 6.858 |

### Same set at each figure's own size, warm (native set)

| Renderer | Figures | Median ms | p90 ms | Native speed-up (median) |
|---|---|---|---|---|
| plotkiln native | 90 | 7.37 | 13.54 | 1.0x |
| plotkiln fallback (QuickJS + plotly.js) | 90 | 50.52 | 109.54 | 6.9x |
| Kaleido (Chrome) | 90 | 99.98 | 131.63 | 13.6x |

plotly-print is not installed (the owner is asked by phase 4); its published warm time is 50 to 140 ms, which is 6.8x to 19.0x the native median above.

### Slowest warm figures, scale 1

| Figure | ms | svg_parse | raster | png |
|---|---|---|---|---|
| bench/corpus/proxy/px_scatter_clusters_5000.json | 49.3 | 13.91 | 14.83 | 8.42 |
| bench/corpus/proxy/px_scatter_size_int_800.json | 49.12 | 3.31 | 19.05 | 23.26 |
| bench/corpus/proxy/px_scatter_5000.json | 48.1 | 13.66 | 15.3 | 6.83 |
| bench/corpus/proxy/px_scatter_clusters_1000.json | 18.34 | 3.11 | 5.02 | 7.03 |
| bench/corpus/proxy/px_scatter_1000.json | 18.04 | 2.92 | 4.77 | 7.09 |

### PNG compression (D12), warm, native set

| Level | Median ms | p90 ms | png stage ms | PNG bytes (median) |
|---|---|---|---|---|
| fast | 4.64 | 8.08 | 0.966 | 29529.5 |
| balanced | 7.56 | 13.41 | 3.842 | 16239.0 |
| high | 11.53 | 20.95 | 7.558 | 16485.5 |

### Memory (D13): one native batch process over all 269 input figures, three passes

| Pass | Peak RSS MB | Peak PSS MB |
|---|---|---|
| 1 | 20.3 | 18.5 |
| 2 | 20.7 | 18.8 |
| 3 | 20.7 | 18.8 |

Spread of peak RSS between passes: 1.6% (target: within 10%).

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
