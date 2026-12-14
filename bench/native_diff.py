#!/usr/bin/env python3
"""Compares the native renderer with plotly.js's own internals (phase 2, D9).

For every figure:

  expected   `plotkiln inspect FIG`: plotly.js's internal state after a
             fallback render (figure size and margins, axes with their drawn
             tick labels and titles, the legend box, the trace groups)
  candidate  `plotkiln batch --route native -f svg`, then the same anchors
             read back from the SVG text

and compares the anchors (phase-2 plan, decision 3):

  plot     plot rectangle of each subplot: overplot group translate plus
           its <clipPath class="plotclip"> rect, against the axes' _offset
           and _length
  ticks    every tick label of every axis: text exactly; drawn anchor point
           (x, y after the text's and its group's transforms), rotation,
           text-anchor and (phase 4, D11) font size
  titles   figure title and axis titles: text, anchor point, rotation
  legend   legend box (g.legend translate plus rect.bg, against the
           legend's _width and _effHeight) and every item's text and
           position inside the legend
  traces   trace groups in document order: type, number of marker paths
           and line paths
  layers   (phase 3) trace layers of each subplot in drawing order
           ("barlayer mlayer", "scatterlayer mlayer", ...)
  geometry (phase 3) per trace group, every fill, line and point path (a
           marker or a bar): the transform and d, compared as path
           strings whose commands must match exactly and whose numbers
           must agree within --geom-tol px (default 0.01)
  axes     (phase 3 review) grid lines, zero lines and axis lines: per
           class (xgrid, yzl, xlines-above, ...) their count and every
           path, against the fallback's own SVG of the figure (a second
           batch run), as geometry; the inspect dump does not hold them.
           Not compared with --candidate fallback, where the reference
           would be the candidate itself

  colorbars (phase 4, D4) every colour bar in document order: the group's
           translate, the box (rect.cbbg), the fill rect (with its
           group's translate) and the outline, the gradient's direction
           and stops, the tick labels (as for axis ticks) and the title
  colors   (phase 4, D4) the colour of every point of a trace with a
           colour scale (marker fill, and marker line stroke when that is
           scaled), as r,g,b,a; traces are matched to the document order of
           the trace groups by trace layer (bars, then scatter), then data
           order. A figure where that does not line up has its colours
           counted as not compared (colors_not_compared), never as
           matching. Points Drawing.translatePoints removes are left out
           (non-numeric positions, and non-positive values on a log axis);
           an open symbol (symbol number % 200 >= 100) is drawn with no
           fill and its colour as stroke (Drawing.singlePointStyle), so it
           is compared there

Strings must match exactly; numbers within --tol px (default 0.5);
geometry within --geom-tol px.

With --kaleido DIR (phase 3, D10), the text anchors of each native SVG are
also read against Kaleido's SVG of the same figure (DIR/<name>.svg, as
written by `bench/kaleido_worker.py refs`): Chrome measures text with its
own font stack, so this is reported (largest delta, anchors over 0.5 px and
over 2 px) and never fails a figure.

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
CATEGORIES = ["plot", "ticks", "titles", "legend", "traces", "layers", "geometry", "axes",
              "colorbars", "colors"]
# per trace, at most this many paths of each kind are compared (the inspect
# dump keeps the same number, MAX_POINTS in js/src/entry.js)
MAX_PATHS = 2000
GEOMETRY_KINDS = ("fills", "lines", "points")
# only in box trace groups: path.box and path.mean
BOX_KINDS = ("boxes", "means")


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


# ---- path geometry -------------------------------------------------------

NUMBER_RE = re.compile(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?")


def geometry(transform, d):
    """A path as one value: {"path": "<transform>|<d>"}; compared by
    path_close."""
    return {"path": "%s|%s" % (transform or "", d or "")}


def path_close(e, g, tol):
    """Whether two geometry values have the same commands and numbers
    within tol. Returns (ok, largest number difference)."""
    a, b = e["path"], g["path"]
    if a == b:
        return True, 0.0
    if NUMBER_RE.sub("#", a) != NUMBER_RE.sub("#", b):
        return False, None
    na = [float(x) for x in NUMBER_RE.findall(a)]
    nb = [float(x) for x in NUMBER_RE.findall(b)]
    worst = max((abs(x - y) for x, y in zip(na, nb)), default=0.0)
    return worst <= tol, worst


def put_geometry(out, i, kind, items):
    items = items[:MAX_PATHS]
    out["geometry/%d/%s/count" % (i, kind)] = len(items)
    for j, it in enumerate(items):
        out["geometry/%d/%s/%d" % (i, kind, j)] = geometry(it.get("transform"), it.get("d"))


# ---- expected anchors from plotkiln inspect -----------------------------

def anchors_from_inspect(d):
    out = {}
    for sp, r in sorted((d.get("subplots") or {}).items()):
        for k in ("x", "y", "w", "h"):
            out["plot/%s/%s" % (sp, k)] = r[k]
    for axid, ax in sorted((d.get("axes") or {}).items()):
        labels = [dict(text_anchor(t, t.get("group_transform")), size=t.get("font_size"))
                  for t in ax.get("ticklabels") or []]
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
    for sp, layers in sorted((d.get("layers") or {}).items()):
        out["layers/%s" % sp] = " ; ".join(layers)
    for i, t in enumerate(d.get("drawn_traces") or []):
        g = t.get("geometry")
        if g is None:  # a dump from before phase 3
            continue
        for kind in GEOMETRY_KINDS:
            put_geometry(out, i, kind, g.get(kind) or [])
        # box groups (phase 4, D2): the box and mean paths
        if "boxes" in g:
            for kind in BOX_KINDS:
                put_geometry(out, i, kind, g.get(kind) or [])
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


def svg_font_size(el):
    """The font-size (px) of a <text>'s style, None without one."""
    m = re.search(r"font-size:\s*([0-9.eE+-]+)px", el.get("style") or "")
    return float(m.group(1)) if m else None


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

    # tick labels: <g class="xtick"><text .../></g>, cartesian only (a polar
    # radial axis also draws <g class="xtick">, inside <g class="polarlayer">,
    # and the inspect dump has no polar axes)
    polar = set()
    for e, _ in find(root, "g", "polarlayer"):
        polar.update(id(x) for x, _ in walk(e))
    ticks = {}
    for e, _ in walk(root):
        if tag(e) != "g" or id(e) in polar:
            continue
        for c in classes(e):
            m = re.match(r"^([xy]\d*)tick$", c)
            if not m:
                continue
            t = next((x for x in e if tag(x) == "text"), None)
            if t is not None:
                a = text_anchor(svg_pos(t), e.get("transform"))
                a["size"] = svg_font_size(t)
                ticks.setdefault(m.group(1), []).append(a)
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

    # trace layers and drawn geometry
    for over, _ in find(root, "g", "overplot"):
        for sp in over:
            if tag(sp) == "g" and classes(sp):
                out["layers/%s" % sp.get("class")] = " ; ".join(
                    l.get("class") or "" for l in sp if tag(l) == "g")
    for i, (e, _) in enumerate(find(root, "g", "trace")):
        def paths(cls):
            return [{"d": x.get("d"), "transform": x.get("transform")}
                    for x, _ in walk(e) if tag(x) == "path" and cls in classes(x)]
        pts = []
        for x, _ in walk(e):
            if "point" not in classes(x):
                continue
            if tag(x) == "path":
                pts.append({"d": x.get("d"), "transform": x.get("transform")})
            elif tag(x) == "g":
                pts += [{"d": y.get("d"), "transform": y.get("transform")}
                        for y, _ in walk(x) if tag(y) == "path"]
        put_geometry(out, i, "fills", paths("js-fill"))
        put_geometry(out, i, "lines", paths("js-line"))
        put_geometry(out, i, "points", pts)
        if "boxes" in classes(e):
            put_geometry(out, i, "boxes", paths("box"))
            put_geometry(out, i, "means", paths("mean"))
    return out


