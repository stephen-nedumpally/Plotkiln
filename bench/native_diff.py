#!/usr/bin/env python3
"""Compares the native renderer with plotly.js's own internals (week 2, D9).

For every figure:

  expected   `plotkiln inspect FIG`: plotly.js's internal state after a
             fallback render (figure size and margins, axes with their drawn
             tick labels and titles, the legend box, the trace groups)
  candidate  `plotkiln batch --route native -f svg`, then the same anchors
             read back from the SVG text

and compares the anchors (week-2 plan, decision 3):

  plot     plot rectangle of each subplot: overplot group translate plus
           its <clipPath class="plotclip"> rect, against the axes' _offset
           and _length
  ticks    every tick label of every axis: text exactly; drawn anchor point
           (x, y after the text's and its group's transforms), rotation and
           text-anchor
  titles   figure title and axis titles: text, anchor point, rotation
  legend   legend box (g.legend translate plus rect.bg, against the
           legend's _width and _effHeight) and every item's text and
           position inside the legend
  traces   trace groups in document order: type, number of marker paths
           and line paths

Strings must match exactly; numbers within --tol px (default 0.5).

    cargo build --release
    python3 bench/native_diff.py                            # the D9 test set, native
    python3 bench/native_diff.py --candidate fallback --strict   # extractor self-check
    python3 bench/native_diff.py figs/ --list more.txt --json out.json --md out.md

`--candidate fallback` reads the fallback's own SVG, so every difference it
reports is a bug in this script or in `__plotkiln_inspect`; it must report
zero. Figures the native renderer refuses are counted as not_eligible with
their gate reason, other failures as error with their error kind.

Not yet here (skeleton): pixel scores against the fallback and against the
baselines (bench/compare.mjs does the pixel comparison for bench/run.py).

Standard library only.
"""

import argparse
import concurrent.futures
import json
import math
import os
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_FIGURES = os.path.join(ROOT, "crates", "plotkiln", "tests", "figures", "native")
BINARY = os.path.join(ROOT, "target", "release", "plotkiln")
SVG_NS = "{http://www.w3.org/2000/svg}"
CATEGORIES = ["plot", "ticks", "titles", "legend", "traces"]


# ---- transforms ---------------------------------------------------------

IDENTITY = (1.0, 0.0, 0.0, 1.0, 0.0, 0.0)
TRANSFORM_RE = re.compile(r"(matrix|translate|scale|rotate|skewX|skewY)\s*\(([^)]*)\)")


def mul(m, n):
    """m * n for 2x3 affine matrices (a, b, c, d, e, f) as in SVG."""
    a, b, c, d, e, f = m
    A, B, C, D, E, F = n
    return (a * A + c * B, b * A + d * B, a * C + c * D, b * C + d * D,
            a * E + c * F + e, b * E + d * F + f)


def parse_transform(s):
    m = IDENTITY
    if not s:
        return m
    for name, args in TRANSFORM_RE.findall(s):
        v = [float(x) for x in re.split(r"[\s,]+", args.strip()) if x]
        if name == "translate":
            t = (1, 0, 0, 1, v[0] if v else 0.0, v[1] if len(v) > 1 else 0.0)
        elif name == "scale":
            sx = v[0] if v else 1.0
            sy = v[1] if len(v) > 1 else sx
            t = (sx, 0, 0, sy, 0, 0)
        elif name == "rotate":
            r = math.radians(v[0] if v else 0.0)
            t = (math.cos(r), math.sin(r), -math.sin(r), math.cos(r), 0, 0)
            if len(v) >= 3:
                t = mul(mul((1, 0, 0, 1, v[1], v[2]), t), (1, 0, 0, 1, -v[1], -v[2]))
        elif name == "matrix" and len(v) == 6:
            t = tuple(v)
        elif name == "skewX":
            t = (1, 0, math.tan(math.radians(v[0])), 1, 0, 0)
        elif name == "skewY":
            t = (1, math.tan(math.radians(v[0])), 0, 1, 0, 0)
        else:
            continue
        m = mul(m, t)
    return m


def num(v, default=0.0):
    if v is None or v == "":
        return default
    if isinstance(v, (int, float)):
        return float(v)
    try:
        return float(v)
    except ValueError:
        return default


