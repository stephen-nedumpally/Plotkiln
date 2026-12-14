#!/usr/bin/env python3
"""Writes the realistic corpus (phase 3, D2).

About 200 figures written the way people write them: plotly.express on the
datasets bundled with plotly.py (real row counts, default `render_mode`, so
px picks scattergl above 1000 points), plus about one in five built with
go.Figure or make_subplots. The mix follows the weights frozen in
`docs/plan/phase-03.md` (D2) before any phase-3 feature landed:

  scatter 50, line 40 (24 with dates), bar 50, histogram 20,
  box/violin/strip 10, pie 8, area 6, heatmap/imshow 6, other 10

and across them about 10% facets, 30% non-default templates, 50% titles,
15% horizontal legends, 10% explicit axis ranges and 10% rich-text titles.

This corpus measures what share of everyday figures the native route takes;
the proxy corpus (make_proxy.py) and the plotly.js mocks measure accuracy.
Changing the weights or the figures after the phase-2 gate has been measured
on it goes through review (see docs/plan/phase-03.md).

Data: plotly.express's bundled datasets (iris, tips, gapminder, stocks,
wind, election, carshare, experiment, medals). Three date series that the
datasets do not cover (hourly, daily over two months, monthly over ten
years) are seeded random walks, marked `synthetic` in the README. Output is
deterministic: the same plotly.py, pandas and numpy give the same bytes.

Needs plotly.express, so pandas: run with the benchmark venv and the system
pandas on the path (nothing is installed):

  PYTHONPATH=/usr/local/lib/python3.13/dist-packages \\
      bench/.venv/bin/python bench/corpus/make_realistic.py

Writes bench/corpus/realistic/*.json, bench/corpus/realistic/README.md and
bench/corpus/realistic.txt (one path per line, relative to the repository
root). Kaleido references are made separately by
`bench/kaleido_worker.py refs` (see bench/corpus/realistic/README.md).

`--set evidence` writes the phase-4 evidence set instead (D6 (c); rule in
EVIDENCE_RULE below): bench/corpus/evidence/*.json, its README.md,
bench/corpus/evidence.txt and bench/corpus/evidence.json (the sha256 of
every figure file, committed so the set is frozen). `--set evidence
--check` regenerates the set in memory and fails if any byte differs from
the committed files or their hashes.
"""

import argparse
import hashlib
import json
import os
import random
import shutil
import sys

import numpy as np
import pandas as pd
import plotly
import plotly.express as px
import plotly.graph_objects as go
from plotly.subplots import make_subplots

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(HERE, "realistic")
LIST = os.path.join(HERE, "realistic.txt")

# Frozen weights (docs/plan/phase-03.md, D2).
WEIGHTS = {
    "scatter": 50,
    "line": 40,
    "bar": 50,
    "histogram": 20,
    "box": 10,
    "pie": 8,
    "area": 6,
    "heatmap": 6,
    "other": 10,
}
LINE_WITH_DATES = 24
# Shares across the whole corpus, applied by seeded assignment below.
SHARES = {
    "template": 0.30,
    "title": 0.50,
    "legend_h": 0.15,
    "range": 0.10,
    "rich_title": 0.10,
}
TEMPLATES = ["plotly_white", "simple_white", "ggplot2", "seaborn", "plotly_dark", "presentation", "none"]


class Spec:
    """One figure before the cross-cutting options are applied."""

    def __init__(self, kind, slug, fig, source, rows, built="px", facets=False, dates=False, cartesian=True):
        self.kind = kind
        self.slug = slug
        self.fig = fig
        self.source = source
        self.rows = rows
        self.built = built
        self.facets = facets
        self.dates = dates
        self.cartesian = cartesian
        self.flags = []


def data():
    d = {
        "iris": px.data.iris(),
        "tips": px.data.tips(),
        "gap": px.data.gapminder(),
        "stocks": px.data.stocks(),
        "wind": px.data.wind(),
        "election": px.data.election(),
        "carshare": px.data.carshare(),
        "experiment": px.data.experiment(),
        "medals_long": px.data.medals_long(),
        "medals_wide": px.data.medals_wide(),
    }
    rng = np.random.default_rng(20261213)
    hours = pd.date_range("2026-03-01", periods=72, freq="h")
    d["hourly"] = pd.DataFrame({"time": hours, "load": 50 + np.cumsum(rng.normal(0, 2, 72))})
    days = pd.date_range("2026-01-01", periods=60, freq="D")
    d["daily"] = pd.DataFrame(
        {
            "day": np.tile(days, 3),
            "visits": np.concatenate([200 + np.cumsum(rng.normal(0, 8, 60)) for _ in range(3)]),
            "site": np.repeat(["web", "ios", "android"], 60),
        }
    )
    months = pd.date_range("2015-01-01", periods=120, freq="MS")
    d["monthly"] = pd.DataFrame({"month": months, "revenue": 1000 + np.cumsum(rng.normal(5, 30, 120))})
    return d


