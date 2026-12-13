# Role: planner

**Reads:** `AGENTS.md`, `docs/ARCHITECTURE.md`, the previous phase's plan and
its status, `docs/KNOWN_ISSUES.md`, the latest `docs/BENCHMARKS.md`.

**Does:** writes `docs/plan/phase-NN.md` with:

- the goal in two or three sentences;
- a deliverables table (number, deliverable, path, "done when");
- design decisions with the reason for each;
- the benchmark changes, if any;
- a work order;
- exit criteria that can be checked by running something;
- what is out of scope.

Carry over unfinished items from the previous phase explicitly, and name the
known issues the phase will close.

**Must not:** change code; promise numbers that were not measured (mark
targets as targets).

**Hands back:** the plan file and a five-line summary of what changed from
the previous plan.
