#!/usr/bin/env python3
"""Speed of the native route by feature tag, synthetic rows and `auto` batches
(phase 3, D11).

    cargo build --release -p plotkiln-cli
    python3 bench/tag_bench.py --md bench/results/phase3/tag-bench.md \\
        --json bench/results/phase3/tag-bench.json \\
        [--baseline bench/results/phase3/synthetic-baseline.json] \\
        [--write-baseline bench/results/phase3/synthetic-baseline.json]

All on this machine, PNG output at 700x500, scale 1, as `native_bench.py`.

* By tag: one `plotkiln batch` process (one worker) renders every figure of
  the realistic corpus that the gate accepts `--repeat` times in a row; the
  first render of each figure is dropped and the figure's time is the median
  of the rest. Each tag's row is the median and p90 (nearest rank) over the
  figures that carry it, with the median of every pipeline stage; `(base)`
  is the figures with no tag, `all` every native figure.
* Compression: the same rows at `--png-compression fast`, with the median
  PNG size beside the time, against the default (`balanced`).
* Synthetic rows: fixed figures (a control, markers at 200 and 1,000, bars
  at 20 and 100 with and without an outline, a fill, a spline and a date
  axis at 1,000 points, and marker styles at 1,000 points), each rendered
  `--synthetic-repeat` times, stage medians. `--write-baseline` stores them;
  `--baseline` compares with a stored run and flags a row whose median is
  more than 15% slower.
* `auto` batches: the whole realistic corpus with `--route auto`, and with
  `--route fallback` for comparison, at `--jobs 1` and `--jobs 4`, one new
  process each: figures per second (wall clock), peak PSS of the process
  tree (sampled every 5 ms) and how many JavaScript engines were loaded.

Percentiles use the nearest rank. Run-to-run noise on this machine is up to
about 10% on medians. Standard library only. Counts are written as k/n.
"""

import argparse
import datetime
import json
import os
import random
import statistics
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from native_bench import BINARY, ROOT, STAGES, batch, machine, quantile  # noqa: E402
from run import tree_pss  # noqa: E402

REALISTIC = os.path.join(HERE, "corpus", "realistic.txt")
SIZE = ["--width", "700", "--height", "500"]
REGRESSION = 0.15


def realistic_paths():
    with open(REALISTIC) as fh:
        return [os.path.join(ROOT, line.strip()) for line in fh if line.strip()]


def per_figure(rows):
    """Report rows of repeated renders -> {path: (median ms, stage medians, png bytes, tags)}."""
    runs = {}
    for r in rows:
        runs.setdefault(r["input"], []).append(r)
    out = {}
    for path, rs in runs.items():
        rs = [r for r in rs[1:] if r["ok"] and r.get("route") == "native"]
        if not rs:
            continue
        stages = {s: statistics.median(r.get("ms_" + s) or 0 for r in rs) for s in STAGES}
        out[path] = (statistics.median(r["ms_total"] for r in rs), stages, rs[0]["bytes"],
                     rs[0].get("features") or [])
    return out


def row(figs):
    totals = [f[0] for f in figs]
    if not totals:
        return {"figures": 0}
    return {
        "figures": len(totals),
        "median_ms": round(statistics.median(totals), 3),
        "p90_ms": round(quantile(totals, 0.9), 3),
        "under_10ms": sum(t < 10 for t in totals),
        "png_bytes_median": statistics.median(f[2] for f in figs),
        "stages_ms": {s: round(statistics.median(f[1][s] for f in figs), 3) for s in STAGES},
    }


def by_tag(paths, extra, repeat):
    rows, _ = batch(paths, ["--route", "native"] + SIZE + extra, repeat=repeat)
    figs = per_figure(rows)
    tags = sorted({t for f in figs.values() for t in f[3]})
    out = {"all": row(list(figs.values())),
           "(base)": row([f for f in figs.values() if not f[3]])}
    for t in tags:
        out[t] = row([f for f in figs.values() if t in f[3]])
    return out


