"""Renders figures with Kaleido (Chrome) for the plotkiln benchmark.

Three modes. bench/run.py calls the first two in a fresh process:

  warm: one Kaleido instance renders every figure in --list one after the
        other; prints one JSON line per figure with its render time.
  one:  renders a single figure and exits (the cold-start measurement:
        Python start, Kaleido import, Chrome launch, render).
  refs: writes reference images for a corpus (phase 3, D2): <name>.png and
        <name>.svg for every figure in --list, then --manifest, a JSON file
        with the sha256 of each image (an SVG hashed with plotly.js's random
        plot and trace ids replaced) and the Kaleido and plotly.js versions, so a regenerated set can be compared with the committed
        one. Figures Kaleido cannot render are listed with their error.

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


def stable_svg(data):
    """The SVG with plotly.js's random ids replaced, for the manifest hash
    only: the plot id (fullLayout._uid, in the defs id, clip paths and
    gradients) and each trace's uid (in `trace<uid>` classes and `cb<uid>`
    colour-bar ids). Each id becomes `uid<n>`, numbered in order of first
    appearance, so the hash is stable across runs."""
    import re

    ids = []
    for pat in (rb'id="defs-([0-9a-f]{6})"', rb"\btrace([0-9a-f]{6})\b", rb"-cb([0-9a-f]{6,})\b"):
        for m in re.finditer(pat, data):
            if m.group(1) not in ids:
                ids.append(m.group(1))
    for i, uid in enumerate(ids):
        data = data.replace(uid, b"uid%03d" % i)
    return data


async def refs(args):
    import hashlib
    import importlib.metadata
    import re

    with open(args.list) as f:
        paths = [p.strip() for p in f if p.strip()]
    os.makedirs(args.out_dir, exist_ok=True)
    manifest = {
        "kaleido": importlib.metadata.version("kaleido"),
        "plotlyjs": os.path.basename(args.plotlyjs),
        "plotlyjs_sha256": hashlib.sha256(Path(args.plotlyjs).read_bytes()).hexdigest(),
        "figures": {},
    }
    async with kaleido.Kaleido(n=1, timeout=args.timeout, **kaleido_kwargs(args)) as k:
        for path in paths:
            name = os.path.splitext(os.path.basename(path))[0]
            entry = {}
            try:
                with open(path) as f:
                    fig = json.load(f)
                w, h = size_of(fig)
                for fmt in ("png", "svg"):
                    data = await k.calc_fig(fig, opts={"format": fmt, "width": w, "height": h})
                    if isinstance(data, str):
                        data = data.encode()
                    with open(os.path.join(args.out_dir, f"{name}.{fmt}"), "wb") as f:
                        f.write(data)
                    if fmt == "svg":
                        data = stable_svg(data)
                    entry[fmt] = hashlib.sha256(data).hexdigest()
            except Exception as e:  # noqa: BLE001 - record every failure
                entry["error"] = str(e).splitlines()[0][:300] if str(e) else type(e).__name__
            manifest["figures"][path] = entry
            print(json.dumps({"input": path, **entry}), flush=True)
    with open(args.manifest, "w") as f:
        json.dump(manifest, f, indent=1, sort_keys=True)
        f.write("\n")


def one(args):
    with open(args.figure) as f:
        fig = json.load(f)
    w, h = size_of(fig)
    png = kaleido.calc_fig_sync(fig, opts={"format": "png", "width": w, "height": h}, kopts=kaleido_kwargs(args))
    with open(args.output, "wb") as f:
        f.write(png)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("mode", choices=["warm", "one", "refs"])
    p.add_argument("--list")
    p.add_argument("--out-dir")
    p.add_argument("--figure")
    p.add_argument("--output")
    p.add_argument("--plotlyjs", required=True)
    p.add_argument("--warmup")
    p.add_argument("--manifest")
    p.add_argument("--timeout", type=float, default=60)
    args = p.parse_args()
    if args.mode == "warm":
        asyncio.run(warm(args))
    elif args.mode == "refs":
        if not (args.list and args.out_dir and args.manifest):
            p.error("refs needs --list, --out-dir and --manifest")
        asyncio.run(refs(args))
    else:
        one(args)


if __name__ == "__main__":
    sys.exit(main())