def norm_dy(v):
    """dy as plotly.js writes it ('0em', None) in one comparable form."""
    if v is None or v in ("", "0", "0em", "0px"):
        return "0"
    return str(v)


def text_anchor(pos, outer=None):
    """Anchors of a drawn <text>: its point after transforms, rotation,
    text-anchor and dy. `pos` holds x, y, transform, anchor, dy, text;
    `outer` is the transform of the enclosing group, if any."""
    m = mul(parse_transform(outer), parse_transform(pos.get("transform")))
    x, y = num(pos.get("x")), num(pos.get("y"))
    a, b, c, d, e, f = m
    return {
        "text": pos.get("text") or "",
        "x": a * x + c * y + e,
        "y": b * x + d * y + f,
        "angle": round(math.degrees(math.atan2(b, a)), 6),
        "anchor": pos.get("anchor") or "start",
        "dy": norm_dy(pos.get("dy")),
    }


def put_list(out, prefix, items):
    out[prefix + "/count"] = len(items)
    for i, item in enumerate(items):
        for k, v in item.items():
            out["%s/%d/%s" % (prefix, i, k)] = v


# ---- expected anchors from plotkiln inspect -----------------------------

def anchors_from_inspect(d):
    out = {}
    for sp, r in sorted((d.get("subplots") or {}).items()):
        for k in ("x", "y", "w", "h"):
            out["plot/%s/%s" % (sp, k)] = r[k]
    for axid, ax in sorted((d.get("axes") or {}).items()):
        labels = [text_anchor(t, t.get("group_transform")) for t in ax.get("ticklabels") or []]
        put_list(out, "ticks/" + axid, labels)
        if ax.get("title_drawn"):
            for k, v in text_anchor(ax["title_drawn"]).items():
                out["titles/%s/%s" % (axid, k)] = v
    fig = d.get("figure") or {}
    if fig.get("title_drawn"):
        for k, v in text_anchor(fig["title_drawn"]).items():
            out["titles/main/%s" % k] = v
    leg = d.get("legend")
    if leg and leg.get("drawn"):
        tm = parse_transform(leg["drawn"].get("transform"))
        bw = num(leg.get("borderwidth"))
        # legend/draw.js: bg rect is _width - bw by _effHeight - bw at bw/2
        out["legend/box/x"] = tm[4] + bw / 2
        out["legend/box/y"] = tm[5] + bw / 2
        out["legend/box/w"] = num(leg.get("_width")) - bw
        out["legend/box/h"] = num(leg.get("_effHeight")) - bw
        items = []
        for it in leg["drawn"].get("items") or []:
            if it.get("text"):
                items.append(text_anchor(it["text"], it.get("transform")))
        put_list(out, "legend/items", items)
    put_list(out, "traces", [
        {"type": t.get("type"), "points": t.get("points"), "lines": t.get("lines")}
        for t in d.get("drawn_traces") or []
    ])
    return out


# ---- candidate anchors from SVG text ------------------------------------

def classes(el):
    return (el.get("class") or "").split()


def tag(el):
    return el.tag[len(SVG_NS):] if el.tag.startswith(SVG_NS) else el.tag


def walk(el, parent=None):
    yield el, parent
    for c in el:
        yield from walk(c, el)


def find(root, tagname, cls):
    return [(e, p) for e, p in walk(root) if tag(e) == tagname and cls in classes(e)]


def svg_text(el):
    return "".join(el.itertext())


def svg_pos(el):
    return {
        "text": svg_text(el), "x": el.get("x"), "y": el.get("y"),
        "transform": el.get("transform"), "anchor": el.get("text-anchor"),
        "dy": el.get("dy"),
    }