# ---- colours and colour bars (phase 4, D4) -------------------------------

HEX_RE = re.compile(r"^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$")
RGB_RE = re.compile(r"^rgba?\(([^)]*)\)$")


def norm_color(c, opacity=None):
    """A CSS colour ('#444', 'rgb(1, 2, 3)', 'rgba(1,2,3,0.5)') as
    "r,g,b,a", with `opacity` (a fill-opacity) taking the place of alpha
    when given. Anything else is returned as it is."""
    if c is None:
        return None
    c = c.strip()
    rgb, a = None, 1.0
    m = HEX_RE.match(c)
    if m:
        h = m.group(1)
        if len(h) == 3:
            h = "".join(x * 2 for x in h)
        rgb = [int(h[i:i + 2], 16) for i in (0, 2, 4)]
    m = RGB_RE.match(c)
    if m:
        parts = [x.strip() for x in m.group(1).split(",")]
        rgb = [round(float(x)) for x in parts[:3]]
        if len(parts) > 3:
            a = float(parts[3])
    if rgb is None:
        return c
    if opacity is not None:
        a = opacity
    return "%d,%d,%d,%s" % (rgb[0], rgb[1], rgb[2], round(a, 4))


def style_of(el, key, up=()):
    """A style property of `el`, else of the nearest element of `up` (its
    ancestors, nearest first) that sets it: the native SVG may set a style
    the points share on their group."""
    for e in (el,) + tuple(up):
        m = re.search(r"(?:^|;)\s*%s:\s*([^;]+)" % re.escape(key), e.get("style") or "")
        if m:
            return m.group(1).strip()
    return None