def scatter(d):
    iris, tips, gap = d["iris"], d["tips"], d["gap"]
    out = []
    pairs = [
        ("sepal_width", "sepal_length"),
        ("petal_width", "petal_length"),
        ("sepal_length", "petal_length"),
        ("sepal_width", "petal_width"),
    ]
    for i, (x, y) in enumerate(pairs):
        out.append(Spec("scatter", f"iris_{x}_{y}", px.scatter(iris, x=x, y=y), "iris", 150))
        out.append(Spec("scatter", f"iris_{x}_{y}_species", px.scatter(iris, x=x, y=y, color="species"), "iris", 150))
    out.append(Spec("scatter", "iris_symbol", px.scatter(iris, x="sepal_width", y="sepal_length", color="species", symbol="species"), "iris", 150))
    out.append(Spec("scatter", "iris_size", px.scatter(iris, x="sepal_width", y="sepal_length", color="species", size="petal_length"), "iris", 150))
    out.append(Spec("scatter", "iris_continuous", px.scatter(iris, x="sepal_width", y="sepal_length", color="petal_length"), "iris", 150))
    out.append(Spec("scatter", "iris_facet_row", px.scatter(iris, x="sepal_width", y="sepal_length", color="species", facet_row="species", hover_data=["petal_width"]), "iris", 150, facets=True))
    out.append(Spec("scatter", "iris_facet_col", px.scatter(iris, x="sepal_width", y="sepal_length", facet_col="species"), "iris", 150, facets=True))
    out.append(Spec("scatter", "iris_marginal", px.scatter(iris, x="sepal_width", y="sepal_length", marginal_x="histogram"), "iris", 150))
    for x, y in [("total_bill", "tip"), ("size", "tip")]:
        out.append(Spec("scatter", f"tips_{x}_{y}", px.scatter(tips, x=x, y=y), "tips", 244))
    for c in ["sex", "smoker", "day", "time"]:
        out.append(Spec("scatter", f"tips_color_{c}", px.scatter(tips, x="total_bill", y="tip", color=c), "tips", 244))
    out.append(Spec("scatter", "tips_facet_col_time", px.scatter(tips, x="total_bill", y="tip", facet_col="time", color="sex"), "tips", 244, facets=True))
    out.append(Spec("scatter", "tips_facet_row_smoker", px.scatter(tips, x="total_bill", y="tip", facet_row="smoker"), "tips", 244, facets=True))
    out.append(Spec("scatter", "tips_facet_grid", px.scatter(tips, x="total_bill", y="tip", facet_row="sex", facet_col="time"), "tips", 244, facets=True))
    out.append(Spec("scatter", "tips_facet_day_wrap", px.scatter(tips, x="total_bill", y="tip", opacity=0.5, facet_col="day", facet_col_wrap=2), "tips", 244, facets=True))
    for year in [1952, 1977, 2007]:
        g = gap.query("year == @year")
        out.append(Spec("scatter", f"gap_{year}", px.scatter(g, x="gdpPercap", y="lifeExp", color="continent"), "gapminder", len(g)))
        out.append(Spec("scatter", f"gap_{year}_log", px.scatter(g, x="gdpPercap", y="lifeExp", color="continent", size="pop", log_x=True, size_max=55, hover_name="country"), "gapminder", len(g)))
    out.append(Spec("scatter", "gap_all_gl", px.scatter(gap, x="gdpPercap", y="lifeExp"), "gapminder", len(gap)))
    out.append(Spec("scatter", "gap_all_gl_color", px.scatter(gap, x="gdpPercap", y="lifeExp", color="continent", log_x=True), "gapminder", len(gap)))
    out.append(Spec("scatter", "gap_europe_2007", px.scatter(gap.query("year == 2007 and continent == 'Europe'"), x="gdpPercap", y="lifeExp", text="country"), "gapminder", 30))
    cs = d["carshare"]
    out.append(Spec("scatter", "carshare_centroids", px.scatter(cs, x="centroid_lon", y="centroid_lat", color="car_hours"), "carshare", len(cs)))
    out.append(Spec("scatter", "carshare_peak", px.scatter(cs, x="centroid_lon", y="centroid_lat", color="peak_hour"), "carshare", len(cs)))
    ex = d["experiment"]
    out.append(Spec("scatter", "experiment_1_2", px.scatter(ex, x="experiment_1", y="experiment_2"), "experiment", 100))
    out.append(Spec("scatter", "experiment_gender_facet", px.scatter(ex, x="experiment_1", y="experiment_2", color="gender", facet_col="group"), "experiment", 100, facets=True))
    out.append(Spec("scatter", "experiment_group_symbol", px.scatter(ex, x="experiment_1", y="experiment_3", color="group", symbol="gender"), "experiment", 100))
    el = d["election"]
    out.append(Spec("scatter", "election_coderre_bergeron", px.scatter(el, x="Coderre", y="Bergeron"), "election", len(el)))
    out.append(Spec("scatter", "election_winner", px.scatter(el, x="Coderre", y="Bergeron", color="winner"), "election", len(el)))
    w = d["wind"]
    out.append(Spec("scatter", "tips_size_by_size", px.scatter(tips, x="total_bill", y="tip", size="size", color="day"), "tips", 244))
    out.append(Spec("scatter", "experiment_trendless_3", px.scatter(ex, x="experiment_2", y="experiment_3", color="group"), "experiment", 100))
    out.append(Spec("scatter", "wind_strength_frequency", px.scatter(w, x="strength", y="frequency", color="direction"), "wind", len(w)))
    # go.Figure: the hand-written equivalents
    f = go.Figure(go.Scatter(x=iris["sepal_width"], y=iris["sepal_length"], mode="markers"))
    out.append(Spec("scatter", "go_iris_markers", f, "iris", 150, built="go"))
    f = go.Figure()
    for sp, g in iris.groupby("species", sort=False):
        f.add_trace(go.Scatter(x=g["sepal_width"], y=g["sepal_length"], mode="markers", name=sp))
    out.append(Spec("scatter", "go_iris_by_species", f, "iris", 150, built="go"))
    f = go.Figure(go.Scatter(x=tips["total_bill"], y=tips["tip"], mode="markers", marker=dict(size=8, color="crimson", line=dict(width=1, color="white"))))
    out.append(Spec("scatter", "go_tips_styled", f, "tips", 244, built="go"))
    f = go.Figure(go.Scatter(x=ex["experiment_1"], y=ex["experiment_2"], mode="markers", marker=dict(color=ex["experiment_3"], colorscale="Viridis", showscale=True)))
    out.append(Spec("scatter", "go_experiment_colorscale", f, "experiment", 100, built="go"))
    f = make_subplots(rows=1, cols=2)
    f.add_trace(go.Scatter(x=iris["sepal_width"], y=iris["sepal_length"], mode="markers", name="sepal"), 1, 1)
    f.add_trace(go.Scatter(x=iris["petal_width"], y=iris["petal_length"], mode="markers", name="petal"), 1, 2)
    out.append(Spec("scatter", "subplots_iris_two", f, "iris", 150, built="subplots", facets=True))
    f = go.Figure(go.Scatter(x=el["Coderre"], y=el["Joly"], mode="markers"))
    out.append(Spec("scatter", "go_election", f, "election", len(el), built="go"))
    f = go.Figure(go.Scatter(x=cs["car_hours"], y=cs["peak_hour"], mode="markers", marker=dict(opacity=0.6)))
    out.append(Spec("scatter", "go_carshare", f, "carshare", len(cs), built="go"))
    return out


