## Native speed by tag, synthetic rows and `auto` batches (phase 3, D11; phase 4, D12)

Machine: Intel(R) Xeon(R) Processor @ 2.30GHz, 4 CPUs. Commit 470aed0 with uncommitted changes, 2026-12-14T11:17:21+00:00, load 0.13 at the start. PNG at 700x500, scale 1, one worker unless stated. Realistic corpus: 143/200 figures the gate accepts.

### Realistic corpus by tag (warm, ms; 5 run(s) of 6 renders per figure)

p90 is the nearest rank; a row of fewer than 10 figures is marked * and shows its largest time instead. Target: median under 10 ms per tag, judged only at 5 figures or more. Floor: SVG parse + raster + PNG (median over the figures); overhead: total minus floor; both medians over figures, so they need not add up to the median. Range: the tag's median in each run.

| Tag | Figures | Median (range over runs) | p90 | Floor | Native overhead | Total / floor | Under 10 ms | Target | Fast: median | Fast: PNG bytes vs balanced | prepare | defaults | native_layout | svg_write | svg_parse | raster | png |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| all | 143 | 7.392 (7.392 to 7.722) | 10.856 | 6.109 | 1.122 | 1.186 | 118/143 | met | 5.599 | +65% | 0.061 | 0.46 | 0.308 | 0.09 | 0.64 | 2.968 | 2.484 |
| (base) | 27 | 7.578 (7.369 to 7.958) | 11.562 | 6.002 | 1.531 | 1.227 | 20/27 | met | 5.755 | +54% | 0.062 | 0.493 | 0.526 | 0.196 | 0.715 | 2.812 | 2.533 |
| axis_range | 20 | 8.2 (7.704 to 8.473) | 10.025 | 6.587 | 1.312 | 1.198 | 17/20 | met | 6.118 | +64% | 0.066 | 0.456 | 0.575 | 0.101 | 0.821 | 3.064 | 2.583 |
| bar | 57 | 6.587 (6.516 to 7.272) | 10.077 | 5.789 | 0.882 | 1.155 | 50/57 | met | 4.949 | +96% | 0.057 | 0.399 | 0.209 | 0.07 | 0.586 | 2.968 | 2.155 |
| box | 6* | 6.632 (6.601 to 6.981) | max 8.398 | 5.462 | 1.131 | 1.204 | 6/6 | met | 5.036 | +52% | 0.061 | 0.523 | 0.182 | 0.194 | 0.642 | 2.464 | 2.356 |
| category_axis | 41 | 6.739 (6.557 to 8.787) | 10.116 | 5.844 | 0.928 | 1.167 | 34/41 | met | 5.053 | +77% | 0.059 | 0.399 | 0.209 | 0.087 | 0.629 | 2.979 | 2.226 |
| colorbar | 5* | 8.547 (8.544 to 11.339) | max 11.499 | 7.121 | 1.96 | 1.301 | 3/5 | met | 6.822 | +45% | 0.068 | 0.677 | 0.837 | 0.31 | 0.937 | 3.51 | 2.743 |
| colorscale | 5* | 8.547 (8.544 to 11.339) | max 11.499 | 7.121 | 1.96 | 1.301 | 3/5 | met | 6.822 | +45% | 0.068 | 0.677 | 0.837 | 0.31 | 0.937 | 3.51 | 2.743 |
| date_axis | 28 | 7.574 (7.455 to 8.134) | 11.634 | 6.401 | 1.031 | 1.174 | 24/28 | met | 5.768 | +62% | 0.059 | 0.459 | 0.343 | 0.068 | 0.544 | 3.064 | 2.658 |
| fill | 7* | 7.708 (7.386 to 9.066) | max 32.866 | 6.705 | 0.988 | 1.166 | 6/7 | met | 5.866 | +69% | 0.067 | 0.467 | 0.379 | 0.077 | 0.627 | 3.466 | 2.474 |
| histogram | 15 | 6.274 (6.179 to 6.549) | 7.497 | 5.267 | 0.928 | 1.174 | 15/15 | met | 4.775 | +91% | 0.057 | 0.492 | 0.203 | 0.063 | 0.512 | 2.648 | 2.083 |
| legend_position | 9* | 7.789 (7.815 to 8.125) | max 8.484 | 6.57 | 1.437 | 1.222 | 9/9 | met | 6.218 | +46% | 0.066 | 0.447 | 0.551 | 0.172 | 0.867 | 3.12 | 2.615 |
| line_shape | 3* | 7.712 (7.291 to 8.0) | max 8.044 | 6.115 | 1.595 | 1.247 | 3/3 | n < 5, not judged | 6.118 | +41% | 0.062 | 0.532 | 0.699 | 0.058 | 0.51 | 3.12 | 2.403 |
| log_axis | 4* | 10.817 (10.547 to 11.541) | max 11.367 | 8.828 | 1.989 | 1.225 | 1/4 | n < 5, not judged | 8.781 | +21% | 0.078 | 0.42 | 1.067 | 0.271 | 1.038 | 4.616 | 3.175 |
| marker_style | 2* | 8.027 (7.833 to 8.106) | max 8.187 | 6.495 | 1.532 | 1.236 | 2/2 | n < 5, not judged | 6.264 | +61% | 0.066 | 0.455 | 0.565 | 0.225 | 0.868 | 2.961 | 2.666 |
| rich_text | 17 | 8.029 (7.636 to 8.33) | 11.499 | 6.777 | 1.322 | 1.194 | 13/17 | met | 6.273 | +63% | 0.061 | 0.487 | 0.387 | 0.108 | 0.945 | 3.077 | 2.6 |

