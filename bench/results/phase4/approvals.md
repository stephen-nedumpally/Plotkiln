## `auto` approvals by tag (phase 4, D6)

Approved: axis_range, bar, box, category_axis, colorbar, colorscale, date_axis, fill, histogram, legend_position, log_axis, marker_style, rich_text (colorbar, colorscale only jointly). Without the evidence set: axis_range, bar, box, category_axis, date_axis, fill, histogram, legend_position, rich_text. Rule: `docs/plan/phase-03.md`, Decisions 1, with `docs/plan/phase-04.md` D6 and the phase-4 build review (`bench/approve.py`). Every carrier must be compared with no difference and no native error, and no carrier's native picture may be further from the reference than the fallback's (0.1% and 1% limits, per figure). Evidence needs at least 10 sources whose fallback picture was compared with a reference picture and whose other tags are approved: twin-free sources (a proxy `tmpl_X` and mock `X` are one source, of the mocks) from at least 2 of mocks, proxy and realistic, plus at most 4 figures from the evidence set, which is never a corpus. Tags that come together are approved as a group: a group passes when each of its tags passes counting the figures whose other tags are approved or in the group. Fixtures never count.

`plotkiln info` auto_native_tags equals the approved set.

| Tag | Carriers | Compared, mismatched or failed | No reference / not comparable | Evidence figures (by corpus) | Twin-free sources (by corpus) | Twin- and duplicate-free (report only) | Evidence-set share | Within 0.1%: native / fallback | Within 1%: native / fallback | Decision | Without the set |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `axis_range` | 96 | 96, 0 | 0 / 0 | 66 (mocks 29, proxy 17, realistic 20) | 49 (mocks 29, realistic 20) | 46 | 0/49 (0 in the set) | 69/71 / 69/71 | 71/71 / 71/71 | approved | approved (45 sources) |
| `bar` | 228 | 228, 0 | 0 / 0 | 95 (evidence 10, mocks 28, realistic 57) | 85 (mocks 28, realistic 57) | 86 | 4/89 (10 in the set) | 94/97 / 94/97 | 97/97 / 97/97 | approved | approved (84 sources) |
| `bar_text` | 0 | 0, 0 | 0 / 0 | 0 (none) | 0 (none) | 0 | 0/0 (0 in the set) | 0/0 / 0/0 | 0/0 / 0/0 | not yet: no figure carries it natively (the gate refuses it); 0 evidence sources (0 twin-free, 0 from the evidence set; needs 10); 0 corpus (needs 2; the evidence set is not one) | not yet (0 sources) |
| `box` | 70 | 70, 0 | 0 / 0 | 23 (evidence 5, mocks 12, realistic 6) | 18 (mocks 12, realistic 6) | 22 | 4/22 (5 in the set) | 24/25 / 24/25 | 25/25 / 25/25 | approved | approved (17 sources) |
| `category_axis` | 196 | 196, 0 | 0 / 0 | 91 (evidence 10, mocks 27, proxy 13, realistic 41) | 69 (mocks 28, realistic 41) | 69 | 4/73 (10 in the set) | 85/93 / 85/93 | 93/93 / 93/93 | approved | approved (69 sources) |
| `colorbar` | 54 | 54, 0 | 0 / 0 | 20 (evidence 10, mocks 3, proxy 2, realistic 5) | 8 (mocks 3, realistic 5) | 12 | 4/12 (10 in the set) | 20/20 / 20/20 | 20/20 / 20/20 | approved jointly with colorscale | not yet (0 sources) |
| `colorscale` | 60 | 60, 0 | 0 / 0 | 22 (evidence 10, mocks 4, proxy 3, realistic 5) | 9 (mocks 4, realistic 5) | 13 | 4/13 (10 in the set) | 22/22 / 22/22 | 22/22 / 22/22 | approved jointly with colorbar | not yet (1 sources) |
| `date_axis` | 91 | 91, 0 | 0 / 0 | 33 (mocks 3, proxy 4, realistic 26) | 31 (mocks 3, proxy 2, realistic 26) | 31 | 0/31 (0 in the set) | 32/36 / 32/36 | 36/36 / 36/36 | approved | approved (31 sources) |
| `fill` | 58 | 58, 0 | 0 / 0 | 17 (mocks 5, proxy 5, realistic 7) | 12 (mocks 5, realistic 7) | 12 | 0/12 (0 in the set) | 20/21 / 20/21 | 21/21 / 21/21 | approved | approved (12 sources) |
| `histogram` | 103 | 103, 0 | 0 / 0 | 31 (evidence 5, mocks 11, realistic 15) | 26 (mocks 11, realistic 15) | 29 | 4/30 (5 in the set) | 30/31 / 30/31 | 31/31 / 31/31 | approved | approved (26 sources) |
| `legend_position` | 87 | 87, 0 | 0 / 0 | 46 (mocks 21, proxy 17, realistic 8) | 29 (mocks 21, realistic 8) | 25 | 0/29 (0 in the set) | 50/50 / 50/50 | 50/50 / 50/50 | approved | approved (29 sources) |
| `line_shape` | 18 | 18, 0 | 0 / 0 | 12 (evidence 5, mocks 2, proxy 2, realistic 3) | 5 (mocks 2, realistic 3) | 9 | 4/9 (5 in the set) | 12/12 / 12/12 | 12/12 / 12/12 | not yet: 9 evidence sources (5 twin-free, 4 from the evidence set; needs 10) | not yet (5 sources) |
| `log_axis` | 58 | 58, 0 | 0 / 0 | 14 (evidence 5, mocks 3, proxy 2, realistic 4) | 7 (mocks 3, realistic 4) | 11 | 4/11 (5 in the set) | 13/14 / 13/14 | 14/14 / 14/14 | approved | not yet (7 sources) |
| `margin_title` | 60 | 60, 0 | 0 / 0 | 20 (mocks 12, proxy 8) | 12 (mocks 12) | 7 | 0/12 (0 in the set) | 19/20 / 19/20 | 20/20 / 20/20 | not yet: 1 corpus (needs 2; the evidence set is not one) | not yet (12 sources) |
| `marker_style` | 24 | 24, 0 | 0 / 0 | 17 (evidence 5, mocks 4, proxy 6, realistic 2) | 9 (mocks 4, proxy 3, realistic 2) | 13 | 4/13 (5 in the set) | 15/17 / 15/17 | 17/17 / 17/17 | approved | not yet (8 sources) |
| `rich_text` | 58 | 58, 0 | 0 / 0 | 29 (mocks 6, proxy 6, realistic 17) | 23 (mocks 6, realistic 17) | 23 | 0/23 (0 in the set) | 31/37 / 31/37 | 37/37 / 37/37 | approved | approved (20 sources) |
| `violin` | 0 | 0, 0 | 0 / 0 | 0 (none) | 0 (none) | 0 | 0/0 (0 in the set) | 0/0 / 0/0 | 0/0 / 0/0 | not yet: no figure carries it natively (the gate refuses it); 0 evidence sources (0 twin-free, 0 from the evidence set; needs 10); 0 corpus (needs 2; the evidence set is not one) | not yet (0 sources) |