def line(d):
    st, gap = d["stocks"], d["gap"]
    out = []
    # with dates (24)
    for n in [105, 52, 20, 10]:
        s = st.head(n)
        out.append(Spec("line", f"stocks_goog_{n}", px.line(s, x="date", y="GOOG"), "stocks", n, dates=True))
    out.append(Spec("line", "stocks_wide", px.line(st, x="date", y=["GOOG", "AAPL", "AMZN"]), "stocks", 105, dates=True))
    out.append(Spec("line", "stocks_all_wide", px.line(st, x="date", y=st.columns[1:]), "stocks", 105, dates=True))
    long = st.melt(id_vars="date", var_name="company", value_name="price")
    out.append(Spec("line", "stocks_long_color", px.line(long, x="date", y="price", color="company"), "stocks", len(long), dates=True))
    out.append(Spec("line", "stocks_markers", px.line(st.head(30), x="date", y="MSFT", markers=True), "stocks", 30, dates=True))
    out.append(Spec("line", "stocks_long_dash", px.line(long, x="date", y="price", line_dash="company"), "stocks", len(long), dates=True))
    out.append(Spec("line", "stocks_facet", px.line(long, x="date", y="price", facet_col="company", facet_col_wrap=3), "stocks", len(long), dates=True, facets=True))
    out.append(Spec("line", "stocks_spline", px.line(st, x="date", y="NFLX", line_shape="spline"), "stocks", 105, dates=True))
    out.append(Spec("line", "stocks_hv", px.line(st.head(40), x="date", y="FB", line_shape="hv"), "stocks", 40, dates=True))
    h, dy, mo = d["hourly"], d["daily"], d["monthly"]
    out.append(Spec("line", "hourly_load", px.line(h, x="time", y="load"), "synthetic", 72, dates=True))
    out.append(Spec("line", "hourly_load_markers", px.line(h, x="time", y="load", markers=True), "synthetic", 72, dates=True))
    out.append(Spec("line", "daily_visits", px.line(dy, x="day", y="visits", color="site"), "synthetic", 180, dates=True))
    out.append(Spec("line", "daily_visits_one", px.line(dy.query("site == 'web'"), x="day", y="visits"), "synthetic", 60, dates=True))
    out.append(Spec("line", "monthly_revenue", px.line(mo, x="month", y="revenue"), "synthetic", 120, dates=True))
    out.append(Spec("line", "monthly_revenue_last2y", px.line(mo.tail(24), x="month", y="revenue", markers=True), "synthetic", 24, dates=True))
    # go.Figure with dates
    f = go.Figure(go.Scatter(x=st["date"], y=st["AAPL"], mode="lines", name="AAPL"))
    out.append(Spec("line", "go_stocks_aapl", f, "stocks", 105, built="go", dates=True))
    f = go.Figure()
    for c in ["GOOG", "AMZN"]:
        f.add_trace(go.Scatter(x=st["date"], y=st[c], mode="lines", name=c))
    out.append(Spec("line", "go_stocks_two", f, "stocks", 105, built="go", dates=True))
    f = go.Figure(go.Scatter(x=mo["month"], y=mo["revenue"], mode="lines+markers"))
    out.append(Spec("line", "go_monthly", f, "synthetic", 120, built="go", dates=True))
    f = go.Figure(go.Scatter(x=h["time"], y=h["load"], mode="lines", line=dict(width=1)))
    out.append(Spec("line", "go_hourly", f, "synthetic", 72, built="go", dates=True))
    f = make_subplots(rows=2, cols=1, shared_xaxes=True)
    f.add_trace(go.Scatter(x=st["date"], y=st["GOOG"], name="GOOG"), 1, 1)
    f.add_trace(go.Scatter(x=st["date"], y=st["AAPL"], name="AAPL"), 2, 1)
    out.append(Spec("line", "subplots_stocks_stacked", f, "stocks", 105, built="subplots", dates=True, facets=True))
    f = go.Figure(go.Scatter(x=dy["day"][:60], y=dy["visits"][:60], mode="lines", fill="tozeroy"))
    out.append(Spec("line", "go_daily_fill", f, "synthetic", 60, built="go", dates=True))
    # numeric x (16)
    for cont in ["Oceania", "Americas"]:
        g = gap.query("continent == @cont")
        out.append(Spec("line", f"gap_lifeexp_{cont.lower()}", px.line(g, x="year", y="lifeExp", color="country"), "gapminder", len(g)))
    for c in ["Canada", "India", "Japan"]:
        g = gap.query("country == @c")
        out.append(Spec("line", f"gap_pop_{c.lower()}", px.line(g, x="year", y="pop"), "gapminder", len(g)))
        out.append(Spec("line", f"gap_gdp_{c.lower()}_markers", px.line(g, x="year", y="gdpPercap", markers=True), "gapminder", len(g)))
    g = gap.query("continent == 'Europe'")
    out.append(Spec("line", "gap_europe_lifeexp", px.line(g, x="year", y="lifeExp", color="country"), "gapminder", len(g)))
    g2 = gap.query("continent in ['Europe', 'Asia']")
    out.append(Spec("line", "gap_group_facet", px.line(g2, x="year", y="lifeExp", line_group="country", facet_col="continent"), "gapminder", len(g2), facets=True))
    g = gap.groupby(["year", "continent"], as_index=False)["lifeExp"].mean()
    out.append(Spec("line", "gap_continent_means", px.line(g, x="year", y="lifeExp", color="continent", markers=True), "gapminder", len(g)))
    w = d["wind"].groupby("strength", as_index=False, sort=False)["frequency"].sum()
    out.append(Spec("line", "wind_by_strength", px.line(w, x=list(range(len(w))), y="frequency"), "wind", len(w)))
    x = np.linspace(0, 4 * np.pi, 200)
    f = go.Figure([go.Scatter(x=x, y=np.sin(x), name="sin"), go.Scatter(x=x, y=np.cos(x), name="cos")])
    out.append(Spec("line", "go_sin_cos", f, "function", 200, built="go"))
    g = gap.query("country in ['China', 'United States']")
    out.append(Spec("line", "gap_china_us_gdp", px.line(g, x="year", y="gdpPercap", color="country", log_y=True), "gapminder", len(g)))
    ex = d["experiment"].reset_index()
    out.append(Spec("line", "experiment_index", px.line(ex, x="index", y=["experiment_1", "experiment_2"]), "experiment", 100))
    g = gap.query("country == 'Canada'")
    f = go.Figure(go.Scatter(x=g["year"], y=g["lifeExp"], mode="lines+markers", line=dict(dash="dash")))
    out.append(Spec("line", "go_canada_dash", f, "gapminder", len(g), built="go"))
    return out


