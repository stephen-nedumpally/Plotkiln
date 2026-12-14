# AGENTS.md: how to work on Plotkiln

This file is for any coding agent (Claude Code, Codex, Cursor and others) and
for people new to the repository. Read it fully before changing code. It is
the single source of project rules; `CLAUDE.md` points here.

## What Plotkiln is

A Rust library and CLI that renders Plotly figure JSON to SVG, PNG and PDF
without a browser. Goal: replace Kaleido (headless Chrome, about 370 MB) for
static export, with a 12 MB binary that starts in under half a second and
uses a tenth of the memory, while matching plotly.js pixel for pixel closely
enough that nobody can tell.

Two paths behind one router (details in `docs/ARCHITECTURE.md`):

1. **Fallback:** plotly.js itself in embedded QuickJS with our DOM shim.
   Covers every 2D trace type. Built in phase 1.
2. **Native:** plotly.js's own logic ported to Rust for the most common
   chart types, behind a gate that refuses what it does not draw
   (`crates/plotkiln/src/native/`). Phases 2 to 4 built scatter, bar,
   histogram and box on linear, log, date and category axes, with colour
   scales and colour bars; `auto` uses it for figures whose feature tags
   are all approved.

**Development is paused after phase 4** (owner's decision, 2026-12-14).
No phase is planned and none is in progress; `docs/plan/STATUS.md` says
what was built and lists candidates for anyone who picks the project up.
Do not start a new phase or plan one unless the owner asks.

## Where things are

- Plan for the current phase: `docs/plan/phase-NN.md`. Read the current one
  before you start; it lists deliverables, exit criteria and work order.
- Architecture: `docs/ARCHITECTURE.md`.
- What is known to be wrong: `docs/KNOWN_ISSUES.md`. Check it before
  "fixing" something that is already understood.
- Benchmark method and latest numbers: `docs/BENCHMARKS.md`.
- Agent role briefs: `.agents/roles/*.md`. If you are given a role, read
  its file; it says what to check and what to hand back.
- Planned versus built, phase by phase: `docs/plan/STATUS.md`.
- What reviewers found and how each finding was settled:
  `docs/reviews/phase-NN.md` (finding ids like R3, J12, B7 are used in
  commit messages and the changelog).
- CLI contract: `docs/api/cli.json` (commands, options, exit codes, error
  kinds) and the JSON Schemas beside it for `--report` lines and
  `plotkiln info`. Change these in the same commit as the CLI.
- What changed: `CHANGELOG.md`.
- The documentation website: `docs/*.html`, generated from the files above
  by `python3 docs/site/build.py` (standard library only). Rebuild it after
  editing any of those files and commit the HTML too;
  `python3 docs/site/build.py --check` fails if it is stale. GitHub Pages can
  serve it from the `docs/` folder.

## Build, test, run

```sh
cargo build --release                 # needs only Rust >= 1.80; js/dist is committed
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings

target/release/plotkiln render fig.json -o fig.png
target/release/plotkiln batch figs/ --out-dir out --jobs 4 --report report.jsonl
target/release/plotkiln info
```

Rebuilding the JavaScript bundle (only when `js/src/*.js` or the pinned
plotly.js commit changes; needs Node 18+ and git):

```sh
PLOTLY_SRC=/path/to/plotly.js js/build.sh   # or let it clone into js/.cache
```

Commit `js/dist/fallback.js` and `js/dist/MANIFEST.txt` together with the
`js/src` change that produced them. `cargo build` embeds `fallback.js` with
`include_str!`, so a stale dist file means the binary runs old shim code.

`js/src/sort.js` replaces `Array.prototype.sort` with a port of V8's
algorithm, so comparator call order (and so output) matches Chrome; keep it
first in the bundle.

Quick JavaScript check without Rust: `node js/test/vm_smoke.js <figure.json>`
runs `fallback.js` in a Node vm (no host font measurement, so widths are
estimates).

Native route checks (after `cargo build --release -p plotkiln-cli`):

```sh
python3 tools/make_goldens.py --check        # goldens match plotly.js (plotkiln inspect)
python3 bench/native_diff.py                 # native vs plotly.js internals at SVG anchors
python3 bench/native_pixels.py --threshold 0 # native vs fallback pixels
python3 bench/native_bench.py --skip-kaleido # speed, compression, memory
python3 bench/tag_bench.py --baseline bench/results/phase3/synthetic_baseline.json # speed by tag, auto batches
PLOTLY_JS=/path/to/plotly.js bench/collect_approvals.sh /tmp/approvals # rebuild inputs, run bench/approve.py
python3 bench/test_approve.py                # the approval rule: twin rule, evidence-set cap, two corpora
```

`collect_approvals.sh` needs the Kaleido references of the proxy and
realistic corpora and the evidence set (`bench/corpus/*_refs/`, not
committed; the command is in each corpus README) and writes to
`bench/results/phase4/` unless given another output directory.

A new figure in `crates/plotkiln/tests/figures/native/` needs its golden
(`python3 tools/make_goldens.py`) and its expected scatter paths
(`python3 crates/plotkiln/tests/data/scatter/make_expected.py`). A figure
with a legend also needs plotly.js's legend SVG
(`python3 tools/legend_svg.py <figure.json>`; `--check` compares them all).

Benchmark (see `docs/BENCHMARKS.md` for setup):

```sh
python3 bench/run.py --mocks /path/to/plotly.js/test/image/mocks --run NAME
python3 bench/run.py --mocks ... --limit 30 --sample 5 --run quick   # fast check
# --force replaces an existing bench/results/NAME; Kaleido uses the plotly.js
# build from the same checkout and the run stops if its version differs
```

## Rules

1. **Do not patch plotly.js.** The bundle is built unmodified from the pinned
   commit. Anything plotly.js needs from a browser goes in `js/src/dom.js`
   or `js/src/canvas.js`.
2. **Text is measured in Rust only** (`fonts.rs`), with the same fonts resvg
   draws with. Do not add width estimates in JavaScript except the Node-only
   smoke path.
3. **Every change that can move pixels is benchmarked.** Run at least the
   quick benchmark before and after, and say in the commit message what
   changed in the "within 0.1%" and "within 1%" shares.
4. **No network at render time.** No fetching fonts, images, MathJax or tiles.
5. **Errors have a stable kind.** New failure modes get a variant in
   `error.rs` with a `kind()` name; reports and tests key on it.
6. **Native rendering ships per feature set** only when it meets the rule in
   `docs/plan/phase-02.md` (no anchor mismatches against plotly.js
   internals, pixel scores at least the fallback's), and the router records
   why each figure took its route.
7. **Keep `js/src` free of dependencies.** Plain ES2020 that QuickJS runs.
8. **Public API changes** in `crates/plotkiln/src/lib.rs` need doc comments
   (`#![warn(missing_docs)]`) and an entry in the phase's plan.
9. Do not install new tools or packages beyond those listed in
   `Cargo.toml`, `bench/package.json` and the benchmark setup without the
   owner's agreement. Do not publish to any registry.
10. **Port, do not imitate.** Native code reproduces plotly.js at the
    pinned commit, function by function, and names its source file and
    function. A ported file starts with plotly.js's MIT notice. Widening
    what the native route draws means widening the gate in the same change,
    with test figures and goldens.

## Conventions

- Rust 2021, `rustfmt` defaults, clippy clean with `-D warnings`.
- Errors: `thiserror` in the library, `anyhow` only in the CLI.
- JavaScript: no build step for `js/src`; names exported to Rust start
  with `__plotkiln_`.
- Commit messages: a short subject in the imperative, then a body that says
  what changed, why, how it was checked, and benchmark deltas when pixels or
  speed moved.
- Docs use plain words and real numbers with the date they were measured.

## Workflow the owner asked for

Each phase follows the same loop, so no work is repeated or missed:

1. **Plan:** write or update `docs/plan/phase-NN.md` (deliverables, decisions,
   exit criteria).
2. **Implement** against the plan.
3. **Review:** separate reviewer agents check the work, one per area (Rust,
   JavaScript shim, benchmark), using `.agents/roles/`.
4. **Fix** what they found, or record it in `docs/KNOWN_ISSUES.md` with the
   reason.
5. **Benchmark** and record numbers in `docs/BENCHMARKS.md`.
6. **Document:** record findings in `docs/reviews/phase-NN.md`, update
   `CHANGELOG.md`, `docs/plan/STATUS.md` and any page whose facts changed,
   then rebuild the site.
7. **Commit** with a detailed message, then move to the next phase.
   Development is paused after phase 4: there is no next phase until the
   owner plans one.

A plan is itself reviewed before building starts: several reviewer agents
read it from different angles (architecture, performance, correctness,
scope), and the decisions go in `docs/reviews/phase-NN-plan.md`.

When you finish a session, update the current phase's plan with its status so
the next agent starts from the files, not from memory.
