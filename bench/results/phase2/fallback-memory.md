## Fallback memory over a long run (one worker)

List: 963 figures. PSS in MB, highest in each block of 50 figures.

| Setting | ok | Wall s | Median ms | Engine loads | Trims | Recycles | Peak PSS MB |
|---|---|---|---|---|---|---|---|
| `--engine-recycle-mb 0` | 963/963 | 111.8 | 71.0 | 1 | 0 | 0 | 345 |
| `--engine-recycle-mb 256` | 963/963 | 109.8 | 69.6 | 2 | 0 | 1 | 321 |
| `--engine-recycle-mb 128` | 963/963 | 111.2 | 70.7 | 3 | 8 | 2 | 256 |

| Figures | `--engine-recycle-mb 0` | `--engine-recycle-mb 256` | `--engine-recycle-mb 128` |
|---|---|---|---|
| 1-50 | 73 | 73 | 73 |
| 51-100 | 73 | 73 | 73 |
| 101-150 | 73 | 73 | 73 |
| 151-200 | 73 | 73 | 73 |
| 201-250 | 73 | 73 | 73 |
| 251-300 | 73 | 73 | 73 |
| 301-350 | 85 | 85 | 85 |
| 351-400 | 83 | 83 | 83 |
| 401-450 | 113 | 117 | 113 |
| 451-500 | 134 | 120 | 132 |
| 501-550 | 148 | 133 | 138 |
| 551-600 | 134 | 119 | 132 |
| 601-650 | 134 | 119 | 132 |
| 651-700 | 147 | 138 | 142 (tt) |
| 701-750 | 169 | 163 | 152 (tR) |
| 751-800 | 187 | 186 | 132 |
| 801-850 | 209 | 209 | 137 (t) |
| 851-900 | 214 | 212 | 144 (ttt) |
| 901-950 | 332 | 321 (R) | 256 (tR) |
| 951-963 | 345 | 165 | 126 |

t: a trim (GC and malloc_trim) after a figure in the block; R: an engine recycle. The budget acts between figures, so it does not bound the peak inside one figure. Before any action, two settings differ only by run-to-run noise (about 10 MB here).