def anchors_from_svg(svg):
    root = ET.fromstring(svg)
    out = {}
    clips = {}
    for e, _ in walk(root):
        if tag(e) == "clipPath" and e.get("id"):
            clips[e.get("id")] = e

    # plot rectangle: <g class="overplot"><g class="xy" transform=... clip-path="url(#...plot)">
    for over, _ in find(root, "g", "overplot"):
        for g in over:
            if tag(g) != "g" or not classes(g):
                continue
            sp = classes(g)[0]
            m = re.match(r"url\(#([^)]+)\)", g.get("clip-path") or "")
            clip = clips.get(m.group(1)) if m else None
            rect = next((r for r in clip if tag(r) == "rect"), None) if clip is not None else None
            if rect is None:
                continue
            t = parse_transform(g.get("transform"))
            out["plot/%s/x" % sp] = t[4] + num(rect.get("x"))
            out["plot/%s/y" % sp] = t[5] + num(rect.get("y"))
            out["plot/%s/w" % sp] = num(rect.get("width"))
            out["plot/%s/h" % sp] = num(rect.get("height"))

    # tick labels: <g class="xtick"><text .../></g>
    ticks = {}
    for e, _ in walk(root):
        if tag(e) != "g":
            continue
        for c in classes(e):
            m = re.match(r"^([xy]\d*)tick$", c)
            if not m:
                continue
            t = next((x for x in e if tag(x) == "text"), None)
            if t is not None:
                ticks.setdefault(m.group(1), []).append(text_anchor(svg_pos(t), e.get("transform")))
    for axid, labels in sorted(ticks.items()):
        put_list(out, "ticks/" + axid, labels)

    # titles: <text class="gtitle">, <text class="xtitle">, <text class="x2title">
    for e, _ in walk(root):
        if tag(e) != "text":
            continue
        for c in classes(e):
            if c == "gtitle":
                key = "main"
            else:
                m = re.match(r"^([xy]\d*)title$", c)
                if not m:
                    continue
                key = m.group(1)
            for k, v in text_anchor(svg_pos(e)).items():
                out["titles/%s/%s" % (key, k)] = v

    # legend box and items
    legends = find(root, "g", "legend")
    if legends:
        g = legends[0][0]
        tm = parse_transform(g.get("transform"))
        bg = next((r for r in g if tag(r) == "rect" and "bg" in classes(r)), None)
        if bg is not None:
            out["legend/box/x"] = tm[4] + num(bg.get("x"))
            out["legend/box/y"] = tm[5] + num(bg.get("y"))
            out["legend/box/w"] = num(bg.get("width"))
            out["legend/box/h"] = num(bg.get("height"))
        items = []
        for it, _ in find(g, "g", "traces"):
            t = next((x for x, _ in walk(it) if tag(x) == "text" and "legendtext" in classes(x)), None)
            if t is not None:
                items.append(text_anchor(svg_pos(t), it.get("transform")))
        put_list(out, "legend/items", items)

    # trace groups
    traces = []
    for e, _ in find(root, "g", "trace"):
        cl = classes(e)
        pts = sum(1 for x, _ in walk(e) if tag(x) == "path" and "point" in classes(x))
        lines = sum(1 for x, _ in walk(e) if tag(x) == "path" and "js-line" in classes(x))
        traces.append({"type": cl[1] if len(cl) > 1 else None, "points": pts, "lines": lines})
    put_list(out, "traces", traces)
    return out


# ---- comparison ---------------------------------------------------------

def compare(expected, got, tol):
    # an axis drawn with no tick labels leaves no <g class="xtick"> in the
    # SVG, so the SVG side has no count for it: that is a count of 0
    got = dict(got)
    for k, v in expected.items():
        if k.startswith("ticks/") and k.endswith("/count") and k not in got:
            got[k] = 0
    diffs = []
    for k in sorted(set(expected) | set(got)):
        if k not in got:
            diffs.append({"anchor": k, "expected": expected[k], "got": None, "why": "missing"})
            continue
        if k not in expected:
            diffs.append({"anchor": k, "expected": None, "got": got[k], "why": "extra"})
            continue
        e, g = expected[k], got[k]
        if isinstance(e, (int, float)) and isinstance(g, (int, float)) \
                and not isinstance(e, bool) and not isinstance(g, bool):
            if not abs(e - g) <= tol:
                diffs.append({"anchor": k, "expected": e, "got": g, "why": "off by %.4g" % (g - e)})
        elif e != g:
            diffs.append({"anchor": k, "expected": e, "got": g, "why": "differs"})
    return diffs


def category(anchor):
    return anchor.split("/", 1)[0]


# ---- running plotkiln ---------------------------------------------------

def run_inspect(binary, path, extra):
    p = subprocess.run([binary, "inspect", path] + extra, capture_output=True, text=True, encoding="utf-8")
    if p.returncode != 0:
        return None, (p.stderr.strip() or "exit %d" % p.returncode)
    try:
        return json.loads(p.stdout), None
    except ValueError as e:
        return None, "inspect output is not JSON: %s" % e


