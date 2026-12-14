#!/usr/bin/env python3
"""Writes the template proxy corpus (phase 2, D11).

Real plotly.py figures differ from plotly.js's image-test mocks in two ways
that matter to the native route: they always carry `layout.template`
(plotly.py's default template "plotly"), and most come from plotly.express,
which sets a recognisable set of trace and layout keys and sends numeric
arrays as base64 typed arrays (`{"dtype": "f8", "bdata": "..."}`).

pandas is not available (and plotly.express cannot run without a dataframe
library), so this script builds that shape by hand, with the standard
library only and no network:

  tmpl_<mock>.json   every eligible plotly.js mock (scatter traces only, on
                     the one x/y pair) with the "plotly" template set in
                     layout.template, as go.Figure(mock) does in plotly.py.
  px_<kind>_<n>.json about 35 figures shaped like px.scatter / px.line
                     output, n = number of points. Data are seeded
                     pseudo-random, so the output is byte-for-byte
                     deterministic.

Also writes bench/corpus/proxy/README.md (what each group is, source mock of
every tmpl_ file) and bench/corpus/proxy.txt (one figure path per line,
relative to the repository root unless --absolute is given).

Usage:
  python3 bench/corpus/make_proxy.py [--mocks PLOTLY_JS/test/image/mocks]
                                     [--template PATH/plotly.json] [--absolute]
"""

import argparse
import base64
import copy
import json
import math
import os
import random
import re
import shutil
import struct
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(HERE, "proxy")
LIST = os.path.join(HERE, "proxy.txt")
DEFAULT_MOCKS = "/home/claude/plotly/plotly.js/test/image/mocks"
DEFAULT_TEMPLATE = os.path.join(
    ROOT, "bench", ".venv", "lib", "python3.13", "site-packages", "plotly", "package_data", "templates", "plotly.json"
)

# plotly.express defaults with the "plotly" template (plotly/express/_core.py,
# apply_default_cascade): colours from template.layout.colorway; the template's
# data.scatter has no marker.symbol / line.dash, so px's own fallbacks apply.
COLORWAY = None  # filled from the template
SYMBOLS = ["circle", "diamond", "square", "x", "cross"]
DASHES = ["solid", "dot", "dash", "longdash", "dashdot", "longdashdot"]
SIZE_MAX = 20  # PxDefaults.size_max


def dumps(obj):
    return json.dumps(obj, separators=(",", ":"), ensure_ascii=False, allow_nan=False)


def write(path, obj):
    with open(path, "w", encoding="utf-8") as f:
        f.write(dumps(obj))
        f.write("\n")


# ---------------------------------------------------------------------------
# typed arrays, as _plotly_utils/utils.py to_typed_array_spec does
# ---------------------------------------------------------------------------

INT_TYPES = [("i1", "b", -128, 127), ("i2", "h", -32768, 32767), ("i4", "i", -2147483648, 2147483647)]


def bdata_f8(values):
    """float64 array -> {"dtype": "f8", "bdata": base64 of little-endian bytes}."""
    return {"dtype": "f8", "bdata": base64.b64encode(struct.pack("<%dd" % len(values), *values)).decode("ascii")}


def bdata_f4(values):
    """float32 array (a float32 column stays float32 in plotly.py)."""
    return {"dtype": "f4", "bdata": base64.b64encode(struct.pack("<%df" % len(values), *values)).decode("ascii")}


def bdata_int(values):
    """int64 array: plotly.py narrows it to the smallest of int8/int16/int32
    that holds min and max, and leaves it a plain list if none does."""
    lo, hi = min(values), max(values)
    for dtype, code, tmin, tmax in INT_TYPES:
        if tmin <= lo and hi <= tmax:
            return {"dtype": dtype, "bdata": base64.b64encode(struct.pack("<%d%s" % (len(values), code), *values)).decode("ascii")}
    return list(values)


def arr(values):
    if all(isinstance(v, int) for v in values):
        return bdata_int(values)
    return bdata_f8([float(v) for v in values])


# ---------------------------------------------------------------------------
# group 1: templated mocks
# ---------------------------------------------------------------------------

AXIS_N = re.compile(r"^[xy]axis\d+$")


