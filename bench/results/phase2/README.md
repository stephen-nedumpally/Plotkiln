# Phase 2 results

Benchmark and accuracy runs for the native route and the fallback memory
budget, 2026-12-13. The summary with context is in `docs/BENCHMARKS.md`;
`provenance.json` records the binary, versions, machine and every command.

| File | What it measures | Figures (denominator) |
|---|---|---|
| `native-bench.md` / `.json` | Native speed (warm, cold, scale 2, point series), PNG compression levels, native memory, and the same set on the fallback and Kaleido | 269 inputs: 45 native test figures and the 224-figure proxy corpus; 90 pass the gate. Targets are judged on the 43 proxy figures with up to 1,000 points |
| `native-diff.md` / `.json` | Native SVG against plotly.js's internal numbers at the plot rectangle, tick labels, titles, legend and trace groups | Same 269 inputs; 90 compared |
| `pixels-test-figures.md` / `.json` | Native PNG against fallback PNG, pixelmatch threshold 0 | 45 native test figures |
| `pixels-proxy-corpus.md` / `.json` | The same | 224 proxy corpus figures |
| `pixels-mocks.md` / `.json` | The same, plus both routes against plotly.js's baseline images | All 1,311 files in plotly.js's `test/image/mocks`, not the 963-figure benchmark corpus (`bench/run.py` drops mocks without a baseline, WebGL, maps and the disallow list). 16 pass the gate |
| `fallback-memory.md` / `.json` | One fallback worker's memory over a long run, per block of 50 figures, with the memory budget off, at 256 MB and at 128 MB | The 963-figure phase-1 corpus (`bench/results/phase1/corpus.txt`) |

Run-to-run noise on this machine is up to about 10% for times and about
10 MB for memory; smaller differences are not findings.