def bar(d):
    tips, gap = d["tips"], d["gap"]
    ml, mw = d["medals_long"], d["medals_wide"]
    out = []
    out.append(Spec("bar", "tips_day_total", px.bar(tips, x="day", y="total_bill"), "tips", 244))
    out.append(Spec("bar", "tips_day_sex", px.bar(tips, x="day", y="total_bill", color="sex"), "tips", 244))
    out.append(Spec("bar", "tips_day_sex_group", px.bar(tips, x="day", y="total_bill", color="sex", barmode="group"), "tips", 244))
    out.append(Spec("bar", "tips_h", px.bar(tips, x="total_bill", y="day", orientation="h"), "tips", 244))
    out.append(Spec("bar", "tips_h_color", px.bar(tips, x="total_bill", y="day", color="time", orientation="h"), "tips", 244))
    out.append(Spec("bar", "tips_facet", px.bar(tips, x="sex", y="total_bill", color="smoker", facet_col="day"), "tips", 244, facets=True))
    agg = tips.groupby("day", as_index=False, sort=False)["total_bill"].sum()
    out.append(Spec("bar", "tips_day_sum", px.bar(agg, x="day", y="total_bill"), "tips", len(agg)))
    out.append(Spec("bar", "tips_day_sum_text", px.bar(agg, x="day", y="total_bill", text_auto=True), "tips", len(agg)))
    agg2 = tips.groupby(["day", "sex"], as_index=False)["tip"].mean()
    out.append(Spec("bar", "tips_mean_group", px.bar(agg2, x="day", y="tip", color="sex", barmode="group"), "tips", len(agg2)))
    out.append(Spec("bar", "tips_facet_time", px.bar(tips, x="day", y="tip", color="sex", facet_col="time"), "tips", 244, facets=True))
    out.append(Spec("bar", "tips_mean_h_group", px.bar(agg2, x="tip", y="day", color="sex", barmode="group", orientation="h"), "tips", len(agg2)))
    out.append(Spec("bar", "medals_long", px.bar(ml, x="nation", y="count", color="medal"), "medals", len(ml)))
    out.append(Spec("bar", "medals_long_group", px.bar(ml, x="nation", y="count", color="medal", barmode="group"), "medals", len(ml)))
    out.append(Spec("bar", "medals_long_text", px.bar(ml, x="nation", y="count", color="medal", text="count"), "medals", len(ml)))
    out.append(Spec("bar", "medals_wide", px.bar(mw, x="nation", y=["gold", "silver", "bronze"]), "medals", len(mw)))
    out.append(Spec("bar", "medals_wide_h", px.bar(mw, y="nation", x=["gold", "silver", "bronze"], orientation="h"), "medals", len(mw)))
    out.append(Spec("bar", "medals_long_h_facet", px.bar(ml, x="count", y="nation", color="medal", orientation="h", facet_col="medal"), "medals", len(ml), facets=True))
    for c in ["Canada", "India", "Brazil", "Germany"]:
        g = gap.query("country == @c")
        out.append(Spec("bar", f"gap_pop_{c.lower()}", px.bar(g, x="year", y="pop"), "gapminder", len(g)))
    g = gap.query("country == 'Japan'")
    out.append(Spec("bar", "gap_lifeexp_japan_color", px.bar(g, x="year", y="lifeExp", color="lifeExp"), "gapminder", len(g)))
    g = gap.query("year == 2007 and continent == 'Oceania'")
    out.append(Spec("bar", "gap_oceania_2007", px.bar(g, x="country", y="pop"), "gapminder", len(g)))
    g = gap.query("year == 2007 and continent == 'Europe'").sort_values("lifeExp")
    out.append(Spec("bar", "gap_europe_2007_sorted", px.bar(g, x="country", y="lifeExp"), "gapminder", len(g)))
    out.append(Spec("bar", "gap_europe_2007_h", px.bar(g, x="lifeExp", y="country", orientation="h"), "gapminder", len(g)))
    g = gap.query("year in [1952, 2007]")
    gg = g.groupby(["continent", "year"], as_index=False)["pop"].sum()
    gg["year"] = gg["year"].astype(str)
    out.append(Spec("bar", "gap_continent_pop_years", px.bar(gg, x="continent", y="pop", color="year", barmode="group"), "gapminder", len(gg)))
    g = gap.query("continent == 'Americas'")
    out.append(Spec("bar", "gap_americas_pop_stack", px.bar(g, x="year", y="pop", color="country"), "gapminder", len(g)))
    el = d["election"]
    out.append(Spec("bar", "election_total", px.bar(el, x="district", y="total"), "election", len(el)))
    out.append(Spec("bar", "election_winner", px.bar(el, x="district", y="total", color="winner"), "election", len(el)))
    out.append(Spec("bar", "election_wide", px.bar(el.head(12), x="district", y=["Coderre", "Bergeron", "Joly"]), "election", 12))
    w = d["wind"]
    out.append(Spec("bar", "iris_species_mean", px.bar(iris_means(d["iris"]), x="species", y="petal_length"), "iris", 3))
    out.append(Spec("bar", "wind_direction", px.bar(w, x="direction", y="frequency", color="strength"), "wind", len(w)))
    ex = d["experiment"].groupby("group", as_index=False)[["experiment_1", "experiment_2", "experiment_3"]].mean()
    out.append(Spec("bar", "experiment_means", px.bar(ex, x="group", y=["experiment_1", "experiment_2", "experiment_3"], barmode="group"), "experiment", len(ex)))
    st = d["stocks"]
    out.append(Spec("bar", "stocks_dates_goog", px.bar(st.head(20), x="date", y="GOOG"), "stocks", 20, dates=True))
    mo = d["monthly"]
    out.append(Spec("bar", "monthly_revenue_bars", px.bar(mo.tail(12), x="month", y="revenue"), "synthetic", 12, dates=True))
    out.append(Spec("bar", "tips_size_count", px.bar(tips["size"].value_counts().sort_index().rename_axis("party").reset_index(name="tables"), x="party", y="tables"), "tips", 6))
    # go.Figure / make_subplots (14)
    f = go.Figure(go.Bar(x=agg["day"], y=agg["total_bill"]))
    out.append(Spec("bar", "go_tips_sum", f, "tips", len(agg), built="go"))
    f = go.Figure([go.Bar(x=mw["nation"], y=mw[m], name=m) for m in ["gold", "silver", "bronze"]])
    out.append(Spec("bar", "go_medals_group", f, "medals", 3, built="go"))
    f = go.Figure([go.Bar(x=mw["nation"], y=mw[m], name=m) for m in ["gold", "silver", "bronze"]])
    f.update_layout(barmode="stack")
    out.append(Spec("bar", "go_medals_stack", f, "medals", 3, built="go"))
    f = go.Figure(go.Bar(y=agg["day"], x=agg["total_bill"], orientation="h"))
    out.append(Spec("bar", "go_tips_h", f, "tips", len(agg), built="go"))
    f = go.Figure(go.Bar(x=agg["day"], y=agg["total_bill"], marker_color="indianred"))
    out.append(Spec("bar", "go_tips_colored", f, "tips", len(agg), built="go"))
    f = go.Figure(go.Bar(x=agg["day"], y=agg["total_bill"], text=agg["total_bill"].round(0), textposition="outside"))
    out.append(Spec("bar", "go_tips_text_outside", f, "tips", len(agg), built="go"))
    f = go.Figure(go.Bar(x=["A", "B", "C", "D"], y=[20, 14, 23, 9], marker=dict(color=["#636efa", "#ef553b", "#00cc96", "#ab63fa"])))
    out.append(Spec("bar", "go_categories_colors", f, "literal", 4, built="go"))
    f = go.Figure([go.Bar(x=["Q1", "Q2", "Q3", "Q4"], y=[5, 7, 3, 8], name="2025"), go.Bar(x=["Q1", "Q2", "Q3", "Q4"], y=[6, 8, 4, 9], name="2026")])
    f.update_layout(barmode="group", bargap=0.15, bargroupgap=0.1)
    out.append(Spec("bar", "go_quarters_group", f, "literal", 4, built="go"))
    f = go.Figure(go.Bar(x=["a", "b", "c", "d", "e"], y=[3, -2, 5, -4, 1]))
    out.append(Spec("bar", "go_negative", f, "literal", 5, built="go"))
    f = go.Figure(go.Bar(x=list(range(1, 21)), y=[(i * 37) % 17 + 3 for i in range(20)]))
    out.append(Spec("bar", "go_numeric_x", f, "literal", 20, built="go"))
    f = make_subplots(rows=1, cols=2)
    f.add_trace(go.Bar(x=agg["day"], y=agg["total_bill"], name="total"), 1, 1)
    agg3 = tips.groupby("day", as_index=False, sort=False)["tip"].sum()
    f.add_trace(go.Bar(x=agg3["day"], y=agg3["tip"], name="tips"), 1, 2)
    out.append(Spec("bar", "subplots_tips_two", f, "tips", 4, built="subplots", facets=True))
    f = go.Figure([go.Bar(x=agg["day"], y=agg["total_bill"], name="bill"), go.Scatter(x=agg3["day"], y=agg3["tip"], name="tip", mode="lines+markers")])
    out.append(Spec("bar", "go_bar_and_line", f, "tips", 4, built="go"))
    f = go.Figure(go.Bar(x=st["date"].head(30), y=st["AMZN"].head(30)))
    out.append(Spec("bar", "go_stocks_dates", f, "stocks", 30, built="go", dates=True))
    f = go.Figure(go.Bar(x=mw["nation"], y=mw["gold"], width=0.4))
    out.append(Spec("bar", "go_narrow", f, "medals", 3, built="go"))
    return out