def run_batch(binary, paths, route, out_dir, jobs, extra):
    """Renders every figure to SVG in one batch process. Returns
    {input path: report line}."""
    report = os.path.join(out_dir, "report.jsonl")
    lst = os.path.join(out_dir, "inputs.txt")
    with open(lst, "w", encoding="utf-8") as f:
        f.write("\n".join(paths) + "\n")
    cmd = [binary, "batch", "--list", lst, "--out-dir", os.path.join(out_dir, "svg"),
           "--route", route, "-f", "svg", "--jobs", str(jobs), "--report", report] + extra
    p = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8")
    lines = {}
    if os.path.isfile(report):
        with open(report, encoding="utf-8") as f:
            for line in f:
                if line.strip():
                    r = json.loads(line)
                    lines[r["input"]] = r
    if not lines:
        sys.exit("plotkiln batch wrote no report (exit %d): %s" % (p.returncode, p.stderr.strip()))
    return lines


def collect(inputs, list_file):
    paths = []
    for p in inputs:
        if os.path.isdir(p):
            paths += sorted(os.path.join(p, f) for f in os.listdir(p)
                            if f.endswith(".json") and not f.endswith(".golden.json"))
        else:
            paths.append(p)
    if list_file:
        with open(list_file, encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if line and not line.startswith("#"):
                    paths.append(line)
    return paths


def name_of(path):
    return os.path.splitext(os.path.basename(path))[0]


def kn(k, n):
    return "%d/%d" % (k, n)


def markdown(summary):
    s = summary
    lines = [
        "## native_diff: %s against plotly.js internals" % s["candidate"],
        "",
        "Figures: %d. Compared: %s; identical at every anchor: %s; not eligible: %s; "
        "candidate error: %s; fallback error: %s. Tolerance %g px."
        % (s["figures"], kn(s["outcomes"]["compared"], s["figures"]),
           kn(s["identical"], s["outcomes"]["compared"]),
           kn(s["outcomes"]["not_eligible"], s["figures"]),
           kn(s["outcomes"]["error"], s["figures"]),
           kn(s["outcomes"]["fallback_error"], s["figures"]), s["tol"]),
        "",
        "| Anchor | Figures matching | Anchors matching |",
        "|---|---|---|",
    ]
    for c in CATEGORIES:
        st = s["categories"][c]
        lines.append("| %s | %s | %s |" % (c, kn(st["figures_ok"], st["figures"]),
                                             kn(st["anchors_ok"], st["anchors"])))
    if s["gate_reasons"]:
        lines += ["", "| Gate reason | Figures |", "|---|---|"]
        for r, n in sorted(s["gate_reasons"].items(), key=lambda x: (-x[1], x[0])):
            lines.append("| %s | %d |" % (r, n))
    if s["error_kinds"]:
        lines += ["", "| Error kind | Figures |", "|---|---|"]
        for r, n in sorted(s["error_kinds"].items(), key=lambda x: (-x[1], x[0])):
            lines.append("| %s | %d |" % (r, n))
    worst = [f for f in s["per_figure"] if f["outcome"] == "compared" and f["diffs"]]
    if worst:
        lines += ["", "| Figure | Differences | First |", "|---|---|---|"]
        for f in sorted(worst, key=lambda f: (-len(f["diffs"]), f["name"]))[:20]:
            d = f["diffs"][0]
            lines.append("| %s | %d | `%s` expected %s got %s |" % (
                f["name"], len(f["diffs"]), d["anchor"],
                json.dumps(d["expected"], ensure_ascii=False), json.dumps(d["got"], ensure_ascii=False)))
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("inputs", nargs="*", help="figure files or directories (default: the D9 test set)")
    ap.add_argument("--list", help="file with more figure paths, one per line")
    ap.add_argument("--candidate", choices=["native", "fallback"], default="native",
                    help="route whose SVG is compared (fallback: self-check of this script)")
    ap.add_argument("--binary", default=BINARY)
    ap.add_argument("--tol", type=float, default=0.5, help="tolerance for numbers, px")
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    ap.add_argument("--font-dir", action="append", default=[], help="passed on to plotkiln")
    ap.add_argument("--json", help="write the JSON summary here (default: stdout after the table)")
    ap.add_argument("--md", help="write the markdown table here (default: stdout)")
    ap.add_argument("--strict", action="store_true",
                    help="exit 1 when a compared figure differs or a figure fails")
    args = ap.parse_args()

    if not os.path.isfile(args.binary):
        sys.exit("no plotkiln binary at %s; run cargo build --release first" % args.binary)
    paths = collect(args.inputs or [DEFAULT_FIGURES], args.list)
    if not paths:
        sys.exit("no figures")
    paths = [os.path.abspath(p) for p in paths]
    extra = []
    for d in args.font_dir:
        extra += ["--font-dir", d]

    with tempfile.TemporaryDirectory(prefix="native_diff-") as tmp:
        with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
            inspected = list(pool.map(lambda p: run_inspect(args.binary, p, extra), paths))
        report = run_batch(args.binary, paths, args.candidate, tmp, max(1, args.jobs), extra)

        per_figure = []
        for path, (dump, ierr) in zip(paths, inspected):
            rec = {"name": name_of(path), "path": os.path.relpath(path, ROOT), "diffs": []}
            line = report.get(path)
            if dump is None:
                rec.update(outcome="fallback_error", error=ierr)
            elif line is None:
                rec.update(outcome="error", error_kind="no_report", error="figure missing from the batch report")
            elif not line["ok"]:
                kind = line.get("error_kind")
                if kind == "not_eligible":
                    rec.update(outcome="not_eligible", reason=line.get("route_reason"),
                               detail=line.get("route_detail"))
                else:
                    rec.update(outcome="error", error_kind=kind, error=line.get("error"))
            else:
                try:
                    with open(line["output"], encoding="utf-8") as f:
                        got = anchors_from_svg(f.read())
                except (OSError, ET.ParseError) as e:
                    rec.update(outcome="error", error_kind="svg_parse", error=str(e))
                else:
                    expected = anchors_from_inspect(dump)
                    rec.update(outcome="compared", route=line.get("route"),
                               anchors={c: sum(1 for k in expected if category(k) == c) for c in CATEGORIES},
                               diffs=compare(expected, got, args.tol))
            per_figure.append(rec)

    outcomes = {k: 0 for k in ("compared", "not_eligible", "error", "fallback_error")}
    gate, kinds = {}, {}
    cats = {c: {"figures": 0, "figures_ok": 0, "anchors": 0, "anchors_ok": 0} for c in CATEGORIES}
    identical = 0
    for f in per_figure:
        outcomes[f["outcome"]] += 1
        if f["outcome"] == "not_eligible":
            gate[f.get("reason") or "?"] = gate.get(f.get("reason") or "?", 0) + 1
        if f["outcome"] == "error":
            kinds[f.get("error_kind") or "?"] = kinds.get(f.get("error_kind") or "?", 0) + 1
        if f["outcome"] != "compared":
            continue
        if not f["diffs"]:
            identical += 1
        for c in CATEGORIES:
            # anchors the reference has that the candidate lacks or draws
            # differently; an extra candidate anchor fails the figure only
            bad = {d["anchor"] for d in f["diffs"] if category(d["anchor"]) == c and d["why"] != "extra"}
            extra = any(category(d["anchor"]) == c and d["why"] == "extra" for d in f["diffs"])
            st = cats[c]
            st["figures"] += 1
            st["figures_ok"] += 0 if (bad or extra) else 1
            st["anchors"] += f["anchors"][c]
            st["anchors_ok"] += f["anchors"][c] - len(bad)
    summary = {
        "candidate": args.candidate,
        "tol": args.tol,
        "figures": len(per_figure),
        "outcomes": outcomes,
        "identical": identical,
        "categories": cats,
        "gate_reasons": gate,
        "error_kinds": kinds,
        "per_figure": per_figure,
    }

    md = markdown(summary)
    if args.md:
        with open(args.md, "w", encoding="utf-8") as f:
            f.write(md)
    else:
        sys.stdout.write(md)
    text = json.dumps(summary, indent=2, ensure_ascii=False, sort_keys=True) + "\n"
    if args.json:
        with open(args.json, "w", encoding="utf-8") as f:
            f.write(text)
    elif args.md:
        sys.stdout.write(text)

    if args.strict and (identical != outcomes["compared"] or outcomes["compared"] != len(per_figure)):
        sys.exit(1)


if __name__ == "__main__":
    main()
