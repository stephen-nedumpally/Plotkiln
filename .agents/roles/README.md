# Agent roles

Each phase of Plotkiln is done by agents in these roles. A brief says what
the role reads, what it does, what it must not do, and what it hands back.
Start every agent by pointing it at `AGENTS.md`, the current phase's plan and
its role file. Reviewers work read-only and report; the implementer fixes.

| Role | File | When |
|---|---|---|
| Planner | `planner.md` | Start of each phase |
| Implementer | `implementer.md` | Building the phase's deliverables and fixing review findings |
| Rust reviewer | `rust-reviewer.md` | After implementation, on `crates/` |
| JavaScript reviewer | `js-reviewer.md` | After implementation, on `js/src/` |
| Benchmark reviewer | `bench-reviewer.md` | After implementation, on `bench/` and the published numbers |

Findings format, shared by all reviewers (one block per finding):

```
[severity: high|medium|low] path:line  short title
What is wrong, and the input that shows it (a mock name, a figure, a command).
Suggested fix, in one or two sentences.
```

High means wrong output, a crash, a hang, unsafe behaviour or a misleading
benchmark number. Medium means a likely bug or a gap a user will hit. Low
means clarity, naming or minor cost. Reviewers report only what they have
checked against the code or by running it; guesses are marked as such.
