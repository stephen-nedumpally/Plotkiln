#!/usr/bin/env python3
"""Pixel parity of the native route against the fallback route (week 2, D9).

For every figure: render a PNG with `--route native`; if the gate accepts
it, render the same figure with `--route fallback` and compare the two with
bench/compare.mjs (pixelmatch, as plotly.js's image tests do). Figures the
gate refuses are counted by reason.

    cargo build --release -p plotkiln-cli
    python3 bench/native_pixels.py                       # tests/figures/native
    python3 bench/native_pixels.py --list bench/corpus/proxy.txt
    python3 bench/native_pixels.py /path/to/plotly.js/test/image/mocks --threshold 0 --md out.md

--threshold is pixelmatch's colour threshold (0.4 like plotly.js's own
tests; 0 counts every changed pixel). Standard library only; needs node and
bench/node_modules (npm ci in bench/).
"""

import argparse
import collections
import concurrent.futures
import json
import os
import re
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_FIGURES = os.path.join(ROOT, "crates", "plotkiln", "tests", "figures", "native")
BINARY = os.path.join(ROOT, "target", "release", "plotkiln")
REASON = re.compile(r"not eligible for the native renderer: ([a-z_]+)")
# trace types neither route draws (geo, mapbox, 3D, ...)
UNSUPPORTED = re.compile(r"unsupported trace type")


def figures(args):
    out = []
    for d in args.dirs or ([] if args.list else [DEFAULT_FIGURES]):
        out += sorted(
            os.path.join(d, f) for f in os.listdir(d) if f.endswith(".json") and not f.endswith(".golden.json")
        )
    if args.list:
        base = ROOT
        with open(args.list) as fh:
            out += [os.path.join(base, line.strip()) for line in fh if line.strip()]
    return out


def render(path, tmp, i):
    native = os.path.join(tmp, f"{i}.native.png")
    fallback = os.path.join(tmp, f"{i}.fallback.png")
    r = subprocess.run([BINARY, "render", path, "-o", native, "--route", "native"], capture_output=True, text=True)
    if r.returncode != 0:
        m = REASON.search(r.stderr)
        if not m and UNSUPPORTED.search(r.stderr):
            return {"path": path, "outcome": "not_eligible", "reason": "unsupported_by_both_routes"}
        return {"path": path, "outcome": "not_eligible" if m else "native_error",
                "reason": m.group(1) if m else r.stderr.strip()[:300]}
    r = subprocess.run([BINARY, "render", path, "-o", fallback, "--route", "fallback"], capture_output=True, text=True)
    if r.returncode != 0:
        return {"path": path, "outcome": "fallback_error", "reason": r.stderr.strip()[:300]}
    return {"path": path, "outcome": "rendered", "test": native, "reference": fallback}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dirs", nargs="*", help="directories of figure JSON")
    ap.add_argument("--list", help="file with one figure path per line, relative to the repository")
    ap.add_argument("--threshold", type=float, default=0.4)
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 2)
    ap.add_argument("--md", help="write a Markdown summary here")
    ap.add_argument("--json", help="write per-figure results here")
    args = ap.parse_args()

    paths = figures(args)
    with tempfile.TemporaryDirectory() as tmp:
        with concurrent.futures.ThreadPoolExecutor(args.jobs) as ex:
            results = list(ex.map(lambda a: render(a[1], tmp, a[0]), enumerate(paths)))
        rendered = [r for r in results if r["outcome"] == "rendered"]
        lines = "".join(json.dumps({"name": r["path"], "test": r["test"], "reference": r["reference"]}) + "\n"
                        for r in rendered)
        cmp = subprocess.run(["node", os.path.join(ROOT, "bench", "compare.mjs"), "--threshold", str(args.threshold)],
                             input=lines, capture_output=True, text=True, cwd=os.path.join(ROOT, "bench"), check=True)
        scores = {s["name"]: s for s in map(json.loads, cmp.stdout.splitlines())}
    for r in rendered:
        s = scores[r["path"]]
        r.update(status=s["status"], diff_pixels=s["diff_pixels"], diff_ratio=s["diff_ratio"])
        del r["test"], r["reference"]

    n = len(results)
    identical = sum(1 for r in rendered if r["status"] == "match")
    within1 = sum(1 for r in rendered if r.get("diff_ratio") is not None and r["diff_ratio"] <= 0.01)
    reasons = collections.Counter(r["reason"] for r in results if r["outcome"] == "not_eligible")
    errors = [r for r in results if r["outcome"] in ("native_error", "fallback_error")]
    md = [
        "## Native pixels against the fallback",
        "",
        f"Figures: {n}. Rendered natively: {len(rendered)}/{n}. Pixel-identical: {identical}/{len(rendered)}; "
        f"within 1%: {within1}/{len(rendered)}. Errors: {len(errors)}. pixelmatch threshold {args.threshold}.",
        "",
    ]
    if reasons:
        md += ["| Gate reason | Figures |", "|---|---|"] + [f"| {k} | {v} |" for k, v in reasons.most_common()] + [""]
    diffs = sorted((r for r in rendered if r["status"] != "match"), key=lambda r: -(r["diff_ratio"] or 0))
    if diffs:
        md += ["| Figure | Differing pixels | Ratio |", "|---|---|---|"]
        md += [f"| {os.path.relpath(r['path'], ROOT)} | {r['diff_pixels']} | {r['diff_ratio']:.5f} |" for r in diffs]
        md.append("")
    for e in errors:
        md.append(f"- {e['outcome']}: {os.path.relpath(e['path'], ROOT)}: {e['reason']}")
    text = "\n".join(md)
    print(text)
    if args.md:
        with open(args.md, "w") as fh:
            fh.write(text + "\n")
    if args.json:
        with open(args.json, "w") as fh:
            json.dump(results, fh, indent=1)
    sys.exit(1 if errors else 0)


if __name__ == "__main__":
    main()
