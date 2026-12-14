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
