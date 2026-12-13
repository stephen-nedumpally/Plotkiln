#!/usr/bin/env python3
"""Speed, size and memory of the native route (week 2, D10, D12, D13).

    cargo build --release -p plotkiln-cli
    python3 bench/native_bench.py --md bench/results/week2/native-bench.md \\
        --json bench/results/week2/native-bench.json

What it measures, all on this machine, one worker, PNG output:

* Eligibility: every figure is rendered once with `--route native`; the ones
  the gate accepts form the native set. Refusals are counted by reason.
* Warm: one `plotkiln batch` process renders each figure of the native set
  `--repeat` times in a row at 700x500, scale 1. The first render of each
  figure is dropped (it pays for first use of the font cache); the figure's
  time is the median of the rest. The row reports the median and the 90th
  percentile over figures, and the median of every pipeline stage
  (`prepare`, `defaults`, `layout`, `svg_write`, `svg_parse`, `raster`,
  `png`).
* Cold: `plotkiln render` as a new process for a sample of the native set,
  `--cold-runs` times each, wall clock from process start to exit (font
  database load, parse, render, write). The figure's time is its median.
* Scale 2: the warm row again at `--scale 2`.
* Points: synthetic scatter figures with 150, 1k, 5k and 20k markers, warm.
* Compression (D12): the warm row at `--png-compression fast`, `balanced`
  and `high`, with the median PNG size beside the time.
* Memory (D13): the native batch over the whole input set three times in one
  process each, peak RSS and peak PSS per run (sampled from /proc), and the
  spread between runs.

Standard library only. Counts are written as k/n.
"""

import argparse
import json
import os
import random
import statistics
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
BINARY = os.path.join(ROOT, "target", "release", "plotkiln")
TEST_FIGURES = os.path.join(ROOT, "crates", "plotkiln", "tests", "figures", "native")
PROXY_LIST = os.path.join(HERE, "corpus", "proxy.txt")
STAGES = ["prepare", "defaults", "native_layout", "svg_write", "svg_parse", "raster", "png"]

sys.path.insert(0, HERE)
from run import tree_pss  # noqa: E402  (PSS of a process tree, from /proc/<pid>/smaps_rollup)


def rss_kb(pid):
    try:
        with open(f"/proc/{pid}/status") as fh:
            for line in fh:
                if line.startswith("VmRSS:"):
                    return int(line.split()[1])
    except OSError:
        pass
    return 0


def load_figures(args):
    out = []
    for d in args.dirs:
        out += sorted(
            os.path.join(d, f) for f in os.listdir(d) if f.endswith(".json") and not f.endswith(".golden.json")
        )
    for lst in args.list:
        with open(lst) as fh:
            out += [os.path.join(ROOT, line.strip()) for line in fh if line.strip()]
    return out


def batch(paths, extra, repeat=1, memory=False):
    """Run one `plotkiln batch` process (one worker) and return its report rows."""
    with tempfile.TemporaryDirectory() as tmp:
        lst = os.path.join(tmp, "list.txt")
        with open(lst, "w") as fh:
            for p in paths:
                for _ in range(repeat):
                    fh.write(p + "\n")
        report = os.path.join(tmp, "report.jsonl")
        cmd = [BINARY, "batch", "--list", lst, "--no-write", "-j", "1", "--report", report] + extra
        proc = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        peak_rss = peak_pss = 0
        if memory:
            while proc.poll() is None:
                peak_rss = max(peak_rss, rss_kb(proc.pid) * 1024)
                peak_pss = max(peak_pss, tree_pss(proc.pid) or 0)
                time.sleep(0.005)
        _, err = proc.communicate()
        if proc.returncode not in (0, 1, 2) or not os.path.exists(report):
            sys.exit(f"plotkiln batch failed ({proc.returncode}): {err[-2000:]}")
        with open(report) as fh:
            rows = [json.loads(line) for line in fh if line.strip()]
    return rows, {"peak_rss": peak_rss, "peak_pss": peak_pss}


def quantile(values, q):
    v = sorted(values)
    if not v:
        return None
    return v[min(len(v) - 1, int(round(q * (len(v) - 1))))]