def walk_up(el, up=()):
    """Like walk, with each element's ancestors, nearest first."""
    yield el, up
    for c in el:
        yield from walk_up(c, (el,) + up)


def put_rect(out, prefix, tm, r):
    """A rect's x, y, width and height, with the translate `tm` added."""
    if r is None:
        return
    out[prefix + "/x"] = tm[4] + num(r.get("x"))
    out[prefix + "/y"] = tm[5] + num(r.get("y"))
    out[prefix + "/w"] = num(r.get("width"))
    out[prefix + "/h"] = num(r.get("height"))


def put_gradient(out, prefix, g):
    if g is None:
        return
    out[prefix + "/dir"] = " ".join(str(g.get(k)) for k in ("x1", "y1", "x2", "y2"))
    put_list(out, prefix + "/stops", [
        {"offset": s.get("offset"), "color": norm_color(s.get("color"), num(s.get("opacity"), 1.0))}
        for s in g.get("stops") or []])


# trace layers in drawing order, for matching traces to their groups, and
# the class each trace type's group carries
LAYER_RANK = {"bar": 0, "histogram": 0, "box": 1, "scatter": 2}
GROUP_TYPE = {"bar": "bars", "histogram": "bars", "box": "boxes", "scatter": "scatter"}


def drawn_order(d):
    """fullData indices in the document order of their trace groups, or
    None when that cannot be matched."""
    traces = d.get("traces") or []
    calcs = d.get("calcdata") or []
    idx = []
    for i, t in enumerate(traces):
        if t.get("visible") is not True or t.get("type") not in LAYER_RANK:
            continue
        cd = calcs[i] if i < len(calcs) else None
        if not cd or not (cd.get("points") or []):
            continue
        idx.append(i)
    idx.sort(key=lambda i: (LAYER_RANK[traces[i]["type"]], i))
    drawn = d.get("drawn_traces") or []
    if len(idx) != len(drawn) or any(GROUP_TYPE[traces[i]["type"]] != t.get("type") for i, t in zip(idx, drawn)):
        return None
    return idx


def is_open_symbol(v):
    """Drawing.symbolNumber(v) % 200 >= 100 for a value fullData holds
    (supplyDefaults has already reduced it to a known name or number)."""
    if isinstance(v, bool) or v is None:
        return False
    if isinstance(v, str):
        try:
            v = float(v)
        except ValueError:
            return "-open" in v
    if not isinstance(v, (int, float)) or not math.isfinite(v):
        return False
    n = math.floor(max(v, 0))
    return n < 400 and n % 200 >= 100


