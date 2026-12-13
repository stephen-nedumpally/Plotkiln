## `auto` approvals by tag (phase 3, D11)

Approved: axis_range, bar, category_axis, date_axis, fill, legend_position, rich_text. Rule: `docs/plan/phase-03.md`, Decisions 1. Every carrier must be compared with no difference and no native error. Evidence needs at least 10 figures with a reference picture from at least 2 corpora, whose other tags are approved; fixtures never count.

| Tag | Carriers | Compared, mismatched or failed | No reference picture | Evidence (by corpus) | Within 0.1%: native / fallback | Within 1%: native / fallback | Decision |
|---|---|---|---|---|---|---|---|
| `axis_range` | 79 | 79, 0 | 15 | 39 (mocks 20, realistic 19) | 38/39 / 38/39 | 39/39 / 39/39 | approved |
| `bar` | 99 | 99, 0 | 0 | 56 (mocks 15, realistic 41) | 54/56 / 54/56 | 56/56 / 56/56 | approved |
| `category_axis` | 116 | 116, 0 | 13 | 52 (mocks 19, realistic 33) | 49/52 / 49/52 | 52/52 / 52/52 | approved |
| `date_axis` | 75 | 75, 0 | 4 | 28 (mocks 2, realistic 26) | 26/28 / 26/28 | 28/28 / 28/28 | approved |
| `fill` | 51 | 51, 0 | 6 | 12 (mocks 5, realistic 7) | 12/12 / 12/12 | 12/12 / 12/12 | approved |
| `legend_position` | 80 | 80, 0 | 17 | 27 (mocks 20, realistic 7) | 27/27 / 27/27 | 27/27 / 27/27 | approved |
| `line_shape` | 13 | 13, 0 | 2 | 5 (mocks 2, realistic 3) | 5/5 / 5/5 | 5/5 / 5/5 | not yet: 5 evidence figures (needs 10) |
| `marker_style` | 17 | 17, 0 | 6 | 5 (mocks 3, realistic 2) | 4/5 / 4/5 | 5/5 / 5/5 | not yet: 5 evidence figures (needs 10) |
| `rich_text` | 31 | 31, 0 | 5 | 15 (mocks 5, realistic 10) | 12/15 / 12/15 | 15/15 / 15/15 | approved |

Text against Chrome (Kaleido SVG, realistic corpus), for tags that move text:

| Tag | Figures | Anchors | Over 0.5 px | Over 2 px | Largest px |
|---|---|---|---|---|---|
| `rich_text` | 10 | 508 | 15 | 0 | 1.00 |
| `legend_position` | 8 | 476 | 6 | 0 | 1.00 |

### Per corpus

| | Figures | Gate-eligible | Approved for `auto` | `auto` drew natively |
|---|---|---|---|---|
| fixtures | 250 | 249/250 | 237/250 | not run |
| mocks | 1311 | 79/1311 | 74/1311 | 74/1311 |
| proxy | 224 | 100/224 | 92/224 | 92/224 |
| realistic | 200 | 113/200 | 108/200 | 108/200 |

### Per call type

| | Figures | Gate-eligible | Approved for `auto` | `auto` drew natively |
|---|---|---|---|---|
| fixtures/fixtures | 250 | 249/250 | 237/250 | not run |
| mocks/mocks | 1311 | 79/1311 | 74/1311 | 74/1311 |
| proxy/px | 36 | 36/36 | 33/36 | 33/36 |
| proxy/tmpl | 188 | 64/188 | 59/188 | 59/188 |
| realistic/go | 39 | 26/39 | 26/39 | 26/39 |
| realistic/px | 157 | 87/157 | 82/157 | 82/157 |
| realistic/subplots | 4 | 0/4 | 0/4 | 0/4 |

### Per tag

Per tag counts only figures that passed the gate; a figure with several tags is in each of their rows, and `(base)` is the phase-2 base, with no tags.

| | Figures | Gate-eligible | Approved for `auto` | `auto` drew natively |
|---|---|---|---|---|
| (base) | 135 | 135/135 | 135/135 | 90/90 |
| axis_range | 79 | 79/79 | 77/79 | 53/55 |
| bar | 99 | 99/99 | 99/99 | 56/56 |
| category_axis | 116 | 116/116 | 116/116 | 65/65 |
| date_axis | 75 | 75/75 | 73/75 | 32/34 |
| fill | 51 | 51/51 | 46/51 | 17/19 |
| legend_position | 80 | 80/80 | 78/80 | 44/45 |
| line_shape | 13 | 13/13 | 0/13 | 0/7 |
| marker_style | 17 | 17/17 | 0/17 | 0/11 |
| rich_text | 31 | 31/31 | 31/31 | 20/20 |

