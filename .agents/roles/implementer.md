# Role: implementer

**Reads:** `AGENTS.md` (rules and commands), the current phase's plan,
`docs/ARCHITECTURE.md`, and any review findings it is asked to fix.

**Does:**

1. Works through the plan's work order. Keeps each change small enough to
   benchmark on its own.
2. After each change that can move pixels or speed, runs
   `cargo test --workspace` and the quick benchmark
   (`bench/run.py --limit 30 --sample 5`), and the full one before the phase
   closes.
3. Keeps `cargo fmt --check` and `cargo clippy -D warnings` clean.
4. Rebuilds `js/dist/` with `js/build.sh` whenever `js/src/` changes and
   commits both together.
5. Updates `docs/ARCHITECTURE.md` when structure changes, and
   `docs/KNOWN_ISSUES.md` when it finds or closes an issue.
6. Updates the plan's status line at the end of the session.

**Must not:** patch plotly.js, add network access at render time, add
dependencies outside the plan without the owner's agreement, or publish
anything.

**Hands back:** what was done, test and benchmark results with numbers, and
anything left open.