### Synthetic rows (warm, ms)

Against the stored baseline: 0 failure(s) of 28 rows (more than 15% slower, or no longer native). Not in the baseline: 11 (histogram_1k, histogram_100k, histogram_dates_100k_M1, box_1k_all_points, violin_10k, colorscale_1k, colorscale_1k_colorbar, log_scatter_20_decades, limit_histogram_5000_bins, limit_histograms_50000_bins, limit_box_budget).

Not native: violin_10k (violin is D5 (should), not built; expected).

Each row: 11 renders in each of 5 fresh process(es), first render dropped; median of the process medians with their range.

| Figure | Median (range) | Change | PNG bytes | Tags | Floor | Native overhead | prepare | defaults | native_layout | svg_write | svg_parse | raster | png |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| control | 5.536 (5.174 to 5.707) | -26% | 10638 | - | 5.131 | 0.405 | 0.005 | 0.172 | 0.098 | 0.046 | 0.388 | 2.515 | 2.228 |
| markers_200 | 8.115 (7.723 to 12.351) | -17% | 22489 | - | 6.187 | 1.928 | 0.024 | 0.753 | 0.638 | 0.296 | 0.787 | 2.672 | 2.728 |
| markers_1000 | 18.913 (18.864 to 22.254) | -19% | 61605 | - | 11.697 | 7.216 | 0.09 | 2.972 | 2.644 | 1.153 | 2.308 | 4.614 | 4.775 |
| fill_1000 | 18.962 (18.238 to 23.718) | -5% | 19772 | fill | 15.118 | 3.844 | 0.041 | 1.412 | 1.956 | 0.082 | 0.601 | 11.72 | 2.797 |
| spline_1000 | 27.745 (27.577 to 39.696) | -4% | 25656 | line_shape | 19.606 | 8.139 | 0.042 | 1.405 | 6.562 | 0.098 | 0.672 | 15.45 | 3.484 |
| dates_1000 | 16.083 (15.499 to 22.82) | -5% | 20624 | date_axis | 11.866 | 4.217 | 0.084 | 1.669 | 1.966 | 0.073 | 0.621 | 8.428 | 2.817 |
| bars_20 | 6.532 (6.235 to 8.636) | -2% | 5153 | bar | 5.92 | 0.612 | 0.009 | 0.262 | 0.16 | 0.045 | 0.42 | 3.417 | 2.083 |
| bars_20_outline | 6.654 (6.63 to 7.952) | -7% | 6044 | bar | 6.017 | 0.637 | 0.009 | 0.24 | 0.18 | 0.045 | 0.399 | 3.612 | 2.006 |
| bars_100 | 10.111 (8.654 to 12.233) | +10% | 7540 | bar | 8.728 | 1.383 | 0.014 | 0.483 | 0.574 | 0.072 | 0.645 | 5.352 | 2.731 |
| bars_100_outline | 10.863 (10.625 to 11.76) | -5% | 11622 | bar | 9.493 | 1.37 | 0.015 | 0.457 | 0.611 | 0.056 | 0.57 | 6.694 | 2.229 |
| markers_1000_symbol_square | 15.663 (15.314 to 22.067) | -13% | 28069 | marker_style | 8.714 | 6.949 | 0.087 | 2.962 | 2.245 | 1.107 | 1.74 | 3.864 | 3.11 |
| markers_1000_symbol_star_open | 30.966 (30.522 to 43.302) | -12% | 147267 | marker_style | 16.393 | 14.573 | 0.092 | 3.024 | 9.633 | 1.262 | 2.43 | 6.683 | 7.28 |
| markers_1000_symbol_per_point | 20.026 (19.669 to 20.481) | -20% | 60286 | marker_style | 11.66 | 8.366 | 0.134 | 3.035 | 3.564 | 1.139 | 2.119 | 4.753 | 4.788 |
| markers_1000_color_per_point | 22.867 (21.8 to 23.716) | -20% | 96897 | marker_style | 13.059 | 9.808 | 0.133 | 3.562 | 3.609 | 1.644 | 2.587 | 4.892 | 5.58 |
| markers_1000_size_per_point | 33.073 (32.382 to 37.234) | -17% | 133609 | - | 24.482 | 8.591 | 0.126 | 3.072 | 3.742 | 1.221 | 2.92 | 14.438 | 7.124 |
| markers_1000_opacity_per_point | 25.313 (23.071 to 36.824) | -11% | 87644 | marker_style | 15.967 | 9.346 | 0.143 | 3.348 | 3.283 | 1.838 | 2.819 | 7.458 | 5.69 |
| markers_1000_outlined | 26.91 (25.803 to 27.649) | -19% | 134737 | - | 17.929 | 8.98 | 0.09 | 2.991 | 3.704 | 1.139 | 2.616 | 8.768 | 6.545 |
| histogram_1k | 7.854 (7.136 to 10.682) | not in baseline | 4459 | bar, histogram | 5.473 | 2.381 | 0.04 | 1.821 | 0.388 | 0.054 | 0.508 | 2.976 | 1.989 |
| histogram_100k | 32.272 (30.168 to 35.326) | not in baseline | 5682 | bar, histogram | 6.254 | 26.018 | 4.333 | 6.547 | 13.07 | 0.081 | 1.143 | 2.94 | 2.171 |
| histogram_dates_100k_M1 | 50.392 (49.204 to 55.445) | not in baseline | 6651 | date_axis, bar, histogram | 6.29 | 44.102 | 5.069 | 18.532 | 16.312 | 0.066 | 0.835 | 3.231 | 2.224 |
| box_1k_all_points | 12.514 (12.14 to 14.452) | not in baseline | 21537 | category_axis, box | 9.127 | 3.386 | 0.036 | 1.53 | 0.275 | 1.171 | 2.249 | 4.226 | 2.652 |
| violin_10k | not native (trace_type) | not in baseline |
| colorscale_1k | 20.746 (20.142 to 22.5) | not in baseline | 71081 | colorscale | 11.703 | 9.043 | 0.098 | 2.776 | 3.843 | 1.644 | 2.505 | 4.701 | 4.497 |
| colorscale_1k_colorbar | 20.922 (20.578 to 24.316) | not in baseline | 70055 | colorscale, colorbar | 11.836 | 9.087 | 0.097 | 2.766 | 4.02 | 1.629 | 2.569 | 4.821 | 4.446 |
| log_scatter_20_decades | 18.361 (17.636 to 20.483) | not in baseline | 62293 | log_axis | 12.044 | 6.317 | 0.105 | 1.659 | 2.768 | 1.167 | 2.357 | 4.752 | 4.935 |
| limit_histogram_5000_bins | 45.93 (43.602 to 47.478) | not in baseline | 5695 | bar, histogram | 15.303 | 30.627 | 0.445 | 1.938 | 24.742 | 0.787 | 7.482 | 5.624 | 2.197 |
| limit_histograms_50000_bins | 318.918 (310.996 to 321.264) | not in baseline | 7805 | bar, histogram | 121.87 | 197.048 | 0.473 | 2.158 | 157.437 | 8.188 | 77.138 | 42.376 | 2.356 |
| limit_box_budget | 165.125 (162.588 to 168.231) | not in baseline | 16091 | box | 64.764 | 100.361 | 0.689 | 3.107 | 87.697 | 4.652 | 36.602 | 25.535 | 2.627 |

### Whole realistic corpus, one batch process

Each row is run 3 times, each in a new process: the median rate with the range, the highest peak PSS (sampled, a close lower bound) and the 1-minute load average before each run.

| Route | Jobs | Figures | Native | Figures/s (median, range) | Peak PSS MB | Engine loads | Load |
|---|---|---|---|---|---|---|---|
| auto | 1 | 196/200 | 140/200 | 28.63 (28.27 to 29.16) | 38.0 | 1 | 0.89, 0.90, 0.91 |
| auto | 4 | 196/200 | 140/200 | 95.42 (88.8 to 101.05) | 120.7 | 4 | 1.00, 1.00, 1.32 |
| fallback | 1 | 196/200 | 0/200 | 12.26 (12.2 to 12.34) | 44.6 | 1 | 1.32, 1.25, 1.19 |
| fallback | 4 | 196/200 | 0/200 | 43.4 (41.61 to 43.94) | 119.7 | 4 | 1.14, 1.37, 1.66 |
