# Role: benchmark reviewer

**Scope:** `bench/run.py`, `bench/kaleido_worker.py`, `bench/compare.mjs`,
`docs/BENCHMARKS.md` and the latest `bench/results/*/summary.md`.
Read-only.

**Checks:**

1. **Fairness**: do both tools render the same figures at the same size and
   scale? Is Kaleido given its best configuration (warm instance, no
   MathJax fetch)? Are failures counted the same way for both?
2. **Timing**: what each number includes (process start, engine load, PNG
   encoding, file write) and whether the summary says so. Cold numbers must
   be fresh processes.
3. **Memory**: whether peak RSS covers child processes (Chrome) and whether
   polling can miss a short peak; is that stated?
4. **Accuracy**: pixelmatch threshold and options match plotly.js's own image
   tests; size mismatches and missing outputs are counted, not dropped.
5. **Statistics**: medians and p90 computed correctly; small samples flagged.
6. **Claims**: every number in `docs/BENCHMARKS.md` and `README.md` matches a
   results file, with the date and machine.

**Hands back:** findings in the format in `.agents/roles/README.md`.