def colors_from_inspect(d):
    """Expected point colours, and the reasons colours that the dump has
    could not be compared (an empty list when all were)."""
    out, skipped = {}, []
    scales = d.get("colorscales") or []
    if not any(scales):
        return out, skipped
    order = drawn_order(d)
    if order is None:
        skipped.append("trace groups do not line up with the scaled traces")
        return out, skipped
    traces = d.get("traces") or []
    axes = d.get("axes") or {}

    def numeric(v):
        return isinstance(v, (int, float)) and not isinstance(v, bool) and math.isfinite(v)

    def axis_type(t, letter):
        ax = axes.get(t.get(letter + "axis") or letter) or {}
        return ax.get("type")

    for g, i in enumerate(order):
        sc = scales[i] if i < len(scales) else None
        if not sc:
            continue
        t = traces[i]
        marker = t.get("marker") or {}
        mcc = sc.get("mcc") or []
        mlcc = sc.get("mlcc") or []
        # the dump's per-point colours, in calcdata order
        n = max(len(mcc), len(mlcc))
        keep = list(range(n))
        opened = [False] * n
        if t["type"] == "scatter":
            if "markers" not in (t.get("mode") or ""):
                continue
            # Drawing.translatePoints removes markers whose position does
            # not map to a pixel: non-numeric, or non-positive on a log axis
            pts = (d["calcdata"][i] or {}).get("points") or []
            logs = {c: axis_type(t, c) == "log" for c in "xy"}

            def drawn(p):
                return all(numeric(p.get(c)) and (not logs[c] or p.get(c) > 0) for c in "xy")
            keep = [j for j in keep if j < len(pts) and drawn(pts[j])]
            sym = marker.get("symbol")
            opened = [is_open_symbol(sym[j] if isinstance(sym, list) and j < len(sym)
                                     else (None if isinstance(sym, list) else sym))
                      for j in range(n)]
        keep = keep[:MAX_PATHS]

        def fill_color(j):
            if j < len(mcc) and mcc[j] is not None:
                return norm_color(mcc[j])
            c = marker.get("color")
            return norm_color(c) if isinstance(c, str) else None

        def item(c, j):
            return {"c": c, "fill": "none"} if opened[j] else {"c": c}
        if sc.get("marker"):
            put_list(out, "colors/%d/fill" % g, [item(fill_color(j), j) for j in keep])
        if sc.get("marker_line"):
            # an open marker's stroke is its fill colour, not marker.line
            put_list(out, "colors/%d/stroke" % g,
                     [item(fill_color(j) if opened[j] else norm_color(mlcc[j] if j < len(mlcc) else None), j)
                      for j in keep])
    return out, skipped


def colors_from_svg(svg, expected):
    """Point colours of the trace groups that `expected` has colours for."""
    root = ET.fromstring(svg)
    out = {}
    groups = [e for e, _ in find(root, "g", "trace")]
    for k in expected:
        m = re.match(r"^colors/(\d+)/(fill|stroke)/count$", k)
        if not m:
            continue
        g, kind = int(m.group(1)), m.group(2)
        if g >= len(groups):
            continue
        items = []
        for x, up in walk_up(groups[g]):
            if "point" not in classes(x):
                continue
            if tag(x) == "path":
                paths = [(x, up)]
            elif tag(x) == "g":
                paths = [(y, yup + up) for y, yup in walk_up(x) if tag(y) == "path"]
            else:
                continue
            for p, pu in paths:
                fill = style_of(p, "fill", pu)
                if fill == "none":
                    # an open marker: its colour is the stroke
                    c = style_of(p, "stroke", pu)
                    items.append({"c": norm_color(c, num(style_of(p, "stroke-opacity", pu), 1.0)),
                                  "fill": "none"})
                    continue
                c = style_of(p, kind, pu)
                items.append({"c": norm_color(c, num(style_of(p, kind + "-opacity", pu), 1.0))})
        put_list(out, "colors/%d/%s" % (g, kind), items[:MAX_PATHS])
    return out