def warm(paths, extra, repeat):
    rows, _ = batch(paths, ["--route", "native"] + extra, repeat=repeat)
    per_fig = {}
    for r in rows:
        per_fig.setdefault(r["input"], []).append(r)
    totals, stages, sizes, slow = [], {s: [] for s in STAGES}, [], []
    for name, runs in per_fig.items():
        runs = [r for r in runs[1:] if r["ok"]]
        if not runs:
            continue
        totals.append(statistics.median(r["ms_total"] for r in runs))
        slow.append((totals[-1], os.path.relpath(name, ROOT),
                     {st: statistics.median(r.get("ms_" + st) or 0 for r in runs) for st in ("svg_parse", "raster", "png")}))
        sizes.append(runs[0]["bytes"])
        for s in STAGES:
            vals = [r.get("ms_" + s) for r in runs if r.get("ms_" + s) is not None]
            if vals:
                stages[s].append(statistics.median(vals))
    return {
        "figures": len(totals),
        "median_ms": statistics.median(totals),
        "p90_ms": quantile(totals, 0.9),
        "max_ms": max(totals),
        "under_10ms": sum(t < 10 for t in totals),
        "png_bytes_median": statistics.median(sizes),
        "stages_ms": {s: round(statistics.median(v), 3) for s, v in stages.items() if v},
        "slowest": [{"ms": round(t, 2), "figure": n, **{k: round(v, 2) for k, v in st.items()}}
                    for t, n, st in sorted(slow, reverse=True)[:5]],
    }


def fallback_warm(paths, repeat):
    """The fallback route on the same set, one engine, first render of each figure dropped."""
    rows, _ = batch(paths, ["--route", "fallback"], repeat=repeat)
    per_fig = {}
    for r in rows:
        per_fig.setdefault(r["input"], []).append(r)
    totals = [statistics.median(x["ms_total"] for x in runs[1:] if x["ok"])
              for runs in per_fig.values() if any(x["ok"] for x in runs[1:])]
    return {"figures": len(totals), "median_ms": statistics.median(totals), "p90_ms": quantile(totals, 0.9)}


def kaleido_warm(paths, python, plotlyjs):
    """Kaleido (Chrome) on the same set, one instance, after one untimed warm-up figure."""
    with tempfile.TemporaryDirectory() as tmp:
        lst = os.path.join(tmp, "list.txt")
        with open(lst, "w") as fh:
            fh.write("\n".join(paths) + "\n")
        cmd = [python, os.path.join(HERE, "kaleido_worker.py"), "warm", "--list", lst, "--out-dir", tmp,
               "--plotlyjs", plotlyjs, "--warmup", os.path.join(ROOT, "tests", "figures", "scatter.json")]
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=3600)
    rows = [json.loads(line) for line in r.stdout.splitlines() if line.strip()]
    totals = [x["ms_total"] for x in rows if x.get("ok")]
    if not totals:
        return None
    return {"figures": len(totals), "of": len(paths), "median_ms": statistics.median(totals),
            "p90_ms": quantile(totals, 0.9)}


def cold(paths, runs, extra):
    per_fig = []
    with tempfile.TemporaryDirectory() as tmp:
        out = os.path.join(tmp, "out.png")
        for p in paths:
            times = []
            for _ in range(runs):
                t = time.perf_counter()
                r = subprocess.run([BINARY, "render", p, "-o", out, "--route", "native"] + extra,
                                   capture_output=True)
                times.append((time.perf_counter() - t) * 1000)
                if r.returncode != 0:
                    sys.exit(f"cold render failed: {p}: {r.stderr.decode()[-500:]}")
            per_fig.append(statistics.median(times))
    return {
        "figures": len(per_fig),
        "runs_each": runs,
        "median_ms": statistics.median(per_fig),
        "p90_ms": quantile(per_fig, 0.9),
        "max_ms": max(per_fig),
        "under_25ms": sum(t < 25 for t in per_fig),
    }


def point_figures(tmp):
    rnd = random.Random(20261213)
    out = {}
    for n in (150, 1000, 5000, 20000):
        fig = {
            "data": [{
                "type": "scatter",
                "mode": "markers",
                "x": [round(rnd.uniform(0, 100), 4) for _ in range(n)],
                "y": [round(rnd.gauss(50, 15), 4) for _ in range(n)],
            }],
            "layout": {"title": {"text": f"{n} markers"}},
        }
        path = os.path.join(tmp, f"points_{n}.json")
        with open(path, "w") as fh:
            json.dump(fig, fh)
        out[n] = path
    return out