def iris_means(iris):
    return iris.groupby("species", as_index=False)["petal_length"].mean()


def histogram(d):
    tips, iris = d["tips"], d["iris"]
    out = []
    out.append(Spec("histogram", "tips_total_bill", px.histogram(tips, x="total_bill"), "tips", 244))
    out.append(Spec("histogram", "tips_total_bill_20", px.histogram(tips, x="total_bill", nbins=20), "tips", 244))
    out.append(Spec("histogram", "tips_total_bill_sex", px.histogram(tips, x="total_bill", color="sex"), "tips", 244))
    out.append(Spec("histogram", "tips_overlay", px.histogram(tips, x="total_bill", color="sex", barmode="overlay"), "tips", 244))
    out.append(Spec("histogram", "tips_percent", px.histogram(tips, x="total_bill", histnorm="percent"), "tips", 244))
    out.append(Spec("histogram", "tips_day", px.histogram(tips, x="day"), "tips", 244))
    out.append(Spec("histogram", "tips_day_sum", px.histogram(tips, x="day", y="total_bill", histfunc="sum", color="time"), "tips", 244))
    out.append(Spec("histogram", "tips_marginal", px.histogram(tips, x="total_bill", marginal="box"), "tips", 244))
    out.append(Spec("histogram", "tips_facet", px.histogram(tips, x="total_bill", facet_col="time"), "tips", 244, facets=True))
    out.append(Spec("histogram", "tips_cumulative", px.histogram(tips, x="total_bill", cumulative=True), "tips", 244))
    out.append(Spec("histogram", "tips_h_facet", px.histogram(tips, y="total_bill", facet_row="sex"), "tips", 244, facets=True))
    out.append(Spec("histogram", "iris_sepal", px.histogram(iris, x="sepal_length"), "iris", 150))
    out.append(Spec("histogram", "iris_species_facet", px.histogram(iris, x="sepal_length", color="species", facet_col="species"), "iris", 150, facets=True))
    out.append(Spec("histogram", "iris_text", px.histogram(iris, x="petal_length", text_auto=True), "iris", 150))
    gap = d["gap"].query("year == 2007")
    out.append(Spec("histogram", "gap_lifeexp_2007", px.histogram(gap, x="lifeExp", nbins=15), "gapminder", len(gap)))
    out.append(Spec("histogram", "experiment_1", px.histogram(d["experiment"], x="experiment_1"), "experiment", 100))
    f = go.Figure(go.Histogram(x=tips["tip"]))
    out.append(Spec("histogram", "go_tips_tip", f, "tips", 244, built="go"))
    f = go.Figure([go.Histogram(x=iris.query("species == 'setosa'")["sepal_length"], name="setosa"), go.Histogram(x=iris.query("species == 'virginica'")["sepal_length"], name="virginica")])
    f.update_layout(barmode="overlay")
    f.update_traces(opacity=0.6)
    out.append(Spec("histogram", "go_iris_overlay", f, "iris", 100, built="go"))
    f = go.Figure(go.Histogram(x=tips["total_bill"], xbins=dict(start=0, end=60, size=5)))
    out.append(Spec("histogram", "go_tips_bins", f, "tips", 244, built="go"))
    f = go.Figure(go.Histogram(x=d["stocks"]["GOOG"], histnorm="probability"))
    out.append(Spec("histogram", "go_stocks_probability", f, "stocks", 105, built="go"))
    return out


def box(d):
    tips = d["tips"]
    out = [
        Spec("box", "tips_box_day", px.box(tips, x="day", y="total_bill"), "tips", 244),
        Spec("box", "tips_box_color_facet", px.box(tips, x="day", y="total_bill", color="smoker", facet_col="time"), "tips", 244, facets=True),
        Spec("box", "tips_box_points", px.box(tips, y="total_bill", points="all"), "tips", 244),
        Spec("box", "tips_violin", px.violin(tips, y="tip", x="smoker", box=True), "tips", 244),
        Spec("box", "tips_violin_color", px.violin(tips, y="tip", color="sex"), "tips", 244),
        Spec("box", "tips_strip", px.strip(tips, x="day", y="total_bill"), "tips", 244),
        Spec("box", "tips_strip_color", px.strip(tips, x="total_bill", y="time", color="sex", orientation="h"), "tips", 244),
        Spec("box", "iris_box", px.box(d["iris"], x="species", y="sepal_width"), "iris", 150),
        Spec("box", "go_box_two", go.Figure([go.Box(y=tips.query("sex == 'Male'")["tip"], name="Male"), go.Box(y=tips.query("sex == 'Female'")["tip"], name="Female")]), "tips", 244, built="go"),
        Spec("box", "go_violin", go.Figure(go.Violin(y=tips["total_bill"], box_visible=True, meanline_visible=True)), "tips", 244, built="go"),
    ]
    return out


def pie(d):
    tips, gap, ml = d["tips"], d["gap"], d["medals_long"]
    g = gap.query("year == 2007 and continent == 'Europe'")
    out = [
        Spec("pie", "tips_day", px.pie(tips, values="tip", names="day"), "tips", 244, cartesian=False),
        Spec("pie", "tips_time_hole", px.pie(tips, values="total_bill", names="time", hole=0.4), "tips", 244, cartesian=False),
        Spec("pie", "medals_nation", px.pie(ml, values="count", names="nation"), "medals", len(ml), cartesian=False),
        Spec("pie", "gap_europe_pop", px.pie(g, values="pop", names="country"), "gapminder", len(g), cartesian=False),
        Spec("pie", "tips_smoker", px.pie(tips, names="smoker"), "tips", 244, cartesian=False),
        Spec("pie", "go_simple", go.Figure(go.Pie(labels=["Oxygen", "Hydrogen", "Carbon", "Nitrogen"], values=[4500, 2500, 1053, 500])), "literal", 4, built="go", cartesian=False),
        Spec("pie", "go_donut_text", go.Figure(go.Pie(labels=["A", "B", "C"], values=[3, 2, 1], hole=0.5, textinfo="label+percent")), "literal", 3, built="go", cartesian=False),
        Spec("pie", "subplots_two_pies", two_pies(tips), "tips", 244, built="subplots", cartesian=False, facets=True),
    ]
    return out


def two_pies(tips):
    f = make_subplots(rows=1, cols=2, specs=[[{"type": "domain"}, {"type": "domain"}]])
    a = tips.groupby("day", sort=False)["tip"].sum()
    b = tips.groupby("day", sort=False)["total_bill"].sum()
    f.add_trace(go.Pie(labels=a.index, values=a.values, name="tips"), 1, 1)
    f.add_trace(go.Pie(labels=b.index, values=b.values, name="bills"), 1, 2)
    return f


