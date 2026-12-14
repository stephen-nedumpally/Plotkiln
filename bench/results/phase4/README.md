# Phase 4 results

Filled in as the deliverables of `docs/plan/phase-04.md` land; D12 adds the
benchmark run itself.

## D6: evidence (measured 2026-12-14, on commit 8b18481)

What changed:

- **Proxy references.** Kaleido (1.5.2, Chrome) PNG and SVG for all 224
  proxy figures, made with the pinned plotly.js build by
  `bench/kaleido_worker.py refs` into `bench/corpus/proxy_refs/` (not
  committed; hashes in `bench/corpus/proxy_refs.json`; command in
  `bench/corpus/proxy/README.md`). None failed. `collect_approvals.sh` now
  passes them to `native_pixels.py` and `native_diff.py --kaleido`, so proxy
  figures count as evidence.
- **Twin rule** (`bench/approve.py`, review finding S1). A proxy `tmpl_X` is
  mock `X` with plotly.py's template, so the two are one source and that
  source belongs to the mocks; `px_` proxy figures and realistic figures are
  sources of their own. The 10-figure count and the two-corpus count are
  taken over sources ("twin-free").
- **Evidence set** (S2, S11). `bench/corpus/make_realistic.py --set evidence`
  writes 45 figures to `bench/corpus/evidence/`, 5 for each of
  `marker_style`, `line_shape`, `log_axis`, `colorscale`, `colorbar`, `box`,
  `histogram`, `violin` and `bar_text`: one plotly express call each over a
  dataset bundled with plotly.py, chosen by the rule in
  `bench/corpus/evidence/README.md` (the first five bundled datasets of at
  most 1000 rows, alphabetically, that have the columns the call needs).
  File hashes are in `bench/corpus/evidence.json`; `--set evidence --check`
  fails if a regenerated figure differs. Kaleido references are in
  `bench/corpus/evidence_refs/` (not committed; hashes in
  `bench/corpus/evidence_refs.json`; none failed). The set is never one of
  the two corpora, and at most 4 of a tag's 10 evidence sources come from
  it. Every set figure is listed in `approvals.md` with its route outcome.
- **Tests** for the rule: `python3 bench/test_approve.py` (16 tests; each of
  the twin rule, the cap, the two-corpus rule and the not-compared rule was
  checked to make tests fail when removed).
