#!/usr/bin/env python3
"""Speed, size and memory of the native route (phase 2, D10, D12, D13).

    cargo build --release -p plotkiln-cli
    python3 bench/native_bench.py --md bench/results/phase2/native-bench.md \\
        --json bench/results/phase2/native-bench.json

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
* Sets: the warm rows are reported for the whole native set and for each
  part of it: the native test figures (written for the gate, so they flatter
  it), the proxy corpus figures made from plotly.py templates (`tmpl_`) and
  those made with plotly express (`px_`). The phase targets are judged on the
  proxy corpus, and only for figures with up to 1,000 points, which is what
  the target says.
* Cold: `plotkiln render` as a new process for `--cold-sample` figures spread
  evenly over the native set ordered by warm time, `--cold-runs` times each,
  wall clock from process start to exit (font database load, parse, render,
  write). The figure's time is its median. The page cache is warm: the
  binary and the figure were read moments before.
* Scale 2: the warm row again at `--scale 2`.
* Points: synthetic scatter figures with 150, 1k, 5k and 20k markers, warm.
* Compression (D12): the warm row at `--png-compression fast`, `balanced`
  and `high`, with the median PNG size beside the time.
* Memory (D13): one native batch process over the whole input set three
  times in a row, peak RSS and peak PSS for each pass (sampled from /proc
  every 5 ms, placed by the report's `ms_start`), and the spread between
  passes. A process that grows pass after pass is leaking.

Percentiles use the nearest rank (the value at rank ceil(q n)). Run-to-run
noise on this machine is up to about 10% on medians, so differences smaller
than that are not findings.

Standard library only. Counts are written as k/n.
"""

import argparse
import base64
import json
import math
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
    """Nearest-rank percentile: the value at rank ceil(q n), counted from 1."""
    v = sorted(values)
    if not v:
        return None
    return v[max(0, math.ceil(q * len(v)) - 1)]


def part_of(path):
    """Which part of the input a figure belongs to."""
    name = os.path.basename(path)
    if os.path.abspath(path).startswith(TEST_FIGURES + os.sep):
        return "fixtures"
    if name.startswith("tmpl_"):
        return "proxy_tmpl"
    if name.startswith("px_"):
        return "proxy_px"
    return "other"


def point_count(path):
    """Points over all traces (the longest of x and y per trace)."""
    try:
        with open(path) as fh:
            fig = json.load(fh)
    except (OSError, ValueError):
        return 0
    data = fig.get("data") if isinstance(fig, dict) else None
    n = 0
    for t in data if isinstance(data, list) else []:
        if isinstance(t, dict):
            n += max((length(t.get(k)) for k in ("x", "y")), default=0)
    return n


DTYPE_BYTES = {"i1": 1, "u1": 1, "u1c": 1, "i2": 2, "u2": 2, "i4": 4, "u4": 4, "f4": 4, "f8": 8}


def length(v):
    """Length of a data array, plain or typed ({dtype, bdata[, shape]}, base64)."""
    if isinstance(v, list):
        return len(v)
    if isinstance(v, dict) and isinstance(v.get("bdata"), str):
        shape = v.get("shape")
        if isinstance(shape, (int, str)) and str(shape).isdigit():
            return int(shape)
        if isinstance(shape, list) and shape and str(shape[0]).isdigit():
            return int(shape[0])
        size = DTYPE_BYTES.get(v.get("dtype"), 8)
        return len(base64.b64decode(v["bdata"])) // size
    return 0


def summary(per_fig):
    """Median, p90, max and count under 10 ms over a {path: ms} map."""
    totals = list(per_fig.values())
    if not totals:
        return {"figures": 0}
    return {"figures": len(totals), "median_ms": statistics.median(totals), "p90_ms": quantile(totals, 0.9),
            "max_ms": max(totals), "under_10ms": sum(t < 10 for t in totals)}