def eligibility(paths):
    rows, _ = batch(paths, ["--route", "native"])
    ok, reasons, errors = [], {}, []
    for r in rows:
        if r["ok"]:
            ok.append(r["input"])
        elif r["error_kind"] == "not_eligible":
            reason = r.get("route_reason") or "unknown"
            reasons[reason] = reasons.get(reason, 0) + 1
        else:
            reason = "unsupported_by_both_routes" if "unsupported trace type" in (r["error"] or "") else None
            if reason:
                reasons[reason] = reasons.get(reason, 0) + 1
            else:
                errors.append((r["input"], r["error_kind"], (r["error"] or "")[:200]))
    return ok, dict(sorted(reasons.items(), key=lambda kv: -kv[1])), errors


def md(res):
    e = res["eligibility"]
    lines = [
        "## Native route benchmark",
        "",
        f"Machine: {res['machine']}. One worker, PNG, `--no-write` for warm rows. "
        f"Native set: {e['native']}/{e['figures']} figures; native errors: {len(e['errors'])}.",
        "",
        "| Row | Figures | Median ms | p90 ms | Max ms | Within target | PNG bytes (median) |",
        "|---|---|---|---|---|---|---|",
    ]

    def row(name, w, target_key, target_label):
        within = f"{w[target_key]}/{w['figures']} {target_label}" if target_key else ""
        size = w.get("png_bytes_median", "")
        lines.append(f"| {name} | {w['figures']} | {w['median_ms']:.2f} | {w['p90_ms']:.2f} | "
                     f"{w['max_ms']:.2f} | {within} | {size} |")

    row("Warm 700x500 scale 1, balanced", res["warm"], "under_10ms", "under 10 ms")
    row("Cold 700x500 scale 1 (new process)", res["cold"], "under_25ms", "under 25 ms")
    row("Warm 700x500 scale 2", res["warm_scale2"], "under_10ms", "under 10 ms")
    for n, w in res["points"].items():
        row(f"Warm {n} markers", w, "under_10ms", "under 10 ms")
    lines += [
        "",
        "### Warm stage medians (ms)",
        "",
        "| Stage | " + " | ".join(STAGES) + " |",
        "|---|" + "---|" * len(STAGES),
    ]
    for name, w in [("scale 1", res["warm"]), ("scale 2", res["warm_scale2"])] + [
        (f"{n} markers", w) for n, w in res["points"].items()
    ]:
        lines.append(f"| {name} | " + " | ".join(str(w["stages_ms"].get(s, "")) for s in STAGES) + " |")
    ss = res["same_set"]
    lines += ["", "### Same set at each figure's own size, warm (native set)", "",
              "| Renderer | Figures | Median ms | p90 ms | Native speed-up (median) |", "|---|---|---|---|---|"]
    for name, key in [("plotkiln native", "native"), ("plotkiln fallback (QuickJS + plotly.js)", "fallback"),
                      ("Kaleido (Chrome)", "kaleido")]:
        w = ss.get(key)
        if w:
            up = w["median_ms"] / ss["native"]["median_ms"]
            lines.append(f"| {name} | {w['figures']} | {w['median_ms']:.2f} | {w['p90_ms']:.2f} | {up:.1f}x |")
    lines += ["", "plotly-print is not installed (the owner is asked by week 4); its published warm time is "
              f"50 to 140 ms, which is {50 / ss['native']['median_ms']:.1f}x to "
              f"{140 / ss['native']['median_ms']:.1f}x the native median above."]
    lines += ["", "### Slowest warm figures, scale 1", "", "| Figure | ms | svg_parse | raster | png |", "|---|---|---|---|---|"]
    lines += [f"| {w['figure']} | {w['ms']} | {w['svg_parse']} | {w['raster']} | {w['png']} |" for w in res["warm"]["slowest"]]
    lines += [
        "",
        "### PNG compression (D12), warm, native set",
        "",
        "| Level | Median ms | p90 ms | png stage ms | PNG bytes (median) |",
        "|---|---|---|---|---|",
    ]
    for level, w in res["compression"].items():
        lines.append(f"| {level} | {w['median_ms']:.2f} | {w['p90_ms']:.2f} | "
                     f"{w['stages_ms'].get('png', '')} | {w['png_bytes_median']} |")
    m = res["memory"]
    lines += [
        "",
        f"### Memory (D13): native batch over all {e['figures']} input figures, three runs",
        "",
        "| Run | Peak RSS MB | Peak PSS MB |",
        "|---|---|---|",
    ]
    for i, r in enumerate(m["runs"], 1):
        lines.append(f"| {i} | {r['peak_rss'] / 1e6:.1f} | {r['peak_pss'] / 1e6:.1f} |")
    lines += ["", f"Spread of peak RSS between runs: {m['rss_spread_pct']:.1f}% (target: within 10%)."]
    lines += ["", "### Gate refusals in the input set", "", "| Reason | Figures |", "|---|---|"]
    lines += [f"| {k} | {v} |" for k, v in e["reasons"].items()]
    return "\n".join(lines) + "\n"


