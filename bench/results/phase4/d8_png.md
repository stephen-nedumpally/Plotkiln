# D8: PNG encoding (measured 2026-12-14, on commit 8b18481 plus the D8 change)

## Settings chosen (final, after review)

| `--png-compression` | Opaque image (new) | Not opaque (unchanged) |
|---|---|---|
| `fast` | RGB, fdeflate, adaptive filters | RGBA, fdeflate, adaptive |
| `balanced` (default) | RGB, zlib level 5, filter Up | RGBA, zlib level 6, adaptive |
| `high` | RGB, zlib level 9, no filter and adaptive both written, smaller kept | RGBA, zlib level 9, adaptive |

- **balanced:** level 5 with filter Up. The implementer chose level 2 (the
  fastest setting whose median file is no larger than the old default's);
  on review it was changed to level 5, which is smaller at the median
  (17,770 against 18,846 B on the native set), has its p90 within 0.4% of
  the old default's and grows no figure by more than 15%, for about 0.3 ms
  more per figure than level 2. Level 2 grew 28 of 113 native figures, by
  up to 24%.
- **fast:** fdeflate with adaptive filters. The implementer chose filter
  Up (the png crate's own fastest pairing); on review it was changed,
  because filter Up made files about 1.8 times the old `fast` (3 times
  `balanced`), while adaptive filters are still faster than the old `fast`
  and slightly smaller (29,719 against 31,830 B median, native set).
- **high:** level 9, writing both no filter and adaptive and keeping the
  smaller (unchanged from the implementer's choice; see the decision
  below).

Rerun with the final build, `--route native`, realistic corpus, three fresh
processes each, median of the runs:

| Compression | ms_png median | ms_png p90 | Bytes median | Bytes p90 | Bytes total |
|---|---|---|---|---|---|
| balanced (level 5, Up) | 2.54 | 3.51 | 17,770 | 30,032 | 2,249,669 |
| fast (fdeflate, adaptive) | 0.76 | 0.97 | 29,719 | 55,374 | 3,585,280 |

## Decision: `high` is slower for smaller files (recorded 2026-12-14)

`high` now encodes every opaque image twice. On the native set its PNG step
went from 9.40 to 15.39 ms (median; p90 14.45 to 22.59 ms) and on the
`auto` set from 9.08 to 14.45 ms, for files 17% smaller at the median
(19,336 to 15,966 B native; 18,032 to 14,772 B `auto`) and 20% smaller in
total, and never larger than the old `high` on any figure (largest ratio
0.96). This is kept: `high`'s documented purpose is the smallest file, the
default is `balanced`, and a caller who wants speed has `balanced` and
`fast`. Level 9 with no filter alone needs one encode (6.54 ms against
8.78 ms for the old `high` in the encoder-only sweep below) but grows bar
charts and heatmaps up to 1.6 times against the old `high`, so it was not
taken.

Review finding F2: every realistic PNG is opaque but was written as RGBA
with adaptive filters, after demultiplying and copying every pixel. D8
writes an RGB PNG when every pixel has alpha 255 (premultiplied and straight
colour are then the same, so no demultiply) and keeps the RGBA path, with
its old settings, otherwise. The opacity check is fused with the RGB copy,
one row at a time, and stops at the first row with a transparent pixel
(`crates/plotkiln/src/output.rs`, `encode_pixmap`).

Machine: 4-core Intel Xeon @ 2.30 GHz, rustc 1.97.0, release build. Another
agent's jobs ran at the same time (load average 4.7 to 6.1 on 4 cores), so
absolute times are a little high; each before/after pair was run
interleaved in the same session.

## History: the implementer's measurements

Everything below was measured by the implementer before the review and is
kept as it was. Where it says "chosen" or "after", it describes the
implementer's first choices: `balanced` at level 2 with filter Up and
`fast` at fdeflate with filter Up, which the review replaced (above). The
`high` rows describe the setting that was kept. The "alternative: level 5"
rows are the `balanced` setting that was kept.

### Settings as first chosen (replaced)

| `--png-compression` | Opaque image (new) | Not opaque (unchanged) |
|---|---|---|
| `fast` | RGB, fdeflate, filter Up | RGBA, fdeflate, adaptive |
| `balanced` (default) | RGB, zlib level 2, filter Up | RGBA, zlib level 6, adaptive |
| `high` | RGB, zlib level 9, no filter and adaptive both written, smaller kept | RGBA, zlib level 9, adaptive |

How each was chosen (encoder-only sweep below, then the batch runs):

- **balanced:** the fastest setting whose median file on the realistic
  corpus is no larger than the old default's, on both the native set (113
  figures) and the `auto` set (196 figures). Level 2 with filter Up passes:
  native median 18,846 B against 19,003 B, `auto` 17,386 B against 17,842 B,
  totals 1% and 0.3% smaller. It is not smaller everywhere: the native p90
  is 4% larger (31,151 against 29,920 B) and 28 of 113 native figures (58 of
  196 `auto`) grow, by at most 24%. Level 5 (the plan's expectation) is
  0.3 ms slower per figure and about 6% smaller; it is listed as the
  alternative below and is a one-line change (`BALANCED_OPAQUE_LEVEL`).
  No filter was faster and smaller at the median, but it is not robust:
  bar charts and heatmaps grow up to 2.75 times, and 81 of 196 figures grow.
  Filter Up never grows a figure by more than 15% at levels 4 and 5.
- **fast:** the fastest setting, as its doc says. fdeflate with filter Up
  (the png crate's own "fastest" pairing). Files are about 1.8 times the old
  `fast` and 3 times `balanced`. fdeflate with adaptive filters would be
  0.3 ms slower and about the old `fast` size (29,719 B median native).
- **high:** the smallest files, as its doc says. Level 9 with no filter is
  the smallest at the median and in total, but bars and heatmaps grow up to
  1.6 times against the old `high`; writing both no filter and adaptive and
  keeping the smaller is never larger than the old `high` on any figure
  (largest ratio 0.96) and is 17% to 18% smaller at the median. It costs
  two encodes: about 6 ms more per figure.

### Batch runs, before and after (first-choice settings)

`target/release/plotkiln batch --list bench/corpus/realistic.txt --route
{native,auto} --png-compression {fast,balanced,high} --no-write --jobs 1`,
each row three fresh processes, value per row the median of the three runs.
Per-figure statistics over figures that rendered (`ok`); "Sum ms_total" adds
the per-figure render times; "Wall s" is the process wall time.

#### `--route native` (113 figures)

| Compression | Build | ms_png median | ms_png p90 | Sum ms_png | Bytes median | Bytes p90 | Bytes total | Sum ms_total | Wall s |
|---|---|---|---|---|---|---|---|---|---|
| balanced | before | 4.37 | 6.97 | 528 | 19,003 | 29,920 | 2,374,536 | 1,235 | 1.27 |
| balanced | **after** | **2.19** | **2.56** | **251** | **18,846** | **31,151** | **2,346,627** | **863** | **0.90** |
| balanced | alternative: level 5 | 2.47 | 3.46 | 296 | 17,770 | 30,032 | 2,249,669 | 935 | 0.98 |
| fast | before | 1.17 | 1.52 | 135 | 31,830 | 59,291 | 3,861,752 | 847 | 0.89 |
| fast | after | 0.53 | 0.71 | 62 | 57,523 | 95,592 | 7,140,148 | 702 | 0.74 |
| high | before | 9.40 | 14.45 | 1,124 | 19,336 | 30,410 | 2,396,896 | 1,853 | 1.89 |
| high | after | 15.39 | 22.59 | 1,772 | 15,966 | 23,936 | 1,916,719 | 2,425 | 2.46 |

#### `--route auto` (196 of 200 figures render; 108 native)

| Compression | Build | ms_png median | ms_png p90 | Sum ms_png | Bytes median | Bytes p90 | Bytes total | Sum ms_total | Wall s |
|---|---|---|---|---|---|---|---|---|---|
| balanced | before | 4.24 | 6.48 | 893 | 17,842 | 41,648 | 4,171,119 | 8,456 | 8.50 |
| balanced | **after** | **2.18** | **2.77** | **448** | **17,386** | **40,925** | **4,156,760** | **8,137** | **8.17** |
| balanced | alternative: level 5 | 2.51 | 3.56 | 530 | 16,670 | 38,691 | 3,983,809 | 8,296 | 8.33 |
| fast | before | 1.05 | 1.42 | 215 | 29,490 | 59,938 | 6,725,801 | 8,185 | 8.22 |
| fast | after | 0.55 | 0.81 | 120 | 53,800 | 98,909 | 12,174,577 | 8,066 | 8.10 |
| high | before | 9.08 | 15.71 | 1,937 | 18,032 | 42,074 | 4,214,853 | 9,758 | 9.80 |
| high | after | 14.45 | 24.31 | 3,019 | 14,772 | 31,249 | 3,330,513 | 10,927 | 10.97 |

Default (`balanced`): PNG step 4.37 to 2.19 ms per native figure (median),
2.2 ms saved; the native corpus's summed render time 1,235 to 863 ms.

### Encoder-only sweep (selection)

The 113 native PNGs decoded and re-encoded in a scratch program with png
0.18.1, best of 5 (first sweep) or 15 (repeats) encodes per figure, median
and p90 over figures; the RGB copy is not included. Three repeats of the
close candidates agreed within 0.05 ms.

| Setting | ms median | ms p90 | Bytes median | Bytes p90 | Bytes total |
|---|---|---|---|---|---|
| RGBA level 6 adaptive (old balanced) | 3.83 | 5.05 | 19,003 | 29,920 | 2,374,536 |
| RGBA fdeflate adaptive (old fast) | 0.56 | 0.68 | 31,830 | 59,291 | 3,861,752 |
| RGBA level 9 adaptive (old high) | 8.78 | 12.04 | 19,336 | 30,410 | 2,396,896 |
| RGB fdeflate Up | 0.19 | 0.33 | 57,523 | 95,592 | 7,140,148 |
| RGB fdeflate adaptive | 0.45 | 0.55 | 29,719 | 55,374 | 3,585,280 |
| RGB level 1 Up | 0.66 | 0.91 | 25,451 | 39,794 | 3,115,248 |
| RGB level 2 Up | 1.87 | 2.17 | 18,846 | 31,151 | 2,346,627 |
| RGB level 3 Up | 2.08 | 3.10 | 18,147 | 30,485 | 2,289,571 |
| RGB level 4 Up | 2.12 | 3.29 | 17,875 | 30,182 | 2,266,282 |
| RGB level 5 Up | 2.14 | 2.61 | 17,770 | 30,032 | 2,249,669 |
| RGB level 6 Up | 2.78 | 3.72 | 17,779 | 29,853 | 2,242,527 |
| RGB level 4 no filter | 2.04 | 2.49 | 17,692 | 26,587 | 2,150,751 |
| RGB level 9 Up | 6.72 | 9.54 | 17,811 | 30,042 | 2,255,733 |
| RGB level 9 adaptive | 7.45 | 10.92 | 18,242 | 28,952 | 2,269,723 |
| RGB level 9 no filter | 6.54 | 9.13 | 15,966 | 23,936 | 1,928,285 |

Level 1 is the miniz fast path and fails the size rule (34% larger).

### Pixels unchanged

- Realistic corpus: every PNG from the old binary and from the new one at
  `fast`, `balanced` and `high`, for `--route native` (113) and `--route
  auto` (196), decoded with the png crate to straight RGBA8 and compared
  byte for byte: 927 of 927 identical, all written as RGB. Nine figures
  (every 14th native figure) were also decoded with a standard-library-only
  Python decoder (zlib plus the five PNG filters), old against new
  `balanced` and `high`: identical.
- Quick benchmark (rule 3), `python3 bench/run.py --mocks
  .../plotly.js/test/image/mocks --limit 30 --sample 5 --skip-kaleido`,
  runs `phase4/d8-quick-before` (old binary) and `phase4/d8-quick` (new,
  first-choice levels; pixels do not depend on the level): within 0.1% of
  pixels 80.0% before and after, within 1% 96.7% before and after,
  pixel-exact 3.3% both; the 31 output PNGs decode to identical pixels.
- Unit tests in `output.rs`: an opaque pixmap is written as RGB and decodes
  to its own bytes at every setting; a pixmap with one half-transparent
  pixel in its last row stays RGBA and decodes to the demultiplied pixels.
- No test or stored hash compares PNG bytes (SVG hashes are unaffected), so
  nothing needed re-blessing.