def warm(paths, extra, repeat):
    rows, _ = batch(paths, ["--route", "native"] + extra, repeat=repeat)
    per_fig = {}
    for r in rows:
        per_fig.setdefault(r["input"], []).append(r)
    totals, stages, sizes, slow, by_fig = [], {s: [] for s in STAGES}, [], [], {}
    for name, runs in per_fig.items():
        runs = [r for r in runs[1:] if r["ok"]]
        if not runs:
            continue
        totals.append(statistics.median(r["ms_total"] for r in runs))
        by_fig[name] = totals[-1]
        slow.append((totals[-1], os.path.relpath(name, ROOT),
                     {st: statistics.median(r.get("ms_" + st) or 0 for r in runs) for st in ("svg_parse", "raster", "png")}))
        sizes.append(runs[0]["bytes"])
        for s in STAGES:
            vals = [r.get("ms_" + s) for r in runs if r.get("ms_" + s) is not None]
            if vals:
                stages[s].append(statistics.median(vals))
    if not totals:
        return {"figures": 0, "per_figure": {}}
    return {
        "figures": len(totals),
        "median_ms": statistics.median(totals),
        "p90_ms": quantile(totals, 0.9),
        "max_ms": max(totals),
        "under_10ms": sum(t < 10 for t in totals),
        "per_figure": by_fig,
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
    if not totals:
        return None
    return {"figures": len(totals), "median_ms": statistics.median(totals), "p90_ms": quantile(totals, 0.9)}


def kaleido_warm(paths, python, plotlyjs):
    """Kaleido (Chrome) on the same set, one instance, after one untimed warm-up figure."""
    with tempfile.TemporaryDirectory() as tmp:
        lst = os.path.join(tmp, "list.txt")
        with open(lst, "w") as fh:
            fh.write("\n".join(paths) + "\n")
        cmd = [python, os.path.join(HERE, "kaleido_worker.py"), "warm", "--list", lst, "--out-dir", tmp,
               "--plotlyjs", plotlyjs, "--warmup", os.path.join(ROOT, "tests", "figures", "scatter.json")]
        try:
            r = subprocess.run(cmd, capture_output=True, text=True, timeout=3600)
        except (OSError, subprocess.TimeoutExpired) as e:
            print(f"kaleido run failed: {e}", file=sys.stderr)
            return None
    rows = [json.loads(line) for line in r.stdout.splitlines() if line.strip()]
    totals = [x["ms_total"] for x in rows if x.get("ok")]
    if not totals:
        return None
    return {"figures": len(totals), "of": len(paths), "median_ms": statistics.median(totals),
            "p90_ms": quantile(totals, 0.9)}


def cold(paths, runs, extra):
    per_fig, failed = [], []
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
                    failed.append((os.path.relpath(p, ROOT), r.stderr.decode(errors="replace")[-300:]))
                    break
            else:
                per_fig.append(statistics.median(times))
    if not per_fig:
        return {"figures": 0, "failed": failed}
    return {
        "figures": len(per_fig),
        "failed": failed,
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


def memory_passes(paths, passes=3):
    """One native batch process over the input `passes` times; peaks per pass."""
    with tempfile.TemporaryDirectory() as tmp:
        lst = os.path.join(tmp, "list.txt")
        with open(lst, "w") as fh:
            fh.write("\n".join(paths * passes) + "\n")
        report = os.path.join(tmp, "report.jsonl")
        cmd = [BINARY, "batch", "--list", lst, "--no-write", "-j", "1", "--report", report, "--route", "native"]
        t0 = time.perf_counter()
        proc = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        samples = []
        while proc.poll() is None:
            samples.append((time.perf_counter() - t0, rss_kb(proc.pid) * 1024, tree_pss(proc.pid) or 0))
            time.sleep(0.005)
        _, err = proc.communicate()
        if proc.returncode not in (0, 1, 2) or not os.path.exists(report):
            sys.exit(f"plotkiln batch failed ({proc.returncode}): {err[-2000:]}")
        with open(report) as fh:
            rows = [json.loads(line) for line in fh if line.strip()]
    n = len(paths)
    bounds = [rows[k * n]["ms_start"] / 1e3 for k in range(1, passes) if k * n < len(rows)]
    out = [{"peak_rss": 0, "peak_pss": 0} for _ in range(passes)]
    for ts, rss, pss in samples:
        k = sum(ts >= b for b in bounds)
        out[k]["peak_rss"] = max(out[k]["peak_rss"], rss)
        out[k]["peak_pss"] = max(out[k]["peak_pss"], pss)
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
        "Share of the proxy corpus the gate accepts: "
        f"{e['proxy_native']}/{e['proxy']} ({100 * e['proxy_native'] / max(1, e['proxy']):.0f}%). "
        "The phase-5 target is 40%.",
    ]
    if not e["native"]:
        lines += ["", "The gate accepted no figure, so there is nothing to time."]
        return "\n".join(lines) + "\n"
    t = res["targets"]
    lines += [
        "",
        "### Targets (judged on the proxy corpus)",
        "",
        "| Target | Figures | Median ms | p90 ms | Max ms | Within target |",
        "|---|---|---|---|---|---|",
    ]
    for name, w, key, label in [
        ("Warm, up to 1k points, under 10 ms", t["warm"], "under_10ms", "under 10 ms"),
        ("Cold, up to 1k points, under 25 ms", t["cold"], "under_25ms", "under 25 ms"),
    ]:
        if w.get("figures"):
            lines.append(f"| {name} | {w['figures']} | {w['median_ms']:.2f} | {w['p90_ms']:.2f} | "
                         f"{w['max_ms']:.2f} | {w[key]}/{w['figures']} {label} |")
        else:
            lines.append(f"| {name} | 0 | | | | |")
    lines += [
        "",
        "### Warm rows",
        "",
        "| Row | Figures | Median ms | p90 ms | Max ms | PNG bytes (median) |",
        "|---|---|---|---|---|---|",
    ]

    def row(name, w):
        if not w.get("figures"):
            lines.append(f"| {name} | 0 | | | | |")
            return
        lines.append(f"| {name} | {w['figures']} | {w['median_ms']:.2f} | {w['p90_ms']:.2f} | "
                     f"{w['max_ms']:.2f} | {int(w['png_bytes_median']) if 'png_bytes_median' in w else ''} |")

    row("Warm 700x500 scale 1, whole native set", res["warm"])
    for key, label in [("fixtures", "native test figures"), ("proxy_tmpl", "proxy corpus, templates"),
                       ("proxy_px", "proxy corpus, plotly express")]:
        row(f"Warm scale 1, {label}", res["parts"].get(key, {}))
    row("Cold 700x500 scale 1 (new process), sample", res["cold"])
    row("Warm 700x500 scale 2, whole native set", res["warm_scale2"])
    for n, w in res["points"].items():
        row(f"Warm {n} markers", w)
    if res["cold"].get("failed"):
        lines += ["", f"Cold renders that failed: {len(res['cold']['failed'])}."]
    lines += ["", "The cold sample is spread evenly over the native set ordered by warm time. The page cache "
              "is warm, so cold here means a new process, not a cold disk. Run-to-run noise is up to about 10%."]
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
    if not ss["native"].get("figures"):
        ss = {"native": None}
    lines += ["", "### Same set at each figure's own size, warm (native set)", "",
              "| Renderer | Figures | Median ms | p90 ms | Native speed-up (median) |", "|---|---|---|---|---|"]
    for name, key in [("plotkiln native", "native"), ("plotkiln fallback (QuickJS + plotly.js)", "fallback"),
                      ("Kaleido (Chrome)", "kaleido")]:
        w = ss.get(key)
        if not w:
            lines.append(f"| {name} | not run | | | |")
        elif ss["native"]:
            up = w["median_ms"] / ss["native"]["median_ms"]
            lines.append(f"| {name} | {w['figures']} | {w['median_ms']:.2f} | {w['p90_ms']:.2f} | {up:.1f}x |")
    if ss["native"]:
        lines += ["", "plotly-print is not installed (the owner is asked by phase 4); its published warm time is "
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
        f"### Memory (D13): one native batch process over all {e['figures']} input figures, three passes",
        "",
        "| Pass | Peak RSS MB | Peak PSS MB |",
        "|---|---|---|",
    ]
    for i, r in enumerate(m["runs"], 1):
        lines.append(f"| {i} | {r['peak_rss'] / 1e6:.1f} | {r['peak_pss'] / 1e6:.1f} |")
    lines += ["", f"Spread of peak RSS between passes: {m['rss_spread_pct']:.1f}% (target: within 10%)."]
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
    ap.add_argument("--cold-sample", type=int, default=30)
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
    proxy = [p for p in paths if part_of(p).startswith("proxy")]
    res = {
        "machine": machine(),
        "eligibility": {"figures": len(paths), "native": len(native), "reasons": reasons, "errors": errors,
                        "proxy": len(proxy), "proxy_native": sum(part_of(p).startswith("proxy") for p in native)},
    }
    if not native:
        text = md(res)
        print(text)
        for path, out in ((args.md, text), (args.json, None)):
            if path:
                with open(path, "w") as fh:
                    fh.write(out if out is not None else json.dumps(res, indent=1))
        return 1
    res["warm"] = warm(native, size, args.repeat)
    by_fig = res["warm"]["per_figure"]
    parts = {}
    for path, ms_ in by_fig.items():
        parts.setdefault(part_of(path), {})[path] = ms_
    res["parts"] = {k: summary(v) for k, v in parts.items()}
    ordered = sorted(by_fig, key=by_fig.get)
    k = min(args.cold_sample, len(ordered))
    sample = [ordered[round(i * (len(ordered) - 1) / max(1, k - 1))] for i in range(k)] if k else []
    sample = list(dict.fromkeys(sample))
    res["cold"] = cold(sample, args.cold_runs, size)
    # targets: proxy corpus, up to 1,000 points
    small = {p for p in by_fig if part_of(p).startswith("proxy") and point_count(p) <= 1000}
    res["targets"] = {"warm": summary({p: by_fig[p] for p in small})}
    cold_small = sorted(small, key=by_fig.get)
    cold_small = [cold_small[round(i * (len(cold_small) - 1) / max(1, min(args.cold_sample, len(cold_small)) - 1))]
                  for i in range(min(args.cold_sample, len(cold_small)))]
    tc = cold(sorted(set(cold_small)), args.cold_runs, size)
    res["targets"]["cold"] = tc
    res["warm_scale2"] = warm(native, size + ["--scale", "2"], args.repeat)
    with tempfile.TemporaryDirectory() as tmp:
        res["points"] = {n: warm([p], size, args.repeat) for n, p in point_figures(tmp).items()}
    res["compression"] = {lv: warm(native, size + ["--png-compression", lv], args.repeat)
                          for lv in ("fast", "balanced", "high")}
    own = warm(native, [], args.repeat)
    res["same_set"] = {"native": own, "fallback": fallback_warm(native, 3)}
    if not args.skip_kaleido and os.path.exists(args.python) and os.path.exists(args.plotlyjs):
        res["same_set"]["kaleido"] = kaleido_warm(native, args.python, args.plotlyjs)
    runs = memory_passes(paths, 3)
    rss = [r["peak_rss"] for r in runs]
    res["memory"] = {"runs": runs, "rss_spread_pct": (max(rss) - min(rss)) / min(rss) * 100 if min(rss) else 0}

    text = md(res)
    if args.md:
        with open(args.md, "w") as fh:
            fh.write(text)
    if args.json:
        keep = {"warm"}
        def strip(o, key=None):
            if isinstance(o, dict):
                return {k: (({os.path.relpath(f, ROOT): v for f, v in w.items()} if key in keep else None)
                            if k == "per_figure" else strip(w, k)) for k, w in o.items()
                        if not (k == "per_figure" and key not in keep)}
            return o
        with open(args.json, "w") as fh:
            json.dump(strip(res), fh, indent=1)
    print(text)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