def area(d):
    gap, st = d["gap"], d["stocks"]
    g = gap.query("continent == 'Oceania'")
    return [
        Spec("area", "gap_continent_pop", px.area(gap, x="year", y="pop", color="continent", line_group="country"), "gapminder", len(gap)),
        Spec("area", "gap_oceania", px.area(g, x="year", y="pop", color="country"), "gapminder", len(g)),
        Spec("area", "stocks_wide", px.area(st, x="date", y=["GOOG", "AAPL"]), "stocks", 105, dates=True),
        Spec("area", "monthly", px.area(d["monthly"], x="month", y="revenue"), "synthetic", 120, dates=True),
        Spec("area", "go_tonexty", go.Figure([go.Scatter(x=st["date"], y=st["GOOG"], fill="tozeroy", name="GOOG"), go.Scatter(x=st["date"], y=st["AAPL"], fill="tonexty", name="AAPL")]), "stocks", 105, built="go", dates=True),
        Spec("area", "go_stackgroup", go.Figure([go.Scatter(x=[1, 2, 3, 4], y=[1, 3, 2, 4], stackgroup="one", name="a"), go.Scatter(x=[1, 2, 3, 4], y=[2, 1, 3, 1], stackgroup="one", name="b")]), "literal", 4, built="go"),
    ]


def heatmap(d):
    iris, tips = d["iris"], d["tips"]
    corr = iris.drop(columns=["species", "species_id"]).corr()
    z = np.arange(30).reshape(5, 6) % 7
    return [
        Spec("heatmap", "iris_corr_imshow", px.imshow(corr, text_auto=".2f"), "iris", 16),
        Spec("heatmap", "imshow_matrix", px.imshow(z), "literal", 30),
        Spec("heatmap", "tips_density", px.density_heatmap(tips, x="total_bill", y="tip"), "tips", 244),
        Spec("heatmap", "tips_density_text", px.density_heatmap(tips, x="day", y="time", z="tip", histfunc="avg", text_auto=True), "tips", 244),
        Spec("heatmap", "go_heatmap", go.Figure(go.Heatmap(z=corr.values, x=list(corr.columns), y=list(corr.index), colorscale="RdBu")), "iris", 16, built="go"),
        Spec("heatmap", "go_heatmap_days", go.Figure(go.Heatmap(z=[[1, 20, 30], [20, 1, 60], [30, 60, 1]], x=["Mon", "Tue", "Wed"], y=["Morning", "Afternoon", "Evening"])), "literal", 9, built="go"),
    ]


def other(d):
    iris, tips, wind = d["iris"], d["tips"], d["wind"]
    return [
        Spec("other", "iris_scatter_matrix", px.scatter_matrix(iris, dimensions=["sepal_length", "sepal_width", "petal_length", "petal_width"], color="species"), "iris", 150),
        Spec("other", "tips_ecdf", px.ecdf(tips, x="total_bill", color="sex"), "tips", 244),
        Spec("other", "wind_bar_polar", px.bar_polar(wind, r="frequency", theta="direction", color="strength"), "wind", len(wind), cartesian=False),
        Spec("other", "wind_line_polar", px.line_polar(wind, r="frequency", theta="direction", color="strength", line_close=True), "wind", len(wind), cartesian=False),
        Spec("other", "tips_sunburst", px.sunburst(tips, path=["day", "time", "sex"], values="total_bill"), "tips", 244, cartesian=False),
        Spec("other", "tips_treemap", px.treemap(tips, path=["day", "time"], values="tip"), "tips", 244, cartesian=False),
        Spec("other", "funnel", px.funnel(dict(number=[39, 27.4, 20.6, 11, 2], stage=["Visit", "Download", "Signup", "Trial", "Paid"]), x="number", y="stage"), "literal", 5),
        Spec("other", "timeline", px.timeline(pd.DataFrame([dict(Task="Plan", Start="2026-01-01", Finish="2026-01-20"), dict(Task="Build", Start="2026-01-15", Finish="2026-03-01"), dict(Task="Ship", Start="2026-03-01", Finish="2026-03-10")]), x_start="Start", x_end="Finish", y="Task"), "literal", 3, dates=True),
        Spec("other", "iris_parallel", px.parallel_coordinates(iris, color="species_id"), "iris", 150, cartesian=False),
        Spec("other", "go_table", go.Figure(go.Table(header=dict(values=["day", "total"]), cells=dict(values=[["Thu", "Fri"], [1096, 326]]))), "literal", 2, built="go", cartesian=False),
    ]