def machine():
    cpu = "unknown CPU"
    try:
        with open("/proc/cpuinfo") as fh:
            for line in fh:
                if line.startswith("model name"):
                    cpu = line.split(":", 1)[1].strip()
                    break
    except OSError:
        pass
    return f"{cpu}, {os.cpu_count()} CPUs"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dirs", nargs="*", help="figure directories (default: the native test figures)")
    ap.add_argument("--list", action="append", default=[], help="file of figure paths relative to the repo root "
                    "(default: bench/corpus/proxy.txt when no directory is given)")
    ap.add_argument("--repeat", type=int, default=6, help="renders per figure in warm rows (first is dropped)")
    ap.add_argument("--cold-sample", type=int, default=15)
    ap.add_argument("--cold-runs", type=int, default=5)
    ap.add_argument("--python", default=os.path.join(HERE, ".venv", "bin", "python"), help="Python with kaleido")
    ap.add_argument("--plotlyjs", default="/home/claude/plotly/plotly.js/dist/plotly.min.js",
                    help="plotly.js build at the pinned commit, for Kaleido")
    ap.add_argument("--skip-kaleido", action="store_true")
    ap.add_argument("--md")
    ap.add_argument("--json")
    args = ap.parse_args()
    if not args.dirs and not args.list:
        args.dirs, args.list = [TEST_FIGURES], [PROXY_LIST]
    if not os.path.exists(BINARY):
        sys.exit("build first: cargo build --release -p plotkiln-cli")

    paths = load_figures(args)
    native, reasons, errors = eligibility(paths)
    print(f"native set: {len(native)}/{len(paths)}; errors {len(errors)}", file=sys.stderr)
    size = ["--width", "700", "--height", "500"]
    res = {
        "machine": machine(),
        "eligibility": {"figures": len(paths), "native": len(native), "reasons": reasons, "errors": errors},
    }
    res["warm"] = warm(native, size, args.repeat)
    step = max(1, len(native) // args.cold_sample)
    res["cold"] = cold(native[::step][: args.cold_sample], args.cold_runs, size)
    res["warm_scale2"] = warm(native, size + ["--scale", "2"], args.repeat)
    with tempfile.TemporaryDirectory() as tmp:
        res["points"] = {n: warm([p], size, args.repeat) for n, p in point_figures(tmp).items()}
    res["compression"] = {lv: warm(native, size + ["--png-compression", lv], args.repeat)
                          for lv in ("fast", "balanced", "high")}
    own = warm(native, [], args.repeat)
    res["same_set"] = {"native": own, "fallback": fallback_warm(native, 3)}
    if not args.skip_kaleido and os.path.exists(args.python) and os.path.exists(args.plotlyjs):
        res["same_set"]["kaleido"] = kaleido_warm(native, args.python, args.plotlyjs)
    runs = [batch(paths, ["--route", "native"], memory=True)[1] for _ in range(3)]
    rss = [r["peak_rss"] for r in runs]
    res["memory"] = {"runs": runs, "rss_spread_pct": (max(rss) - min(rss)) / min(rss) * 100 if min(rss) else 0}

    text = md(res)
    if args.md:
        with open(args.md, "w") as fh:
            fh.write(text)
    if args.json:
        with open(args.json, "w") as fh:
            json.dump(res, fh, indent=1)
    print(text)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
