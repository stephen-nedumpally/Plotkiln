# Benchmarks

Four sets of numbers live here. Phases 4 and 3 measure `auto` and the
native route on the realistic corpus, per feature tag; phase 2 measured the
native route on the figures its gate accepted; phase 1 the fallback route
on the whole corpus. Raw files: `bench/results/phase4/`,
`bench/results/phase3/`, `bench/results/phase2/` and
`bench/results/phase1-rerun/`.

Phase 4's numbers are the last measured: development is paused after
phase 4.

## Native route and `auto` (phase 4)

Run 2026-12-14 (D12), same 4-core machine, nothing else running, release
build, PNG at `balanced`. Source: `bench/results/phase4/tag_bench.md`,
`ab_9ff12b7.md` and `approvals.md`; commands, load averages and every
table in `bench/results/phase4/README.md`.

Approved for `auto`: 13 tags, the phase-3 seven plus `marker_style`,
`log_axis`, `histogram`, `colorscale` and `colorbar` (approved together)
and `box`. `line_shape` is one evidence source short (9 of 10);
`margin_title` has evidence from the mocks only. `log_axis`,
`marker_style`, `colorscale` and `colorbar` pass only with the capped
evidence set.

### Shares (phase 3 in brackets)

| | Realistic (200) | Proxy (224) |
|---|---|---|
| Gate-eligible (`--route native`) | 143, 71.5% (113, 56.5%) | 113, 50.4% (100, 44.6%) |
| `auto` drew natively | 140, 70.0% (108, 54.0%) | 103, 46.0% (92, 41.1%) |

Targets: realistic `auto` at least 65%, met; proxy gate at least 50%,
met by one figure; proxy gate 55%, missed by 10 figures.

### `auto` on the realistic corpus (200 figures, one batch process)

Each row run three times; median with the range.

| Route | Workers | Figures/s | Peak PSS |
|---|---|---|---|
| `auto` (140 drawn natively) | 1 | 28.6 (28.3 to 29.2) | 38.0 MB |
| fallback only | 1 | 12.3 (12.2 to 12.3) | 44.6 MB |
| `auto` | 4 | 95.4 (88.8 to 101.1) | 120.7 MB |
| fallback only | 4 | 43.4 (41.6 to 43.9) | 119.7 MB |

### Warm native render, realistic corpus (700x500, scale 1)

143 figures, 5 runs; floor is SVG parse, raster and PNG encoding. A tag is
judged against the 10 ms median only with at least 5 figures.

| Tag | Figures | Median ms | p90 ms | Floor ms | Median under 10 ms |
|---|---|---|---|---|---|
| all native figures | 143 | 7.39 | 10.86 | 6.11 | yes (118/143 figures under 10 ms) |
| no tags | 27 | 7.58 | 11.56 | 6.00 | yes |
| `bar` | 57 | 6.59 | 10.08 | 5.79 | yes |
| `category_axis` | 41 | 6.74 | 10.12 | 5.84 | yes |
| `date_axis` | 28 | 7.57 | 11.63 | 6.40 | yes |
| `axis_range` | 20 | 8.20 | 10.03 | 6.59 | yes |
| `rich_text` | 17 | 8.03 | 11.50 | 6.78 | yes |
| `histogram` | 15 | 6.27 | 7.50 | 5.27 | yes |
| `legend_position` | 9 | 7.79 | 8.48 (max) | 6.57 | yes |
| `fill` | 7 | 7.71 | 32.87 (max) | 6.71 | yes |
| `box` | 6 | 6.63 | 8.40 (max) | 5.46 | yes |
| `colorscale`, `colorbar` | 5 | 8.55 | 11.50 (max) | 7.12 | yes |
| `log_axis` | 4 | 10.82 | 11.37 (max) | 8.83 | not judged (n < 5) |

Against phase 3 (9ff12b7, interleaved in the same session on its 113
native figures, 6 rounds): every tag 17% to 26% faster, all figures 9.99
to 7.88 ms. The gain is the PNG encoder (D8); native work above the floor
is about 1.2 to 1.3 ms in both.

### Synthetic rows and limits

