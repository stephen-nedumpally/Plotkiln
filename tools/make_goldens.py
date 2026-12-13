#!/usr/bin/env python3
"""Writes plotly.js ground truth for the native renderer's tests (phase 2, D9).

For every figure in crates/plotkiln/tests/figures/native/*.json this runs

    target/release/plotkiln inspect FIGURE

(plotly.js in the fallback engine, then a dump of its internal state: figure
size and margins, each cartesian axis with range, dtick, tick0, tick values
and labels, the tick angle used, drawn label and title positions, the legend
box and the full traces) and writes the output to
crates/plotkiln/tests/goldens/<name>.json, byte for byte.

    cargo build --release
    python3 tools/make_goldens.py            # write or refresh the goldens
    python3 tools/make_goldens.py --check    # exit 1 if any golden is stale

--check also fails on a figure with no golden and on a golden with no figure.

The goldens depend on the fonts plotkiln finds (text widths move margins,
legend boxes and tick angles), so regenerate them on the machine whose
fonts the tests run with, or pass the same --font-dir both times.

Standard library only.
"""

import argparse
import concurrent.futures
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FIGURES = os.path.join(ROOT, "crates", "plotkiln", "tests", "figures", "native")
GOLDENS = os.path.join(ROOT, "crates", "plotkiln", "tests", "goldens")
BINARY = os.path.join(ROOT, "target", "release", "plotkiln")
BUNDLE = os.path.join(ROOT, "js", "dist", "fallback.js")


def inspect(binary, figure, extra):
    """Returns (stdout text, error text or None)."""
    proc = subprocess.run(
        [binary, "inspect", figure] + extra,
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    if proc.returncode != 0:
        return None, proc.stderr.strip() or "exit code %d" % proc.returncode
    return proc.stdout, None


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--check", action="store_true", help="compare only; exit 1 when a golden is stale")
    ap.add_argument("--binary", default=BINARY, help="plotkiln binary (default: target/release/plotkiln)")
    ap.add_argument("--figures", default=FIGURES, help="directory of figure JSON files")
    ap.add_argument("--out", default=GOLDENS, help="directory for the goldens")
    ap.add_argument("--font-dir", action="append", default=[], help="passed on to plotkiln (repeatable)")
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 1, help="parallel plotkiln processes")
    args = ap.parse_args()

    if not os.path.isfile(args.binary):
        sys.exit("no plotkiln binary at %s; run cargo build --release first" % args.binary)
    if os.path.isfile(BUNDLE) and os.path.getmtime(BUNDLE) > os.path.getmtime(args.binary):
        print("warning: js/dist/fallback.js is newer than %s; rebuild with cargo build --release"
              % os.path.relpath(args.binary, ROOT), file=sys.stderr)

    names = sorted(f[:-5] for f in os.listdir(args.figures) if f.endswith(".json"))
    if not names:
        sys.exit("no figures in %s" % args.figures)
    extra = []
    for d in args.font_dir:
        extra += ["--font-dir", d]

    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
        results = list(pool.map(
            lambda n: inspect(args.binary, os.path.join(args.figures, n + ".json"), extra), names))

    failed = [(n, err) for n, (_, err) in zip(names, results) if err is not None]
    for n, err in failed:
        print("error: %s: %s" % (n, err), file=sys.stderr)
    if failed:
        sys.exit(1)

    os.makedirs(args.out, exist_ok=True)
    existing = sorted(f[:-5] for f in os.listdir(args.out) if f.endswith(".json"))
    orphans = [n for n in existing if n not in names]
    stale, written = [], 0
    for n, (text, _) in zip(names, results):
        path = os.path.join(args.out, n + ".json")
        old = None
        if os.path.isfile(path):
            with open(path, encoding="utf-8") as f:
                old = f.read()
        if old == text:
            continue
        stale.append(n)
        if not args.check:
            with open(path, "w", encoding="utf-8", newline="\n") as f:
                f.write(text)
            written += 1

    if args.check:
        for n in stale:
            print("stale: %s" % n, file=sys.stderr)
        for n in orphans:
            print("no figure for golden: %s" % n, file=sys.stderr)
        if stale or orphans:
            print("%d/%d goldens stale, %d orphaned; run python3 tools/make_goldens.py"
                  % (len(stale), len(names), len(orphans)), file=sys.stderr)
            sys.exit(1)
        print("%d/%d goldens up to date" % (len(names), len(names)))
        return

    for n in orphans:
        os.remove(os.path.join(args.out, n + ".json"))
    print("%d goldens: %d written, %d unchanged, %d orphans removed"
          % (len(names), written, len(names) - written, len(orphans)))


if __name__ == "__main__":
    main()
