#!/usr/bin/env python3
"""Write the legend part of plotly.js's SVG for the legend tests.

For every figure in crates/plotkiln/tests/data/legend/figures (or the
figures named on the command line), render it with the fallback route
(plotly.js in QuickJS) to SVG and keep two pieces: the legend's
`<clipPath id="legend...">` element and the `<g class="legend">` group.
They are written to crates/plotkiln/tests/data/legend/svg/<name>.svg,
which `native::legend::tests::legend_matches_plotly` compares with the
native drawing.

    cargo build --release -p plotkiln-cli
    python3 tools/legend_svg.py                 # every legend figure
    python3 tools/legend_svg.py --check         # exit 1 when one is stale
"""
import argparse
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DATA = os.path.join(ROOT, "crates", "plotkiln", "tests", "data", "legend")
BINARY = os.path.join(ROOT, "target", "release", "plotkiln")


def element(svg, start):
    """The element that starts at `start`, through its matching end tag."""
    name = svg[start + 1:svg.index(" ", start)]
    depth = 0
    i = start
    while True:
        j = svg.index("<", i)
        k = svg.index(">", j)
        tag = svg[j:k + 1]
        if tag.startswith("</" + name):
            depth -= 1
        elif tag.startswith("<" + name + " ") or tag.startswith("<" + name + ">"):
            if not tag.endswith("/>"):
                depth += 1
        i = k + 1
        if depth == 0:
            return svg[start:i]


def legend_part(svg):
    """clipPath + legend group, or None when plotly.js drew no legend."""
    c = svg.find('<clipPath id="legend')
    g = svg.find('<g class="legend"')
    if c < 0 or g < 0:
        return None
    return element(svg, c) + "\n" + element(svg, g) + "\n"


def render(binary, figure):
    out = subprocess.run(
        [binary, "render", "--route", "fallback", "-f", "svg", "-o", "-", figure],
        check=True, capture_output=True,
    )
    return out.stdout.decode("utf-8")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("figures", nargs="*", help="figure JSON files (default: every legend figure)")
    ap.add_argument("--check", action="store_true", help="compare only; exit 1 when one is stale")
    ap.add_argument("--binary", default=BINARY)
    a = ap.parse_args()
    figs = a.figures or sorted(
        os.path.join(DATA, "figures", f)
        for f in os.listdir(os.path.join(DATA, "figures")) if f.endswith(".json"))
    stale = 0
    for f in figs:
        name = os.path.splitext(os.path.basename(f))[0]
        part = legend_part(render(a.binary, f))
        path = os.path.join(DATA, "svg", name + ".svg")
        old = open(path, encoding="utf-8").read() if os.path.exists(path) else None
        if part is None:
            continue
        if old != part:
            stale += 1
            if a.check:
                print("stale:", name)
            else:
                with open(path, "w", encoding="utf-8") as fh:
                    fh.write(part)
                print("wrote", name)
    if a.check and stale:
        sys.exit(1)


if __name__ == "__main__":
    main()
