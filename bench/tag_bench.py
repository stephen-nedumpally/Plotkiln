#!/usr/bin/env python3
"""Speed of the native route by feature tag, synthetic rows and `auto` batches
(phase 3, D11; phase 4, D12).

    cargo build --release -p plotkiln-cli
    python3 bench/tag_bench.py --md bench/results/phase4/tag_bench.md \\
        --json bench/results/phase4/tag_bench.json \\
        [--baseline bench/results/phase3/synthetic_baseline.json] \\
        [--write-baseline bench/results/phase4/synthetic_baseline.json]
    python3 bench/tag_bench.py --ab OLD_BINARY NEW_BINARY \\
        --ab-figures bench/results/phase3/tag_bench.json --md ab.md --json ab.json

All on this machine, PNG output at 700x500, scale 1, as `native_bench.py`.

* By tag: `--runs` fresh `plotkiln batch` processes (one worker each) render
  every figure of the realistic corpus that the gate accepts `--repeat`
  times in a row; the first render of each figure in a process is dropped,
  a figure's time in a run is the median of the rest and its time overall
  the median over runs. Each tag's row is the median and p90 (nearest rank)
  over the figures that carry it, with the range of the tag's median over
  the runs and the median of every pipeline stage; `(base)` is the figures
  with no tag, `all` every native figure. Beside each row: the floor (SVG
  parse, raster and PNG encoding, the stages every renderer pays) and the
  native overhead (total minus floor), each the median over figures, and
  total over floor (phase-4 plan D12, F1). A tag's median is judged against
  the plan's target (under 10 ms) only when at least 5 figures carry it
  (F3); smaller rows are reported, marked "n < 5". A row of fewer than 10
  figures shows its largest time in place of p90. The JSON keeps every
  figure's median.
* Compression: the same rows at `--png-compression fast`, with the median
  PNG size beside the time, against the default (`balanced`).
* Synthetic rows: fixed figures, each rendered `--synthetic-repeat` times in
  each of `--synthetic-processes` fresh processes (at least 5 for a stored
  baseline), one row per process, rows interleaved; a row's time is the
  median over processes of each process's median (first render dropped),
  with the range. Phase 3's rows (a control, markers at 200 and 1,000, bars
  at 20 and 100 with and without an outline, a fill, a spline and a date
  axis at 1,000 points, and marker styles at 1,000 points) come first and
  are unchanged; phase 4's rows follow, from their own seeded generator:
  histograms of 1,000 and 100,000 values, a date histogram of 100,000 values
  with `M1` bins, a box of 1,000 values with every point, a violin of 10,000
  values (expected "not native" until D5), 1,000 markers on a colour scale
  without and with a colour bar, a log scatter across 20 decades, and one
  row at each D9 limit (5,000 bins in one histogram; 50,000 bins in all,
  where the drawn-element budget of 100,000 binds before the 100,000-bin
  cap, since a bin weighs 2; 10,000 boxes, the box drawn-element budget). `--write-baseline` stores the rows with
  the run's arguments, commit, date and load average; `--baseline` compares
  with a stored run: a row more than 15% slower, or a row the baseline has
  that is no longer native, is a failure; rows the baseline lacks are
  reported as "not in baseline", rows not drawn natively as "not native".
  A run with fewer repeats than the baseline used is refused.
* `auto` batches: the whole realistic corpus with `--route auto`, and with
  `--route fallback` for comparison, at `--jobs 1` and `--jobs 4`, each run
  `--batch-repeats` times (default 3) in a new process: figures per second
  (wall clock) as the median with the range, peak PSS of the process tree
  and how many JavaScript engines were loaded, with the 1-minute load
  average before each run. The phase-3 review found single runs at
  `--jobs 4` that did not reproduce, hence the repeats.
* A/B (`--ab A B`, phase-4 plan D12, F4): two binaries over one figure list
  (`--ab-figures`: a text file of paths, or a tag_bench JSON whose
  `by_tag.figures` names the frozen phase-3 native set), `--ab-rounds`
  rounds in one session, each round one fresh batch process per binary in
  alternating order (A B, B A, ...). Per figure, the median over rounds;
  per tag (tags as binary A reports them), each binary's median over
  figures, their ratio B/A with its range over rounds, and the median of the
  per-figure ratios. A tag whose median is more than 15% slower on B fails,
  and so does a figure native on A but not on B.

PSS (proportional set size) counts shared pages divided among the
processes that map them, and is sampled every 5 ms, so a peak shorter than
that can be missed; read it as a close lower bound, not an exact peak.

Percentiles use the nearest rank. Run-to-run noise on this machine is up to
about 10% on medians, more at `--jobs 4` on a busy machine. Standard
library only. Counts are written as k/n.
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
import native_bench  # noqa: E402
from native_bench import ROOT, STAGES, machine, quantile  # noqa: E402
from run import tree_pss  # noqa: E402

REALISTIC = os.path.join(HERE, "corpus", "realistic.txt")
SIZE = ["--width", "700", "--height", "500"]
REGRESSION = 0.15
SMALL_ROW = 10
MIN_JUDGED = 5  # phase-4 plan D12 (F3): a tag's median is judged at n >= 5 only
MIN_BASELINE_PROCESSES = 5
TARGET_MS = 10.0
FLOOR = ("svg_parse", "raster", "png")  # what every renderer pays (F1)


def binary():
    return native_bench.BINARY


def batch(paths, extra, repeat=1):
    """One `plotkiln batch` process (one worker) of the current binary."""
    return native_bench.batch(paths, extra, repeat=repeat)


def loadavg():
    try:
        return os.getloadavg()[0]
    except OSError:
        return None


def commit():
    p = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT, capture_output=True, text=True)
    dirty = subprocess.run(["git", "status", "--porcelain", "--untracked-files=no"], cwd=ROOT,
                           capture_output=True, text=True).stdout.strip()
    return (p.stdout.strip() + (" with uncommitted changes" if dirty else "")) or None


def realistic_paths():
    with open(REALISTIC) as fh:
        return [os.path.join(ROOT, line.strip()) for line in fh if line.strip()]


def floor_of(stages):
    return sum(stages.get(s) or 0 for s in FLOOR)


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


def merge_runs(runs):
    """Per-run per_figure results -> one per_figure result, each number the
    median over the runs that drew the figure natively."""
    out = {}
    for path in sorted({p for r in runs for p in r}):
        fs = [r[path] for r in runs if path in r]
        stages = {s: statistics.median(f[1][s] for f in fs) for s in STAGES}
        out[path] = (statistics.median(f[0] for f in fs), stages, fs[0][2], fs[0][3])
    return out


def row(figs, run_medians=None):
    totals = [f[0] for f in figs]
    if not totals:
        return {"figures": 0}
    median = statistics.median(totals)
    floors = [floor_of(f[1]) for f in figs]
    judged = len(totals) >= MIN_JUDGED
    out = {
        "figures": len(totals),
        "small": len(totals) < SMALL_ROW,
        "median_ms": round(median, 3),
        "p90_ms": round(quantile(totals, 0.9), 3),
        "max_ms": round(max(totals), 3),
        "judged": judged,
        "target_met": (median < TARGET_MS) if judged else None,
        "under_10ms": sum(t < 10 for t in totals),
        "floor_ms": round(statistics.median(floors), 3),
        "overhead_ms": round(statistics.median(t - fl for t, fl in zip(totals, floors)), 3),
        "total_over_floor": round(statistics.median(t / fl for t, fl in zip(totals, floors) if fl > 0), 3)
        if any(fl > 0 for fl in floors) else None,
        "png_bytes_median": statistics.median(f[2] for f in figs),
        "stages_ms": {s: round(statistics.median(f[1][s] for f in figs), 3) for s in STAGES},
    }
    if run_medians:
        out["median_range_ms"] = [round(min(run_medians), 3), round(max(run_medians), 3)]
        out["runs"] = len(run_medians)
    return out


def tag_rows(figs, runs=None):
    """Rows by tag over merged figures; `runs` (per-run results) give each row's range."""
    tags = sorted({t for f in figs.values() for t in f[3]})
    select = {"all": lambda f: True, "(base)": lambda f: not f[3]}
    select.update({t: (lambda t: lambda f: t in f[3])(t) for t in tags})
    out = {}
    for name, pick in select.items():
        meds = None
        if runs:
            meds = [statistics.median(f[0] for f in r.values() if pick(f)) for r in runs
                    if any(pick(f) for f in r.values())]
        out[name] = row([f for f in figs.values() if pick(f)], meds)
    return out