def colorbars_from_inspect(d):
    out = {}
    bars = d.get("colorbars") or []
    if not bars:
        return out
    out["colorbars/count"] = len(bars)
    for i, cb in enumerate(bars):
        p = "colorbars/%d" % i
        tm = parse_transform(cb.get("transform"))
        out[p + "/x"], out[p + "/y"] = tm[4], tm[5]
        put_rect(out, p + "/box", IDENTITY, cb.get("bg"))
        put_rect(out, p + "/fill", parse_transform(cb.get("fills_transform")), cb.get("fill"))
        put_rect(out, p + "/outline", IDENTITY, cb.get("outline"))
        put_gradient(out, p + "/gradient", cb.get("gradient"))
        put_list(out, p + "/ticks", [text_anchor(t, t.get("group_transform"))
                                     for t in cb.get("ticklabels") or []])
        if cb.get("title"):
            for k, v in text_anchor(cb["title"]).items():
                out[p + "/title/" + k] = v
    return out


def colorbars_from_svg(svg):
    root = ET.fromstring(svg)
    out = {}
    bars = [e for e, _ in find(root, "g", "colorbar")]
    if not bars:
        return out
    grads = {e.get("id"): e for e, _ in walk(root) if tag(e) == "linearGradient"}
    out["colorbars/count"] = len(bars)
    for i, g in enumerate(bars):
        p = "colorbars/%d" % i
        tm = parse_transform(g.get("transform"))
        out[p + "/x"], out[p + "/y"] = tm[4], tm[5]
        kids = [x for x in g]
        bg = next((x for x in kids if tag(x) == "rect" and "cbbg" in classes(x)), None)
        put_rect(out, p + "/box", IDENTITY, bg)
        fills = next((x for x in kids if tag(x) == "g" and "cbfills" in classes(x)), None)
        fill = next((x for x, _ in walk(fills) if tag(x) == "rect" and "cbfill" in classes(x)), None) \
            if fills is not None else None
        put_rect(out, p + "/fill", parse_transform(fills.get("transform") if fills is not None else None), fill)
        outline = next((x for x in kids if tag(x) == "rect" and "cboutline" in classes(x)), None)
        put_rect(out, p + "/outline", IDENTITY, outline)
        if fill is not None:
            m = re.search(r"url\(['\"]?#([^'\")]+)", fill.get("style") or "")
            ge = grads.get(m.group(1)) if m else None
            if ge is not None:
                put_gradient(out, p + "/gradient", {
                    "x1": ge.get("x1"), "y1": ge.get("y1"), "x2": ge.get("x2"), "y2": ge.get("y2"),
                    "stops": [{"offset": s.get("offset"), "color": s.get("stop-color"),
                               "opacity": s.get("stop-opacity")} for s in ge if tag(s) == "stop"]})
        ticks = []
        for e, parent in walk(g):
            if tag(e) == "text" and parent is not None and tag(parent) == "g" \
                    and any(c.endswith("tick") for c in classes(parent)):
                ticks.append(text_anchor(svg_pos(e), parent.get("transform")))
        put_list(out, p + "/ticks", ticks)
        title = next((e for e, _ in walk(g) if tag(e) == "text"
                      and any("title" in c for c in classes(e))), None)
        if title is not None:
            for k, v in text_anchor(svg_pos(title)).items():
                out[p + "/title/" + k] = v
    return out


AXIS_PATH_RE = re.compile(r"^[xy]\d*(grid|zl|lines-above|lines-below)$")


def axis_lines_from_svg(svg):
    """Grid, zero-line and axis-line paths by class, in document order."""
    root = ET.fromstring(svg)
    by_class = {}
    for e, _ in walk(root):
        if tag(e) != "path":
            continue
        cls = next((c for c in classes(e) if AXIS_PATH_RE.match(c)), None)
        # plotly.js keeps an empty <path class="xlines-below"> for axis
        # lines it does not draw; a path with no d draws nothing
        if cls and (e.get("d") or "").strip():
            by_class.setdefault(cls, []).append(geometry(e.get("transform"), e.get("d")))
    out = {}
    for cls, items in sorted(by_class.items()):
        out["axes/%s/count" % cls] = len(items)
        for j, g in enumerate(items[:MAX_PATHS]):
            out["axes/%s/%d" % (cls, j)] = g
    return out


# ---- comparison ---------------------------------------------------------

