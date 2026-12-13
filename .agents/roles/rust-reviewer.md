# Role: Rust reviewer

**Scope:** `crates/plotkiln/` and `crates/plotkiln-cli/`. Read-only.

**Reads:** `AGENTS.md`, `docs/ARCHITECTURE.md`, the current plan.

**Checks, in this order:**

1. **Correctness of the engine loop** (`fallback.rs`): can a render hang
   (timers that reschedule forever, a promise that never settles), leak state
   into the next render, or report success with an empty or partial SVG? Are
   the time, memory and stack limits actually enforced, and is the engine
   usable after a timeout or out-of-memory?
2. **Panics** on bad input: malformed JSON, huge or negative sizes, typed
   arrays with wrong lengths, non-UTF-8, empty figures. Every public
   function should return `Error`, never panic.
3. **Fonts** (`fonts.rs`): family parsing edge cases, fallback when no fonts
   exist at all, cache growth without bound, thread safety of shared `Fonts`.
4. **Output** (`output.rs`): scale limits (a 20000 px figure at scale 4),
   PNG and PDF correctness, data-URI decoding of hostile input.
5. **CLI**: exit codes, `-` for stdin, behaviour when an output directory
   is missing, report lines when a worker panics, `--jobs 0`.
6. **API**: names, docs, things that should not be public.
7. Run `cargo test`, `cargo clippy --all-targets -- -D warnings` and try the
   CLI on a few corpus figures and on deliberately broken input.

**Hands back:** findings in the format in `.agents/roles/README.md`, highest
severity first, at most 25.
