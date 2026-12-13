#!/usr/bin/env python3
"""Memory of one fallback worker over a long run (phase 2, D13).

    python3 bench/fallback_memory.py --list bench/results/phase1/corpus.txt \\
        --md bench/results/phase2/fallback-memory.md

One `plotkiln batch` process with one worker renders every figure of the
list with `--route fallback` (one QuickJS engine, reused). The process's
PSS is sampled every few milliseconds; each sample is placed at a figure
index by adding up the per-figure times in the report, and the series is
reported as the highest PSS in each block of 50 figures.

Run it once per setting given with --setting (extra CLI arguments, for
example "--engine-recycle-mb 0" or "--engine-recycle-mb 256"), so the
settings can be compared on the same list. Standard library only.
"""

import argparse
import json
import os
import shlex
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
BINARY = os.path.join(ROOT, "target", "release", "plotkiln")
sys.path.insert(0, HERE)
from run import tree_pss  # noqa: E402

BLOCK = 50


def run(paths, extra):
    with tempfile.TemporaryDirectory() as tmp:
        lst = os.path.join(tmp, "list.txt")
        with open(lst, "w") as fh:
            fh.write("\n".join(paths) + "\n")
        report = os.path.join(tmp, "report.jsonl")
        cmd = [BINARY, "batch", "--list", lst, "--no-write", "-j", "1", "--route", "fallback",
               "--report", report] + extra
        t0 = time.perf_counter()
        proc = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        samples = []
        while proc.poll() is None:
            samples.append((time.perf_counter() - t0, tree_pss(proc.pid)))
            time.sleep(0.01)
        wall = time.perf_counter() - t0
        _, err = proc.communicate()
        if not os.path.exists(report):
            sys.exit(f"plotkiln batch wrote no report ({proc.returncode}): {err[-1000:]}")
        with open(report) as fh:
            rows = [json.loads(line) for line in fh if line.strip()]
    # each sample goes to the figure that had started last when it was
    # taken (report field ms_start: ms since the batch process started; the
    # process starts a few ms after t0, so samples land at most that early)
    starts = [r["ms_start"] / 1e3 for r in rows]
    nblocks = (len(rows) + BLOCK - 1) // BLOCK
    blocks = [0] * nblocks
    i = 0
    for ts, pss in samples:
        while i + 1 < len(starts) and ts >= starts[i + 1]:
            i += 1
        b = i // BLOCK
        blocks[b] = max(blocks[b], pss)
    actions = [{"trim": 0, "recycle": 0} for _ in range(nblocks)]
    for k, r in enumerate(rows):
        a = r.get("memory_action")
        if a in ("trim", "recycle"):
            actions[k // BLOCK][a] += 1
    loads = sum(1 for r in rows if r.get("ms_engine_load") is not None)
    ms = sorted(r["ms_total"] for r in rows if r["ok"])
    return {
        "figures": len(rows),
        "ok": sum(r["ok"] for r in rows),
        "wall_s": wall,
        "median_ms": ms[len(ms) // 2] if ms else float("nan"),
        "engine_loads": loads,
        "peak_pss": max((p for _, p in samples), default=0),
        "block_peak_pss": blocks,
        "block_actions": actions,
        "trims": sum(a["trim"] for a in actions),
        "recycles": sum(a["recycle"] for a in actions),
        "stderr_tail": err.strip().splitlines()[-1:] if err else [],
    }


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--list", required=True, help="file of figure paths (absolute, or relative to the repo root)")
    ap.add_argument("--setting", action="append", help="extra CLI arguments for one run (repeatable)")
    ap.add_argument("--md")
    ap.add_argument("--json")
    args = ap.parse_args()
    with open(args.list) as fh:
        paths = [os.path.join(ROOT, line.strip()) for line in fh if line.strip()]
    settings = args.setting or [""]
    results = {}
    for s in settings:
        print(f"running: {s or '(defaults)'}", file=sys.stderr)
        results[s or "(defaults)"] = run(paths, shlex.split(s))

    lines = ["## Fallback memory over a long run (one worker)", "",
             f"List: {len(paths)} figures. PSS in MB, highest in each block of {BLOCK} figures.", "",
             "| Setting | ok | Wall s | Median ms | Engine loads | Trims | Recycles | Peak PSS MB |",
             "|---|---|---|---|---|---|---|---|"]
    for name, r in results.items():
        lines.append(f"| `{name}` | {r['ok']}/{r['figures']} | {r['wall_s']:.1f} | {r['median_ms']:.1f} | "
                     f"{r['engine_loads']} | {r['trims']} | {r['recycles']} | {r['peak_pss'] / 1e6:.0f} |")
    lines += ["", "| Figures | " + " | ".join(f"`{n}`" for n in results) + " |",
              "|---|" + "---|" * len(results)]
    nblocks = max(len(r["block_peak_pss"]) for r in results.values())
    for b in range(nblocks):
        cells = []
        for r in results.values():
            v = r["block_peak_pss"][b] if b < len(r["block_peak_pss"]) else 0
            acts = r["block_actions"][b] if b < len(r["block_actions"]) else {"trim": 0, "recycle": 0}
            mark = "".join(["t" * acts["trim"], "R" * acts["recycle"]])
            cells.append(f"{v / 1e6:.0f}" + (f" ({mark})" if mark else ""))
        lines.append(f"| {b * BLOCK + 1}-{min((b + 1) * BLOCK, len(paths))} | " + " | ".join(cells) + " |")
    lines += ["", "t: a trim (GC and malloc_trim) after a figure in the block; R: an engine recycle. "
              "The budget acts between figures, so it does not bound the peak inside one figure. "
              "Before any action, two settings differ only by run-to-run noise (about 10 MB here)."]
    text = "\n".join(lines) + "\n"
    if args.md:
        with open(args.md, "w") as fh:
            fh.write(text)
    if args.json:
        with open(args.json, "w") as fh:
            json.dump(results, fh, indent=1)
    print(text)


if __name__ == "__main__":
    main()