def compare(expected, got, tol, geom_tol=0.01):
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
        if isinstance(e, dict) and isinstance(g, dict) and "path" in e:
            ok, worst = path_close(e, g, geom_tol)
            if not ok:
                why = "path commands differ" if worst is None else "path off by %.4g" % worst
                diffs.append({"anchor": k, "expected": e["path"][:200], "got": g["path"][:200], "why": why})
            continue
        if isinstance(e, (int, float)) and isinstance(g, (int, float)) \
                and not isinstance(e, bool) and not isinstance(g, bool):
            if not abs(e - g) <= tol:
                diffs.append({"anchor": k, "expected": e, "got": g, "why": "off by %.4g" % (g - e)})
        elif e != g:
            diffs.append({"anchor": k, "expected": e, "got": g, "why": "differs"})
    return diffs


def category(anchor):
    return anchor.split("/", 1)[0]


# ---- text anchors against Kaleido (Chrome) ---------------------------------

TEXT_CATEGORIES = ("ticks", "titles", "legend")


def kaleido_deltas(ref_dir, name, got):
    """Text anchors of the candidate against Kaleido's SVG: the largest
    numeric delta and how many anchors differ by more than 0.5 and 2 px.
    Text that differs is counted, not compared. Never a failure."""
    path = os.path.join(ref_dir, name + ".svg")
    try:
        with open(path, encoding="utf-8") as f:
            ref = anchors_from_svg(f.read())
    except (OSError, ET.ParseError) as e:
        return {"error": str(e)}
    worst, over_half, over_two, text_diff, n = 0.0, 0, 0, 0, 0
    for k, e in ref.items():
        if category(k) not in TEXT_CATEGORIES or k not in got:
            continue
        g = got[k]
        if isinstance(e, (int, float)) and isinstance(g, (int, float)) \
                and not isinstance(e, bool) and not isinstance(g, bool):
            if k.endswith("/count"):
                continue
            n += 1
            dlt = abs(e - g)
            worst = max(worst, dlt)
            over_half += dlt > 0.5
            over_two += dlt > 2
        elif e != g:
            text_diff += 1
    return {"anchors": n, "max_delta": round(worst, 3), "over_0_5": over_half,
            "over_2": over_two, "text_differs": text_diff}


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
        "candidate error: %s; fallback error: %s. Tolerance %g px (geometry %g px)."
        % (s["figures"], kn(s["outcomes"]["compared"], s["figures"]),
           kn(s["identical"], s["outcomes"]["compared"]),
           kn(s["outcomes"]["not_eligible"], s["figures"]),
           kn(s["outcomes"]["error"], s["figures"]),
           kn(s["outcomes"]["fallback_error"], s["figures"]), s["tol"], s["geom_tol"]),
        "",
        "| Anchor | Figures matching | Anchors matching |",
        "|---|---|---|",
    ]
    for c in CATEGORIES:
        st = s["categories"][c]
        lines.append("| %s | %s | %s |" % (c, kn(st["figures_ok"], st["figures"]),
                                             kn(st["anchors_ok"], st["anchors"])))
    if s.get("colors_not_compared"):
        lines += ["", "Point colours not compared (the trace groups could not be matched to the "
                  "scaled traces; never counted as matching): %d figures." % s["colors_not_compared"]]
    if s.get("kaleido"):
        k = s["kaleido"]
        lines += ["", "Text anchors against Kaleido (Chrome), report only: %d anchors on %d figures; "
                  "over 0.5 px: %d; over 2 px: %d (on %d figures); largest %.3g px; missing references: %d."
                  % (k["anchors"], k["figures"], k["over_0_5"], k["over_2"], k["figures_over_2"],
                     k["max_delta"], k["missing_refs"])]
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
    ap.add_argument("--geom-tol", type=float, default=0.01, help="tolerance for path numbers, px")
    ap.add_argument("--kaleido", help="directory of Kaleido SVG references (<name>.svg); "
                    "reports text-anchor deltas of the candidate against Chrome")
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    ap.add_argument("--font-dir", action="append", default=[], help="passed on to plotkiln")
    ap.add_argument("--timeout", type=float,
                    help="per-figure time limit in seconds, passed on to every plotkiln run "
                    "(inspect, the candidate and the fallback reference; plotkiln's default "
                    "is 60)")
    ap.add_argument("--json", help="write the JSON summary here (default: stdout after the table)")
    ap.add_argument("--md", help="write the markdown table here (default: stdout)")
    ap.add_argument("--strict", action="store_true",
                    help="exit 1 when a compared figure differs or a figure fails; a "
                    "figure whose trace types the fallback bundle does not carry "
                    "(WebGL types such as scattergl, splom, parcoords) is not a failure")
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
    if args.timeout is not None:
        extra += ["--timeout", "%g" % args.timeout]

    with tempfile.TemporaryDirectory(prefix="native_diff-") as tmp:
        with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
            inspected = list(pool.map(lambda p: run_inspect(args.binary, p, extra), paths))
        report = run_batch(args.binary, paths, args.candidate, tmp, max(1, args.jobs), extra)
        reference = {}
        if args.candidate != "fallback":
            ref_dir = os.path.join(tmp, "fallback")
            os.makedirs(ref_dir)
            reference = run_batch(args.binary, paths, "fallback", ref_dir, max(1, args.jobs), extra)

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
                        svg_text_ = f.read()
                    got = anchors_from_svg(svg_text_)
                    got.update(colorbars_from_svg(svg_text_))
                except (OSError, ET.ParseError) as e:
                    rec.update(outcome="error", error_kind="svg_parse", error=str(e))
                else:
                    expected = anchors_from_inspect(dump)
                    expected.update(colorbars_from_inspect(dump))
                    exp_colors, not_compared = colors_from_inspect(dump)
                    expected.update(exp_colors)
                    got.update(colors_from_svg(svg_text_, expected))
                    ref = reference.get(path)
                    if ref is not None and ref.get("ok"):
                        with open(ref["output"], encoding="utf-8") as f:
                            expected.update(axis_lines_from_svg(f.read()))
                        got.update(axis_lines_from_svg(open(line["output"], encoding="utf-8").read()))
                    rec.update(outcome="compared", route=line.get("route"),
                               anchors={c: sum(1 for k in expected if category(k) == c) for c in CATEGORIES},
                               diffs=compare(expected, got, args.tol, args.geom_tol))
                    if not_compared:
                        rec["colors_not_compared"] = not_compared
                    if args.kaleido:
                        rec["kaleido"] = kaleido_deltas(args.kaleido, rec["name"], got)
            per_figure.append(rec)

    outcomes = {k: 0 for k in ("compared", "not_eligible", "error", "fallback_error")}
    gate, kinds = {}, {}
    cats = {c: {"figures": 0, "figures_ok": 0, "anchors": 0, "anchors_ok": 0} for c in CATEGORIES}
    identical = 0
    colors_skipped = 0
    for f in per_figure:
        colors_skipped += 1 if f.get("colors_not_compared") else 0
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
    kal = [f["kaleido"] for f in per_figure if f.get("kaleido") and "error" not in f["kaleido"]]
    summary_kaleido = None
    if args.kaleido:
        summary_kaleido = {
            "figures": len(kal),
            "anchors": sum(k["anchors"] for k in kal),
            "over_0_5": sum(k["over_0_5"] for k in kal),
            "over_2": sum(k["over_2"] for k in kal),
            "figures_over_2": sum(1 for k in kal if k["over_2"]),
            "max_delta": max((k["max_delta"] for k in kal), default=0.0),
            "missing_refs": sum(1 for f in per_figure if f.get("kaleido") and "error" in f["kaleido"]),
        }
    summary = {
        "kaleido": summary_kaleido,
        "candidate": args.candidate,
        "tol": args.tol,
        "figures": len(per_figure),
        "outcomes": outcomes,
        "identical": identical,
        "categories": cats,
        "geom_tol": args.geom_tol,
        "gate_reasons": gate,
        "error_kinds": kinds,
        "colors_not_compared": colors_skipped,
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

    unsupported = sum(1 for f in per_figure if f.get("outcome") == "fallback_error"
                      and "unsupported trace type" in str(f.get("error") or ""))
    if args.strict and (identical != outcomes["compared"]
                        or outcomes["compared"] + unsupported != len(per_figure)):
        sys.exit(1)


if __name__ == "__main__":
    main()
