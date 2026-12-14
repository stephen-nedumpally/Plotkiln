## `auto` approvals by tag (phase 4, D6)

Approved: axis_range, bar, category_axis, date_axis, fill, legend_position, marker_style, rich_text. Without the evidence set: axis_range, bar, category_axis, date_axis, fill, legend_position, rich_text. Rule: `docs/plan/phase-03.md`, Decisions 1, with `docs/plan/phase-04.md` D6. Every carrier must be compared with no difference and no native error. Evidence needs at least 10 sources with a reference picture, whose other tags are approved: twin-free sources (a proxy `tmpl_X` and mock `X` are one source, of the mocks) from at least 2 of mocks, proxy and realistic, plus at most 4 figures from the evidence set, which is never a corpus. Fixtures never count.

| Tag | Carriers | Compared, mismatched or failed | No reference picture | Evidence figures (by corpus) | Twin-free sources (by corpus) | Evidence-set share | Within 0.1%: native / fallback | Within 1%: native / fallback | Decision | Without the set |
|---|---|---|---|---|---|---|---|---|---|---|
| `axis_range` | 79 | 79, 0 | 0 | 55 (mocks 21, proxy 15, realistic 19) | 40 (mocks 21, realistic 19) | 0/40 (0 in the set) | 54/55 / 54/55 | 55/55 / 55/55 | approved | approved (39 sources) |
| `bar` | 99 | 99, 0 | 0 | 56 (mocks 15, realistic 41) | 56 (mocks 15, realistic 41) | 0/56 (0 in the set) | 54/56 / 54/56 | 56/56 / 56/56 | approved | approved (56 sources) |
| `bar_text` | 0 | 0, 0 | 0 | 0 (none) | 0 (none) | 0/0 (0 in the set) | 0/0 / 0/0 | 0/0 / 0/0 | not yet: no figure carries it natively (the gate refuses it); 0 evidence sources (0 twin-free, 0 from the evidence set; needs 10); 0 corpus (needs 2; the evidence set is not one) | not yet (0 sources) |
| `box` | 0 | 0, 0 | 0 | 0 (none) | 0 (none) | 0/0 (0 in the set) | 0/0 / 0/0 | 0/0 / 0/0 | not yet: no figure carries it natively (the gate refuses it); 0 evidence sources (0 twin-free, 0 from the evidence set; needs 10); 0 corpus (needs 2; the evidence set is not one) | not yet (0 sources) |
| `category_axis` | 116 | 116, 0 | 0 | 65 (mocks 19, proxy 13, realistic 33) | 53 (mocks 20, realistic 33) | 0/53 (0 in the set) | 58/65 / 58/65 | 65/65 / 65/65 | approved | approved (53 sources) |
| `colorbar` | 0 | 0, 0 | 0 | 0 (none) | 0 (none) | 0/0 (0 in the set) | 0/0 / 0/0 | 0/0 / 0/0 | not yet: no figure carries it natively (the gate refuses it); 0 evidence sources (0 twin-free, 0 from the evidence set; needs 10); 0 corpus (needs 2; the evidence set is not one) | not yet (0 sources) |
| `colorscale` | 0 | 0, 0 | 0 | 0 (none) | 0 (none) | 0/0 (0 in the set) | 0/0 / 0/0 | 0/0 / 0/0 | not yet: no figure carries it natively (the gate refuses it); 0 evidence sources (0 twin-free, 0 from the evidence set; needs 10); 0 corpus (needs 2; the evidence set is not one) | not yet (0 sources) |
| `date_axis` | 75 | 75, 0 | 0 | 32 (mocks 2, proxy 4, realistic 26) | 30 (mocks 2, proxy 2, realistic 26) | 0/30 (0 in the set) | 28/32 / 28/32 | 32/32 / 32/32 | approved | approved (30 sources) |
| `fill` | 51 | 51, 0 | 0 | 17 (mocks 5, proxy 5, realistic 7) | 12 (mocks 5, realistic 7) | 0/12 (0 in the set) | 16/17 / 16/17 | 17/17 / 17/17 | approved | approved (12 sources) |
| `histogram` | 0 | 0, 0 | 0 | 0 (none) | 0 (none) | 0/0 (0 in the set) | 0/0 / 0/0 | 0/0 / 0/0 | not yet: no figure carries it natively (the gate refuses it); 0 evidence sources (0 twin-free, 0 from the evidence set; needs 10); 0 corpus (needs 2; the evidence set is not one) | not yet (0 sources) |
| `legend_position` | 80 | 80, 0 | 0 | 44 (mocks 20, proxy 17, realistic 7) | 27 (mocks 20, realistic 7) | 0/27 (0 in the set) | 44/44 / 44/44 | 44/44 / 44/44 | approved | approved (27 sources) |
| `line_shape` | 18 | 18, 0 | 0 | 12 (evidence 5, mocks 2, proxy 2, realistic 3) | 5 (mocks 2, realistic 3) | 4/9 (5 in the set) | 12/12 / 12/12 | 12/12 / 12/12 | not yet: 9 evidence sources (5 twin-free, 4 from the evidence set; needs 10) | not yet (5 sources) |
| `log_axis` | 0 | 0, 0 | 0 | 0 (none) | 0 (none) | 0/0 (0 in the set) | 0/0 / 0/0 | 0/0 / 0/0 | not yet: no figure carries it natively (the gate refuses it); 0 evidence sources (0 twin-free, 0 from the evidence set; needs 10); 0 corpus (needs 2; the evidence set is not one) | not yet (0 sources) |
| `marker_style` | 22 | 22, 0 | 0 | 16 (evidence 5, mocks 3, proxy 6, realistic 2) | 8 (mocks 3, proxy 3, realistic 2) | 4/12 (5 in the set) | 14/16 / 14/16 | 16/16 / 16/16 | approved | not yet (8 sources) |
| `rich_text` | 31 | 31, 0 | 0 | 20 (mocks 5, proxy 5, realistic 10) | 15 (mocks 5, realistic 10) | 0/15 (0 in the set) | 15/20 / 15/20 | 20/20 / 20/20 | approved | approved (15 sources) |
| `violin` | 0 | 0, 0 | 0 | 0 (none) | 0 (none) | 0/0 (0 in the set) | 0/0 / 0/0 | 0/0 / 0/0 | not yet: no figure carries it natively (the gate refuses it); 0 evidence sources (0 twin-free, 0 from the evidence set; needs 10); 0 corpus (needs 2; the evidence set is not one) | not yet (0 sources) |

