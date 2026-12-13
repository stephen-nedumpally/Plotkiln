# Benchmark run phase1-rerun

```
platform: Linux-6.18.44-fc-v1607-x86_64-with-glibc2.39
python: 3.13.18
cpus: 4
cpu: Intel(R) Xeon(R) Processor @ 2.30GHz
mem: 16473228 kB
started: 2026-12-13T04:10:47+00:00
finished: 2026-12-13T04:18:57+00:00
plotkiln binary sha256: 2765957a4ba0f0bfa2f00eefed9a262ceb737f34e50a2acfcf4780e03f496cbf
plotly.js: 4.3.1 (both contenders; Kaleido's file sha256 367a0bf2901fce0962aa5eb7b2313b80b09e07fb14a2b19703218717bb21db4f)
versions: node v22.23.5, pixelmatch 7.2.0, kaleido 1.5.2, choreographer 1.4.0, plotly 6.6.0, chrome 142.0.7444.175
```

## Corpus

- plotly.js mocks: 1311; benchmarked: **963**
- left out: {'disallowed': 8, 'unsupported_traces': 340, 'no_baseline': 0, 'unreadable': 0}
- cold and memory sample: 40 figures, evenly spaced

## Results

| Metric | plotkiln | Kaleido |
|---|---|---|
| Rendered without error (warm run) | 100.0% | 100.0% |
| Cold start + one figure, median ms | 265.7 | 1517.5 |
| Cold runs that failed | 0 | 0 |
| Warm, per figure, median ms | 72.5 | 117.8 |
| Warm, per figure, p90 ms (nearest rank) | 207.4 | 175.4 |
| Whole corpus, one worker, s | 112.3 | 132.5 |
| Throughput, 4 workers, figures/s | 33.3 | n/a |
| Peak memory (PSS), cold, median MB | 32.8 | 535.2 |
| Peak memory (PSS), warm run of 40 figures, MB | 55.9 | 1020.8 |
| Peak memory (PSS), 4 workers over the corpus, MB | 468.8 | n/a |
| Install size, MB | 10.9 | 372.9 |
| Pixel-exact vs baseline | 2.2% | 5.8% |
| Within 0.1% of pixels | 81.0% | 98.4% |
| Within 1% of pixels | 97.1% | 99.0% |
| Native share | 0% (phase 1: fallback only) | n/a |

## How to read this

- Accuracy compares against plotly.js's committed baselines, which upstream CI makes with Kaleido, a newer Chrome, MathJax and CI's fonts. Neither contender here has the same Chrome, fonts or MathJax, so neither can reach 100%; Kaleido's score shows how far a real Chrome on this machine is from the baselines.
- Timing passes and memory passes are separate runs; nothing polls the process during a timing pass.
- Memory is PSS: proportional set size summed over the process tree (Chrome's renderer and GPU processes included), polled every 5 ms in the memory passes.
- Warm times exclude one untimed warm-up figure. Cold times are fresh processes including start-up.
- Install size counts: plotkiln, the one binary; Kaleido, kaleido 0.3 MB, choreographer 0.3 MB, logistro 0.0 MB, chrome 372.2 MB (Python and plotly.py not counted).

## Largest pixel differences (plotkiln)

- `font-textshadow-scatter`: 7.85%
- `legend_mathjax_title_and_items`: 6.49%
- `font-decorline-scatter`: 5.46%
- `mathjax`: 4.88%
- `font-weight-scatter`: 4.3%
- `font-variant-bar`: 3.38%
- `font-textcase-scatter`: 3.07%
- `text_on_shapes_basic`: 2.76%
- `font-variant-scatter`: 2.66%
- `image_source_axis_reverse_zsmooth`: 2.06%
- `table_wrapped_birds`: 2.06%
- `container-legend`: 1.62%
- `table_plain_birds`: 1.62%
- `font-wishlist`: 1.56%
- `japanese`: 1.52%