def by_tag(paths, extra, repeat, runs=1):
    per_run = []
    for _ in range(runs):
        rows, _ = batch(paths, ["--route", "native"] + SIZE + extra, repeat=repeat)
        per_run.append(per_figure(rows))
    figs = merge_runs(per_run)
    out = tag_rows(figs, per_run)
    out["figures"] = {os.path.relpath(p, ROOT): round(f[0], 3) for p, f in sorted(figs.items())}
    out["figure_tags"] = {os.path.relpath(p, ROOT): f[3] for p, f in sorted(figs.items())}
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
    figs.update(phase4_figures())  # appended: phase 3's rows above are unchanged
    out = {}
    for name, f in figs.items():
        f.setdefault("layout", {}).update(lay)
        p = os.path.join(tmp, name + ".json")
        with open(p, "w") as fh:
            json.dump(f, fh)
        out[name] = p
    return out


# rows expected not to be drawn natively in this phase (reported, not failed)
EXPECTED_NOT_NATIVE = {"violin_10k": "violin is D5 (should), not built"}


def phase4_figures():
    """Phase 4's synthetic rows (plan D12), from their own seeded generator so
    phase 3's rows keep their data."""
    rnd = random.Random(4)
    gauss = lambda n: [round(rnd.gauss(0, 1), 4) for _ in range(n)]
    days = lambda n: [str(datetime.date(2000, 1, 1) + datetime.timedelta(days=rnd.randrange(7305)))
                      for _ in range(n)]
    figs = {
        "histogram_1k": {"data": [{"type": "histogram", "x": gauss(1000)}]},
        "histogram_100k": {"data": [{"type": "histogram", "x": gauss(100_000)}]},
        "histogram_dates_100k_M1": {"data": [{"type": "histogram", "x": days(100_000),
                                              "xbins": {"size": "M1"}}]},
        "box_1k_all_points": {"data": [{"type": "box", "y": gauss(1000), "boxpoints": "all"}]},
        "violin_10k": {"data": [{"type": "violin", "y": gauss(10_000)}]},
    }
    for bar in (False, True):
        figs["colorscale_1k" + ("_colorbar" if bar else "")] = {"data": [{
            "type": "scatter", "mode": "markers", "x": gauss(1000), "y": gauss(1000),
            "marker": {"color": gauss(1000), "colorscale": "Viridis", "showscale": bar}}]}
    figs["log_scatter_20_decades"] = {
        "data": [{"type": "scatter", "mode": "markers", "x": [rnd.random() for _ in range(1000)],
                  "y": [10 ** rnd.uniform(-10, 10) for _ in range(1000)]}],
        "layout": {"yaxis": {"type": "log"}}}
    # D9 limits (crates/plotkiln/src/native/histogram.rs, boxes.rs): each row
    # sits exactly at its limit, so it is still drawn natively
    uniform = lambda n: [rnd.random() for _ in range(n)]
    one = {"start": 0, "end": 1, "size": 0.0002}  # 5,000 bins
    figs["limit_histogram_5000_bins"] = {"data": [{"type": "histogram", "x": uniform(10_000), "xbins": one}]}
    # the drawn-element budget (100,000; a bin weighs 2, a box 10) binds
    # before MAX_HIST_BINS_TOTAL, so the most bins drawn natively in all
    # histograms is 50,000 (D12 fixed these two rows: the first draft had 20
    # histograms and 50,000 boxes, both over the budget and so not native)
    figs["limit_histograms_50000_bins"] = {"data": [
        {"type": "histogram", "x": uniform(1000), "xbins": one} for _ in range(10)],
        "layout": {"showlegend": False}}
    figs["limit_box_budget"] = {"data": [{"type": "box", "x": list(range(10_000)), "y": uniform(10_000)}]}
    return figs