def assign(specs, rng):
    """Spreads the cross-cutting options over the figures, seeded."""
    n = len(specs)
    idx = list(range(n))

    def pick(share, ok):
        cand = [i for i in idx if ok(specs[i])]
        rng.shuffle(cand)
        return set(cand[: round(share * n)])

    tmpl = pick(SHARES["template"], lambda s: True)
    title = pick(SHARES["title"], lambda s: True)
    # rich-text titles are a subset of the titled figures
    rich = set(sorted(title, key=lambda i: specs[i].slug)[:: max(1, len(title) // round(SHARES["rich_title"] * n))][: round(SHARES["rich_title"] * n)])
    leg = pick(SHARES["legend_h"], lambda s: s.cartesian)
    rng_ = pick(SHARES["range"], lambda s: s.cartesian and not s.facets and s.kind in ("scatter", "line", "area", "histogram", "bar") and y_extent(s.fig)[0] is not None)
    for i, s in enumerate(specs):
        f = s.fig
        if i in tmpl:
            t = TEMPLATES[i % len(TEMPLATES)]
            f.update_layout(template=t)
            s.flags.append(f"template={t}")
        if i in rich:
            f.update_layout(title=dict(text=f"<b>{pretty(s.slug)}</b><br><sup>{s.source} data</sup>"))
            s.flags.append("rich_title")
        elif i in title:
            f.update_layout(title=dict(text=pretty(s.slug)))
            s.flags.append("title")
        if i in leg:
            f.update_layout(legend=dict(orientation="h", yanchor="bottom", y=1.02, xanchor="right", x=1))
            s.flags.append("legend_h")
        if i in rng_:
            lo, hi = y_extent(f)
            if lo is not None:
                pad = (hi - lo) * 0.1 or 1
                f.update_yaxes(range=[float(lo - pad), float(hi + pad)])
                s.flags.append("range")
        if s.facets:
            s.flags.append("facets")


def pretty(slug):
    return slug.replace("_", " ").capitalize()


def y_extent(fig):
    vals = []
    for t in fig.data:
        y = getattr(t, "y", None)
        if y is None:
            continue
        a = np.asarray(y)
        if a.dtype.kind in "iuf":
            vals.append(a[np.isfinite(a)])
    if not vals:
        return None, None
    a = np.concatenate(vals)
    if a.size == 0:
        return None, None
    return float(a.min()), float(a.max())


def main():
    rng = random.Random(3)
    d = data()
    groups = {
        "scatter": scatter(d),
        "line": line(d),
        "bar": bar(d),
        "histogram": histogram(d),
        "box": box(d),
        "pie": pie(d),
        "area": area(d),
        "heatmap": heatmap(d),
        "other": other(d),
    }
    bad = [f"{k}: {len(groups[k])} figures, the frozen weight is {w}" for k, w in WEIGHTS.items() if len(groups[k]) != w]
    if bad:
        sys.exit("\n".join(bad))
    dated = sum(s.dates for s in groups["line"])
    if dated != LINE_WITH_DATES:
        sys.exit(f"line: {dated} with dates, the frozen weight is {LINE_WITH_DATES}")
    specs = [s for k in WEIGHTS for s in groups[k]]
    slugs = [f"{s.kind}_{s.slug}" for s in specs]
    dup = {x for x in slugs if slugs.count(x) > 1}
    if dup:
        sys.exit(f"duplicate names: {sorted(dup)}")
    assign(specs, rng)

    if os.path.isdir(OUT):
        shutil.rmtree(OUT)
    os.makedirs(OUT)
    paths = []
    rows = []
    for i, s in enumerate(specs):
        name = f"{s.kind}_{s.slug}.json"
        text = s.fig.to_json()
        # Stable key order and no trailing whitespace; the numbers stay as
        # plotly.py wrote them (base64 typed arrays for numeric columns).
        obj = json.loads(text)
        with open(os.path.join(OUT, name), "w") as f:
            json.dump(obj, f, separators=(",", ":"), sort_keys=True)
            f.write("\n")
        paths.append(os.path.relpath(os.path.join(OUT, name), ROOT))
        types = sorted({t.get("type", "scatter") for t in obj.get("data", [])})
        rows.append((name, s.kind, s.built, s.source, s.rows, ",".join(types), " ".join(s.flags)))
    with open(LIST, "w") as f:
        f.write("\n".join(paths) + "\n")
    write_readme(specs, rows)
    print(f"wrote {len(specs)} figures to {os.path.relpath(OUT, ROOT)}")


def write_readme(specs, rows):
    n = len(specs)

    def share(pred):
        k = sum(1 for s in specs if pred(s))
        return f"{k} ({100 * k / n:.0f}%)"

    built = {b: sum(1 for s in specs if s.built == b) for b in ("px", "go", "subplots")}
    lines = [
        "# Realistic corpus (phase 3, D2)",
        "",
        "Generated by `bench/corpus/make_realistic.py`; do not edit by hand. "
        f"plotly.py {plotly.__version__}, pandas {pd.__version__}, numpy {np.__version__}.",
        "",
        "Figures written the way people write them, with plotly.express on its bundled "
        "datasets (real row counts, default `render_mode`) and about one in five with "
        "`go.Figure` or `make_subplots`. Weights were frozen in `docs/plan/phase-03.md` "
        "before any phase-3 feature landed. Rows marked `synthetic` are seeded random walks "
        "for date spans the datasets lack.",
        "",
        "## Mix",
        "",
        "| | figures |",
        "|---|---|",
    ]
    for k, w in WEIGHTS.items():
        lines.append(f"| {k} | {w} |")
    lines += [
        f"| **total** | **{n}** |",
        "",
        f"- line figures with date x: {sum(s.dates for s in specs if s.kind == 'line')} of {WEIGHTS['line']}",
        f"- built with px / go.Figure / make_subplots: {built['px']} / {built['go']} / {built['subplots']}",
        f"- facets or subplots: {share(lambda s: s.facets)}",
        f"- non-default template: {share(lambda s: any(x.startswith('template=') for x in s.flags))}",
        f"- title (plain or rich): {share(lambda s: 'title' in s.flags or 'rich_title' in s.flags)}",
        f"- rich-text title: {share(lambda s: 'rich_title' in s.flags)}",
        f"- horizontal legend: {share(lambda s: 'legend_h' in s.flags)}",
        f"- explicit axis range: {share(lambda s: 'range' in s.flags)}",
        "",
        "## Kaleido references",
        "",
        "PNG and SVG from Kaleido (Chrome) running the pinned plotly.js build, one command, "
        "written to `bench/corpus/realistic_refs/` (not committed; regenerate with):",
        "",
        "```sh",
        "bench/.venv/bin/python bench/kaleido_worker.py refs --list bench/corpus/realistic.txt \\",
        "    --out-dir bench/corpus/realistic_refs --manifest bench/corpus/realistic_refs.json \\",
        "    --plotlyjs /home/claude/plotly/plotly.js/dist/plotly.min.js",
        "```",
        "",
        "`bench/corpus/realistic_refs.json` (committed) records the hash of every reference "
        "and the Kaleido and plotly.js versions, so a regenerated set can be checked against it. "
        "SVG hashes replace plotly.js's random plot and trace ids first; two runs agree on every "
        "figure except `other_go_table` (the table keeps other random ids). PNG hashes depend on "
        "the Chrome build Kaleido finds.",
        "",
        "## Figures",
        "",
        "| file | kind | built | data | rows | trace types | options |",
        "|---|---|---|---|---|---|---|",
    ]
    for r in rows:
        lines.append("| " + " | ".join(str(x) for x in r) + " |")
    with open(os.path.join(OUT, "README.md"), "w") as f:
        f.write("\n".join(lines) + "\n")


# ---------------------------------------------------------------------------
# Evidence set (phase 4, D6 (c))
# ---------------------------------------------------------------------------

EV_OUT = os.path.join(HERE, "evidence")
EV_LIST = os.path.join(HERE, "evidence.txt")
EV_MANIFEST = os.path.join(HERE, "evidence.json")
EV_PER_TAG = 5
# px.scatter and px.line draw more than this many rows with WebGL by default
# (render_mode="auto"), which neither route draws; one limit for every tag.
EV_MAX_ROWS = 1000
EV_MAX_CATEGORIES = 12
EV_LINE_SHAPES = ["spline", "hv", "vh", "hvh", "vhv"]

EVIDENCE_RULE = """\
Written by rule before any phase-4 feature landed (D6 (c)); nothing here was
chosen by looking at how a figure renders.

- Datasets: every dataset bundled with plotly.py that `px.data` loads
  without arguments and that has at most 1000 rows (px.scatter and px.line
  switch to WebGL above that by default), in alphabetical order: carshare,
  election, experiment, iris, medals_long, medals_wide, stocks, tips, wind
  (gapminder, 1704 rows, is left out).
- Column roles, in each dataset's own column order: *numeric* = integer or
  float columns except ids (names ending `_id`); *categorical* = string
  columns other than `date` with at most 12 distinct values; *date* = the
  column named `date`.
- Each tag takes the first 5 datasets in that order that have the columns
  its call needs, and makes one figure per dataset with one plotly express
  call, every argument at its default except the columns and the one
  argument that sets the tag (num[i] is the i-th numeric column, cat[0]
  the first categorical one):
  - `marker_style`: `px.scatter(x=num[0], y=num[1], symbol=cat[0])`
  - `line_shape`: `px.line(x=date or num[0], y=the next numeric column,
    line_shape=...)`, shapes spline, hv, vh, hvh, vhv in that order
  - `log_axis`: `px.scatter(x=num[0], y=the first later numeric column
    whose values are all positive, log_y=True)`
  - `colorscale`: `px.scatter(x=num[0], y=num[1], color=num[2])`
  - `colorbar`: `px.bar(x=cat[0], y=num[0], color=num[1])` (px's vertical
    colour bar on `layout.coloraxis`)
  - `box`: `px.box(x=cat[0], y=num[0])`
  - `histogram`: `px.histogram(x=num[0])`
  - `violin`: `px.violin(x=cat[0], y=num[0])`
  - `bar_text`: `px.bar(x=cat[0], y=num[0], text_auto=True)`
- Every generated figure is a carrier of its tag and is reported by
  `bench/approve.py`, whatever the route does with it; none is dropped.
- The set is never one of the two corpora an approval needs, and at most 4
  of a tag's 10 evidence figures may come from it (`bench/approve.py`).
"""


def ev_roles(df):
    num = [c for c in df.columns if df[c].dtype.kind in "iuf" and not c.endswith("_id")]
    date = "date" if "date" in df.columns else None
    cat = [c for c in df.columns
           if c != "date" and df[c].dtype.kind not in "iufbmM" and df[c].nunique() <= EV_MAX_CATEGORIES]
    return num, cat, date


def ev_datasets():
    names = ["carshare", "election", "experiment", "gapminder", "iris", "medals_long", "medals_wide", "stocks",
             "tips", "wind"]
    out = []
    for n in sorted(names):
        df = getattr(px.data, n)()
        if len(df) <= EV_MAX_ROWS:
            out.append((n, df))
    return out


def ev_calls(df, num, cat, date):
    """Tag -> (call text, kwargs, px function) for one dataset, or None
    where the dataset lacks the columns."""

    def c(fn, **kw):
        return (fn, kw)

    out = {}
    if len(num) >= 2 and cat:
        out["marker_style"] = c("scatter", x=num[0], y=num[1], symbol=cat[0])
    if date and num:
        out["line_shape"] = c("line", x=date, y=num[0])
    elif len(num) >= 2:
        out["line_shape"] = c("line", x=num[0], y=num[1])
    pos = [n for n in num[1:] if (df[n] > 0).all()]
    if num and pos:
        out["log_axis"] = c("scatter", x=num[0], y=pos[0], log_y=True)
    if len(num) >= 3:
        out["colorscale"] = c("scatter", x=num[0], y=num[1], color=num[2])
    if cat and len(num) >= 2:
        out["colorbar"] = c("bar", x=cat[0], y=num[0], color=num[1])
    if cat and num:
        out["box"] = c("box", x=cat[0], y=num[0])
        out["violin"] = c("violin", x=cat[0], y=num[0])
        out["bar_text"] = c("bar", x=cat[0], y=num[0], text_auto=True)
    if num:
        out["histogram"] = c("histogram", x=num[0])
    return out


EV_TAGS = ["marker_style", "line_shape", "log_axis", "colorscale", "colorbar", "box", "histogram", "violin",
           "bar_text"]


def ev_specs():
    """The evidence figures by rule: [(name, tag, dataset, call text, figure)]."""
    sets = ev_datasets()
    calls = [(n, df, ev_calls(df, *ev_roles(df))) for n, df in sets]
    out = []
    for tag in EV_TAGS:
        picked = [(n, df, cs[tag]) for n, df, cs in calls if tag in cs][:EV_PER_TAG]
        if len(picked) != EV_PER_TAG:
            sys.exit(f"evidence: {tag} has {len(picked)} datasets, needs {EV_PER_TAG}")
        for i, (n, df, (fn, kw)) in enumerate(picked, 1):
            if tag == "line_shape":
                kw = dict(kw, line_shape=EV_LINE_SHAPES[i - 1])
            args = ", ".join(f"{k}={v!r}" for k, v in kw.items())
            text = f"px.{fn}(px.data.{n}(), {args})"
            fig = getattr(px, fn)(df, **kw)
            out.append((f"{tag}_{i}_{n}", tag, n, text, fig))
    return out


def ev_bytes(fig):
    obj = json.loads(fig.to_json())
    return (json.dumps(obj, separators=(",", ":"), sort_keys=True) + "\n").encode()


def evidence_main(check):
    specs = ev_specs()
    files = {name: ev_bytes(fig) for name, _, _, _, fig in specs}
    rel = {name: os.path.relpath(os.path.join(EV_OUT, name + ".json"), ROOT) for name in files}
    manifest = {
        "plotly": plotly.__version__,
        "pandas": pd.__version__,
        "numpy": np.__version__,
        "figures": {rel[name]: {"tag": tag, "dataset": ds, "call": text,
                                "sha256": hashlib.sha256(files[name]).hexdigest()}
                    for name, tag, ds, text, _ in specs},
    }
    if check:
        with open(EV_MANIFEST) as f:
            committed = json.load(f)
        bad = []
        for path, entry in manifest["figures"].items():
            want = committed["figures"].get(path, {}).get("sha256")
            disk = os.path.join(ROOT, path)
            have = hashlib.sha256(open(disk, "rb").read()).hexdigest() if os.path.exists(disk) else None
            if not (entry["sha256"] == want == have):
                bad.append(path)
        extra = set(committed["figures"]) - set(manifest["figures"])
        if bad or extra:
            sys.exit(f"evidence set differs from bench/corpus/evidence.json: {sorted(bad) + sorted(extra)}")
        print(f"evidence set matches its manifest ({len(files)} figures)")
        return
    if os.path.isdir(EV_OUT):
        shutil.rmtree(EV_OUT)
    os.makedirs(EV_OUT)
    for name, data in files.items():
        with open(os.path.join(EV_OUT, name + ".json"), "wb") as f:
            f.write(data)
    with open(EV_LIST, "w") as f:
        f.write("\n".join(sorted(rel.values())) + "\n")
    with open(EV_MANIFEST, "w") as f:
        json.dump(manifest, f, indent=1, sort_keys=True)
        f.write("\n")
    lines = [
        "# Evidence set (phase 4, D6)",
        "",
        "Generated by `bench/corpus/make_realistic.py --set evidence`; do not edit by hand. "
        f"plotly.py {plotly.__version__}, pandas {pd.__version__}, numpy {np.__version__}. "
        "`bench/corpus/evidence.json` (committed) holds the sha256 of every figure file; "
        "`make_realistic.py --set evidence --check` fails if a regenerated figure differs.",
        "",
        "## Rule",
        "",
        EVIDENCE_RULE.rstrip(),
        "",
        "## Kaleido references",
        "",
        "PNG and SVG from Kaleido (Chrome) running the pinned plotly.js build, written to "
        "`bench/corpus/evidence_refs/` (not committed; regenerate with):",
        "",
        "```sh",
        "bench/.venv/bin/python bench/kaleido_worker.py refs --list bench/corpus/evidence.txt \\",
        "    --out-dir bench/corpus/evidence_refs --manifest bench/corpus/evidence_refs.json \\",
        "    --plotlyjs /home/claude/plotly/plotly.js/dist/plotly.min.js",
        "```",
        "",
        "## Figures",
        "",
        "| file | tag | call | sha256 (first 16) |",
        "|---|---|---|---|",
    ]
    for name, tag, ds, text, _ in specs:
        lines.append(f"| {name}.json | {tag} | `{text}` | {manifest['figures'][rel[name]]['sha256'][:16]} |")
    with open(os.path.join(EV_OUT, "README.md"), "w") as f:
        f.write("\n".join(lines) + "\n")
    print(f"wrote {len(files)} evidence figures to {os.path.relpath(EV_OUT, ROOT)}")


def cli():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--set", choices=["realistic", "evidence"], default="realistic")
    ap.add_argument("--check", action="store_true", help="evidence set only: compare with the committed files")
    a = ap.parse_args()
    if a.set == "evidence":
        evidence_main(a.check)
    elif a.check:
        ap.error("--check is for --set evidence")
    else:
        main()


if __name__ == "__main__":
    cli()