def mock_reason(fig):
    """None when the mock is eligible, else why not."""
    data = fig.get("data")
    if not isinstance(data, list) or not data:
        return "no traces"
    if not all(isinstance(t, dict) and t.get("type", "scatter") == "scatter" for t in data):
        return "non-scatter trace"
    if any(t.get("xaxis", "x") != "x" or t.get("yaxis", "y") != "y" for t in data):
        return "trace on another axis pair"
    layout = fig.get("layout") or {}
    if not isinstance(layout, dict):
        return "layout is not an object"
    if any(AXIS_N.match(k) for k in layout):
        return "layout defines xaxisN/yaxisN"
    if "template" in layout:
        return "sets layout.template already (plotly.py would keep it)"
    return None


def templated_mocks(mocks, template):
    """Uses the same pool as bench/run.py's corpus (minus upstream's disallow
    list and mocks without a baseline), then keeps scatter-only, one-pair mocks."""
    image = os.path.dirname(mocks.rstrip("/"))
    disallow = set()
    coll = os.path.join(image, "compare_pixels_collections.json")
    if os.path.exists(coll):
        with open(coll) as f:
            disallow = set(json.load(f).get("disallow", []))
    baselines = os.path.join(image, "baselines")
    out, skipped = [], {}
    for name in sorted(os.listdir(mocks)):
        if not name.endswith(".json"):
            continue
        stem = name[:-5]
        if stem in disallow or not os.path.exists(os.path.join(baselines, stem + ".png")):
            continue
        try:
            with open(os.path.join(mocks, name), encoding="utf-8") as f:
                fig = json.load(f)
        except (OSError, ValueError):
            skipped[stem] = "unreadable"
            continue
        if not isinstance(fig, dict):
            continue
        reason = mock_reason(fig)
        if reason is not None:
            # only record skips among scatter-only mocks; the rest are simply other chart types
            if reason not in ("non-scatter trace", "no traces"):
                skipped[stem] = reason
            continue
        fig = copy.deepcopy(fig)
        layout = fig.get("layout")
        if layout is None:
            layout = fig["layout"] = {}
        layout["template"] = copy.deepcopy(template)
        out.append((stem, fig))
    return out, skipped


# ---------------------------------------------------------------------------
# group 2: plotly.express-shaped figures
# ---------------------------------------------------------------------------

def ordered(d):
    """Keys sorted, nested dicts too, with "type" last: the order plotly.py's
    to_json gives a px trace."""
    if isinstance(d, dict) and "bdata" in d:
        return d  # typed array spec keeps plotly.py's {"dtype", "bdata"} order
    if isinstance(d, dict):
        keys = sorted(k for k in d if k != "type")
        res = {k: ordered(d[k]) for k in keys}
        if "type" in d:
            res["type"] = d["type"]
        return res
    return d