def synthetic(repeat, processes=1, names=None):
    """Each row in `processes` fresh processes (one row per process, rows
    interleaved): the median over processes of each process's median, with
    the range."""
    with tempfile.TemporaryDirectory() as tmp:
        figs = synthetic_figures(tmp)
        if names:
            figs = {n: p for n, p in figs.items() if n in names}
        got = {name: [] for name in figs}
        why = {}
        for _ in range(processes):
            for name, p in figs.items():
                rows, _ = batch([p], ["--route", "native"] + SIZE, repeat=repeat)
                res = per_figure(rows)
                if p in res:
                    got[name].append(res[p])
                elif rows:
                    why[name] = rows[-1].get("route_reason") or rows[-1].get("error_kind")
        out = {}
        for name in figs:
            runs = got[name]
            if not runs:
                out[name] = {"error": "not native", "reason": why.get(name),
                             "expected": name in EXPECTED_NOT_NATIVE}
                continue
            meds = [r[0] for r in runs]
            stages = {s: round(statistics.median(r[1][s] for r in runs), 3) for s in STAGES}
            ms = statistics.median(meds)
            fl = floor_of(stages)
            out[name] = {"median_ms": round(ms, 3), "range_ms": [round(min(meds), 3), round(max(meds), 3)],
                         "processes": len(runs), "png_bytes": runs[0][2], "tags": runs[0][3],
                         "floor_ms": round(fl, 3), "overhead_ms": round(ms - fl, 3), "stages_ms": stages}
        return out


