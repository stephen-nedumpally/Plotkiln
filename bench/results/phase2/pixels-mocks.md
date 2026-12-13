## Native pixels against the fallback

Figures: 1311. Rendered natively: 16/1311. Pixel-identical: 16/16; within 1%: 16/16. Errors: 0. pixelmatch threshold 0.0.

| Gate reason | Figures |
|---|---|
| trace_type | 555 |
| unsupported_by_both_routes | 348 |
| trace_feature | 86 |
| axis_type | 66 |
| rich_text | 64 |
| subplot | 52 |
| font_feature | 35 |
| legend_layout | 20 |
| margin_option | 18 |
| axis_range_explicit | 18 |
| layout_component | 12 |
| automargin_would_push | 7 |
| axis_position | 5 |
| scattermode | 3 |
| axis_extra | 2 |
| tick_label_style | 2 |
| no_visible_data | 1 |
| axis_domain | 1 |

### Against upstream baselines (pixelmatch 0.4): 16/16 rendered figures have one

Native further from the baseline than the fallback by more than 0.1% of pixels: 0/16.

| Figure | Native vs baseline | Fallback vs baseline |
|---|---|---|
| mocks/axes-ticks.json | 0.0009 | 0.0009 |
| mocks/styling_names.json | 0.0007 | 0.0007 |
| mocks/line_scatter_regular_side.json | 0.0004 | 0.0004 |
| mocks/line_scatter.json | 0.0004 | 0.0004 |
| mocks/show_legend.json | 0.0003 | 0.0003 |
| mocks/bubble_nonnumeric-sizes.json | 0.0003 | 0.0003 |
| mocks/basic_line.json | 0.0003 | 0.0003 |
| mocks/axes_booleans.json | 0.0002 | 0.0002 |
| mocks/tick_prefix_suffix_exponent.json | 0.0001 | 0.0001 |
| mocks/line_style.json | 0.0001 | 0.0001 |
| mocks/axes_range_mode.json | 0.0000 | 0.0000 |
| mocks/global_font.json | 0.0000 | 0.0000 |
| mocks/axislabel_separatethousands.json | 0.0000 | 0.0000 |
| mocks/axes_reversed.json | 0.0000 | 0.0000 |
| mocks/legend_labels.json | 0.0000 | 0.0000 |
| mocks/axes_line_noticklabels.json | 0.0000 | 0.0000 |

