# Benchmark run phase4/d12-quick-9ff12b7

```
platform: Linux-6.18.44-fc-v1607-x86_64-with-glibc2.39
python: 3.13.18
cpus: 4
cpu: Intel(R) Xeon(R) Processor @ 2.30GHz
mem: 16473224 kB
started: 2026-12-14T11:21:27+00:00
finished: 2026-12-14T11:21:42+00:00
plotkiln binary sha256: d0f05be821f2b2e2e1f3138bba35b0eb82869e8426026f17d8a6b4d383c390ab
plotly.js: 4.3.1 (both contenders; Kaleido's file sha256 None)
versions: node v22.23.5, pixelmatch 7.2.0
```

## Corpus

- plotly.js mocks: 1311; benchmarked: **30**
- left out: {'disallowed': 8, 'unsupported_traces': 340, 'no_baseline': 0, 'unreadable': 0}
- cold and memory sample: 5 figures, evenly spaced

## Results

| Metric | plotkiln | Kaleido |
|---|---|---|
| Rendered without error (warm run) | 100.0% | n/a |
| Cold start + one figure, median ms | 315.3 | n/a |
| Cold runs that failed | 0 | n/a |
| Warm, per figure, median ms | 84.9 | n/a |
| Warm, per figure, p90 ms (nearest rank) | 395.4 | n/a |
| Whole corpus, one worker, s | 5.1 | n/a |
| Throughput, 4 workers, figures/s | 18.5 | n/a |
| Peak memory (PSS), cold, median MB | 34.1 | n/a |
| Peak memory (PSS), warm run of 5 figures, MB | 35.3 | n/a |
| Peak memory (PSS), 4 workers over the corpus, MB | 178.7 | n/a |
| Install size, MB | 12.3 | n/a |
| Pixel-exact vs baseline | 3.3% | n/a |
| Within 0.1% of pixels | 80.0% | n/a |
| Within 1% of pixels | 96.7% | n/a |
| Native share | 0% (phase 1: fallback only) | n/a |

## How to read this

- Accuracy compares against plotly.js's committed baselines, which upstream CI makes with Kaleido, a newer Chrome, MathJax and CI's fonts. Neither contender here has the same Chrome, fonts or MathJax, so neither can reach 100%; Kaleido's score shows how far a real Chrome on this machine is from the baselines.
- Timing passes and memory passes are separate runs; nothing polls the process during a timing pass.
- Memory is PSS: proportional set size summed over the process tree (Chrome's renderer and GPU processes included), polled every 5 ms in the memory passes.
- Warm times exclude one untimed warm-up figure. Cold times are fresh processes including start-up.
- Install size counts: plotkiln, the one binary; Kaleido, n/a (Python and plotly.py not counted).

## Largest pixel differences (plotkiln)

- `heatmap-text-color-on-missing-data`: 1.02%
- `round-worldcup`: 0.69%
- `axes_custom-ticks_log-date`: 0.59%
- `bar-marker-line-colorscales`: 0.16%
- `axes_breaks-candlestick2`: 0.13%
- `sankey_messy`: 0.13%
- `pie_pattern`: 0.09%
- `0`: 0.08%
- `polar_sector`: 0.08%
- `sunburst_first`: 0.06%
- `treemap_values`: 0.05%
- `animation`: 0.03%
- `contour_constraints_edge_cases`: 0.03%
- `image_cat`: 0.03%
- `mult-yaxes-manual-shift`: 0.03%
