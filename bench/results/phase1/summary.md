# Benchmark run phase1

> WITHDRAWN in part (2026-12-13). This first run gave Kaleido a different plotly.js than Plotkiln and measured memory as RSS while timing. Its Kaleido accuracy and all memory numbers are not valid; see bench/results/phase1-rerun and docs/reviews/phase-01.md (B1 to B16). Kept as a record.

```
date: 2026-12-13T03:31:16+00:00
platform: Linux-6.18.44-fc-v1607-x86_64-with-glibc2.39
python: 3.13.18
cpus: 4
cpu: Intel(R) Xeon(R) Processor @ 2.30GHz
mem: 16473228 kB
plotkiln commit: uncommitted
```

## Corpus

- plotly.js mocks: 1311; benchmarked: **963**
- left out: {'disallowed': 8, 'unsupported_traces': 340, 'no_baseline': 0, 'unreadable': 0}

## Results

| Metric | plotkiln | Kaleido |
|---|---|---|
| Rendered without error | 100.0% | 100.0% |
| Cold start + one figure, median ms | 303.2 | 1597.0 |
| Warm, per figure, median ms | 71.4 | 116.3 |
| Warm, per figure, p90 ms | 207.8 | 168.8 |
| Whole corpus, one worker, s | 111.5 | 130.2 |
| Throughput, 4 workers, figures/s | 33.1 | n/a |
| Peak memory, cold, median MB | 61.8 | 1078.3 |
| Peak memory, warm run, MB | 358.6 | 7338.9 |
| Install size, MB | 12.8 | 372.9 |
| Pixel-exact vs baseline | 2.2% | 5.8% |
| Within 0.1% of pixels | 80.8% | 94.7% |
| Within 1% of pixels | 96.8% | 96.5% |
| Native share | 0% (phase 1: fallback only) | n/a |

Accuracy compares against plotly.js's committed baselines (Kaleido 1.2 + Chrome in CI). Kaleido here is a newer version, so its own score shows how much the reference drifts between Chrome builds.

## Largest pixel differences (plotkiln)

- `font-textshadow-scatter`: 7.85%
- `sankey_circular_large`: 7.26%
- `legend_mathjax_title_and_items`: 6.49%
- `font-decorline-scatter`: 5.31%
- `mathjax`: 4.88%
- `font-variant-bar`: 4.3%
- `font-weight-scatter`: 4.3%
- `font-textcase-scatter`: 3.07%
- `text_on_shapes_basic`: 2.69%
- `font-variant-scatter`: 2.66%
- `table_wrapped_birds`: 2.2%
- `image_source_axis_reverse_zsmooth`: 2.06%
- `container-legend`: 1.83%
- `table_plain_birds`: 1.7%
- `automargin-minreducedwidth`: 1.61%
