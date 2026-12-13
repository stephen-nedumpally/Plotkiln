## Native speed by tag, synthetic rows and `auto` batches (phase 3, D11; rerun after the phase-3 review)

Machine: Intel(R) Xeon(R) Processor @ 2.30GHz, 4 CPUs. Commit 8106437 with the phase-3 review changes (uncommitted when measured; committed as the phase-3 close), 2026-12-13T18:37:37+00:00, load 0.00 at the start. PNG at 700x500, scale 1, one worker unless stated. Realistic corpus: 113/200 figures the gate accepts.

### Realistic corpus by tag (warm, ms)

p90 is the nearest rank; a row of fewer than 10 figures is marked * and shows its largest time instead. Target: median under 10 ms per tag.

| Tag | Figures | Median | p90 | Under 10 ms | Target | Fast: median | Fast: PNG bytes vs balanced | prepare | defaults | native_layout | svg_write | svg_parse | raster | png |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| all | 113 | 9.576 | 13.256 | 69/113 | met | 5.791 | +67% | 0.062 | 0.43 | 0.391 | 0.089 | 0.649 | 3.141 | 4.458 |
| (base) | 27 | 9.696 | 13.732 | 17/27 | met | 6.017 | +54% | 0.062 | 0.461 | 0.508 | 0.202 | 0.724 | 2.943 | 4.541 |
| axis_range | 19 | 9.797 | 13.256 | 11/19 | met | 6.407 | +73% | 0.062 | 0.425 | 0.516 | 0.099 | 0.649 | 3.199 | 4.287 |
| bar | 41 | 8.246 | 12.875 | 31/41 | met | 5.012 | +89% | 0.058 | 0.376 | 0.207 | 0.076 | 0.601 | 3.165 | 3.548 |
| category_axis | 33 | 8.246 | 13.468 | 22/33 | met | 5.087 | +83% | 0.061 | 0.383 | 0.211 | 0.086 | 0.627 | 3.063 | 3.638 |
| date_axis | 28 | 9.614 | 14.81 | 17/28 | met | 5.796 | +64% | 0.061 | 0.459 | 0.351 | 0.071 | 0.563 | 3.158 | 4.656 |
| fill | 7* | 9.962 | max 35.496 | 4/7 | met | 6.828 | +71% | 0.068 | 0.462 | 0.403 | 0.077 | 0.649 | 4.138 | 4.245 |
| legend_position | 8* | 10.141 | max 12.262 | 3/8 | not met | 6.587 | +48% | 0.069 | 0.483 | 0.561 | 0.206 | 0.929 | 3.29 | 4.793 |
| line_shape | 3* | 10.044 | max 10.084 | 1/3 | not met | 6.977 | +53% | 0.064 | 0.521 | 0.709 | 0.058 | 0.514 | 3.272 | 4.192 |
| marker_style | 2* | 10.402 | max 10.551 | 0/2 | not met | 6.5 | +58% | 0.07 | 0.499 | 0.561 | 0.237 | 0.901 | 3.099 | 4.787 |
| rich_text | 10 | 10.368 | 12.467 | 4/10 | not met | 6.396 | +75% | 0.063 | 0.427 | 0.482 | 0.101 | 0.989 | 3.341 | 4.565 |

### Synthetic rows (warm, ms)

Against the stored baseline: 0 of 17 rows more than 15% slower.

| Figure | Median | PNG bytes | Tags | prepare | defaults | native_layout | svg_write | svg_parse | raster | png |
|---|---|---|---|---|---|---|---|---|---|---|
| control | 7.447 (+6%) | 11293 | - | 0.006 | 0.179 | 0.091 | 0.047 | 0.391 | 2.672 | 3.907 |
| markers_200 | 9.753 (-1%) | 24316 | - | 0.023 | 0.737 | 0.595 | 0.271 | 0.742 | 2.617 | 4.615 |
| markers_1000 | 23.227 (+0%) | 67490 | - | 0.085 | 2.992 | 2.617 | 1.159 | 2.274 | 5.131 | 8.506 |
| fill_1000 | 20.039 (+0%) | 21441 | fill | 0.037 | 1.354 | 2.03 | 0.08 | 0.528 | 11.074 | 4.654 |
| spline_1000 | 28.884 (+2%) | 26849 | line_shape | 0.037 | 1.335 | 6.796 | 0.098 | 0.573 | 14.876 | 4.982 |
| dates_1000 | 16.889 (+1%) | 22360 | date_axis | 0.079 | 1.64 | 2.098 | 0.071 | 0.524 | 7.651 | 4.624 |
| bars_20 | 6.69 (+1%) | 5796 | bar | 0.009 | 0.231 | 0.146 | 0.043 | 0.373 | 2.763 | 3.047 |
| bars_20_outline | 7.149 (+3%) | 6746 | bar | 0.009 | 0.231 | 0.172 | 0.045 | 0.391 | 3.051 | 3.164 |
| bars_100 | 9.212 (+2%) | 8698 | bar | 0.014 | 0.428 | 0.465 | 0.052 | 0.512 | 4.223 | 3.452 |
| bars_100_outline | 11.483 (+0%) | 12997 | bar | 0.014 | 0.423 | 0.58 | 0.054 | 0.523 | 5.928 | 3.797 |
| markers_1000_symbol_square | 18.081 (+0%) | 28816 | marker_style | 0.086 | 3.049 | 2.292 | 1.129 | 1.682 | 4.327 | 5.123 |
| markers_1000_symbol_star_open | 35.315 (-0%) | 151330 | marker_style | 0.086 | 3.012 | 9.648 | 1.235 | 2.327 | 6.381 | 12.18 |
| markers_1000_symbol_per_point | 24.938 (-2%) | 66259 | marker_style | 0.128 | 3.067 | 3.644 | 1.22 | 2.038 | 5.223 | 8.912 |
| markers_1000_color_per_point | 28.525 (-5%) | 106202 | marker_style | 0.126 | 3.51 | 3.521 | 1.607 | 2.442 | 5.154 | 11.763 |
| markers_1000_size_per_point | 39.775 (+2%) | 136530 | - | 0.109 | 3.143 | 3.785 | 1.212 | 3.058 | 15.007 | 12.692 |
| markers_1000_opacity_per_point | 28.441 (+3%) | 91518 | marker_style | 0.121 | 3.053 | 3.035 | 1.695 | 2.572 | 7.88 | 9.553 |
| markers_1000_outlined | 33.093 (-2%) | 145081 | - | 0.086 | 3.04 | 3.626 | 1.182 | 2.537 | 8.992 | 13.247 |

### Whole realistic corpus, one batch process

Each row is run 3 times, each in a new process: the median rate with the range, the highest peak PSS (sampled, a close lower bound) and the 1-minute load average before each run.

| Route | Jobs | Figures | Native | Figures/s (median, range) | Peak PSS MB | Engine loads | Load |
|---|---|---|---|---|---|---|---|
| auto | 1 | 196/200 | 108/200 | 22.34 (22.21 to 22.44) | 38.1 | 1 | 0.22, 0.34, 0.44 |
| auto | 4 | 196/200 | 108/200 | 79.87 (79.63 to 80.89) | 120.0 | 4 | 0.49, 0.85, 0.85 |
| fallback | 1 | 196/200 | 0/200 | 12.6 (12.55 to 12.61) | 41.9 | 1 | 1.10, 1.08, 1.06 |
| fallback | 4 | 196/200 | 0/200 | 46.63 (45.66 to 46.64) | 119.7 | 4 | 1.05, 1.28, 1.50 |