Evidence-set share: evidence-set figures counted / sources counted (twin-free plus evidence set, the set capped at 4). "Without the set" is the same rule with the evidence set left out of the evidence. The pixel columns count every carrier whose fallback picture was compared with its reference, whatever its other tags. "Twin- and duplicate-free" is the sources counted (twin-free plus at most 4 evidence-set figures) with figures whose `data` is identical also joined (an evidence-set figure and a corpus figure, or two mocks); it is reported and does not gate (decision recorded in the phase-4 build review, B6).

### Carriers by trace type

Each cell: carriers (of them, evidence). A figure with several trace types is in each column.

| Tag | bar | box | histogram | scatter |
|---|---|---|---|---|
| `axis_range` | 19 (17) | 6 (4) | 2 (2) | 76 (49) |
| `bar` | 127 (64) | 3 (2) | 103 (31) | 16 (6) |
| `bar_text` |  |  |  |  |
| `box` | 3 (2) | 70 (23) |  | 5 (3) |
| `category_axis` | 78 (44) | 59 (19) | 7 (2) | 58 (28) |
| `colorbar` | 10 (6) |  | 2 (0) | 43 (14) |
| `colorscale` | 10 (6) |  | 3 (0) | 48 (16) |
| `date_axis` | 8 (3) | 2 (0) | 11 (1) | 70 (29) |
| `fill` |  |  |  | 58 (17) |
| `histogram` | 2 (0) |  | 103 (31) | 1 (0) |
| `legend_position` | 7 (5) | 1 (1) | 1 (1) | 83 (44) |
| `line_shape` |  |  |  | 18 (12) |
| `log_axis` | 5 (0) | 3 (1) | 2 (0) | 49 (13) |
| `margin_title` | 6 (2) | 2 (2) | 1 (0) | 53 (17) |
| `marker_style` |  | 1 (0) |  | 23 (17) |
| `rich_text` | 6 (5) | 3 (1) | 6 (4) | 45 (20) |
| `violin` |  |  |  |  |