Phase 3's 17 rows: none more than 15% slower than the stored baseline
(-26% to +10%). New rows (median of 5 processes): histogram of 1,000
values 7.9 ms, of 100,000 values 32.3 ms, a date histogram of 100,000
values in month bins 50.4 ms, a box of 1,000 values with every point 12.5
ms, 1,000 markers on a colour scale 20.7 ms (20.9 with a colour bar), a log
scatter across 20 decades 18.4 ms. Each D9 limit under 1 s: one histogram
of 5,000 bins 46 ms, 50,000 bins in all (the drawn-element budget) 319 ms,
10,000 boxes (the budget) 165 ms. Violin is not built.

### Accuracy

Every figure the native route draws in the fixtures, mocks, proxy,
realistic and evidence sets matches plotly.js's internal numbers at every
anchor, and its PNG is identical to the fallback's (mocks 120/120, proxy
113/113, realistic 143/143, evidence 35/35). Against Chrome (Kaleido SVG)
text differs by at most 1.02 px. The quick benchmark's within-0.1% and
within-1% shares are unchanged (80.0% and 96.7%).

## Native route and `auto` (phase 3)

Run 2026-12-13 after the phase-3 review, same 4-core machine, release
build, PNG at `balanced`. Source: `bench/results/phase3/tag_bench.md` and
`approvals.md`; details in `bench/results/phase3/README.md`.

### `auto` on the realistic corpus (200 figures, one batch process)

Each row run three times; median with the range.

| Route | Workers | Figures/s | Peak PSS |
|---|---|---|---|
| `auto` (108 drawn natively) | 1 | 22.3 (22.2 to 22.4) | 38.1 MB |
| fallback only | 1 | 12.6 | 41.9 MB |
| `auto` | 4 | 79.9 (79.6 to 80.9) | 120.0 MB |
| fallback only | 4 | 46.6 | 119.7 MB |

### Warm native render, realistic corpus (700x500, scale 1)

| Tag | Figures | Median ms | p90 ms | Median under 10 ms |
|---|---|---|---|---|
| all native figures | 113 | 9.58 | 13.26 | yes (69/113 figures under 10 ms) |
| no tags | 27 | 9.70 | 13.73 | yes |
| `bar` | 41 | 8.25 | 12.88 | yes |
| `category_axis` | 33 | 8.25 | 13.47 | yes |
| `date_axis` | 28 | 9.61 | 14.81 | yes |
| `axis_range` | 19 | 9.80 | 13.26 | yes |
| `rich_text` | 10 | 10.37 | 12.47 | no |
| `legend_position` | 8 | 10.14 | 12.26 | no |
| `fill` | 7 | 9.96 | 35.50 (max) | yes |

Rasterising and PNG encoding take about 7.6 of the 9.6 ms median;
`--png-compression fast` brings the median to 5.8 ms for PNGs 67% larger.

### Accuracy

Every figure the native route draws in the fixtures (249), mocks (79),
proxy (349) and realistic (362) sets matches plotly.js's internal numbers
at every anchor, including grid and axis lines, and its PNG is identical
to the fallback's (mocks 79/79, proxy 100/100, realistic 113/113). Against
Chrome (Kaleido SVG) text differs by at most 1.00 px. Seven tags are
approved for `auto`; see `bench/results/phase3/approvals.md`.

## Native route (phase 2)

