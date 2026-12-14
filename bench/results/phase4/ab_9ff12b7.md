## A/B: native speed by tag, two binaries interleaved (phase 4, D12)

A: `/tmp/d12/bin/plotkiln-9ff12b7`. B: `/tmp/d12/bin/plotkiln-new`. 113 figures, 6 rounds of one fresh process per binary (order alternating), 6 renders per figure per process, first dropped. Native: A 113/113, B 113/113. Tags as A reports them. Check: B's tag median at most 15% slower than A's (judged at 5 figures or more), and every figure native on A still native on B. Load (1 min) before each round: 0.60, 0.66, 0.74, 0.80, 0.84, 0.88.

Result: pass.

| Tag | Figures | A median | B median | B/A (range over rounds) | Median figure ratio | A floor | B floor | Check |
|---|---|---|---|---|---|---|---|---|
| all | 113 | 9.985 | 7.884 | 0.79 (0.706 to 0.832) | 0.79 | 8.654 | 6.638 | ok |
| (base) | 27 | 10.197 | 8.076 | 0.792 (0.751 to 0.87) | 0.791 | 8.494 | 6.559 | ok |
| axis_range | 19 | 10.468 | 7.745 | 0.74 (0.683 to 0.814) | 0.779 | 8.869 | 6.46 | ok |
| bar | 41 | 8.82 | 7.255 | 0.823 (0.642 to 0.873) | 0.806 | 7.889 | 6.46 | ok |
| category_axis | 33 | 8.854 | 7.139 | 0.806 (0.62 to 0.916) | 0.801 | 7.916 | 6.334 | ok |
| date_axis | 28 | 10.185 | 8.151 | 0.8 (0.692 to 0.851) | 0.789 | 8.877 | 6.892 | ok |
| fill | 7 | 9.985 | 8.311 | 0.832 (0.697 to 0.894) | 0.825 | 8.934 | 7.21 | ok |
| legend_position | 8 | 10.501 | 8.32 | 0.792 (0.727 to 0.833) | 0.787 | 8.856 | 6.858 | ok |
| line_shape | 3 | 10.526 | 8.331 | 0.792 (0.747 to 0.856) | 0.817 | 8.665 | 6.723 | n < 5, not judged |
| marker_style | 2 | 10.294 | 8.118 | 0.789 (0.635 to 0.845) | 0.789 | 8.659 | 6.566 | n < 5, not judged |
| rich_text | 10 | 10.441 | 8.34 | 0.799 (0.727 to 0.846) | 0.799 | 9.267 | 6.928 | ok |