### Evidence set, every figure

Each figure is a carrier of its intended tag (`bench/corpus/evidence/README.md`); none is dropped. Each file is checked against its sha256 in `bench/corpus/evidence.json`. "Counted" means it counted as evidence for that tag.

| Figure | Intended tag | Route outcome | Counted |
|---|---|---|---|
| bar_text_1_election | `bar_text` | refused: bar_feature (data[0].texttemplate) | no |
| bar_text_2_experiment | `bar_text` | refused: bar_feature (data[0].texttemplate) | no |
| bar_text_3_iris | `bar_text` | refused: bar_feature (data[0].texttemplate) | no |
| bar_text_4_medals_long | `bar_text` | refused: bar_feature (data[0].texttemplate) | no |
| bar_text_5_medals_wide | `bar_text` | refused: bar_feature (data[0].texttemplate) | no |
| box_1_election | `box` | native (category_axis, box); compared, no difference | yes |
| box_2_experiment | `box` | native (category_axis, box); compared, no difference | yes |
| box_3_iris | `box` | native (category_axis, box); compared, no difference | yes |
| box_4_medals_long | `box` | native (category_axis, box); compared, no difference | yes |
| box_5_medals_wide | `box` | native (category_axis, box); compared, no difference | yes |
| colorbar_1_election | `colorbar` | native (category_axis, bar, colorscale, colorbar); compared, no difference | yes |
| colorbar_2_experiment | `colorbar` | native (category_axis, bar, colorscale, colorbar); compared, no difference | yes |
| colorbar_3_iris | `colorbar` | native (category_axis, bar, colorscale, colorbar); compared, no difference | yes |
| colorbar_4_medals_wide | `colorbar` | native (category_axis, bar, colorscale, colorbar); compared, no difference | yes |
| colorbar_5_tips | `colorbar` | native (category_axis, bar, colorscale, colorbar); compared, no difference | yes |
| colorscale_1_carshare | `colorscale` | native (colorscale, colorbar); compared, no difference | yes |
| colorscale_2_election | `colorscale` | native (colorscale, colorbar); compared, no difference | yes |
| colorscale_3_experiment | `colorscale` | native (colorscale, colorbar); compared, no difference | yes |
| colorscale_4_iris | `colorscale` | native (colorscale, colorbar); compared, no difference | yes |
| colorscale_5_medals_wide | `colorscale` | native (colorscale, colorbar); compared, no difference | yes |
| histogram_1_carshare | `histogram` | native (bar, histogram); compared, no difference | yes |
| histogram_2_election | `histogram` | native (bar, histogram); compared, no difference | yes |
| histogram_3_experiment | `histogram` | native (bar, histogram); compared, no difference | yes |
| histogram_4_iris | `histogram` | native (bar, histogram); compared, no difference | yes |
| histogram_5_medals_long | `histogram` | native (bar, histogram); compared, no difference | yes |
| line_shape_1_carshare | `line_shape` | native (line_shape); compared, no difference | yes |
| line_shape_2_election | `line_shape` | native (line_shape); compared, no difference | yes |
| line_shape_3_experiment | `line_shape` | native (line_shape); compared, no difference | yes |
| line_shape_4_iris | `line_shape` | native (line_shape); compared, no difference | yes |
| line_shape_5_medals_wide | `line_shape` | native (line_shape); compared, no difference | yes |
| log_axis_1_carshare | `log_axis` | native (log_axis); compared, no difference | yes |
| log_axis_2_election | `log_axis` | native (log_axis); compared, no difference | yes |
| log_axis_3_experiment | `log_axis` | native (log_axis); compared, no difference | yes |
| log_axis_4_iris | `log_axis` | native (log_axis); compared, no difference | yes |
| log_axis_5_medals_wide | `log_axis` | native (log_axis); compared, no difference | yes |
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
| `rich_text` | 26 | 1523 | 27 | 0 | 1.00 |
| `legend_position` | 27 | 1663 | 29 | 0 | 1.02 |