def auto_batches(paths, route, jobs, repeats):
    """auto_batch `repeats` times: the median run by figures per second,
    with every run's rate and load average."""
    runs = []
    for _ in range(repeats):
        load = loadavg()
        r = auto_batch(paths, route, jobs)
        r["load_1min"] = load
        runs.append(r)
    rates = sorted(r["figures_per_s"] for r in runs)
    out = dict(sorted(runs, key=lambda r: r["figures_per_s"])[len(runs) // 2])
    out.update(repeats=repeats, figures_per_s=round(statistics.median(rates), 2),
               figures_per_s_range=[rates[0], rates[-1]],
               peak_pss_mb=max(r["peak_pss_mb"] for r in runs),
               runs=[{k: r[k] for k in ("figures_per_s", "wall_s", "peak_pss_mb", "load_1min")} for r in runs])
    return out


def auto_batch(paths, route, jobs):
    with tempfile.TemporaryDirectory() as tmp:
        lst = os.path.join(tmp, "list.txt")
        with open(lst, "w") as fh:
            fh.write("\n".join(paths) + "\n")
        report = os.path.join(tmp, "report.jsonl")
        cmd = [binary(), "batch", "--list", lst, "--no-write", "-j", str(jobs), "--report", report,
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
    """Each synthetic row against the stored baseline: a row more than 15%
    slower, or a baseline row that is no longer native, is a failure; rows
    the baseline lacks are "not in baseline"."""
    flags = {}
    for name, r in syn.items():
        b = baseline.get(name)
        if b is None or "median_ms" not in b:
            flags[name] = {"status": "not in baseline", "regression": False}
            continue
        if "median_ms" not in r:
            flags[name] = {"status": "no longer native", "baseline_ms": b["median_ms"], "regression": True}
            continue
        change = r["median_ms"] / b["median_ms"] - 1 if b["median_ms"] > 0 else 0.0
        flags[name] = {"status": "compared", "baseline_ms": b["median_ms"], "change": round(change, 3),
                       "regression": change > REGRESSION}
    for name, b in baseline.items():
        if name not in syn and "median_ms" in b:
            flags[name] = {"status": "missing from this run", "baseline_ms": b["median_ms"], "regression": True}
    return flags


def stage_cells(r):
    return " | ".join(str(r["stages_ms"][s]) for s in STAGES)


def tag_table(by_tag, by_tag_fast=None):
    lines = [f"p90 is the nearest rank; a row of fewer than {SMALL_ROW} figures is marked * and shows its "
             f"largest time instead. Target: median under {TARGET_MS:g} ms per tag, judged only at "
             f"{MIN_JUDGED} figures or more. Floor: SVG parse + raster + PNG (median over the figures); "
             "overhead: total minus floor; both medians over figures, so they need not add up to the median. "
             "Range: the tag's median in each run.", "",
             "| Tag | Figures | Median (range over runs) | p90 | Floor | Native overhead | Total / floor "
             "| Under 10 ms | Target | Fast: median | Fast: PNG bytes vs balanced | " + " | ".join(STAGES) + " |",
             "|---|---|---|---|---|---|---|---|---|---|---|" + "---|" * len(STAGES)]
    for tag, r in by_tag.items():
        if tag in ("figures", "figure_tags") or not r.get("figures"):
            continue
        f = (by_tag_fast or {}).get(tag, {})
        size = (f"{f['png_bytes_median'] / r['png_bytes_median'] - 1:+.0%}"
                if f.get("png_bytes_median") and r.get("png_bytes_median") else "")
        n = f"{r['figures']}*" if r["small"] else r["figures"]
        p90 = f"max {r['max_ms']}" if r["small"] else r["p90_ms"]
        rng = r.get("median_range_ms")
        med = f"{r['median_ms']} ({rng[0]} to {rng[1]})" if rng else str(r["median_ms"])
        target = ("met" if r["target_met"] else "not met") if r["judged"] else f"n < {MIN_JUDGED}, not judged"
        lines.append(f"| {tag} | {n} | {med} | {p90} | {r['floor_ms']} | {r['overhead_ms']} "
                     f"| {r['total_over_floor']} | {r['under_10ms']}/{r['figures']} | {target} "
                     f"| {f.get('median_ms', '')} | {size} | " + stage_cells(r) + " |")
    return lines


def synthetic_table(res):
    lines = []
    flags = res.get("regressions")
    if flags is not None:
        bad = [n for n, c in flags.items() if c["regression"]]
        new = [n for n, c in flags.items() if c["status"] == "not in baseline"]
        lines += [f"Against the stored baseline: {len(bad)} failure(s) of {len(flags)} rows (more than "
                  f"{REGRESSION:.0%} slower, or no longer native)" + (f": {', '.join(bad)}" if bad else "")
                  + f". Not in the baseline: {len(new)}" + (f" ({', '.join(new)})" if new else "") + ".", ""]
    not_native = [n for n, r in res["synthetic"].items() if "error" in r]
    if not_native:
        lines += ["Not native: " + ", ".join(
            n + (f" ({EXPECTED_NOT_NATIVE[n]}; expected)" if n in EXPECTED_NOT_NATIVE else " (not expected)")
            for n in not_native) + ".", ""]
    procs = res["args"].get("synthetic_processes", 1)
    lines += [f"Each row: {res['args']['synthetic_repeat']} renders in each of {procs} fresh process(es), "
              "first render dropped; median of the process medians with their range.", "",
              "| Figure | Median (range) | Change | PNG bytes | Tags | Floor | Native overhead | "
              + " | ".join(STAGES) + " |",
              "|---|---|---|---|---|---|---|" + "---|" * len(STAGES)]
    for name, r in res["synthetic"].items():
        c = (flags or {}).get(name)
        ch = (f"{c['change']:+.0%}" if c and "change" in c else c["status"] if c else "")
        if "error" in r:
            lines.append(f"| {name} | not native ({r.get('reason') or '?'}) | {ch} |")
            continue
        lo, hi = r.get("range_ms", [r["median_ms"]] * 2)
        lines.append(f"| {name} | {r['median_ms']} ({lo} to {hi}) | {ch} | {r['png_bytes']} "
                     f"| {', '.join(r['tags']) or '-'} | {r['floor_ms']} | {r['overhead_ms']} | "
                     + stage_cells(r) + " |")
    return lines


def md(res):
    lines = ["## Native speed by tag, synthetic rows and `auto` batches (phase 3, D11; phase 4, D12)", "",
             f"Machine: {res['machine']}. Commit {res['commit']}, {res['date']}, load "
             f"{res['load_1min_start'] or 0:.2f} at the start. PNG at 700x500, scale 1, one worker unless "
             f"stated. Realistic corpus: {res['eligible']} figures the gate accepts.", ""]
    if res.get("by_tag"):
        lines += [f"### Realistic corpus by tag (warm, ms; {res['args']['runs']} run(s) of "
                  f"{res['args']['repeat']} renders per figure)", ""] + tag_table(res["by_tag"], res.get("by_tag_fast"))
    if res.get("synthetic"):
        lines += ["", "### Synthetic rows (warm, ms)", ""] + synthetic_table(res)
    if res.get("auto"):
        lines += ["", "### Whole realistic corpus, one batch process", "",
                  "Each row is run %d times, each in a new process: the median rate with the range, the highest "
                  "peak PSS (sampled, a close lower bound) and the 1-minute load average before each run."
                  % res["args"]["batch_repeats"], "",
                  "| Route | Jobs | Figures | Native | Figures/s (median, range) | Peak PSS MB | Engine loads | Load |",
                  "|---|---|---|---|---|---|---|---|"]
        for a in res["auto"]:
            lo, hi = a["figures_per_s_range"]
            load = ", ".join("%.2f" % r["load_1min"] for r in a["runs"] if r["load_1min"] is not None)
            lines.append(f"| {a['route']} | {a['jobs']} | {a['ok']}/{a['figures']} | {a['native']}/{a['figures']} "
                         f"| {a['figures_per_s']} ({lo} to {hi}) | {a['peak_pss_mb']} | {a['engine_loads']} "
                         f"| {load} |")
    return "\n".join(lines) + "\n"


def ab_paths(spec):
    """A/B figure list: a text file of paths (relative to the repository or
    absolute), or a tag_bench JSON whose by_tag.figures names them."""
    with open(spec) as fh:
        text = fh.read()
    if spec.endswith(".json"):
        names = list(json.loads(text)["by_tag"]["figures"])
    else:
        names = [line.strip() for line in text.splitlines() if line.strip()]
    return [n if os.path.isabs(n) else os.path.join(ROOT, n) for n in names]


def ab(a_bin, b_bin, paths, rounds, repeat):
    """Two binaries interleaved in one session (A B, B A, ...): per tag,
    each binary's median, the ratio B/A with its range over rounds, and the
    median per-figure ratio; a tag more than 15% slower on B, or a figure
    native on A and not on B, fails."""
    per = {"a": [], "b": []}
    loads = []
    for i in range(rounds):
        loads.append(loadavg())
        for side in (("a", "b") if i % 2 == 0 else ("b", "a")):
            native_bench.BINARY = a_bin if side == "a" else b_bin
            rows, _ = batch(paths, ["--route", "native"] + SIZE, repeat=repeat)
            per[side].append(per_figure(rows))
    fa, fb = merge_runs(per["a"]), merge_runs(per["b"])
    lost = sorted(os.path.relpath(p, ROOT) for p in fa if p not in fb)
    never = sorted(os.path.relpath(p, ROOT) for p in paths if p not in fa)
    tags = sorted({t for f in fa.values() for t in f[3]})
    select = {"all": lambda f: True, "(base)": lambda f: not f[3]}
    select.update({t: (lambda t: lambda f: t in f[3])(t) for t in tags})
    rows = {}
    for name, pick in select.items():
        both = [p for p, f in fa.items() if pick(f) and p in fb]
        if not both:
            continue
        ma = statistics.median(fa[p][0] for p in both)
        mb = statistics.median(fb[p][0] for p in both)
        per_round = []
        for ra, rb in zip(per["a"], per["b"]):
            common = [p for p in both if p in ra and p in rb]
            if common:
                per_round.append(statistics.median(rb[p][0] for p in common)
                                 / statistics.median(ra[p][0] for p in common))
        ratio = mb / ma
        rows[name] = {"figures": len(both), "a_median_ms": round(ma, 3), "b_median_ms": round(mb, 3),
                      "ratio": round(ratio, 3),
                      "ratio_range": [round(min(per_round), 3), round(max(per_round), 3)] if per_round else None,
                      "median_figure_ratio": round(statistics.median(fb[p][0] / fa[p][0] for p in both), 3),
                      "a_floor_ms": round(statistics.median(floor_of(fa[p][1]) for p in both), 3),
                      "b_floor_ms": round(statistics.median(floor_of(fb[p][1]) for p in both), 3),
                      "judged": len(both) >= MIN_JUDGED,
                      "slower": ratio > 1 + REGRESSION}
    failures = [n for n, r in rows.items() if r["slower"] and (r["judged"] or n in ("all", "(base)"))]
    return {"a": a_bin, "b": b_bin, "rounds": rounds, "repeat": repeat, "figures": len(paths),
            "native_a": len(fa), "native_b": len(fb), "no_longer_native": lost, "not_native_on_a": never,
            "load_1min": loads, "tags": rows, "failures": failures, "ok": not failures and not lost}


def ab_md(r):
    lines = ["## A/B: native speed by tag, two binaries interleaved (phase 4, D12)", "",
             f"A: `{r['a']}`. B: `{r['b']}`. {r['figures']} figures, {r['rounds']} rounds of one fresh process "
             f"per binary (order alternating), {r['repeat']} renders per figure per process, first dropped. "
             f"Native: A {r['native_a']}/{r['figures']}, B {r['native_b']}/{r['figures']}. Tags as A reports them. "
             f"Check: B's tag median at most {REGRESSION:.0%} slower than A's (judged at {MIN_JUDGED} figures "
             "or more), and every figure native on A still native on B. Load (1 min) before each round: "
             + ", ".join("%.2f" % x for x in r["load_1min"] if x is not None) + ".", "",
             f"Result: {'pass' if r['ok'] else 'FAIL'}"
             + (f"; slower: {', '.join(r['failures'])}" if r["failures"] else "")
             + (f"; no longer native: {', '.join(r['no_longer_native'])}" if r["no_longer_native"] else "")
             + ".", ""]
    if r["not_native_on_a"]:
        lines += [f"Not native on A (left out): {', '.join(os.path.relpath(p, ROOT) for p in r['not_native_on_a'])}.", ""]
    lines += ["| Tag | Figures | A median | B median | B/A (range over rounds) | Median figure ratio "
              "| A floor | B floor | Check |", "|---|---|---|---|---|---|---|---|---|"]
    for name, t in r["tags"].items():
        rng = t["ratio_range"]
        chk = ("slower" if t["slower"] else "ok") if t["judged"] or name in ("all", "(base)") else \
            f"n < {MIN_JUDGED}, not judged" + (" (slower)" if t["slower"] else "")
        lines.append(f"| {name} | {t['figures']} | {t['a_median_ms']} | {t['b_median_ms']} | {t['ratio']} "
                     f"({rng[0]} to {rng[1]}) | {t['median_figure_ratio']} | {t['a_floor_ms']} "
                     f"| {t['b_floor_ms']} | {chk} |")
    return "\n".join(lines) + "\n"


def write(text, data, args):
    if args.md:
        with open(args.md, "w") as fh:
            fh.write(text)
    else:
        print(text)
    if args.json:
        with open(args.json, "w") as fh:
            json.dump(data, fh, indent=1, sort_keys=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--binary", default=native_bench.BINARY, help="plotkiln binary (default target/release)")
    ap.add_argument("--repeat", type=int, default=6, help="renders per figure per process (first is dropped)")
    ap.add_argument("--runs", type=int, default=3, help="fresh processes for the by-tag rows")
    ap.add_argument("--synthetic-repeat", type=int, default=11)
    ap.add_argument("--synthetic-processes", type=int, default=MIN_BASELINE_PROCESSES,
                    help="fresh processes per synthetic row")
    ap.add_argument("--batch-repeats", type=int, default=3, help="runs of each whole-corpus batch row")
    ap.add_argument("--limit", type=int, help="only the first N realistic figures (quick check)")
    ap.add_argument("--only", choices=("tags", "synthetic"), help="run one part only (quick check)")
    ap.add_argument("--rows", help="comma-separated synthetic rows to run (quick check)")
    ap.add_argument("--baseline", help="synthetic rows of an earlier run, to flag regressions")
    ap.add_argument("--write-baseline", help="store this run's synthetic rows here")
    ap.add_argument("--ab", nargs=2, metavar=("A", "B"), help="A/B mode: old and new binary")
    ap.add_argument("--ab-figures", default=os.path.join(HERE, "results", "phase3", "tag_bench.json"),
                    help="A/B figure list: paths, or a tag_bench JSON (default: the frozen phase-3 native set)")
    ap.add_argument("--ab-rounds", type=int, default=5)
    ap.add_argument("--md")
    ap.add_argument("--json")
    args = ap.parse_args()
    native_bench.BINARY = args.binary

    if args.ab:
        paths = ab_paths(args.ab_figures)[:args.limit]
        res = ab(args.ab[0], args.ab[1], paths, args.ab_rounds, args.repeat)
        res.update(machine=machine(), commit=commit(),
                   date=datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds"))
        write(ab_md(res), res, args)
        sys.exit(0 if res["ok"] else 1)

    baseline = None
    if args.baseline:
        with open(args.baseline) as fh:
            baseline = json.load(fh)
        want = (baseline.get("args") or {}).get("synthetic_repeat")
        if want and args.synthetic_repeat < want:
            sys.exit(f"--baseline was stored with --synthetic-repeat {want}; this run uses "
                     f"{args.synthetic_repeat}, too few to compare")
    if args.write_baseline and args.synthetic_processes < MIN_BASELINE_PROCESSES:
        sys.exit(f"--write-baseline needs --synthetic-processes {MIN_BASELINE_PROCESSES} or more")
    paths = realistic_paths()[:args.limit]
    native = []
    if args.only != "synthetic":
        probe, _ = batch(paths, ["--route", "native"] + SIZE)
        native = [r["input"] for r in probe if r["ok"] and r.get("route") == "native"]
    res = {"machine": machine(), "eligible": f"{len(native)}/{len(paths)}" if native else "not run",
           "args": {"repeat": args.repeat, "runs": args.runs, "synthetic_repeat": args.synthetic_repeat,
                    "synthetic_processes": args.synthetic_processes, "batch_repeats": args.batch_repeats,
                    "limit": args.limit, "binary": args.binary},
           "commit": commit(), "date": datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds"),
           "load_1min_start": loadavg()}
    if args.only in (None, "tags"):
        res["by_tag"] = by_tag(native, [], args.repeat, args.runs)
        res["by_tag_fast"] = by_tag(native, ["--png-compression", "fast"], args.repeat, args.runs)
    if args.only in (None, "synthetic"):
        names = set(args.rows.split(",")) if args.rows else None
        res["synthetic"] = synthetic(args.synthetic_repeat, args.synthetic_processes, names)
        if baseline is not None:
            res["regressions"] = compare(res["synthetic"],
                                         {n: b for n, b in baseline["synthetic"].items() if not names or n in names})
    if args.only is None:
        res["auto"] = [auto_batches(paths, route, jobs, args.batch_repeats)
                       for route in ("auto", "fallback") for jobs in (1, 4)]
    if args.write_baseline:
        with open(args.write_baseline, "w") as fh:
            json.dump({k: res[k] for k in ("machine", "args", "commit", "date", "load_1min_start", "synthetic")},
                      fh, indent=1, sort_keys=True)
    write(md(res), res, args)
    failed = [n for n, c in (res.get("regressions") or {}).items() if c["regression"]]
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