Evidence-set share: evidence-set figures counted / sources counted (twin-free plus evidence set, the set capped at 4). "Without the set" is the same rule with the evidence set left out of the evidence.

### Evidence set, every figure

Each figure is a carrier of its intended tag (`bench/corpus/evidence/README.md`); none is dropped. "Counted" means it counted as evidence for that tag.

| Figure | Intended tag | Route outcome | Counted |
|---|---|---|---|
| bar_text_1_election | `bar_text` | refused: bar_feature (data[0].texttemplate) | no |
| bar_text_2_experiment | `bar_text` | refused: bar_feature (data[0].texttemplate) | no |
| bar_text_3_iris | `bar_text` | refused: bar_feature (data[0].texttemplate) | no |
| bar_text_4_medals_long | `bar_text` | refused: bar_feature (data[0].texttemplate) | no |
| bar_text_5_medals_wide | `bar_text` | refused: bar_feature (data[0].texttemplate) | no |
| box_1_election | `box` | refused: trace_type (data[0].type) | no |
| box_2_experiment | `box` | refused: trace_type (data[0].type) | no |
| box_3_iris | `box` | refused: trace_type (data[0].type) | no |
| box_4_medals_long | `box` | refused: trace_type (data[0].type) | no |
| box_5_medals_wide | `box` | refused: trace_type (data[0].type) | no |
| colorbar_1_election | `colorbar` | refused: bar_feature (data[0].marker.color) | no |
| colorbar_2_experiment | `colorbar` | refused: bar_feature (data[0].marker.color) | no |
| colorbar_3_iris | `colorbar` | refused: bar_feature (data[0].marker.color) | no |
| colorbar_4_medals_wide | `colorbar` | refused: bar_feature (data[0].marker.color) | no |
| colorbar_5_tips | `colorbar` | refused: bar_feature (data[0].marker.color) | no |
| colorscale_1_carshare | `colorscale` | refused: trace_feature (data[0].marker.color) | no |
| colorscale_2_election | `colorscale` | refused: trace_feature (data[0].marker.color) | no |
| colorscale_3_experiment | `colorscale` | refused: trace_feature (data[0].marker.color) | no |
| colorscale_4_iris | `colorscale` | refused: trace_feature (data[0].marker.color) | no |
| colorscale_5_medals_wide | `colorscale` | refused: trace_feature (data[0].marker.color) | no |
| histogram_1_carshare | `histogram` | refused: trace_type (data[0].type) | no |
| histogram_2_election | `histogram` | refused: trace_type (data[0].type) | no |
| histogram_3_experiment | `histogram` | refused: trace_type (data[0].type) | no |
| histogram_4_iris | `histogram` | refused: trace_type (data[0].type) | no |
| histogram_5_medals_long | `histogram` | refused: trace_type (data[0].type) | no |
| line_shape_1_carshare | `line_shape` | native (line_shape); compared, no difference | yes |
| line_shape_2_election | `line_shape` | native (line_shape); compared, no difference | yes |
| line_shape_3_experiment | `line_shape` | native (line_shape); compared, no difference | yes |
| line_shape_4_iris | `line_shape` | native (line_shape); compared, no difference | yes |
| line_shape_5_medals_wide | `line_shape` | native (line_shape); compared, no difference | yes |
| log_axis_1_carshare | `log_axis` | refused: axis_type (layout.yaxis.type=log) | no |
| log_axis_2_election | `log_axis` | refused: axis_type (layout.yaxis.type=log) | no |
| log_axis_3_experiment | `log_axis` | refused: axis_type (layout.yaxis.type=log) | no |
| log_axis_4_iris | `log_axis` | refused: axis_type (layout.yaxis.type=log) | no |
| log_axis_5_medals_wide | `log_axis` | refused: axis_type (layout.yaxis.type=log) | no |
| marker_style_1_election | `marker_style` | native (marker_style); compared, no difference | yes |
| marker_style_2_experiment | `marker_style` | native (marker_style); compared, no difference | yes |
| marker_style_3_iris | `marker_style` | native (marker_style); compared, no difference | yes |
| marker_style_4_medals_wide | `marker_style` | native (marker_style); compared, no difference | yes |
| marker_style_5_tips | `marker_style` | native (marker_style); compared, no difference | yes |
| violin_1_election | `violin` | refused: trace_type (data[0].type) | no |
| violin_2_experiment | `violin` | refused: trace_type (data[0].type) | no |
| violin_3_iris | `violin` | refused: trace_type (data[0].type) | no |
| violin_4_medals_long | `violin` | refused: trace_type (data[0].type) | no |
| violin_5_medals_wide | `violin` | refused: trace_type (data[0].type) | no |