### Per corpus

| | Figures | Gate-eligible | Approved for `auto` | `auto` drew natively |
|---|---|---|---|---|
| evidence | 45 | 35/45 | 30/45 | 30/45 |
| fixtures | 480 | 479/480 | 433/480 | not run |
| mocks | 1311 | 120/1311 | 106/1311 | 106/1311 |
| proxy | 224 | 113/224 | 103/224 | 103/224 |
| realistic | 200 | 143/200 | 140/200 | 140/200 |

### Per call type

| | Figures | Gate-eligible | Approved for `auto` | `auto` drew natively |
|---|---|---|---|---|
| evidence/evidence | 45 | 35/45 | 30/45 | 30/45 |
| fixtures/fixtures | 480 | 479/480 | 433/480 | not run |
| mocks/mocks | 1311 | 120/1311 | 106/1311 | 106/1311 |
| proxy/px | 36 | 36/36 | 36/36 | 36/36 |
| proxy/tmpl | 188 | 77/188 | 67/188 | 67/188 |
| realistic/go | 39 | 32/39 | 32/39 | 32/39 |
| realistic/px | 157 | 111/157 | 108/157 | 108/157 |
| realistic/subplots | 4 | 0/4 | 0/4 | 0/4 |

### Per tag

Per tag counts only figures that passed the gate; a figure with several tags is in each of their rows, and `(base)` is the phase-2 base, with no tags. The `auto` column counts every `auto` line with tags (drawn natively, held back for an unapproved tag, or given up after the gate).

| | Figures | Gate-eligible | Approved for `auto` | `auto` drew natively |
|---|---|---|---|---|
| (base) | 135 | 135/135 | 135/135 | 90/90 |
| axis_range | 96 | 96/96 | 91/96 | 66/71 |
| bar | 228 | 228/228 | 221/228 | 95/97 |
| box | 70 | 70/70 | 68/70 | 23/25 |
| category_axis | 196 | 196/196 | 191/196 | 91/93 |
| colorbar | 54 | 54/54 | 50/54 | 20/20 |
| colorscale | 60 | 60/60 | 56/60 | 22/22 |
| date_axis | 91 | 91/91 | 86/91 | 33/36 |
| fill | 58 | 58/58 | 51/58 | 17/21 |
| histogram | 103 | 103/103 | 102/103 | 31/31 |
| legend_position | 87 | 87/87 | 81/87 | 46/50 |
| line_shape | 18 | 18/18 | 0/18 | 0/12 |
| log_axis | 58 | 58/58 | 56/58 | 14/14 |
| margin_title | 60 | 60/60 | 0/60 | 0/20 |
| marker_style | 24 | 24/24 | 24/24 | 17/17 |
| rich_text | 58 | 58/58 | 45/58 | 29/37 |

