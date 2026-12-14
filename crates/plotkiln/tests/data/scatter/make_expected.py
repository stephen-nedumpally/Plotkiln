#!/usr/bin/env python3
"""Writes plotly.js ground truth for the scatter module's tests
(crates/plotkiln/src/native/scatter.rs).

For every figure in crates/plotkiln/tests/figures/native (except any the
gate rejects) and in crates/plotkiln/tests/data/scatter/figures this runs

    target/release/plotkiln render FIGURE -o OUT.svg --route fallback

and stores the `<g class="trace scatter ...">` groups of plotly.js's SVG, in
paint order, as `svg/<name>.json` (`traces`), with the `<g class="trace
bars">` groups under `bars` when the figure has any (read by bar.rs's
tests) and the `<g class="trace boxes">` groups under `boxes` (read by
boxes.rs's tests). For the extra figures in `figures/` it also stores the part of
`plotkiln inspect FIGURE` the tests read (figure size, `_size`, per-axis
`range`, `_length`, `_offset`, `_m`, `_b`) as `goldens/<name>.json`; the native figures use crates/plotkiln/tests/goldens.

    cargo build --release -p plotkiln-cli
    python3 crates/plotkiln/tests/data/scatter/make_expected.py

Standard library only.
"""

import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", "..", "..", ".."))
NATIVE = os.path.join(ROOT, "crates", "plotkiln", "tests", "figures", "native")
EXTRA = os.path.join(HERE, "figures")
BINARY = os.path.join(ROOT, "target", "release", "plotkiln")
SKIP = set()  # every native fixture is eligible since phase 3 (D3)


def trace_groups(svg, kind="scatter"):
    """The trace groups of the scatter (or bar) layer, as text."""
    out = []
    pos = 0
    key = '<g class="trace ' + kind
    while True:
        i = svg.find(key, pos)
        if i < 0:
            return out
        depth = 0
        j = i
        while True:
            lt = svg.index("<", j)
            gt = svg.index(">", lt)
            tag = svg[lt : gt + 1]
            if tag.startswith("</g"):
                depth -= 1
            elif tag.startswith("<g") and not tag.endswith("/>"):
                depth += 1
            j = gt + 1
            if depth == 0:
                break
        out.append(svg[i:j])
        pos = j


def run(args):
    p = subprocess.run([BINARY] + args, capture_output=True, text=True)
    if p.returncode != 0:
        sys.exit("plotkiln %s: %s" % (" ".join(args), p.stderr))
    return p.stdout


def main():
    os.makedirs(os.path.join(HERE, "svg"), exist_ok=True)
    os.makedirs(os.path.join(HERE, "goldens"), exist_ok=True)
    figs = []
    for d, extra in ((NATIVE, False), (EXTRA, True)):
        for f in sorted(os.listdir(d)):
            if f.endswith(".json") and f[:-5] not in SKIP:
                figs.append((f[:-5], os.path.join(d, f), extra))
    with tempfile.TemporaryDirectory() as tmp:
        for name, path, extra in figs:
            out = os.path.join(tmp, name + ".svg")
            run(["render", path, "-o", out, "--route", "fallback"])
            with open(out, encoding="utf-8") as fh:
                svg = fh.read()
            groups = trace_groups(svg)
            expected = {"traces": groups}
            # the bar layer, for the bar module's tests (phase 3, D7)
            bars = trace_groups(svg, "bars")
            if bars:
                expected["bars"] = bars
            # the box layer, for the box module's tests (phase 4, D2)
            boxes = trace_groups(svg, "boxes")
            if boxes:
                expected["boxes"] = boxes
            with open(os.path.join(HERE, "svg", name + ".json"), "w") as fh:
                json.dump(expected, fh, indent=0)
                fh.write("\n")
            if extra:
                g = json.loads(run(["inspect", path]))
                keep = {
                    "figure": {k: g["figure"][k] for k in ("width", "height", "_size")},
                    "axes": {
                        letter: {k: g["axes"][letter][k] for k in ("range", "_length", "_offset", "_m", "_b")}
                        for letter in ("x", "y")
                    },
                }
                with open(os.path.join(HERE, "goldens", name + ".json"), "w") as fh:
                    json.dump(keep, fh, indent=1)
                    fh.write("\n")
            print(name, len(groups))


if __name__ == "__main__":
    main()