- `collect_approvals.sh` takes an output directory (default
  `bench/results/phase4`, so phase 3's approvals stay as they were) and
  `PLOTKILN_BIN`; it copies the binary into the work dir so one build serves
  the whole run. `native_pixels.py` gained `--binary`.

Command (about 9 minutes on 4 CPUs, 2026-12-14):

```sh
PLOTLY_JS=/home/claude/plotly/plotly.js bench/collect_approvals.sh /tmp/approvals4
```

Result (`approvals.md`, `approvals.json`): every native figure in every
set still matches plotly.js at every anchor and is pixel-identical to the
fallback (mocks 79/79, proxy 100/100, realistic 113/113, evidence 10/10).

| Tag | Approved | Evidence figures | Twin-free sources | Evidence-set share | Approved without the set |
|---|---|---|---|---|---|
| `axis_range` | yes | 55 | 40 | 0/40 | yes |
| `bar` | yes | 56 | 56 | 0/56 | yes |
| `category_axis` | yes | 65 | 53 | 0/53 | yes |
| `date_axis` | yes | 32 | 30 | 0/30 | yes |
| `fill` | yes | 17 | 12 | 0/12 | yes |
| `legend_position` | yes | 44 | 27 | 0/27 | yes |
| `rich_text` | yes | 20 | 15 | 0/15 | yes |
| `marker_style` | **yes (new)** | 16 | 8 | 4/12 | no |
| `line_shape` | no | 12 | 5 | 4/9 | no |
| `log_axis` | no | 0 | 0 | 0/0 | no |
| `colorscale` | no | 0 | 0 | 0/0 | no |
| `colorbar` | no | 0 | 0 | 0/0 | no |
| `box` | no | 0 | 0 | 0/0 | no |
| `histogram` | no | 0 | 0 | 0/0 | no |
| `violin` | no | 0 | 0 | 0/0 | no |
| `bar_text` | no | 0 | 0 | 0/0 | no |

Evidence figures counts every qualifying figure (both twins, every set
figure); the share is set figures counted over sources counted.

- `marker_style` is approved: 8 twin-free sources (mocks 3, proxy `px_` 3,
  realistic 2) plus 4 of its 5 evidence-set figures make 12, from three
  corpora. It rests on the evidence set: without it, 8 sources. Phase 3
  had 5 evidence figures.
- `line_shape` is one source short: 5 twin-free (mocks 2, realistic 3; its 2
  proxy figures are `tmpl_` twins) plus 4 from the set make 9 of 10.
- The seven tags phase 3 approved stay approved under the twin rule; the
  smallest margin is `fill` (12 sources).
- The other seven tags are expected to fail now: the gate does not admit
  log axes (`axis_type`), histogram, box or violin (`trace_type`), colour
  arrays on scatter (`trace_feature`) or bars (`bar_feature`), or bar text
  (`bar_feature`, `texttemplate`). All 35 of their evidence-set figures are
  refused and listed.
- `auto` in this build still holds back `marker_style` (the binary's
  approved list is updated with D12), so `auto` drew none of its 16
  evidence carriers natively.
- Text against Chrome now includes the proxy corpus: over 0.5 px on 27 of
  690 `rich_text` anchors and 29 of 1228 `legend_position` anchors, none
  over 2 px, largest 1.02 px (phase 3, realistic only: 15 and 6, largest
  1.00 px). Report only; the rule does not gate on it.

## D12: benchmark and approvals (measured 2026-12-14, on 470aed0 with the D12 changes)

Machine: Linux x86-64 container, 4 vCPUs (Intel Xeon @ 2.30 GHz), 16 GB,
nothing else running; each step run alone, one after another. Release
build. The 1-minute load average is given for each step.

What D12 changed besides results: `router::AUTO_NATIVE_TAGS` is the
approved set below (13 tags, in `Tag::ALL` order; doc comment dated and
sourced); `tests/render.rs` `auto_routes_by_approved_tags` pinned
`marker_style` as unapproved and now uses `line_shape`; and two of
`tag_bench.py`'s D9 limit rows were fixed (below).

### Commands

```sh
cargo build --release
python3 bench/test_approve.py && python3 bench/test_tag_bench.py
for c in proxy realistic evidence; do
    python3 bench/check_inputs.py refs bench/corpus/${c}_refs.json bench/corpus/${c}_refs
done
PLOTLY_JS=/home/claude/plotly/plotly.js bench/collect_approvals.sh /tmp/d12/approvals   # old list
# set AUTO_NATIVE_TAGS, rebuild, cargo test --workspace --release, then again:
PLOTLY_JS=/home/claude/plotly/plotly.js bench/collect_approvals.sh /tmp/d12/approvals2  # final
# 9ff12b7 built in a git worktree under /tmp (CARGO_TARGET_DIR under /tmp), binaries copied:
python3 bench/tag_bench.py --ab /tmp/d12/bin/plotkiln-9ff12b7 /tmp/d12/bin/plotkiln-new --ab-rounds 6 \
    --md bench/results/phase4/ab_9ff12b7.md --json bench/results/phase4/ab_9ff12b7.json
python3 bench/tag_bench.py --runs 5 --synthetic-processes 5 \
    --baseline bench/results/phase3/synthetic_baseline.json \
    --write-baseline bench/results/phase4/synthetic_baseline.json \
    --md bench/results/phase4/tag_bench.md --json bench/results/phase4/tag_bench.json
python3 bench/run.py --mocks /home/claude/plotly/plotly.js/test/image/mocks --limit 30 --sample 5 \
    --skip-kaleido --plotkiln /tmp/d12/bin/plotkiln-<9ff12b7|new> --run phase4/d12-quick-<9ff12b7|new>
```

| Step | Wall time | Load (1 min) before, after |
|---|---|---|
| Build (already current), script tests, reference checks | 4 s | 1.08, 1.07 |
| `collect_approvals.sh`, old list | 9 min 17 s | 0.99, 2.91 |
| Rebuild with the new list | 38 s | 1.62 |
| `cargo test --workspace --release` (153 tests, all pass) | 2 min 18 s | 1.62, 2.12 |
| `collect_approvals.sh`, final build | 9 min 11 s | 0.10, 3.70 |
| Build 9ff12b7 | 1 min 19 s | 1.55, 2.84 |
| A/B, 6 rounds | 1 min 23 s | 0.60 to 0.88 (per round) |
| `tag_bench.py` full run (second run; see the limit rows) | 3 min 35 s | 0.13, 1.66 |
| Quick benchmark, each binary | 15 s, 13 s | 1.58, 1.35 |

The two approval runs gave the same decisions, anchors and pixels; only the
`auto` columns moved. `approvals.md` and `approvals.json` are from the
second (final) run, and `approve.py` reports "`plotkiln info`
auto_native_tags equals the approved set". `approve.py` still titles the
file "(phase 4, D6)"; the content is D12's.

### Approvals (`approvals.md`, `approvals.json`)

Approved for `auto` (13): `axis_range`, `bar`, `box`, `category_axis`,
`colorbar`, `colorscale`, `date_axis`, `fill`, `histogram`,
`legend_position`, `log_axis`, `marker_style`, `rich_text`. Phase 3 had the
first seven of these without `box`; new in the binary: `marker_style`,
`log_axis`, `histogram`, `colorscale`, `colorbar`, `box`.

| Tag | Approved | Carriers | Compared, mismatched | Evidence figures | Twin-free sources | Evidence-set share | Within 0.1%: native / fallback | Approved without the set |
|---|---|---|---|---|---|---|---|---|
| `axis_range` | yes | 96 | 96, 0 | 66 | 49 | 0/49 | 69/71 / 69/71 | yes |
| `bar` | yes | 228 | 228, 0 | 95 | 85 | 4/89 | 94/97 / 94/97 | yes |
| `box` | **yes (new)** | 70 | 70, 0 | 23 | 18 | 4/22 | 24/25 / 24/25 | yes |
| `category_axis` | yes | 196 | 196, 0 | 91 | 69 | 4/73 | 85/93 / 85/93 | yes |
| `colorbar` | **yes (new)**, jointly with `colorscale` | 54 | 54, 0 | 20 | 8 | 4/12 | 20/20 / 20/20 | no |
| `colorscale` | **yes (new)**, jointly with `colorbar` | 60 | 60, 0 | 22 | 9 | 4/13 | 22/22 / 22/22 | no |
| `date_axis` | yes | 91 | 91, 0 | 33 | 31 | 0/31 | 32/36 / 32/36 | yes |
| `fill` | yes | 58 | 58, 0 | 17 | 12 | 0/12 | 20/21 / 20/21 | yes |
| `histogram` | **yes (new)** | 103 | 103, 0 | 31 | 26 | 4/30 | 30/31 / 30/31 | yes |
| `legend_position` | yes | 87 | 87, 0 | 46 | 29 | 0/29 | 50/50 / 50/50 | yes |
| `line_shape` | no: 9 sources of 10 | 18 | 18, 0 | 12 | 5 | 4/9 | 12/12 / 12/12 | no |
| `log_axis` | **yes (new)** | 58 | 58, 0 | 14 | 7 | 4/11 | 13/14 / 13/14 | no |
| `margin_title` | no: one corpus (mocks) | 60 | 60, 0 | 20 | 12 | 0/12 | 19/20 / 19/20 | no |
| `marker_style` | **yes (new in the binary)** | 24 | 24, 0 | 17 | 9 | 4/13 | 15/17 / 15/17 | no |
| `rich_text` | yes | 58 | 58, 0 | 29 | 23 | 0/23 | 31/37 / 31/37 | yes |
| `bar_text` | no: not built (gate refuses) | 0 | 0, 0 | 0 | 0 | 0/0 | 0/0 / 0/0 | no |
| `violin` | no: not built (gate refuses) | 0 | 0, 0 | 0 | 0 | 0/0 | 0/0 / 0/0 | no |

- Every carrier in every set matches plotly.js at every anchor
  (`native_diff`: fixtures 479/479, mocks 120/120, proxy 592/592, realistic
  622/622, evidence 514/514 compared entries identical) and every native
  PNG is pixel-identical to the fallback's (mocks 120/120, proxy 113/113,
  realistic 143/143, evidence 35/35); no native picture is further from
  the reference than the fallback's by more than 0.1% of pixels.