def synthetic_figures(tmp):
    rnd = random.Random(3)
    xs = lambda n: [rnd.random() * 100 for _ in range(n)]
    walk = lambda n: [round(sum(rnd.uniform(-1, 1) for _ in range(5)), 3) for _ in range(n)]
    lay = {"width": 700, "height": 500}
    figs = {
        "control": {"data": [{"y": [1, 3, 2]}]},
        "markers_200": {"data": [{"type": "scatter", "mode": "markers", "x": xs(200), "y": xs(200)}]},
        "markers_1000": {"data": [{"type": "scatter", "mode": "markers", "x": xs(1000), "y": xs(1000)}]},
        "fill_1000": {"data": [{"type": "scatter", "mode": "lines", "y": walk(1000), "fill": "tozeroy"}]},
        "spline_1000": {"data": [{"type": "scatter", "mode": "lines", "y": walk(1000),
                                  "line": {"shape": "spline"}}]},
        "dates_1000": {"data": [{"type": "scatter", "mode": "lines", "y": walk(1000),
                                 "x": [str(datetime.date(2022, 1, 1) + datetime.timedelta(days=i))
                                       for i in range(1000)]}]},
    }
    for n in (20, 100):
        for outline in (False, True):
            m = {"line": {"width": 1, "color": "black"}} if outline else {}
            figs[f"bars_{n}" + ("_outline" if outline else "")] = {
                "data": [{"type": "bar", "x": list(range(n)), "y": xs(n), "marker": m}]}
    styles = {
        "symbol_square": {"symbol": "square"},
        "symbol_star_open": {"symbol": "star-open"},
        "symbol_per_point": {"symbol": [rnd.choice(["circle", "square", "diamond", "x"]) for _ in range(1000)]},
        "color_per_point": {"color": [f"rgb({rnd.randrange(256)},{rnd.randrange(256)},{rnd.randrange(256)})"
                                      for _ in range(1000)]},
        "size_per_point": {"size": [rnd.randrange(3, 15) for _ in range(1000)]},
        "opacity_per_point": {"opacity": [round(rnd.random(), 2) for _ in range(1000)]},
        "outlined": {"line": {"width": 1, "color": "black"}},
    }
    for name, m in styles.items():
        figs["markers_1000_" + name] = {"data": [{"type": "scatter", "mode": "markers",
                                                  "x": xs(1000), "y": xs(1000), "marker": m}]}
    out = {}
    for name, f in figs.items():
        f.setdefault("layout", {}).update(lay)
        p = os.path.join(tmp, name + ".json")
        with open(p, "w") as fh:
            json.dump(f, fh)
        out[name] = p
    return out


def synthetic(repeat):
    with tempfile.TemporaryDirectory() as tmp:
        figs = synthetic_figures(tmp)
        rows, _ = batch(list(figs.values()), ["--route", "native"] + SIZE, repeat=repeat)
        res = per_figure(rows)
        out = {}
        for name, p in figs.items():
            if p not in res:
                out[name] = {"error": "not native"}
                continue
            ms, stages, size, tags = res[p]
            out[name] = {"median_ms": round(ms, 3), "png_bytes": size, "tags": tags,
                         "stages_ms": {s: round(v, 3) for s, v in stages.items()}}
        return out


def auto_batch(paths, route, jobs):
    with tempfile.TemporaryDirectory() as tmp:
        lst = os.path.join(tmp, "list.txt")
        with open(lst, "w") as fh:
            fh.write("\n".join(paths) + "\n")
        report = os.path.join(tmp, "report.jsonl")
        cmd = [BINARY, "batch", "--list", lst, "--no-write", "-j", str(jobs), "--report", report,
               "--route", route] + SIZE
        t0 = time.perf_counter()
        proc = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        peak = 0
        while proc.poll() is None:
            peak = max(peak, tree_pss(proc.pid) or 0)
            time.sleep(0.005)
        wall = time.perf_counter() - t0
        _, err = proc.communicate()
        if proc.returncode not in (0, 1, 2) or not os.path.exists(report):
            sys.exit(f"plotkiln batch failed ({proc.returncode}): {err[-2000:]}")
        with open(report) as fh:
            rows = [json.loads(line) for line in fh if line.strip()]
    ok = [r for r in rows if r["ok"]]
    return {"route": route, "jobs": jobs, "figures": len(rows), "ok": len(ok),
            "native": sum(r.get("route") == "native" for r in ok),
            "wall_s": round(wall, 3), "figures_per_s": round(len(rows) / wall, 2),
            "peak_pss_mb": round(peak / 2**20, 1),
            "engine_loads": sum(r.get("ms_engine_load") is not None for r in rows)}


def compare(syn, baseline):
    flags = {}
    for name, r in syn.items():
        b = baseline.get(name, {})
        if "median_ms" in r and "median_ms" in b and b["median_ms"] > 0:
            change = r["median_ms"] / b["median_ms"] - 1
            flags[name] = {"baseline_ms": b["median_ms"], "change": round(change, 3),
                           "regression": change > REGRESSION}
    return flags