class Px:
    """Builds one figure the way plotly.express's make_figure does for
    px.scatter / px.line on a single x/y subplot (no facets, marginals,
    animation, trendlines or continuous colour)."""

    def __init__(self, kind, template, x_label, y_label):
        assert kind in ("scatter", "line")
        self.kind = kind
        self.template = template
        self.x_label, self.y_label = x_label, y_label
        self.traces = []
        self.group_keys = []  # legend title parts (labels shown in trace names)
        self.size_label = None
        self.markers = False

    def build(self, rows, color=None, symbol=None, dash=None, size=None, hover_name=None, markers=False,
              x_encode=arr, y_encode=arr):
        """rows: list of dicts with keys "x", "y" and any group / size / hover columns.
        color/symbol/dash/size/hover_name: column names (also the labels)."""
        groupers = [g for g in (color, dash, symbol) if g]
        # (variable, column, sequence) in px's grouped_mappings order: color, dash, symbol
        mappings = []
        if self.kind == "scatter":
            mappings.append(("color", color, COLORWAY))
            mappings.append(("symbol", symbol, SYMBOLS))
        else:
            mappings.append(("color", color, COLORWAY))
            mappings.append(("dash", dash, DASHES))
            mappings.append(("symbol", symbol, SYMBOLS))
        # groups in order of first appearance (get_groups_and_orders)
        orders = {}
        for col in groupers:
            seen = []
            for r in rows:
                if r[col] not in seen:
                    seen.append(r[col])
            orders[col] = seen
        val_maps = {}
        for var, col, seq in mappings:
            if col:
                val_maps[var] = {v: seq[i % len(seq)] for i, v in enumerate(orders[col])}
        uniq_groupers = list(dict.fromkeys(groupers))
        groups = {}
        for r in rows:
            key = tuple(r[c] for c in uniq_groupers)
            groups.setdefault(key, []).append(r)
        # groups are iterated in the product order of each column's order
        def sort_key(k):
            return tuple(orders[c].index(v) for c, v in zip(uniq_groupers, k))
        sizeref = None
        if size:
            sizeref = max(r[size] for r in rows) / SIZE_MAX ** 2
            self.size_label = size
        shown = set()
        for key in sorted(groups, key=sort_key):
            grows = groups[key]
            vals = dict(zip(uniq_groupers, key))
            labels = {}  # label -> value, for hover and name (dict keeps first insertion)
            for var, col, _ in mappings:
                if col:
                    labels.setdefault(col, str(vals[col]))
            name = ", ".join(labels.values())
            t = {
                "legendgroup": name,
                "name": name,
                "orientation": "v",
                "showlegend": name != "" and name not in shown,
                "type": "scatter",
                "xaxis": "x",
                "yaxis": "y",
            }
            shown.add(name)
            marker, line = {}, {}
            for var, col, seq in mappings:
                v = val_maps[var][vals[col]] if col else seq[0]
                if var == "color":
                    (marker if self.kind == "scatter" else line)["color"] = v
                elif var == "symbol":
                    marker["symbol"] = v
                elif var == "dash":
                    line["dash"] = v
            hover = ["%s=%s" % (k, v) for k, v in labels.items()]
            hover += ["%s=%%{x}" % self.x_label, "%s=%%{y}" % self.y_label]
            header = ""
            t["x"] = x_encode([r["x"] for r in grows])
            t["y"] = y_encode([r["y"] for r in grows])
            if size:
                marker["size"] = arr([r[size] for r in grows])
                marker["sizemode"] = "area"
                marker["sizeref"] = sizeref
                hover.append("%s=%%{marker.size}" % size)
            if hover_name:
                t["hovertext"] = [r[hover_name] for r in grows]  # object column: stays a list
                header = "<b>%{hovertext}</b><br><br>"
            t["hovertemplate"] = header + "<br>".join(hover) + "<extra></extra>"
            if self.kind == "scatter":
                t["mode"] = "markers"
            else:
                t["mode"] = "lines+markers" if (markers or symbol) else "lines"
            t["marker"] = marker
            if line:
                t["line"] = line
            self.traces.append(ordered(t))
        self.group_keys = list(dict.fromkeys(groupers))
        return self

    def figure(self):
        legend = {"tracegroupgap": 0}
        if self.group_keys:
            legend["title"] = {"text": ", ".join(self.group_keys)}
        if self.size_label:
            legend["itemsizing"] = "constant"  # the template sets no legend.itemsizing
        layout = {
            "template": copy.deepcopy(self.template),
            "xaxis": {"anchor": "y", "domain": [0.0, 1.0], "title": {"text": self.x_label}},
            "yaxis": {"anchor": "x", "domain": [0.0, 1.0], "title": {"text": self.y_label}},
            "legend": ordered(legend),
            "margin": {"t": 60},  # no title and the template sets no margin.t
        }
        return {"data": self.traces, "layout": layout}


def rng_for(name):
    return random.Random(zlib.crc32(name.encode()))


def rnd(v, nd):
    return round(v, nd)


def walk(r, n, start=0.0, sd=1.0, drift=0.0, nd=4):
    y, v = [], start
    for _ in range(n):
        v += r.gauss(drift, sd)
        y.append(rnd(v, nd))
    return y


def dates(n, start=(2020, 1, 1), step_days=1):
    # proleptic Gregorian via ordinal arithmetic, stdlib only
    import datetime
    d0 = datetime.date(*start)
    return ["%sT00:00:00" % (d0 + datetime.timedelta(days=i * step_days)).isoformat() for i in range(n)]