Text against Chrome (Kaleido SVG, every corpus with Kaleido references), for tags that move text:

| Tag | Figures | Anchors | Over 0.5 px | Over 2 px | Largest px |
|---|---|---|---|---|---|
| `rich_text` | 15 | 690 | 27 | 0 | 1.00 |
| `legend_position` | 25 | 1228 | 29 | 0 | 1.02 |

### Per corpus

| | Figures | Gate-eligible | Approved for `auto` | `auto` drew natively |
|---|---|---|---|---|
| evidence | 45 | 10/45 | 5/45 | 0/45 |
| fixtures | 250 | 249/250 | 243/250 | not run |
| mocks | 1311 | 79/1311 | 77/1311 | 74/1311 |
| proxy | 224 | 100/224 | 98/224 | 92/224 |
| realistic | 200 | 113/200 | 110/200 | 108/200 |

### Per call type

| | Figures | Gate-eligible | Approved for `auto` | `auto` drew natively |
|---|---|---|---|---|
| evidence/evidence | 45 | 10/45 | 5/45 | 0/45 |
| fixtures/fixtures | 250 | 249/250 | 243/250 | not run |
| mocks/mocks | 1311 | 79/1311 | 77/1311 | 74/1311 |
| proxy/px | 36 | 36/36 | 36/36 | 33/36 |
| proxy/tmpl | 188 | 64/188 | 62/188 | 59/188 |
| realistic/go | 39 | 26/39 | 26/39 | 26/39 |
| realistic/px | 157 | 87/157 | 84/157 | 82/157 |
| realistic/subplots | 4 | 0/4 | 0/4 | 0/4 |

### Per tag

Per tag counts only figures that passed the gate; a figure with several tags is in each of their rows, and `(base)` is the phase-2 base, with no tags.

| | Figures | Gate-eligible | Approved for `auto` | `auto` drew natively |
|---|---|---|---|---|
| (base) | 135 | 135/135 | 135/135 | 90/90 |
| axis_range | 79 | 79/79 | 79/79 | 53/55 |
| bar | 99 | 99/99 | 99/99 | 56/56 |
| category_axis | 116 | 116/116 | 116/116 | 65/65 |
| date_axis | 75 | 75/75 | 73/75 | 32/34 |
| fill | 51 | 51/51 | 47/51 | 17/19 |
| legend_position | 80 | 80/80 | 79/80 | 44/45 |
| line_shape | 18 | 18/18 | 0/18 | 0/12 |
| marker_style | 22 | 22/22 | 22/22 | 0/16 |
| rich_text | 31 | 31/31 | 31/31 | 20/20 |