Run 2026-12-13 on the same 4-core machine, one worker, PNG at the default
`balanced` compression. Source: `bench/results/phase2/native-bench.md`. The
input is the 45 native test figures plus the 224-figure proxy corpus (made
from plotly.py's templates and plotly express); 90 of the 269 pass the
gate, 47 of them from the proxy corpus. Run-to-run noise is up to about
10%.

### Against the phase-2 targets (proxy corpus, up to 1,000 points)

| Target | Result |
|---|---|
| Warm render under 10 ms, 700x500, scale 1 | median 8.9 ms; 26/43 figures under 10 ms; p90 15.7 ms. **Median met, not every figure.** Plotly express scatter figures are the slow part (median 10.8 ms): their many markers make SVG parsing and rasterising cost more |
| Cold render under 25 ms (new process) | median 15.2 ms; 28/30 under 25 ms |
| Native batch memory over the input three times within 10% | 20.4, 20.8, 20.8 MB peak RSS per pass (1.6% spread) |
| A native render never creates the QuickJS engine | met: the test `native_png_is_identical_to_the_fallback_png` (`tests/native_parity.rs`) renders every native test figure and checks that the engine was never created; `ms_engine_load` is null on native report lines |

### Same figures, each at its own size, warm

| Renderer | Median ms | p90 ms | Native is faster by |
|---|---|---|---|
| Plotkiln native | 7.4 | 13.5 | |
| Plotkiln fallback (plotly.js in QuickJS) | 50.5 | 109.5 | 6.9x |
| Kaleido 1.5.2 (Chrome) | 100.0 | 131.6 | 13.6x |
| plotly-print (published figure, not run here) | 50 to 140 | | 6.8x to 19x |

### Accuracy

- `bench/native_diff.py`: 90/90 eligible figures identical to plotly.js's
  internal numbers at every anchor checked (plot rectangle, 6,594 tick
  labels, titles, legend, trace groups), at 0.5 px.
- `bench/native_pixels.py` at pixelmatch threshold 0: every eligible figure
  pixel-identical to the fallback (43/43 test figures, 47/47 proxy corpus,
  16/16 plotly.js mocks).
- Against plotly.js's own baseline images, 16/16 eligible mocks are within
  0.1% of pixels, and the native route is never further from the baseline
  than the fallback. Only the mocks have baselines; the proxy corpus and
  the test figures do not.

### PNG compression (decision D12; encoding changed in phase 4, D8)

Since phase 4 (D8) an image whose pixels are all opaque is written as RGB
instead of RGBA, without demultiplying, and each level uses settings
measured for opaque charts; images with transparency keep the phase-2
settings. Pixels are unchanged; PNG bytes changed. Measured 2026-12-14 on
the 113 native realistic figures, `--route native`, three runs each,
median; source `bench/results/phase4/d8_png.md`.

| Level | Opaque image settings | PNG step median ms (before D8) | PNG bytes median (before D8) |
|---|---|---|---|
| fast | fdeflate, adaptive filters | 0.76 (1.17) | 29,719 (31,830) |
| balanced (default) | zlib level 5, filter Up | 2.54 (4.37) | 17,770 (19,003) |
| high | zlib level 9, no filter or adaptive, smaller kept | 15.39 (9.40) | 15,966 (19,336) |

`balanced` stays the default. The PNG step takes a little over half its old
time and files are 6% smaller at the median and 5% in total; no figure grows
by more than 15%. Level 2 was 0.3 ms faster but grew some figures by up to
24%, so it was not used. `fast` is faster and slightly smaller than before
(filter Up alone would halve its time again but double the files); `high`
gives the smallest files, about 10% under `balanced`, at 6 times its time.

Phase 2's measurement (RGBA, adaptive filters, native proxy set) was fast
4.8 ms and 29,530 B, balanced 7.3 ms and 16,239 B, high 11.4 ms and
16,486 B (`bench/results/phase2/native-bench.md`).

### Fallback memory over a long run (decision D13)

One fallback worker over the 963-figure corpus, PSS sampled every 10 ms.
Source: `bench/results/phase2/fallback-memory.md`.

| `--engine-recycle-mb` | Wall s | Engine loads | Trims | Recycles | Peak PSS MB | PSS at the end MB |
|---|---|---|---|---|---|---|
| 0 (off) | 111.8 | 1 | 0 | 0 | 345 | 345 |
| 256 (default) | 109.8 | 2 | 0 | 1 | 321 | 165 |
| 128 | 111.2 | 3 | 8 | 2 | 256 | 126 |

The budget costs no measurable time and keeps a long run from growing, but
it acts between figures: one heavy figure near the end of the corpus still
takes the process above the budget while it renders.

## Fallback route (phase 1)

Latest run: `phase1-rerun`, 2026-12-13, Plotkiln 0.1.0 (phase 1, fallback
route only) against Kaleido 1.5.2. Raw files: `bench/results/phase1-rerun/`
(`summary.md`, `summary.json`, `provenance.json`, `by_trace.md`).

### Headline

On the 963 plotly.js test figures Plotkiln can draw, on one 4-core machine:

| Metric | Plotkiln | Kaleido | Ratio |
|---|---|---|---|
| Install size | 10.9 MB | 372.9 MB | 34x smaller |
| Cold start + one figure, median | 266 ms | 1518 ms | 5.7x faster |
| Memory, one cold render (PSS, median) | 33 MB | 535 MB | 16x less |
| Memory, warm run of 40 figures (PSS peak) | 56 MB | 1021 MB | 18x less |
| Warm, per figure, median | 72.5 ms | 117.8 ms | 1.6x faster |
| Warm, per figure, p90 | 207 ms | 175 ms | **Kaleido 1.2x faster** |
| Whole corpus, one worker | 112 s | 133 s | 1.2x faster |
| Throughput, 4 workers | 33.3 figures/s | not measured | |
| Rendered without error | 100% | 100% | |
| Within 1% of the reference pixels | 97.1% | 99.0% | |
| Within 0.1% of the reference pixels | 81.0% | 98.4% | |
| Pixel-exact | 2.2% | 5.8% | |

What this says, plainly:

- Plotkiln wins clearly on size, start-up and memory, which is what matters
  for serverless functions, CI jobs, agents and small containers.
- Warm speed is only a little better on the median and **worse on the slow
  tail**. Almost all of Plotkiln's time is plotly.js running in QuickJS: of
  the 72.5 ms median, 62.8 ms is layout (JavaScript) and 8.6 ms is PNG
  encoding. QuickJS is an interpreter; Chrome's V8 has a JIT. The native Rust
  route (phase 2 onward) is how this gets faster.
- Accuracy is close at the 1% level and behind at the 0.1% level. Most of
  the 0.1% gap is text: glyph edges and anti-aliasing from our font
  rasteriser against Chrome's, and fractional width differences that move a
  label by a pixel. The largest single differences are listed in
  [Known issues](KNOWN_ISSUES.md).
- Memory over a long parallel run is the number to watch: 4 workers over the
  whole corpus peaked at 469 MB PSS, against 56 MB for one worker over 40
  figures. Some of that is four engines and large figures; how much is
  growth over the run is not yet measured (planned for phase 2).

### By trace type

Figures with several trace types count under each. "Within 0.1%" is the
share of figures whose differing pixels are at most 0.1% of the image.

| Trace type | Figures | Plotkiln within 0.1% | Kaleido within 0.1% | Plotkiln within 1% | Plotkiln warm median ms |
|---|---|---|---|---|---|
| scatter | 374 | 80% | 97% | 96% | 81 |
| bar | 146 | 77% | 99% | 97% | 75 |
| heatmap | 67 | 81% | 99% | 97% | 72 |
| pie | 47 | 74% | 98% | 94% | 61 |
| carpet | 45 | 91% | 100% | 100% | 186 |
| contour | 44 | 80% | 100% | 100% | 141 |
| box | 40 | 92% | 100% | 100% | 72 |
| histogram | 37 | 81% | 100% | 100% | 46 |
| waterfall | 36 | 81% | 100% | 97% | 84 |
| contourcarpet | 35 | 94% | 100% | 100% | 187 |
| sankey | 35 | 80% | 100% | 97% | 27 |
| funnel | 34 | 71% | 100% | 91% | 103 |
| treemap | 27 | 74% | 100% | 96% | 156 |
| sunburst | 26 | 92% | 100% | 92% | 121 |
| violin | 25 | 100% | 100% | 100% | 69 |
| scatterpolar | 19 | 95% | 100% | 100% | 111 |
| funnelarea | 19 | 89% | 100% | 89% | 79 |
| icicle | 15 | 73% | 100% | 100% | 131 |
| image | 15 | 93% | 100% | 93% | 87 |
| parcats | 14 | 93% | 100% | 100% | 20 |
| candlestick | 12 | 58% | 100% | 100% | 154 |
| indicator | 11 | 36% | 100% | 91% | 34 |
| barpolar | 11 | 82% | 100% | 100% | 112 |
| histogram2d | 10 | 50% | 100% | 90% | 142 |
| scatterternary | 10 | 70% | 80% | 100% | 42 |
| histogram2dcontour | 9 | 78% | 100% | 100% | 174 |
| ohlc | 8 | 50% | 100% | 100% | 114 |
| quiver | 8 | 88% | 100% | 100% | 61 |
| scattersmith | 7 | 100% | 100% | 100% | 65 |
| scattercarpet | 4 | 50% | 100% | 100% | 96 |
| table | 4 | 25% | 75% | 25% | 174 |

Scatter, bar, heatmap and pie together appear in about two thirds of the
corpus, which is why the native route starts with them. Regenerate this table
with `python3 bench/by_trace.py bench/results/<run>`.

Slowest figures in the warm run: `26` (3.9 s), `image_astronaut_source`
(3.0 s), `violin_bandwidth-edge-cases` (2.0 s), then six figures between 0.6
and 1.0 s (large treemap and icicle, `image_cat`, `heatmap_legend`, `18`,
`candlestick_rangeslider_thai`, `minorloglabels`).

## Method

**Corpus.** plotly.js `test/image/mocks/*.json` at the pinned commit
(package version 4.3.1): 1311 mocks. Left out: 8 on upstream's own disallow
list and 340 with trace types Plotkiln does not draw (WebGL, 3D, maps).
963 remain. Cold and memory passes use 40 of them, evenly spaced through the
sorted list (`sample.txt` in the run directory).

**Reference images.** Upstream's committed baselines in
`test/image/baselines/`. Upstream CI makes them with Kaleido 1.2, Chrome
154, MathJax v4 and CI's own fonts. This machine has Chrome 142, no MathJax,
and the fonts listed in `docs/KNOWN_ISSUES.md`. So neither contender can be
pixel-exact against the baselines; Kaleido's own score shows how far a real
Chrome on this machine already is from them, and is the practical ceiling.

**Contenders.**

- Plotkiln: the release binary (`cargo build --release`), sha256 recorded in
  `provenance.json`. Warm: `plotkiln batch --jobs 1` over the corpus with the
  engine already loaded. Parallel: `plotkiln batch --jobs 4 --no-write`.
  Cold: a fresh `plotkiln render` process per figure.
- Kaleido 1.5.2 (plotly.py 6.6.0, choreographer 1.4.0) with the Chrome that
  choreographer downloads (142.0.7444.175), in a Python virtual environment
  in `bench/.venv`. Kaleido is given the **same plotly.js build** as Plotkiln
  (the pinned checkout's `dist/plotly.min.js`); the harness stops if the two
  versions differ. Warm: one Kaleido instance, one Chrome tab, over the
  corpus. Cold: a fresh Python process per figure (import, Chrome launch,
  render).

**Timing.** Both contenders render one untimed warm-up figure first
(`tests/figures/scatter.json`). Timing passes run with nothing polling the
process. Percentiles are nearest-rank.

**Memory.** Separate passes from timing, because polling `/proc` slows the
process being measured. Memory is PSS (proportional set size) from
`/proc/<pid>/smaps_rollup`, summed over the process and all its children
(Chrome's renderer and GPU processes included), sampled every 5 ms; the
figure reported is the peak. PSS splits shared pages between the processes
that share them, so Chrome's many processes are not overcounted.

**Accuracy.** pixelmatch 7.2.0 with threshold 0.4 (the setting plotly.js's
own image tests use) on each PNG against its baseline.

**Install size.** Plotkiln: the one binary. Kaleido: the kaleido,
choreographer and logistro packages plus the downloaded Chrome (Python and
plotly.py not counted).

**Machine.** Linux x86-64 cloud container, 4 vCPUs (Intel Xeon @ 2.30 GHz),
16 GB RAM, Python 3.13, Node 22.

**Network.** The run makes no network requests from Plotkiln. Chrome tried
to reach www.google.com 20 times during the Kaleido passes (its own
background requests); the sandbox's network proxy refused them. This did not
fail any render, but it is worth knowing that Kaleido's Chrome phones out
unless the network blocks it.

## Rerun it

Phase 4 (D12), after `cargo build --release`; `/tmp/old/plotkiln` is
9ff12b7 built in a scratch worktree:

```sh
for c in proxy realistic evidence; do
    python3 bench/check_inputs.py refs bench/corpus/${c}_refs.json bench/corpus/${c}_refs
done
PLOTLY_JS=/path/to/plotly.js bench/collect_approvals.sh /tmp/approvals
python3 bench/tag_bench.py --ab /tmp/old/plotkiln target/release/plotkiln --ab-rounds 6 \
    --md bench/results/phase4/ab_9ff12b7.md --json bench/results/phase4/ab_9ff12b7.json
python3 bench/tag_bench.py --runs 5 --synthetic-processes 5 \
    --baseline bench/results/phase3/synthetic_baseline.json \
    --write-baseline bench/results/phase4/synthetic_baseline.json \
    --md bench/results/phase4/tag_bench.md --json bench/results/phase4/tag_bench.json
```

Phase 3, after `cargo build --release`:

```sh
PLOTLY_JS=/path/to/plotly.js bench/collect_approvals.sh /tmp/approvals
python3 bench/tag_bench.py --md bench/results/phase3/tag_bench.md \
    --json bench/results/phase3/tag_bench.json --baseline bench/results/phase3/synthetic_baseline.json
```

Native route (phase 2), after `cargo build --release -p plotkiln-cli`:

```sh
python3 bench/native_bench.py --md bench/results/phase2/native-bench.md --json bench/results/phase2/native-bench.json
python3 bench/native_diff.py crates/plotkiln/tests/figures/native --list bench/corpus/proxy.txt \
    --md bench/results/phase2/native-diff.md --json bench/results/phase2/native-diff.json
python3 bench/native_pixels.py /path/to/plotly.js/test/image/mocks --threshold 0 \
    --baselines /path/to/plotly.js/test/image/baselines --md bench/results/phase2/pixels-mocks.md
python3 bench/fallback_memory.py --list bench/results/phase1/corpus.txt --setting "--engine-recycle-mb 0" \
    --setting "--engine-recycle-mb 256" --setting "--engine-recycle-mb 128" --md bench/results/phase2/fallback-memory.md
```

The full list, with every option used, is in
`bench/results/phase2/provenance.json`.

Fallback route (phase 1):

```sh
cargo build --release
(cd bench && npm ci)
python3 -m venv bench/.venv && bench/.venv/bin/pip install kaleido==1.5.2 plotly==6.6.0
bench/.venv/bin/python -c "import kaleido; kaleido.get_chrome_sync()"   # downloads Chrome
python3 bench/run.py --mocks /path/to/plotly.js/test/image/mocks --run my-run
python3 bench/by_trace.py bench/results/my-run
```

The plotly.js checkout must be at the pinned commit (see `js/build.sh`) and
have `dist/plotly.min.js` built. A full run takes about 8 minutes on the
machine above.

## History

| Run | Date | Notes |
|---|---|---|
| `phase4` (D12) | 2026-12-14 | `auto` approvals (13 tags), shares, A/B against 9ff12b7, native per tag on the realistic corpus, synthetic rows and D9 limits. Two limit rows of `tag_bench.py` fixed before the run that is kept (they were over the drawn-element budget and not native). |
| `phase4/d8_png.md` | 2026-12-14 | PNG encoding (D8): opaque images as RGB; settings per compression level chosen by measurement on the realistic corpus; pixels unchanged. |
| `phase3` | 2026-12-13 | `auto` and native per tag on the realistic corpus; approvals. Measured again after the phase-3 review (B1 to B11 in `docs/reviews/phase-03.md`): three runs per batch row, stricter approval tool, axis-line anchors. |
| `phase2` | 2026-12-13 | Native route: speed, accuracy, compression, memory; fallback memory budget. Reworked after the phase-2 review (B1 to B12 in `docs/reviews/phase-02.md`): targets judged on the proxy corpus, not on the test figures. |
| `phase1-rerun` | 2026-12-13 | First valid comparison. Same plotly.js for both, PSS memory, separate timing and memory passes. |
| `phase1` | 2026-12-13 | **Withdrawn in part.** Kaleido loaded a different plotly.js than Plotkiln (so its accuracy is not comparable), and memory was RSS measured during the timing passes (Chrome's shared memory counted once per process). Plotkiln's own accuracy numbers from it were close to the rerun's. Review findings B1 to B16 in `docs/reviews/phase-01.md`. |
