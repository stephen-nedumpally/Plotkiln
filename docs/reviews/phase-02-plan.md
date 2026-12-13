# Phase 2 plan review

Date: 2026-12-13. The draft plan (v1) was read by four reviewer agents, each
from one angle, with the repository, the pinned plotly.js source and the
release binary available read-only. They wrote 45 findings. This page
records each finding and what was decided; the revised plan is
`docs/plan/phase-02.md` (v2).

Status words: **adopted** (in v2 as proposed), **adapted** (in v2 in a
changed form, reason given), **deferred** (moved to a named later phase),
**declined** (not taken, reason given).

## What changed between v1 and v2

| Area | v1 | v2 |
|---|---|---|
| Defaults | generated from `plot-schema.json`; templates merged under the figure | static leaves generated; computed defaults hand-ported; `coerce` with per-attribute template lookup |
| Gate | separate pre-pass over the JSON | a by-product of the defaults pass: consumed keys, unknown keys, unsupported values |
| Margins | automargin out of scope | margin solver and layout loop in scope (the default legend needs them) |
| Ground truth | tick values parsed from fallback SVG | plotly.js internals dumped from the fallback as golden JSON |
| Routing | `--route`, reuse `unsupported` | typed `Route`, stable reason codes, `not_eligible` kind, kill switch, retry on fallback, lazy engine |
| `auto` | may switch proven sets this phase | stays on the fallback all phase; decided in phase 3 with an exact-match rule |
| Realistic corpus | plotly.express with Kaleido references | template proxy corpus without pandas; the real one moves to phase 3 |
| Targets | warm < 10 ms, cold < 50 ms | warm < 10 ms at 700x500, scale 1, up to 1k points; cold < 25 ms; scale and point series reported apart |
| Carry-overs | memory, text study, tail profiling | memory only; the other two moved to phase 3 |

## Architecture (A1 to A10)

| Id | Sev | Finding | Decision |
|---|---|---|---|
| A1 | high | plotly.js applies templates per attribute in `coerce`, with trace-template cycling and `xaxis2` inheriting `xaxis`; a pre-merge breaks these and drags unused template keys into the gate | adopted: port `coerce`, `traceTemplater`, `newContainer` (D2) |
| A2 | high | Key defaults are computed at run time (mode from point count, colours from colorway, grid colour mixed from background), so the schema alone is wrong | adopted: static leaves generated (D3), computed defaults hand-ported (D2) |
| A3 | high | A separate gate drifts from the defaults code and cannot see resolved values; `legendgroup` is not inert | adopted: gate is the defaults pass, one registry (decision 2) |
| A4 | high | The default legend pushes margins through `autoMargin`; autorange padding depends on axis length | adopted: margin solver and layout loop (D5) |
| A5 | med | No trace-module interface, calcdata, axis ids or draw layer for later phases | adopted: `TraceModule` trait, axis-type enum, calc stage, draw tree |
| A6 | med | Route API underspecified: free-text reasons, `decide` without the request | adopted: typed `Route`, reason codes, `feature_set`, retry on fallback (D1) |
| A7 | med | Reusing `unsupported` overloads a stable kind; report schema rejects new fields | adopted: `not_eligible` kind, schemas updated (D1, D14) |
| A8 | med | Parsing ticks out of SVG is lossy and ties unit tests to QuickJS | adopted: `__plotkiln_inspect` and committed goldens (D9) |
| A9 | low | `render` always re-serialises the JSON; SVG skips the font check | adopted: native takes the `Value`; fonts checked for native SVG too |
| A10 | low | "Same element structure" is open-ended | adopted: compare a few anchors only (decision 3) |

## Performance (P1 to P10)

Measurements by the reviewer on this machine: encode on eligible-like
figures is usvg parse 0.5 ms, raster 2.1 ms, PNG at the current level 3.2
ms (0.5 ms at the fast level); font database 3 ms with a warm page cache;
the CLI loads QuickJS (183 to 195 ms) even when not needed; fallback memory
grows over a diverse corpus (26 to 324 MB) but stays flat when the same
figures repeat.

| Id | Sev | Finding | Decision |
|---|---|---|---|
| P1 | high | PNG compression is half of encode and leaves native about 2 ms of layout budget | adapted: `--png-compression` option (D12); default kept this phase because files grow about 1.9x; decided with the numbers |
| P2 | high | The CLI always creates the QuickJS engine, so native cold under 50 ms is impossible | adopted: lazy engine with a test (D1) |
| P3 | med | Encode is one number | adopted: per-stage times (D10) |
| P4 | med | Cost scales with markers; the target needs a figure class | adopted: target at 700x500, scale 1, up to 1k points; point series (D10) |
| P5 | med | Scale 2 costs 3.2x | adopted: separate row |
| P6 | med | Fallback memory grows with diverse figures; native caches must be bounded | adopted: PSS-threshold recycling and a flat-memory check (D13) |
| P7 | low-med | First CJK or emoji glyph costs 15 to 19 ms cold (whole font copied) | deferred to phase 3 (font index), noted in KNOWN_ISSUES |
| P8 | low | Cold font scan 3 ms warm cache, 30 ms cold cache | adopted: define cold as warm page cache; report fonts time |
| P9 | low | The library does not build without the `fallback` feature | adopted: fix and test (D1) |
| P10 | low | Text is shaped twice | declined this phase: 0.4 ms; revisit with profiles |

