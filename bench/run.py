#!/usr/bin/env python3
"""plotkiln benchmark: speed, memory, size and accuracy against Kaleido.

What it measures (all on the same machine, in one run):

  corpus      plotly.js's own image-test mocks at the pinned commit, minus
              upstream's "disallow" list, minus mocks without a baseline,
              minus figures with trace types plotkiln does not draw yet
              (WebGL, maps). Reference images are upstream's baselines,
              which plotly.js CI makes with Kaleido and Chrome.
  plotkiln    warm: `plotkiln batch --jobs 1` over the whole corpus
                    (per-figure time with the engine already loaded);
              parallel: `plotkiln batch --jobs N --no-write` (throughput);
              cold: a fresh `plotkiln render` process per figure on an
                    evenly spaced sample (start-up + plotly.js load +
                    render + PNG write).
  kaleido     warm: one Kaleido instance (one Chrome tab) over the corpus;
              cold: a fresh Python process per figure on the same sample
                    (import + Chrome launch + render).
              Kaleido is given the same plotly.js build as plotkiln (the
              pinned commit's dist/plotly.min.js); the run stops if the
              versions differ.
  memory      measured in separate passes from the timing passes, because
              polling /proc slows the measured process. Memory is PSS
              (proportional set size) summed over the process tree, so
              Chrome's shared pages are not counted once per process.
              warm memory: a warm run over the sample (a fixed number of
              figures, since warm memory grows with run length);
              cold memory: one fresh process per sample figure.
  accuracy    pixelmatch (threshold 0.4, as in plotly.js's image tests) of
              each output against the upstream baseline; reported as the
              share of figures whose differing pixels are 0, <= 0.1 % and
              <= 1 % of the image.

Both contenders render one untimed warm-up figure (tests/figures/
scatter.json) before the timed warm run.

Output: bench/results/<run>/ with results.jsonl (one line per figure and
contender), summary.json, summary.md, machine.txt, provenance.json,
logs/ (stderr of every step) and png/. An existing run directory is
refused unless --force is given, which clears it first.

Usage:
  bench/run.py --mocks PLOTLY_JS/test/image/mocks [--jobs 4] [--sample 40]
               [--limit N] [--skip-kaleido] [--force] [--run NAME]
               [--plotlyjs PLOTLY_JS/dist/plotly.min.js]

Needs: a release build of plotkiln (cargo build --release), node with
bench/node_modules (npm ci in bench/), and for Kaleido a venv with kaleido
and its Chrome (see docs/BENCHMARKS.md).
"""

import argparse
import datetime
import hashlib
import json
import math
import os
import platform
import re
import shutil
import statistics
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
WARMUP_FIGURE = os.path.join(ROOT, "tests", "figures", "scatter.json")


# ---------------------------------------------------------------------------
# process measurement
# ---------------------------------------------------------------------------

def _children(pid):
    out = []
    try:
        for tid in os.listdir(f"/proc/{pid}/task"):
            with open(f"/proc/{pid}/task/{tid}/children") as f:
                out.extend(int(x) for x in f.read().split())
    except OSError:
        pass
    return out


def _pss(pid):
    """Proportional set size: shared pages split between the processes that
    share them, so summing over Chrome's process tree does not count shared
    libraries and shared memory several times (plain RSS would)."""
    try:
        with open(f"/proc/{pid}/smaps_rollup") as f:
            for line in f:
                if line.startswith("Pss:"):
                    return int(line.split()[1]) * 1024
    except OSError:
        pass
    return 0


def tree_pss(pid):
    """PSS of a process and all its descendants, in bytes."""
    total, stack, seen = 0, [pid], set()
    while stack:
        p = stack.pop()
        if p in seen:
            continue
        seen.add(p)
        total += _pss(p)
        stack.extend(_children(p))
    return total