- Four of the new approvals rest on the evidence set: without it,
  `log_axis` has 7 sources, `marker_style` 8, `colorscale` 1 and
  `colorbar` 0 (their corpus figures carry each other's tag, so each is
  approved only as a pair). `histogram` (26 twin-free sources) and `box`
  (18) pass without the set.
- `line_shape` is still one source short (5 twin-free plus 4 from the
  set); `margin_title` has 12 sources, all from the mocks (its 8 proxy
  figures are `tmpl_` twins).
- Text against Chrome (Kaleido SVG): `rich_text` 1523 anchors, 27 over
  0.5 px, largest 1.00 px; `legend_position` 1663 anchors, 29 over 0.5
  px, largest 1.02 px; none over 2 px.

### Corpus shares with the final build

From the final run's batch reports (`--route native` for the gate,
`--route auto`); phase 3 is 9ff12b7 run the same way today (it reproduces
phase 3's census: 113/200 and 100/224). Refusal counts are one per figure
(the report names the first reason the gate met).

| | Realistic, phase 3 | Realistic, phase 4 | Proxy, phase 3 | Proxy, phase 4 |
|---|---|---|---|---|
| Gate-eligible (`--route native`) | 113/200 (56.5%) | 143/200 (71.5%) | 100/224 (44.6%) | 113/224 (50.4%) |
| `auto` native | 108/200 (54.0%) | **140/200 (70.0%)** | 92/224 (41.1%) | 103/224 (46.0%) |
| `auto` fallback | 88/200 | 56/200 | 132/224 | 121/224 |
| Failed on both routes (scattergl, splom, parcoords) | 4 | 4 | 0 | 0 |
| Held back for an unapproved tag | 5 (`line_shape` 3, `marker_style` 2) | 3 (`line_shape`) | 8 (`marker_style` 6, `line_shape` 2) | 10 (`margin_title` 8, `line_shape` 2) |

Mocks: `auto` 106/1311 native (phase 3: 74). Evidence set: 30/45.

Refusals, realistic (phase 3 → phase 4): `trace_type` 51 → 21 (pie 8,
heatmap 4, violin 3, and one each of six other types), `subplot` 15 → 21 (figures that now pass
the trace check meet it next), `bar_feature` 5 → 4, `trace_feature` 5 →
1, `axis_type` 4 → 0, unsupported traces 4 → 4, `legend_layout` 3 → 3,
`histogram_feature` 0 → 3 (`texttemplate`, `histogram2d`).

Refusals, proxy (phase 3 → phase 4): `trace_feature` 45 → 28 (`mode`
with text 10, error bars 10, marker angles 4, others 4), `colorbar` 0 → 14 (new code: colour-bar title markup,
`ticklabelposition` and other unported colour-bar options),
`layout_component` 13 → 13, `axis_extra` 9 → 12, `date_feature` 10 → 11,
`axis_position` 5 → 7, `rich_text` 6 → 6, `legend_layout` 6 → 6,
`font_feature` 5 → 5, `margin_option` 8 → 0, `automargin_would_push` 6 →
0, `axis_type` 3 → 0, and 1 or 2 each of `scattermode`, `axis_domain`,
`tickformat`, `tick_label_style`, `category_feature`.

### A/B against phase 3 (`ab_9ff12b7.md`, `ab_9ff12b7.json`)

9ff12b7 (A) against this build (B), interleaved in one session, on the
frozen phase-3 native set (113 realistic figures, `tag_bench.py`'s default
`--ab-figures`), 6 rounds of one fresh process per binary, 6 renders per
figure, first dropped. Both draw all 113 natively. Result: pass; no tag is
slower.

| Tag | Figures | 9ff12b7 median ms | Now median ms | Now / 9ff12b7 (range over rounds) | Floor 9ff12b7 / now |
|---|---|---|---|---|---|
| all | 113 | 9.985 | 7.884 | 0.79 (0.71 to 0.83) | 8.65 / 6.64 |
| (base) | 27 | 10.197 | 8.076 | 0.79 (0.75 to 0.87) | 8.49 / 6.56 |
| `axis_range` | 19 | 10.468 | 7.745 | 0.74 (0.68 to 0.81) | 8.87 / 6.46 |
| `bar` | 41 | 8.820 | 7.255 | 0.82 (0.64 to 0.87) | 7.89 / 6.46 |
| `category_axis` | 33 | 8.854 | 7.139 | 0.81 (0.62 to 0.92) | 7.92 / 6.33 |
| `date_axis` | 28 | 10.185 | 8.151 | 0.80 (0.69 to 0.85) | 8.88 / 6.89 |
| `fill` | 7 | 9.985 | 8.311 | 0.83 (0.70 to 0.89) | 8.93 / 7.21 |
| `legend_position` | 8 | 10.501 | 8.320 | 0.79 (0.73 to 0.83) | 8.86 / 6.86 |
| `rich_text` | 10 | 10.441 | 8.340 | 0.80 (0.73 to 0.85) | 9.27 / 6.93 |
| `line_shape` (n < 5) | 3 | 10.526 | 8.331 | 0.79 | 8.67 / 6.72 |
| `marker_style` (n < 5) | 2 | 10.294 | 8.118 | 0.79 | 8.66 / 6.57 |

The gain is in the floor (PNG encoding, D8): native overhead above the
floor is about the same (1.33 ms against 1.25 ms for all figures).

### Speed by tag, realistic corpus (`tag_bench.md`, `tag_bench.json`)

143 native figures, 5 runs of 6 renders each, first dropped; median with
the range of the tag's median over runs. Floor: SVG parse, raster and PNG.
Phase 3's medians (`bench/results/phase3/tag_bench.md`, other session) in
the last column.

| Tag | Figures | Median ms (range) | p90 ms | Floor | Native overhead | Total / floor | Under 10 ms | 10 ms target | Phase 3 median |
|---|---|---|---|---|---|---|---|---|---|
| all | 143 | 7.39 (7.39 to 7.72) | 10.86 | 6.11 | 1.12 | 1.19 | 118/143 | met | 9.58 (113 figures) |
| (base) | 27 | 7.58 (7.37 to 7.96) | 11.56 | 6.00 | 1.53 | 1.23 | 20/27 | met | 9.70 |
| `axis_range` | 20 | 8.20 (7.70 to 8.47) | 10.03 | 6.59 | 1.31 | 1.20 | 17/20 | met | 9.80 |
| `bar` | 57 | 6.59 (6.52 to 7.27) | 10.08 | 5.79 | 0.88 | 1.16 | 50/57 | met | 8.25 |
| `category_axis` | 41 | 6.74 (6.56 to 8.79) | 10.12 | 5.84 | 0.93 | 1.17 | 34/41 | met | 8.25 |
| `date_axis` | 28 | 7.57 (7.46 to 8.13) | 11.63 | 6.40 | 1.03 | 1.17 | 24/28 | met | 9.61 |
| `rich_text` | 17 | **8.03** (7.64 to 8.33) | 11.50 | 6.78 | 1.32 | 1.19 | 13/17 | met | 10.37 |
| `histogram` (new) | 15 | 6.27 (6.18 to 6.55) | 7.50 | 5.27 | 0.93 | 1.17 | 15/15 | met | - |
| `legend_position` | 9* | **7.79** (7.82 to 8.13) | max 8.48 | 6.57 | 1.44 | 1.22 | 9/9 | met | 10.14 |
| `fill` | 7* | 7.71 (7.39 to 9.07) | max 32.87 | 6.71 | 0.99 | 1.17 | 6/7 | met | 9.96 |
| `box` (new) | 6* | 6.63 (6.60 to 6.98) | max 8.40 | 5.46 | 1.13 | 1.20 | 6/6 | met | - |
| `colorscale` (new) | 5* | 8.55 (8.54 to 11.34) | max 11.50 | 7.12 | 1.96 | 1.30 | 3/5 | met | - |
| `colorbar` (new) | 5* | 8.55 (8.54 to 11.34) | max 11.50 | 7.12 | 1.96 | 1.30 | 3/5 | met | - |
| `log_axis` (new) | 4* | 10.82 (10.55 to 11.54) | max 11.37 | 8.83 | 1.99 | 1.23 | 1/4 | n < 5, not judged | - |
| `line_shape` | 3* | 7.71 (7.29 to 8.00) | max 8.04 | 6.12 | 1.60 | 1.25 | 3/3 | n < 5, not judged | 10.04 |
| `marker_style` | 2* | 8.03 (7.83 to 8.11) | max 8.19 | 6.50 | 1.53 | 1.24 | 2/2 | n < 5, not judged | 10.40 |

\* fewer than 10 figures: largest time in place of p90. A median and its
range are taken differently (median over figures of each figure's median
over runs, against each run's median over figures), so a median can sit
just outside its range, as for `legend_position`.

- `rich_text` and `legend_position` are under 10 ms now (8.03 and 7.79),
  through the lower floor; their overhead above the floor is 1.3 and
  1.4 ms. The realistic set the gate accepts grew from 113 to 143, so
  these rows are not the same figures as phase 3's (the A/B above is).
- `log_axis` is over 10 ms (10.82) on its 4 realistic figures, which is
  below the n of 5 at which a tag is judged; its floor is higher (8.8 ms,
  more ink to rasterise) and its overhead 2.0 ms.
- `--png-compression fast`: all figures 5.60 ms median, PNGs 65% larger.

### Synthetic rows (`tag_bench.md`; new baseline `synthetic_baseline.json`)

Each row in 5 fresh processes, 11 renders each, first dropped; median of
the process medians with their range. Against phase 3's stored baseline:
0 of the 17 phase-3 rows more than 15% slower, none no longer native; 11
new rows "not in baseline"; `violin_10k` not native (violin, D5, not
built; expected).

| Row | Median ms (range) | Change vs phase 3 | Tags | Floor | Native overhead |
|---|---|---|---|---|---|
| control | 5.54 (5.17 to 5.71) | -26% | - | 5.13 | 0.41 |
| markers_1000 | 18.91 (18.86 to 22.25) | -19% | - | 11.70 | 7.22 |
| bars_100 | 10.11 (8.65 to 12.23) | +10% | bar | 8.73 | 1.38 |
| markers_1000_symbol_star_open | 30.97 (30.52 to 43.30) | -12% | marker_style | 16.39 | 14.57 |
| spline_1000 | 27.75 (27.58 to 39.70) | -4% | line_shape | 19.61 | 8.14 |
| histogram_1k | 7.85 (7.14 to 10.68) | new | bar, histogram | 5.47 | 2.38 |
| histogram_100k | 32.27 (30.17 to 35.33) | new | bar, histogram | 6.25 | 26.02 |
| histogram_dates_100k_M1 | 50.39 (49.20 to 55.45) | new | date_axis, bar, histogram | 6.29 | 44.10 |
| box_1k_all_points | 12.51 (12.14 to 14.45) | new | category_axis, box | 9.13 | 3.39 |
| violin_10k | not native (`trace_type`) | new, expected | - | - | - |
| colorscale_1k | 20.75 (20.14 to 22.50) | new | colorscale | 11.70 | 9.04 |
| colorscale_1k_colorbar | 20.92 (20.58 to 24.32) | new | colorscale, colorbar | 11.84 | 9.09 |
| log_scatter_20_decades | 18.36 (17.64 to 20.48) | new | log_axis | 12.04 | 6.32 |
| limit_histogram_5000_bins | 45.93 (43.60 to 47.48) | new | bar, histogram | 15.30 | 30.63 |
| limit_histograms_50000_bins | 318.92 (311.00 to 321.26) | new | bar, histogram | 121.87 | 197.05 |
| limit_box_budget | 165.13 (162.59 to 168.23) | new | box | 64.76 | 100.36 |

The other phase-3 rows are in `tag_bench.md` (changes -20% to -2%).
`bars_100` (+10%) is the only phase-3 row slower than its baseline; its
range over processes is 8.65 to 12.23 ms and the A/B (same session) has
`bar` 18% faster, so it reads as noise, under the 15% limit either way.

**D9 limits, each under 1 s:** one histogram at `MAX_HIST_BINS` (5,000
bins) 46 ms; 10 histograms of 5,000 bins (50,000 bins, 100,000 weighted
drawn elements, the budget) 319 ms; 10,000 boxes (100,000 weighted drawn
elements) 165 ms. `MAX_KDE_EVALS` has no row: violin is not built.

**Limit rows fixed.** The first full run (same day, discarded) drew
neither `limit_histograms_100000_bins` (20 histograms of 5,000 bins) nor
`limit_box_budget` (50,000 boxes) natively: the build review's weights (a
bin 2, a box 10) put them at 199,676 and 500,000 drawn elements, over the
100,000 budget, so the gate refused them (`trace_feature`). The budget
binds before `MAX_HIST_BINS_TOTAL` (100,000 bins), which therefore cannot
be reached natively. `tag_bench.py` now builds
`limit_histograms_50000_bins` (10 histograms) and a `limit_box_budget` of
10,000 boxes, each exactly at the budget; `test_tag_bench.py` follows.
Every other row is as before.

### Whole realistic corpus, one batch process

Each row 3 times in a new process; median with the range.

| Route | Jobs | Native | Figures/s | Phase 3 | Peak PSS MB | Load |
|---|---|---|---|---|---|---|
| `auto` | 1 | 140/200 | 28.63 (28.27 to 29.16) | 22.34 | 38.0 | 0.89 to 0.91 |
| `auto` | 4 | 140/200 | 95.42 (88.80 to 101.05) | 79.87 | 120.7 | 1.00 to 1.32 |
| fallback | 1 | 0/200 | 12.26 (12.20 to 12.34) | 12.60 | 44.6 | 1.19 to 1.32 |
| fallback | 4 | 0/200 | 43.40 (41.61 to 43.94) | 46.63 | 119.7 | 1.14 to 1.66 |

The fallback rows are 3% and 7% below phase 3's (other session, load up
to 1.66 here against 1.50); not investigated in D12.

