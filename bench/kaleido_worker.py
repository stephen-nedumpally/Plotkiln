"""Renders figures with Kaleido (Chrome) for the plotkiln benchmark.

Two modes, both called by bench/run.py in a fresh process:

  warm: one Kaleido instance renders every figure in --list one after the
        other; prints one JSON line per figure with its render time.
  one:  renders a single figure and exits (the cold-start measurement:
        Python start, Kaleido import, Chrome launch, render).

Figure size follows plotly.js's make_baseline.py exactly: 700 x 500 unless
layout.autosize is unset or false and layout.width / height are given.
MathJax is disabled (mathjax=False) so Kaleido does not fetch it from a CDN;
plotkiln has no MathJax either, so both sides render LaTeX the same way
(as raw text).

--plotlyjs must be given: bench/run.py passes the plotly.js build at the
pinned commit, so Kaleido and plotkiln run the same plotly.js. Without it
Kaleido would use the (older) copy bundled with plotly.py.

--warmup renders one figure, untimed and not saved, before the "ready"
line, so the first timed figure does not pay for Chrome's first layout.
"""

import argparse
import asyncio
import json
import os
import sys
import time

from pathlib import Path

import kaleido


def size_of(fig):
    width, height = 700, 500
    layout = fig.get("layout") or {}
    if not layout.get("autosize"):
        width = layout.get("width", width)
        height = layout.get("height", height)
    return width, height


def kaleido_kwargs(args):
    # A (url, charset) pair is passed straight into Kaleido's page; a
    # file:// URL works where Chrome loads the page from a temp directory.
    return {"mathjax": False, "plotlyjs": (Path(args.plotlyjs).resolve().as_uri(), "utf-8")}


async def warm(args):
    with open(args.list) as f:
        paths = [p.strip() for p in f if p.strip()]
    os.makedirs(args.out_dir, exist_ok=True)
    t_open = time.perf_counter()
    async with kaleido.Kaleido(n=1, timeout=args.timeout, **kaleido_kwargs(args)) as k:
        if args.warmup:
            with open(args.warmup) as f:
                fig = json.load(f)
            w, h = size_of(fig)
            await k.calc_fig(fig, opts={"format": "png", "width": w, "height": h})
        print(json.dumps({"event": "ready", "ms": (time.perf_counter() - t_open) * 1e3}), flush=True)
        for path in paths:
            name = os.path.splitext(os.path.basename(path))[0]
            line = {"input": path, "ok": False}
            t = time.perf_counter()
            try:
                with open(path) as f:
                    fig = json.load(f)
                w, h = size_of(fig)
                png = await k.calc_fig(fig, opts={"format": "png", "width": w, "height": h})
                with open(os.path.join(args.out_dir, name + ".png"), "wb") as f:
                    f.write(png)
                line["ok"] = True
                line["bytes"] = len(png)
            except Exception as e:  # noqa: BLE001 - report every failure
                line["error"] = str(e).splitlines()[0][:300] if str(e) else type(e).__name__
            line["ms_total"] = (time.perf_counter() - t) * 1e3
            print(json.dumps(line), flush=True)


def one(args):
    with open(args.figure) as f:
        fig = json.load(f)
    w, h = size_of(fig)
    png = kaleido.calc_fig_sync(fig, opts={"format": "png", "width": w, "height": h}, kopts=kaleido_kwargs(args))
    with open(args.output, "wb") as f:
        f.write(png)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("mode", choices=["warm", "one"])
    p.add_argument("--list")
    p.add_argument("--out-dir")
    p.add_argument("--figure")
    p.add_argument("--output")
    p.add_argument("--plotlyjs", required=True)
    p.add_argument("--warmup")
    p.add_argument("--timeout", type=float, default=60)
    args = p.parse_args()
    if args.mode == "warm":
        asyncio.run(warm(args))
    else:
        one(args)


if __name__ == "__main__":
    sys.exit(main())