def run_measured(cmd, stderr_path, stdout=None, timeout=600, memory=False, poll=0.005):
    """Runs cmd and returns (returncode, wall seconds, peak PSS bytes or None).

    With memory=False nothing polls the process, so the wall time is clean.
    With memory=True the PSS of the whole process tree is read every `poll`
    seconds and the highest value is returned; a peak shorter than the
    interval can be missed. stderr goes to stderr_path (appended).
    """
    with open(stderr_path, "ab") as err:
        t0 = time.perf_counter()
        p = subprocess.Popen(cmd, stdout=stdout or subprocess.DEVNULL, stderr=err)
        if not memory:
            try:
                rc = p.wait(timeout=timeout)
            except subprocess.TimeoutExpired:
                p.kill()
                p.wait()
                rc = -9
            return rc, time.perf_counter() - t0, None
        peak = 0
        while True:
            peak = max(peak, tree_pss(p.pid))
            pid, status, _ = os.wait4(p.pid, os.WNOHANG)
            if pid:
                rc = os.waitstatus_to_exitcode(status)
                break
            if time.perf_counter() - t0 > timeout:
                p.kill()
                p.wait()
                rc = -9
                break
            time.sleep(poll)
        p.returncode = rc
        return rc, time.perf_counter() - t0, peak


def du(path):
    if os.path.isfile(path):
        return os.path.getsize(path)
    total = 0
    for dirpath, _, files in os.walk(path):
        for f in files:
            fp = os.path.join(dirpath, f)
            if not os.path.islink(fp):
                total += os.path.getsize(fp)
    return total


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def tail(path, n=500):
    try:
        with open(path, "rb") as f:
            return f.read().decode(errors="replace")[-n:].strip()
    except OSError:
        return ""


# ---------------------------------------------------------------------------
# corpus
# ---------------------------------------------------------------------------

def plotkiln_info(binary):
    out = subprocess.run([binary, "info"], capture_output=True, text=True, check=True).stdout
    return json.loads(out)