def md(res):
    lines = ["## Native speed by tag, synthetic rows and `auto` batches (phase 3, D11)", "",
             f"Machine: {res['machine']}. PNG at 700x500, scale 1, one worker unless stated. "
             f"Realistic corpus: {res['eligible']} figures the gate accepts.", "",
             "### Realistic corpus by tag (warm, ms)", "",
             "| Tag | Figures | Median | p90 | Under 10 ms | Fast: median | Fast: PNG bytes vs balanced | "
             + " | ".join(STAGES) + " |",
             "|---|---|---|---|---|---|---|" + "---|" * len(STAGES)]
    for tag, r in res["by_tag"].items():
        if not r.get("figures"):
            continue
        f = res["by_tag_fast"].get(tag, {})
        size = (f"{f['png_bytes_median'] / r['png_bytes_median'] - 1:+.0%}"
                if f.get("png_bytes_median") and r.get("png_bytes_median") else "")
        lines.append(f"| {tag} | {r['figures']} | {r['median_ms']} | {r['p90_ms']} | {r['under_10ms']}/{r['figures']} "
                     f"| {f.get('median_ms', '')} | {size} | "
                     + " | ".join(str(r["stages_ms"][s]) for s in STAGES) + " |")
    lines += ["", "### Synthetic rows (warm, ms)", ""]
    if res.get("regressions") is not None:
        bad = [n for n, c in res["regressions"].items() if c["regression"]]
        lines += [f"Against the stored baseline: {len(bad)} of {len(res['regressions'])} rows more than "
                  f"{REGRESSION:.0%} slower" + (f" ({', '.join(bad)})" if bad else "") + ".", ""]
    lines += ["| Figure | Median | PNG bytes | Tags | " + " | ".join(STAGES) + " |",
              "|---|---|---|---|" + "---|" * len(STAGES)]
    for name, r in res["synthetic"].items():
        if "error" in r:
            lines.append(f"| {name} | {r['error']} |")
            continue
        c = (res.get("regressions") or {}).get(name)
        ch = f" ({c['change']:+.0%})" if c else ""
        lines.append(f"| {name} | {r['median_ms']}{ch} | {r['png_bytes']} | {', '.join(r['tags']) or '-'} | "
                     + " | ".join(str(r["stages_ms"][s]) for s in STAGES) + " |")
    lines += ["", "### Whole realistic corpus, one batch process", "",
              "| Route | Jobs | Figures | Native | Figures/s | Peak PSS MB | Engine loads |",
              "|---|---|---|---|---|---|---|"]
    for a in res["auto"]:
        lines.append(f"| {a['route']} | {a['jobs']} | {a['ok']}/{a['figures']} | {a['native']}/{a['figures']} "
                     f"| {a['figures_per_s']} | {a['peak_pss_mb']} | {a['engine_loads']} |")
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--repeat", type=int, default=6, help="renders per figure (first is dropped)")
    ap.add_argument("--synthetic-repeat", type=int, default=11)
    ap.add_argument("--baseline", help="synthetic rows of an earlier run, to flag regressions")
    ap.add_argument("--write-baseline", help="store this run's synthetic rows here")
    ap.add_argument("--md")
    ap.add_argument("--json")
    args = ap.parse_args()

    paths = realistic_paths()
    probe, _ = batch(paths, ["--route", "native"] + SIZE)
    native = [r["input"] for r in probe if r["ok"] and r.get("route") == "native"]
    res = {"machine": machine(), "eligible": f"{len(native)}/{len(paths)}"}
    res["by_tag"] = by_tag(native, [], args.repeat)
    res["by_tag_fast"] = by_tag(native, ["--png-compression", "fast"], args.repeat)
    res["synthetic"] = synthetic(args.synthetic_repeat)
    if args.baseline:
        with open(args.baseline) as fh:
            res["regressions"] = compare(res["synthetic"], json.load(fh)["synthetic"])
    res["auto"] = [auto_batch(paths, route, jobs) for route in ("auto", "fallback") for jobs in (1, 4)]
    if args.write_baseline:
        with open(args.write_baseline, "w") as fh:
            json.dump({"machine": res["machine"], "synthetic": res["synthetic"]}, fh, indent=1, sort_keys=True)
    text = md(res)
    if args.md:
        with open(args.md, "w") as fh:
            fh.write(text)
    else:
        print(text)
    if args.json:
        with open(args.json, "w") as fh:
            json.dump(res, fh, indent=1, sort_keys=True)


if __name__ == "__main__":
    main()