def px_figures(template):
    figs = []

    def add(kind, tag, n, builder):
        name = "px_%s_%s_%d" % (kind, tag, n) if tag else "px_%s_%d" % (kind, n)
        r = rng_for(name)
        figs.append((name, builder(r, n)))

    # ---- px.scatter -------------------------------------------------------
    def single(r, n):
        rows = []
        for _ in range(n):
            x = rnd(r.uniform(0, 10), 4)
            rows.append({"x": x, "y": rnd(2 * x + 1 + r.gauss(0, 2), 4)})
        return Px("scatter", template, "x", "y").build(rows).figure()

    for n in (10, 100, 1000, 5000):
        add("scatter", "", n, single)

    species = [("setosa", 3.4, 5.0, 1.5), ("versicolor", 2.8, 5.9, 4.3), ("virginica", 3.0, 6.6, 5.6)]

    def iris_rows(r, n):
        rows = []
        per = n // len(species)
        for sp, w, l, p in species:
            for _ in range(per):
                rows.append({"x": rnd(w + r.gauss(0, 0.35), 1), "y": rnd(l + r.gauss(0, 0.45), 1),
                             "species": sp, "petal_length": rnd(max(0.1, p + r.gauss(0, 0.4)), 1)})
        return rows

    add("scatter", "iris", 150, lambda r, n: Px("scatter", template, "sepal_width", "sepal_length")
        .build(iris_rows(r, n), color="species").figure())
    add("scatter", "iris_size", 150, lambda r, n: Px("scatter", template, "sepal_width", "sepal_length")
        .build(iris_rows(r, n), color="species", size="petal_length").figure())
    add("scatter", "iris_symbol", 150, lambda r, n: Px("scatter", template, "sepal_width", "sepal_length")
        .build(iris_rows(r, n), symbol="species").figure())

    def size_single(r, n):
        rows = [{"x": rnd(r.uniform(-5, 5), 3), "y": rnd(r.uniform(-5, 5), 3), "weight": rnd(r.uniform(1, 50), 2)}
                for _ in range(n)]
        return Px("scatter", template, "x", "y").build(rows, size="weight").figure()

    add("scatter", "size", 60, size_single)

    def size_int(r, n):
        rows = [{"x": r.randint(0, 1000), "y": r.randint(-500, 500), "count": r.randint(1, 30000)} for _ in range(n)]
        return Px("scatter", template, "x", "y").build(rows, size="count").figure()

    add("scatter", "size_int", 800, size_int)

    def tips(r, n):
        rows = []
        for _ in range(n):
            bill = rnd(max(3.0, r.gauss(19.8, 8.9)), 2)
            rows.append({"x": bill, "y": rnd(max(1.0, 0.15 * bill + r.gauss(0, 1.0)), 2),
                         "sex": r.choice(["Female", "Male"]), "smoker": r.choice(["No", "Yes"])})
        return Px("scatter", template, "total_bill", "tip").build(rows, color="sex", symbol="smoker").figure()

    add("scatter", "tips", 244, tips)

    def clusters(k):
        def b(r, n):
            centres = [(r.uniform(-50, 50), r.uniform(-50, 50), r.uniform(2, 10)) for _ in range(k)]
            rows = []
            for i in range(n):
                cx, cy, sd = centres[i * k // n]
                rows.append({"x": rnd(cx + r.gauss(0, sd), 4), "y": rnd(cy + r.gauss(0, sd), 4),
                             "cluster": "c%d" % (i * k // n)})
            return Px("scatter", template, "x", "y").build(rows, color="cluster").figure()
        return b

    add("scatter", "clusters", 1000, clusters(5))
    add("scatter", "clusters", 5000, clusters(8))
    add("scatter", "groups12", 360, clusters(12))
    add("scatter", "groups2", 10, clusters(2))

    def negative(r, n):
        rows = [{"x": rnd(r.uniform(-1000, -1), 3), "y": rnd(r.gauss(-250, 120), 3)} for _ in range(n)]
        return Px("scatter", template, "x", "y").build(rows).figure()

    add("scatter", "neg", 200, negative)

    continents = ["Asia", "Europe", "Africa", "Americas", "Oceania"]

    def gapminder(r, n):
        rows = []
        for i in range(n):
            gdp = 10 ** r.uniform(2.4, 5.0)
            rows.append({"x": rnd(gdp, 6), "y": rnd(40 + 9 * math.log10(gdp) + r.gauss(0, 4), 3),
                         "continent": continents[i % 5], "pop": r.randint(60000, 1318683096),
                         "country": "Country %03d" % i})
        rows.sort(key=lambda row: continents.index(row["continent"]))
        return Px("scatter", template, "gdpPercap", "lifeExp").build(
            rows, color="continent", size="pop", hover_name="country").figure()

    add("scatter", "gapminder", 142, gapminder)

    def ints(r, n):
        rows = [{"x": r.randint(-100, 100), "y": r.randint(-2000000000, 2000000000)} for _ in range(n)]
        return Px("scatter", template, "x", "y").build(rows).figure()

    add("scatter", "int", 100, ints)

    def f4(r, n):
        rows = [{"x": r.uniform(0, 1), "y": r.gauss(0, 1)} for _ in range(n)]
        return Px("scatter", template, "x", "y").build(rows, x_encode=bdata_f4, y_encode=bdata_f4).figure()

    add("scatter", "f4", 300, f4)

    def hovername(r, n):
        rows = [{"x": rnd(r.uniform(0, 100), 2), "y": rnd(r.uniform(0, 100), 2), "label": "item %d" % i}
                for i in range(n)]
        return Px("scatter", template, "x", "y").build(rows, hover_name="label").figure()

    add("scatter", "hovername", 50, hovername)

    def large(r, n):
        rows = [{"x": rnd(r.uniform(1e9, 5e9), 0), "y": rnd(r.gauss(0, 3e7), 1)} for _ in range(n)]
        return Px("scatter", template, "revenue", "profit").build(rows).figure()

    add("scatter", "large", 400, large)

    # ---- px.line ----------------------------------------------------------
    def line_single(r, n):
        y = walk(r, n, start=100.0, sd=1.5)
        rows = [{"x": i, "y": y[i]} for i in range(n)]
        return Px("line", template, "x", "y").build(rows).figure()

    for n in (10, 100, 1000, 5000):
        add("line", "", n, line_single)

    def line_markers(r, n):
        y = walk(r, n, sd=0.8)
        rows = [{"x": i, "y": y[i]} for i in range(n)]
        return Px("line", template, "step", "value").build(rows, markers=True).figure()

    add("line", "markers", 50, line_markers)

    def sine(series):
        def b(r, n):
            per = n // len(series)
            rows = []
            for s, f in series:
                for i in range(per):
                    t = rnd(i * 4 * math.pi / (per - 1), 6)
                    rows.append({"x": t, "y": rnd(f(t) + r.gauss(0, 0.02), 6), "series": s})
            return Px("line", template, "t", "value").build(rows, color="series").figure()
        return b

    add("line", "sine", 600, sine([("sin", math.sin), ("cos", math.cos),
                                   ("damped", lambda t: math.exp(-t / 6) * math.sin(3 * t))]))
    add("line", "sine", 3000, sine([("sin", math.sin), ("cos", math.cos)]))

    countries = [("France", "Europe", 67), ("Germany", "Europe", 68), ("Italy", "Europe", 66),
                 ("Brazil", "Americas", 51), ("Canada", "Americas", 68), ("Mexico", "Americas", 50)]

    def life(r, n, dash_col):
        years = n // len(countries)
        rows = []
        for c, cont, base in countries:
            v = base
            for i in range(years):
                v += r.uniform(0.0, 0.6)
                rows.append({"x": 1952 + i, "y": rnd(v, 3), "country": c, "continent": cont})
        return rows

    add("line", "dash", 300, lambda r, n: Px("line", template, "year", "lifeExp")
        .build(life(r, n, None), color="country", dash="continent").figure())
    add("line", "dash_same", 240, lambda r, n: Px("line", template, "year", "lifeExp")
        .build(life(r, n, None), color="country", dash="country").figure())

    def dash_only(r, n):
        rows = []
        for g in ("low", "mid", "high"):
            y = walk(r, n // 3, start={"low": -10, "mid": 0, "high": 10}[g], sd=0.5)
            rows += [{"x": i, "y": y[i], "scenario": g} for i in range(n // 3)]
        return Px("line", template, "x", "y").build(rows, dash="scenario").figure()

    add("line", "dash_only", 150, dash_only)

    def line_large(r, n):
        y = walk(r, n, start=0.0, sd=4e8, drift=-1e7, nd=1)
        rows = [{"x": i, "y": y[i]} for i in range(n)]
        return Px("line", template, "x", "y").build(rows).figure()

    add("line", "large", 500, line_large)

    def line_neg(r, n):
        rows = []
        for g, s in (("A", -5.0), ("B", -50.0)):
            y = walk(r, n // 2, start=s, sd=2.0, drift=-0.3)
            rows += [{"x": i * 0.5, "y": y[i], "group": g} for i in range(n // 2)]
        return Px("line", template, "x", "y").build(rows, color="group").figure()

    add("line", "neg", 400, line_neg)

    def line_symbol(r, n):
        rows = []
        for g in ("north", "south", "west"):
            y = walk(r, n // 3, start=20.0, sd=1.0)
            rows += [{"x": i, "y": y[i], "region": g} for i in range(n // 3)]
        return Px("line", template, "month", "sales").build(rows, color="region", symbol="region").figure()

    add("line", "symbol", 90, line_symbol)

    def line_dates(r, n):
        x = dates(n)
        y = walk(r, n, start=50.0, sd=1.2)
        rows = [{"x": x[i], "y": y[i]} for i in range(n)]
        return Px("line", template, "date", "price").build(rows, x_encode=list).figure()

    add("line", "dates", 365, line_dates)

    def stocks(r, n):
        names = ["GOOG", "AAPL", "AMZN", "FB", "NFLX", "MSFT"]
        per = n // len(names)
        x = dates(per, (2018, 1, 1), 7)
        rows = []
        for s in names:
            v = 1.0
            for i in range(per):
                if i:
                    v *= math.exp(r.gauss(0.003, 0.03))
                rows.append({"x": x[i], "y": rnd(v, 6), "company": s})
        return Px("line", template, "date", "value").build(rows, color="company", x_encode=list).figure()

    add("line", "stocks", 600, stocks)

    def markers_groups(r, n):
        rows = []
        for g in ("control", "treated", "placebo"):
            y = walk(r, n // 3, start=0.0, sd=1.0)
            rows += [{"x": i, "y": y[i], "arm": g} for i in range(n // 3)]
        return Px("line", template, "week", "response").build(rows, color="arm", markers=True).figure()

    add("line", "markers_groups", 120, markers_groups)

    return figs


# ---------------------------------------------------------------------------

README = """# Template proxy corpus (D11)

Generated by `bench/corpus/make_proxy.py`; do not edit by hand. Rerun it to
regenerate (output is deterministic: seeded data, fixed key order).

Real plotly.py figures always carry plotly.py's default template ("plotly")
under `layout.template`, which switches on axis automargin among other
things, and most come from plotly.express. The plotly.js image-test mocks
have neither, so the native share measured on the mocks alone says little
about real figures. This corpus stands in for real plotly.py output. It was
made with the standard library only: pandas is not installed, so
plotly.express could not be run; its output shape was copied from
plotly 6.6.0's source (`plotly/express/_core.py`, `_chart_types.py`,
`_plotly_utils/utils.py`).

**Reference pictures** (phase 4, D6): PNG and SVG from Kaleido (Chrome)
running the pinned plotly.js build, written to `bench/corpus/proxy_refs/`
(not committed; regenerate with the command below).
`bench/corpus/proxy_refs.json` (committed) records the hash of every
reference and the Kaleido and plotly.js versions. A `tmpl_<mock>` figure
and its source mock count as one source in `bench/approve.py` (twin rule).

```sh
bench/.venv/bin/python bench/kaleido_worker.py refs --list bench/corpus/proxy.txt \\
    --out-dir bench/corpus/proxy_refs --manifest bench/corpus/proxy_refs.json \\
    --plotlyjs /home/claude/plotly/plotly.js/dist/plotly.min.js
```

The template is `plotly/package_data/templates/plotly.json` from plotly
6.6.0, copied verbatim into every figure.

## Group 1: templated mocks (`tmpl_<mock>.json`, {n_tmpl} figures)

Every mock of the benchmark's mock pool (plotly.js `test/image/mocks`, minus
upstream's `disallow` list and mocks without a baseline, as in
`bench/run.py`) whose traces are all `scatter` (missing `type` counts as
scatter), whose traces use only the `x`/`y` axis pair, and whose layout
defines no `xaxisN`/`yaxisN`. The mock is copied unchanged and the template
is set at `layout.template`, which is what `go.Figure(mock)` does in
plotly.py: the template only supplies defaults, so nothing the mock sets is
overridden.

Skipped scatter-only mocks ({n_skipped}):

{skipped}

## Group 2: plotly.express-shaped figures (`px_<kind>_<n>.json`, {n_px} figures)

Hand-built in the shape `px.scatter` / `px.line` produce in plotly 6.6.0 with
the default template, on one x/y subplot (no facets, marginals, animation,
trendlines or continuous colour). `<n>` is the number of points. What is
reproduced, per `make_figure` / `infer_config` / `make_trace_kwargs`:

- per trace: `type: "scatter"`, `xaxis: "x"`, `yaxis: "y"`,
  `orientation: "v"`, `legendgroup` and `name` (the group values joined by
  ", "; "" for a single trace), `showlegend` (true for the first trace of
  each non-empty name), explicit `mode` (`markers` for px.scatter; `lines`,
  or `lines+markers` with `markers=True` or a `symbol` column, for px.line),
  `hovertemplate` (`col=value` for groups, then `x=%{{x}}`, `y=%{{y}}`,
  `size=%{{marker.size}}`, `<b>%{{hovertext}}</b><br><br>` header with
  `hover_name`, ending `<extra></extra>`);
- discrete colour from the template's colorway (`marker.color` for
  px.scatter, `line.color` for px.line), `marker.symbol` from px's default
  symbol sequence (always set, "circle" when not grouped), `line.dash` from
  px's default dash sequence on px.line;
- size mapping: `marker.size` array, `marker.sizemode: "area"`,
  `marker.sizeref = max(size) / size_max**2` with `size_max = 20`, and
  `legend.itemsizing: "constant"`;
- layout: `xaxis`/`yaxis` with `anchor`, `domain: [0.0, 1.0]` and
  `title.text` (column name), `legend.tracegroupgap: 0`, `legend.title.text`
  (the grouping columns), `margin.t: 60`, `template`.
- numeric arrays as plotly.py 6 typed arrays: `{{"dtype", "bdata"}}` with
  little-endian bytes in standard base64; float64 as `f8` (one figure has a
  float32 column, `f4`); int64 narrowed to the smallest of `i1`/`i2`/`i4`
  that holds the values. Date and string columns stay plain lists
  (dates as `YYYY-MM-DDT00:00:00`).

One deliberate difference: px switches to `scattergl` above 1000 points
(`render_mode="auto"`); here those figures stay `scatter`, as with
`render_mode="svg"`, because WebGL traces are outside the benchmark.

| figure | points | traces |
|---|---|---|
{px_rows}

## Templated mocks and their sources

| figure | source mock |
|---|---|
{tmpl_rows}
"""


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--mocks", default=DEFAULT_MOCKS)
    ap.add_argument("--template", default=DEFAULT_TEMPLATE)
    ap.add_argument("--absolute", action="store_true", help="write absolute paths to proxy.txt")
    a = ap.parse_args()

    with open(a.template, encoding="utf-8") as f:
        template = json.load(f)
    global COLORWAY
    COLORWAY = template["layout"]["colorway"]

    tmpl, skipped = templated_mocks(a.mocks, template)
    px = px_figures(template)

    if os.path.isdir(OUT):
        shutil.rmtree(OUT)
    os.makedirs(OUT)
    paths = []
    for stem, fig in tmpl:
        p = os.path.join(OUT, "tmpl_%s.json" % stem)
        write(p, fig)
        paths.append(p)
    px_rows = []
    for name, fig in px:
        p = os.path.join(OUT, name + ".json")
        if os.path.exists(p):
            sys.exit("duplicate figure name " + name)
        write(p, fig)
        paths.append(p)
        px_rows.append("| `%s` | %s | %d |" % (name, name.rsplit("_", 1)[1], len(fig["data"])))

    skipped_txt = "\n".join("- `%s`: %s" % (k, v) for k, v in sorted(skipped.items())) or "- none"
    tmpl_rows = "\n".join("| `tmpl_%s.json` | `%s.json` |" % (s, s) for s, _ in tmpl)
    with open(os.path.join(OUT, "README.md"), "w", encoding="utf-8") as f:
        f.write(README.format(n_tmpl=len(tmpl), n_skipped=len(skipped), skipped=skipped_txt, n_px=len(px),
                              px_rows="\n".join(px_rows), tmpl_rows=tmpl_rows))
    with open(LIST, "w", encoding="utf-8") as f:
        for p in sorted(paths):
            f.write((p if a.absolute else os.path.relpath(p, ROOT)) + "\n")
    print("templated mocks: %d, px figures: %d, skipped scatter-only mocks: %d -> %s"
          % (len(tmpl), len(px), len(skipped), os.path.relpath(OUT, ROOT)), file=sys.stderr)


if __name__ == "__main__":
    main()