def plotlyjs_version(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        head = f.read(400)
    m = re.search(r"plotly\.js v(\d+\.\d+\.\d+\S*)", head)
    return m.group(1) if m else None


def trace_types(fig):
    return {t.get("type", "scatter") for t in fig.get("data", []) if isinstance(t, dict)}


def sample(items, k):
    """k items spread evenly over the list (the whole list if k >= len)."""
    if k <= 0:
        return []
    if k >= len(items):
        return list(items)
    step = len(items) / k
    return [items[int(i * step)] for i in range(k)]


def build_corpus(mocks, supported, limit=None):
    disallow = set()
    coll = os.path.join(os.path.dirname(mocks.rstrip("/")), "compare_pixels_collections.json")
    if os.path.exists(coll):
        with open(coll) as f:
            disallow = set(json.load(f).get("disallow", []))
    baselines = os.path.join(os.path.dirname(mocks.rstrip("/")), "baselines")
    corpus, skipped = [], {"disallowed": 0, "unsupported_traces": 0, "no_baseline": 0, "unreadable": 0}
    for name in sorted(os.listdir(mocks)):
        if not name.endswith(".json"):
            continue
        stem_ = name[:-5]
        if stem_ in disallow:
            skipped["disallowed"] += 1
            continue
        if not os.path.exists(os.path.join(baselines, stem_ + ".png")):
            skipped["no_baseline"] += 1
            continue
        try:
            with open(os.path.join(mocks, name)) as f:
                fig = json.load(f)
        except (OSError, ValueError):
            skipped["unreadable"] += 1
            continue
        if not trace_types(fig) <= supported:
            skipped["unsupported_traces"] += 1
            continue
        corpus.append(os.path.join(mocks, name))
    if limit:
        corpus = sample(corpus, limit)
    return corpus, skipped, baselines


def write_list(path, items):
    with open(path, "w") as f:
        f.write("\n".join(items) + "\n")


# ---------------------------------------------------------------------------
# contenders
# ---------------------------------------------------------------------------

def run_plotkiln_batch(binary, list_file, out_dir, report, jobs, logs, step, memory=False):
    cmd = [binary, "batch", "--list", list_file, "--jobs", str(jobs), "--report", report]
    cmd += ["--out-dir", out_dir] if out_dir else ["--no-write"]
    log = os.path.join(logs, step + ".stderr")
    rc, wall, peak = run_measured(cmd, log, timeout=7200, memory=memory)
    if rc not in (0, 2):  # 2 = some figures failed, which is data
        sys.exit(f"plotkiln batch ({step}) failed with {rc}: {tail(log)}")
    with open(report) as f:
        lines = [json.loads(line) for line in f if line.strip()]
    return {"wall_s": wall, "peak_pss": peak, "lines": lines}


def run_plotkiln_cold(binary, figures, tmp, logs, memory=False):
    rows = []
    log = os.path.join(logs, "plotkiln_cold%s.stderr" % ("_memory" if memory else ""))
    for path in figures:
        out = os.path.join(tmp, os.path.basename(path)[:-5] + ".png")
        rc, wall, peak = run_measured([binary, "render", path, "-o", out], log, memory=memory)
        rows.append({"input": path, "ok": rc == 0, "wall_ms": wall * 1e3, "peak_pss": peak})
    return rows


def run_kaleido_warm(python, list_file, out_dir, plotlyjs, log_jsonl, logs, step, memory=False):
    cmd = [python, os.path.join(HERE, "kaleido_worker.py"), "warm", "--list", list_file,
           "--out-dir", out_dir, "--plotlyjs", plotlyjs, "--warmup", WARMUP_FIGURE]
    err = os.path.join(logs, step + ".stderr")
    with open(log_jsonl, "w") as f:
        rc, wall, peak = run_measured(cmd, err, stdout=f, timeout=7200, memory=memory)
    if rc != 0:
        print(f"warning: kaleido {step} exited {rc}: {tail(err)}", file=sys.stderr)
    lines, ready_ms = [], None
    with open(log_jsonl) as f:
        for line in f:
            row = json.loads(line)
            if row.get("event") == "ready":
                ready_ms = row["ms"]
            else:
                lines.append(row)
    return {"wall_s": wall, "peak_pss": peak, "lines": lines, "ready_ms": ready_ms, "rc": rc}


def run_kaleido_cold(python, figures, tmp, plotlyjs, logs, memory=False):
    rows = []
    log = os.path.join(logs, "kaleido_cold%s.stderr" % ("_memory" if memory else ""))
    for path in figures:
        out = os.path.join(tmp, os.path.basename(path)[:-5] + ".png")
        cmd = [python, os.path.join(HERE, "kaleido_worker.py"), "one", "--figure", path, "--output", out,
               "--plotlyjs", plotlyjs]
        rc, wall, peak = run_measured(cmd, log, timeout=300, memory=memory)
        rows.append({"input": path, "ok": rc == 0, "wall_ms": wall * 1e3, "peak_pss": peak})
    return rows


def compare(out_dir, names, baselines):
    payload = "".join(
        json.dumps({"name": n, "test": os.path.join(out_dir, n + ".png"), "reference": os.path.join(baselines, n + ".png")}) + "\n"
        for n in names
    )
    res = subprocess.run(["node", os.path.join(HERE, "compare.mjs")], input=payload, capture_output=True, text=True, check=True)
    return {row["name"]: row for row in map(json.loads, res.stdout.splitlines())}


# ---------------------------------------------------------------------------
# summary
# ---------------------------------------------------------------------------

def stem(path):
    return os.path.basename(path)[:-5]


def pct(n, d):
    return round(100.0 * n / d, 1) if d else 0.0


def accuracy(cmp, names):
    ratios = [cmp[n]["diff_ratio"] for n in names if n in cmp and cmp[n]["diff_ratio"] is not None]
    total = len(names)
    return {
        "compared": total,
        "exact": pct(sum(1 for n in names if cmp.get(n, {}).get("status") == "match"), total),
        "within_0_1pct": pct(sum(1 for r in ratios if r <= 0.001), total),
        "within_1pct": pct(sum(1 for r in ratios if r <= 0.01), total),
        "size_mismatch": sum(1 for n in names if cmp.get(n, {}).get("status") == "size_mismatch"),
        "missing": sum(1 for n in names if cmp.get(n, {}).get("status") in (None, "missing", "error")),
        "median_diff_pct": round(100 * statistics.median(ratios), 4) if ratios else None,
    }


def ms_stats(values):
    """median, nearest-rank p90 (the ceil(0.9 n)-th smallest), mean, n."""
    values = sorted(v for v in values if v is not None)
    if not values:
        return None
    return {
        "median": round(statistics.median(values), 1),
        "p90": round(values[max(0, math.ceil(0.9 * len(values)) - 1)], 1),
        "mean": round(statistics.mean(values), 1),
        "n": len(values),
    }


def mb(b):
    return round(b / 1e6, 1) if b else None


def median_mb(rows):
    vals = [r["peak_pss"] for r in rows if r["ok"] and r["peak_pss"]]
    return mb(statistics.median(vals)) if vals else None


def machine():
    lines = [f"platform: {platform.platform()}", f"python: {platform.python_version()}",
             f"cpus: {os.cpu_count()}"]
    try:
        with open("/proc/cpuinfo") as f:
            model = next((l.split(":", 1)[1].strip() for l in f if l.startswith("model name")), "?")
        lines.append(f"cpu: {model}")
        with open("/proc/meminfo") as f:
            lines.append("mem: " + f.readline().split(":", 1)[1].strip())
    except OSError:
        pass
    return "\n".join(lines) + "\n"


def tool_versions(python):
    v = {}
    try:
        v["node"] = subprocess.run(["node", "--version"], capture_output=True, text=True).stdout.strip()
    except OSError:
        v["node"] = None
    try:
        with open(os.path.join(HERE, "node_modules", "pixelmatch", "package.json")) as f:
            v["pixelmatch"] = json.load(f)["version"]
    except OSError:
        v["pixelmatch"] = None
    if python and os.path.exists(python):
        out = subprocess.run([python, "-c", "import importlib.metadata as m, json;"
                              "print(json.dumps({k: m.version(k) for k in ('kaleido','choreographer','plotly')}))"],
                             capture_output=True, text=True).stdout
        try:
            v.update(json.loads(out))
        except ValueError:
            pass
        tag = os.path.expanduser("~/.local/share/choreographer/deps/version_tag.txt")
        if os.path.exists(tag):
            with open(tag) as f:
                v["chrome"] = (f.read().split() or ["?"])[0]  # file holds version, then a build id
    return v


def kaleido_install(python):
    """Bytes on disk that Kaleido needs, by part: the kaleido, choreographer
    and logistro packages, and the Chrome that choreographer downloads.
    Python itself and plotly.py are not counted."""
    out = subprocess.run([python, "-c", "import kaleido,choreographer,logistro,os;"
                          "print(*[os.path.dirname(m.__file__) for m in (kaleido,choreographer,logistro)])"],
                         capture_output=True, text=True).stdout.split()
    parts = {os.path.basename(p): du(p) for p in out}
    chrome_dir = os.path.expanduser("~/.local/share/choreographer/deps")
    if os.path.isdir(chrome_dir):
        parts["chrome"] = du(chrome_dir)
    return parts


def write_summary(run_dir, s):
    with open(os.path.join(run_dir, "summary.json"), "w") as f:
        json.dump(s, f, indent=2)
    pk, ka = s["plotkiln"], s.get("kaleido")

    def row(label, a, b):
        return f"| {label} | {a if a is not None else 'n/a'} | {b if b is not None else 'n/a'} |"

    def g(d, *keys):
        for k in keys:
            if d is None:
                return None
            d = d.get(k)
        return d

    prov = s["provenance"]
    md = [f"# Benchmark run {s['run']}", "", "```", s["machine"].strip(),
          f"started: {prov['started']}", f"finished: {prov['finished']}",
          f"plotkiln binary sha256: {prov['plotkiln_sha256']}",
          f"plotly.js: {prov['plotly_js']} (both contenders; Kaleido's file sha256 {prov['kaleido_plotlyjs_sha256']})",
          "versions: " + ", ".join(f"{k} {v}" for k, v in prov["versions"].items()),
          "```", "",
          "## Corpus", "",
          f"- plotly.js mocks: {s['corpus']['total_mocks']}; benchmarked: **{s['corpus']['size']}**",
          f"- left out: {s['corpus']['skipped']}",
          f"- cold and memory sample: {s['corpus']['cold_sample']} figures, evenly spaced", "",
          "## Results", "",
          "| Metric | plotkiln | Kaleido |", "|---|---|---|",
          row("Rendered without error (warm run)", f"{pk['success_pct']}%", ka and f"{ka['success_pct']}%"),
          row("Cold start + one figure, median ms", g(pk, "cold_ms", "median"), g(ka, "cold_ms", "median")),
          row("Cold runs that failed", pk["cold_failures"], ka and ka["cold_failures"]),
          row("Warm, per figure, median ms", g(pk, "warm_ms", "median"), g(ka, "warm_ms", "median")),
          row("Warm, per figure, p90 ms (nearest rank)", g(pk, "warm_ms", "p90"), g(ka, "warm_ms", "p90")),
          row("Whole corpus, one worker, s", round(pk["warm_wall_s"], 1), ka and round(ka["warm_wall_s"], 1)),
          row(f"Throughput, {pk['jobs']} workers, figures/s", pk["parallel_fps"], None),
          row("Peak memory (PSS), cold, median MB", pk["cold_pss_mb"], ka and ka["cold_pss_mb"]),
          row(f"Peak memory (PSS), warm run of {s['corpus']['cold_sample']} figures, MB",
              mb(pk["warm_sample_peak_pss"]), ka and mb(ka["warm_sample_peak_pss"])),
          row(f"Peak memory (PSS), {pk['jobs']} workers over the corpus, MB", mb(pk["parallel_peak_pss"]), None),
          row("Install size, MB", pk["install_mb"], ka and ka["install_mb"]),
          row("Pixel-exact vs baseline", f"{pk['accuracy']['exact']}%", ka and f"{ka['accuracy']['exact']}%"),
          row("Within 0.1% of pixels", f"{pk['accuracy']['within_0_1pct']}%", ka and f"{ka['accuracy']['within_0_1pct']}%"),
          row("Within 1% of pixels", f"{pk['accuracy']['within_1pct']}%", ka and f"{ka['accuracy']['within_1pct']}%"),
          row("Native share", "0% (phase 1: fallback only)", None),
          "", "## How to read this", "",
          "- Accuracy compares against plotly.js's committed baselines, which upstream CI makes with Kaleido, "
          "a newer Chrome, MathJax and CI's fonts. Neither contender here has the same Chrome, fonts or MathJax, "
          "so neither can reach 100%; Kaleido's score shows how far a real Chrome on this machine is from the baselines.",
          "- Timing passes and memory passes are separate runs; nothing polls the process during a timing pass.",
          f"- Memory is {s['memory_metric'].upper()}: proportional set size summed over the process tree (Chrome's "
          "renderer and GPU processes included), polled every 5 ms in the memory passes.",
          "- Warm times exclude one untimed warm-up figure. Cold times are fresh processes including start-up.",
          "- Install size counts: plotkiln, the one binary; Kaleido, "
          + (", ".join(f"{k} {v} MB" for k, v in ka["install_parts"].items()) if ka else "n/a")
          + " (Python and plotly.py not counted).",
          ""]
    if pk["failures"]:
        md += ["## plotkiln failures (warm run)", ""] + [f"- `{f['name']}` ({f.get('kind')}): {f['error']}" for f in pk["failures"][:50]] + [""]
    if pk["parallel_failures"]:
        md += [f"Parallel run failures: {pk['parallel_failures']}", ""]
    if ka and ka["failures"]:
        md += ["## Kaleido failures (warm run)", ""] + [f"- `{f['name']}`: {f['error']}" for f in ka["failures"][:50]] + [""]
    md += ["## Largest pixel differences (plotkiln)", ""] + [f"- `{n}`: {r}%" for n, r in pk["worst"]] + [""]
    with open(os.path.join(run_dir, "summary.md"), "w") as f:
        f.write("\n".join(md))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--mocks", required=True, help="plotly.js test/image/mocks directory")
    ap.add_argument("--plotkiln", default=os.path.join(ROOT, "target", "release", "plotkiln"))
    ap.add_argument("--python", default=os.path.join(HERE, ".venv", "bin", "python"), help="Python with kaleido installed")
    ap.add_argument("--plotlyjs", help="plotly.js for Kaleido (default: dist/plotly.min.js of the checkout that holds --mocks)")
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    ap.add_argument("--sample", type=int, default=40, help="figures in the cold and memory sample")
    ap.add_argument("--limit", type=int, help="use N evenly spaced corpus figures (quick runs)")
    ap.add_argument("--skip-kaleido", action="store_true")
    ap.add_argument("--force", action="store_true", help="replace an existing run directory")
    ap.add_argument("--run", help="run name (default: date and time)")
    a = ap.parse_args()
    if a.sample < 1:
        ap.error("--sample must be at least 1")
    if a.limit is not None and a.limit < 1:
        ap.error("--limit must be at least 1")

    started = datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds")
    run = a.run or datetime.datetime.now().strftime("%Y-%m-%d-%H%M")
    run_dir = os.path.join(HERE, "results", run)
    if os.path.exists(run_dir):
        if not a.force:
            sys.exit(f"{run_dir} exists; pick another --run or pass --force to replace it")
        shutil.rmtree(run_dir)
    logs = os.path.join(run_dir, "logs")
    os.makedirs(logs)

    info = plotkiln_info(a.plotkiln)
    mocks_abs = os.path.abspath(a.mocks.rstrip("/"))
    plotlyjs = a.plotlyjs or os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(mocks_abs))), "dist", "plotly.min.js")
    if not a.skip_kaleido:
        if not os.path.exists(plotlyjs):
            sys.exit(f"{plotlyjs} not found; pass --plotlyjs")
        kv = plotlyjs_version(plotlyjs)
        if kv != info.get("plotly_js"):
            sys.exit(f"plotly.js mismatch: plotkiln has {info.get('plotly_js')}, {plotlyjs} is {kv}")

    corpus, skipped, baselines = build_corpus(a.mocks, set(info["fallback_traces"]), a.limit)
    names = [stem(p) for p in corpus]
    if stem(WARMUP_FIGURE) in names:
        sys.exit("a corpus figure has the warm-up figure's name")
    corpus_file = os.path.join(run_dir, "corpus.txt")
    write_list(corpus_file, corpus)
    warm_file = os.path.join(run_dir, "corpus_with_warmup.txt")
    write_list(warm_file, [WARMUP_FIGURE] + corpus)
    cold_sample = sample(corpus, a.sample)
    sample_file = os.path.join(run_dir, "sample.txt")
    write_list(sample_file, cold_sample)
    print(f"corpus: {len(corpus)} figures ({skipped}); sample: {len(cold_sample)}", file=sys.stderr)

    # --- plotkiln: timing passes ---
    png = os.path.join(run_dir, "png")
    print("plotkiln: warm batch (1 worker)", file=sys.stderr)
    pk_out = os.path.join(png, "plotkiln")
    os.makedirs(pk_out)
    warm = run_plotkiln_batch(a.plotkiln, warm_file, pk_out, os.path.join(run_dir, "plotkiln_warm.jsonl"), 1, logs, "plotkiln_warm")
    warm_lines = [l for l in warm["lines"] if l["input"] != WARMUP_FIGURE]
    print(f"plotkiln: parallel batch ({a.jobs} workers)", file=sys.stderr)
    par = run_plotkiln_batch(a.plotkiln, corpus_file, None, os.path.join(run_dir, "plotkiln_parallel.jsonl"), a.jobs, logs,
                             "plotkiln_parallel")
    print("plotkiln: cold sample", file=sys.stderr)
    tmp = os.path.join(png, "plotkiln_cold")
    os.makedirs(tmp)
    cold = run_plotkiln_cold(a.plotkiln, cold_sample, tmp, logs)
    # --- plotkiln: memory passes ---
    print("plotkiln: memory passes", file=sys.stderr)
    shutil.rmtree(tmp)
    os.makedirs(tmp)
    cold_mem = run_plotkiln_cold(a.plotkiln, cold_sample, tmp, logs, memory=True)
    shutil.rmtree(tmp)
    warm_mem = run_plotkiln_batch(a.plotkiln, sample_file, None, os.path.join(logs, "plotkiln_warm_memory.jsonl"), 1, logs,
                                  "plotkiln_warm_memory", memory=True)
    par_mem = run_plotkiln_batch(a.plotkiln, corpus_file, None, os.path.join(logs, "plotkiln_parallel_memory.jsonl"), a.jobs,
                                 logs, "plotkiln_parallel_memory", memory=True)
    pk_cmp = compare(pk_out, names, baselines)

    ok = [l for l in warm_lines if l["ok"]]
    worst = sorted(((n, round(100 * c["diff_ratio"], 2)) for n, c in pk_cmp.items() if c.get("diff_ratio") is not None),
                   key=lambda x: -x[1])[:15]
    pk = {
        "version": info.get("plotkiln"),
        "plotly_js": info.get("plotly_js"),
        "success_pct": pct(len(ok), len(corpus)),
        "failures": [{"name": stem(l["input"]), "kind": l.get("error_kind"), "error": l.get("error")}
                     for l in warm_lines if not l["ok"]],
        "warm_ms": ms_stats([l["ms_total"] for l in ok]),
        "warm_layout_ms": ms_stats([l.get("ms_layout") for l in ok]),
        "warm_encode_ms": ms_stats([l.get("ms_encode") for l in ok]),
        "warm_wall_s": warm["wall_s"],
        "jobs": a.jobs,
        "parallel_wall_s": par["wall_s"],
        "parallel_fps": round(len(corpus) / par["wall_s"], 1),
        "parallel_failures": sum(1 for l in par["lines"] if not l["ok"]),
        "parallel_peak_pss": par_mem["peak_pss"],
        "warm_sample_peak_pss": warm_mem["peak_pss"],
        "cold_ms": ms_stats([r["wall_ms"] for r in cold if r["ok"]]),
        "cold_failures": sum(1 for r in cold if not r["ok"]),
        "cold_pss_mb": median_mb(cold_mem),
        "install_mb": mb(du(a.plotkiln)),
        "accuracy": accuracy(pk_cmp, names),
        "worst": worst,
    }

    # --- kaleido ---
    ka, ka_cmp, kw_by = None, {}, {}
    if not a.skip_kaleido:
        print("kaleido: warm (1 Chrome tab)", file=sys.stderr)
        ka_out = os.path.join(png, "kaleido")
        os.makedirs(ka_out)
        kw = run_kaleido_warm(a.python, corpus_file, ka_out, plotlyjs, os.path.join(run_dir, "kaleido_warm.jsonl"), logs,
                              "kaleido_warm")
        print("kaleido: cold sample", file=sys.stderr)
        ktmp = os.path.join(png, "kaleido_cold")
        os.makedirs(ktmp)
        kc = run_kaleido_cold(a.python, cold_sample, ktmp, plotlyjs, logs)
        print("kaleido: memory passes", file=sys.stderr)
        shutil.rmtree(ktmp)
        os.makedirs(ktmp)
        kc_mem = run_kaleido_cold(a.python, cold_sample, ktmp, plotlyjs, logs, memory=True)
        shutil.rmtree(ktmp)
        kmem_out = os.path.join(png, "kaleido_memory")
        os.makedirs(kmem_out)
        kw_mem = run_kaleido_warm(a.python, sample_file, kmem_out, plotlyjs, os.path.join(logs, "kaleido_warm_memory.jsonl"),
                                  logs, "kaleido_warm_memory", memory=True)
        shutil.rmtree(kmem_out)
        ka_cmp = compare(ka_out, names, baselines)
        kok = [l for l in kw["lines"] if l["ok"]]
        kw_by = {stem(l["input"]): l for l in kw["lines"]}
        parts = kaleido_install(a.python)
        ka = {
            "success_pct": pct(len(kok), len(corpus)),
            "failures": [{"name": stem(l["input"]), "error": l.get("error")} for l in kw["lines"] if not l["ok"]],
            "exit_code": kw["rc"],
            "warm_ms": ms_stats([l["ms_total"] for l in kok]),
            "warm_wall_s": kw["wall_s"],
            "warm_sample_peak_pss": kw_mem["peak_pss"],
            "ready_ms": kw["ready_ms"],
            "cold_ms": ms_stats([r["wall_ms"] for r in kc if r["ok"]]),
            "cold_failures": sum(1 for r in kc if not r["ok"]),
            "cold_pss_mb": median_mb(kc_mem),
            "install_mb": mb(sum(parts.values())),
            "install_parts": {k: mb(v) for k, v in parts.items()},
            "accuracy": accuracy(ka_cmp, names),
        }

    # --- per-figure results ---
    with open(os.path.join(run_dir, "results.jsonl"), "w") as f:
        by_name = {stem(l["input"]): l for l in warm_lines}
        for n in names:
            l = by_name.get(n, {})
            f.write(json.dumps({"name": n, "contender": "plotkiln", "ok": l.get("ok"), "ms": l.get("ms_total"),
                                "error_kind": l.get("error_kind"), "error": l.get("error"), "pixels": pk_cmp.get(n)}) + "\n")
            if ka is not None:
                k = kw_by.get(n, {})
                f.write(json.dumps({"name": n, "contender": "kaleido", "ok": k.get("ok"), "ms": k.get("ms_total"),
                                    "error": k.get("error"), "pixels": ka_cmp.get(n)}) + "\n")

    provenance = {
        "argv": sys.argv,
        "started": started,
        "finished": datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds"),
        "plotkiln_binary": a.plotkiln,
        "plotkiln_sha256": sha256(a.plotkiln),
        "plotkiln_info": info,
        "plotly_js": info.get("plotly_js"),
        "kaleido_plotlyjs": None if a.skip_kaleido else plotlyjs,
        "kaleido_plotlyjs_sha256": None if a.skip_kaleido else sha256(plotlyjs),
        "versions": tool_versions(None if a.skip_kaleido else a.python),
    }
    with open(os.path.join(run_dir, "provenance.json"), "w") as f:
        json.dump(provenance, f, indent=2)
    s = {"run": run, "machine": machine(), "provenance": provenance, "memory_metric": "pss",
         "corpus": {"total_mocks": len([x for x in os.listdir(a.mocks) if x.endswith('.json')]),
                    "size": len(corpus), "skipped": skipped, "cold_sample": len(cold_sample)},
         "plotkiln": pk, "kaleido": ka}
    with open(os.path.join(run_dir, "machine.txt"), "w") as f:
        f.write(s["machine"])
    write_summary(run_dir, s)
    print(open(os.path.join(run_dir, "summary.md")).read())


if __name__ == "__main__":
    main()