## Correctness and fidelity (F1 to F14)

| Id | Sev | Finding | Decision |
|---|---|---|---|
| F1 | high | The legend always pushes margins; plot width changes with measured text | adopted (D5) |
| F2 | high | Most defaults are rules in code, plus `cleanLayout` aliases | adopted (D2) |
| F3 | high | Autorange padding uses ppad = max(size/1.6, 3), picks the pair maximising dv/dp, has its own branches for modes | adopted (D4) |
| F4 | high | Autotype samples the first trace, counts numeric strings unless `autotypenumbers` is strict | adopted (D2); `strict` from the template is supported because plotly.py sets it |
| F5 | high | JavaScript rounding and number-to-string differ from Rust (`toFixed`, `Math.round`, exponent forms) | adopted: `jsnum.rs` with tests (D4) |
| F6 | med | Tick count follows axis length: constrain(len/80 or len/40, 4, 9) + 1 | adopted (D4) |
| F7 | med | x tick labels auto-rotate on overlap | adopted (D4) |
| F8 | med | Grid at zero dropped when zeroline shows; zeroline rules; no half-pixel snapping in export | adopted (D7) |
| F9 | med | Scatter drawing details (miter limit, group opacity, dash scaling, radius rounding, line simplification, legend clamps) | adopted (D6, D8) |
| F10 | med | Legend constants; grouped order with `legendgroup`; when showlegend defaults on | adopted (D8) |
| F11 | med | Text constants and pseudo-HTML in titles and names | adopted for plain text; rich text is a gate reason (D7) |
| F12 | med | Fallback SVG holds rounded values; native must reuse the shim's text geometry | adopted (D9, D7) |
| F13 | low | plotly.express needs pandas | adopted: proxy corpus without pandas (D11) |
| F14 | high | plotly.py's template has many sections that do not apply | adopted: template keys read only when coerced (D2) |

The fidelity reviewer's list of gate reasons was adopted as the "Gate
reasons" section of the plan.

## Scope and risk (S1 to S11)

| Id | Sev | Finding | Decision |
|---|---|---|---|
| S1 | high | Real eligible set is 27 to 71 mocks, and 0 plotly.py figures without template and automargin support | adopted: template-aware defaults, margin solver, proxy corpus |
| S2 | high | Run the gate first and let the counts reshape the plan | adopted: work-order step 1 with a checkpoint |
| S3 | high | A 1% pixel gate lets wrong tick labels through; auto must not switch yet | adopted: exact internal comparison, `auto` off, kill switch, retry on fallback (decision 5) |
| S4 | med | Exit criteria weaker than the bar for auto, and noisy on small sets | adopted: k/n counts, floor vs auto rule separated |
| S5 | high | The phase-5 rule cannot be judged as written | adopted: measurable form in the plan; plotly-print install to be asked by phase 4 |
| S6 | med | 10 ms is mostly encode | adopted with P1 and P3 |
| S7 | med | Full SVG structure parity is a hidden cost | adopted (decision 3) |
| S8 | med | Generated defaults give false confidence | adopted with A2 |
| S9 | med | Ported code needs plotly.js's MIT notice; d3-format would add a BSD notice | adopted: notices in ported files and THIRD_PARTY; d3-format deferred |
| S10 | med | The realistic corpus costs too much now | adopted: proxy now, real corpus phase 3 |
| S11 | low | Text study and tail profiling do not serve phase 2 | adopted: moved to phase 3; memory kept |

## Open questions, as answered

1. **Bar now?** No, all four agreed. Bar adds cross-trace calculation and is
   mostly on category axes; the trait hooks are defined now, bar comes in
   phase 3.
2. **Automargin now?** Yes for the margin solver, because the legend needs
   it. Axis automargin as a push source is a should-have, with a gate reason
   when it would move a margin.
3. **SVG text?** Yes, behind a draw tree; parse is about 0.5 ms.
4. **Fallback as ground truth?** Yes for layout numbers, through internals
   not SVG; it is blind to errors both share, so baseline and Kaleido
   comparisons stay.
5. **Too large?** Yes. Cut: realistic corpus with pandas, text study, tail
   profiling, d3-format, full SVG parity, turning on `auto`. Never cut: the
   gate, exact tick and label checks, per-stage timing.