### Quick benchmark (AGENTS rule 3)

`bench/run.py --limit 30 --sample 5 --skip-kaleido` on 9ff12b7 and on this
build (`phase4/d12-quick-9ff12b7`, `phase4/d12-quick-new`): within 0.1% of pixels 80.0% before and after, within 1%
96.7% before and after, pixel-exact 3.3% both; warm median 84.9 and 79.7
ms. Of these 30 mocks, 3 go native under `auto` on 9ff12b7 and 4 now.
`run.py`'s summary still prints a fixed "Native share 0% (phase 1:
fallback only)" row; that row is stale text, not a measurement.

### Exit criteria and targets

| Criterion | Result |
|---|---|
| Approvals: `histogram`, `box`, `log_axis`, `colorscale`, `colorbar`, `marker_style` approved [target] | met; `log_axis`, `marker_style`, `colorscale` and `colorbar` only with the evidence set, the last two only as a pair |
| `line_shape` approved or its shortfall counted | counted: 9 of 10 sources |
| Realistic `auto` share at least 65% [target] | met: 70.0% (140/200; phase 3 54.0%) |
| Proxy gate share at least 50% [must] | met, by one figure: 50.4% (113/224; phase 3 44.6%) |
| Proxy gate share 55% [target] | missed: 113/224, 10 figures short of 123 |
| Proxy `auto` share reported | 46.0% (103/224; phase 3 41.1%) |
| `auto` sends only fully approved figures | yes on every corpus (`approvals.md`: approved = drawn natively) |
| No tag more than 15% slower than 9ff12b7 (A/B) | met: every tag 17% to 26% faster |
| `rich_text`, `legend_position` medians under 10 ms [target] | met: 8.03 and 7.79 ms |
| New tags with n of at least 5 against their floor | `histogram` 6.27 ms (floor 5.27), `box` 6.63 (5.46), `colorscale` and `colorbar` 8.55 (7.12); `log_axis` n = 4, 10.82 ms, not judged |
| Each D9 limit under 1 s | met for the three built limits (46, 319, 165 ms); no violin limit |
| Within-0.1% and within-1% shares not down (quick) | met: 80.0% and 96.7%, unchanged |
