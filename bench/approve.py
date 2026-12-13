#!/usr/bin/env python3
"""Decides which native feature tags `auto` may use (phase 3, D11).

Applies the rule in `docs/plan/phase-03.md` ("Decisions", item 1) to
measurements that the other bench scripts already wrote:

    python3 bench/approve.py \\
        --report  native.jsonl     # plotkiln batch --route native --report (tags per figure)
        --diff    nd_*.json        # bench/native_diff.py --json (anchors and geometry)
        --pixels  px_*.json        # bench/native_pixels.py --baselines ... --json
        [--auto   auto.jsonl]      # plotkiln batch --route auto --report (what auto did)
        --md out.md --json out.json

A tag T is approved when all of these hold, given the set A of tags already
approved (the phase-2 base, with no tags, always is):

* No mismatch: every figure that carries T and was compared has zero
  anchor and geometry differences against plotly.js, and none failed on
  the native route.
* Evidence: the figures that carry T, whose other tags are all in A, and
  that have a reference picture for both routes (plotly.js's baselines for
  the mocks, Kaleido for the realistic corpus). The native test fixtures
  never count: they were written for the gate.
* At least 10 evidence figures, from at least two corpora.
* Native's share within 0.1% of the reference, and within 1%, is each at
  least the fallback's (pixelmatch at threshold 0.4, counted k/n).

Approving a tag can make other figures count as evidence, so the rule is
applied again until nothing changes. Tags that move text (`rich_text`,
`legend_position`) also get their native-against-Chrome text deltas
reported; the rule does not gate on them.

Standard library only. Counts are written as k/n.
"""

import argparse
import collections
import json
import os
import re

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TEXT_TAGS = ("rich_text", "legend_position")
MIN_FIGURES = 10
MIN_CORPORA = 2


def corpus_of(path):
    p = path.replace(os.sep, "/")
    if "/tests/figures/native/" in p or p.startswith("crates/plotkiln/tests/figures/native/"):
        return "fixtures"
    if "bench/corpus/realistic/" in p:
        return "realistic"
    if "bench/corpus/proxy/" in p:
        return "proxy"
    # native_pixels.py names a figure outside the repo by its last two parts
    if "/test/image/mocks/" in p or p.startswith("mocks/"):
        return "mocks"
    return "other"


def key(path):
    """A figure's identity across scripts: corpus and file name."""
    return corpus_of(path), os.path.splitext(os.path.basename(path))[0]


def call_types():
    """Realistic figure name -> px, go or make_subplots (from the corpus README)."""
    out = {}
    readme = os.path.join(ROOT, "bench", "corpus", "realistic", "README.md")
    if os.path.exists(readme):
        for line in open(readme, encoding="utf-8"):
            m = re.match(r"\|\s*([\w.-]+)\.json\s*\|\s*[^|]*\|\s*([\w.]+)\s*\|", line)
            if m:
                out[m.group(1)] = m.group(2)
    return out


def call_type(k, calls):
    corpus, name = k
    if corpus == "realistic":
        return calls.get(name, "?")
    if corpus == "proxy":
        return "tmpl" if name.startswith("tmpl_") else "px" if name.startswith("px_") else "?"
    return corpus


def read_report(paths):
    """Batch report lines -> {key: line}."""
    out = {}
    for p in paths:
        for line in open(p, encoding="utf-8"):
            r = json.loads(line)
            out[key(r["input"])] = r
    return out


def read_diffs(paths):
    out = {}
    for p in paths:
        for f in json.load(open(p, encoding="utf-8"))["per_figure"]:
            out[key(f["path"])] = f
    return out


def read_pixels(paths):
    out = {}
    for p in paths:
        for f in json.load(open(p, encoding="utf-8")):
            out[key(f["path"])] = f
    return out


def ratio(px, route):
    v = (px or {}).get("baseline", {}).get(route, {})
    return v.get("diff_ratio") if v.get("status") in ("match", "diff") else None


def decide(figs):
    """Applies the rule until it settles. Returns (approved, rows)."""
    tags = sorted({t for f in figs.values() for t in f["tags"]})
    approved = set()
    while True:
        rows = {}
        for t in tags:
            carriers = [f for f in figs.values() if t in f["tags"]]
            compared = [f for f in carriers if f["diff"] is not None]
            bad = [f for f in compared if f["mismatch"]]
            errors = [f for f in carriers if f["native_error"]]
            evidence = [f for f in carriers
                        if f["corpus"] != "fixtures"
                        and set(f["tags"]) - {t} <= approved
                        and f["ref_native"] is not None and f["ref_fallback"] is not None]
            corpora = collections.Counter(f["corpus"] for f in evidence)
            share = lambda route, lim: sum(1 for f in evidence if f["ref_" + route] <= lim)
            row = {
                "tag": t,
                "carriers": len(carriers),
                "carriers_by_corpus": dict(collections.Counter(f["corpus"] for f in carriers)),
                "compared": len(compared),
                "mismatches": [f["name"] for f in bad],
                "native_errors": [f["name"] for f in errors],
                "evidence": len(evidence),
                "evidence_by_corpus": dict(corpora),
                "native_0.1%": share("native", 0.001),
                "fallback_0.1%": share("fallback", 0.001),
                "native_1%": share("native", 0.01),
                "fallback_1%": share("fallback", 0.01),
            }
            why = []
            if bad or errors:
                why.append(f"{len(bad) + len(errors)} figure(s) differ or fail")
            if len(evidence) < MIN_FIGURES:
                why.append(f"{len(evidence)} evidence figures (needs {MIN_FIGURES})")
            if len(corpora) < MIN_CORPORA:
                why.append(f"{len(corpora)} corpus (needs {MIN_CORPORA})")
            if row["native_0.1%"] < row["fallback_0.1%"]:
                why.append("fewer within 0.1% than the fallback")
            if row["native_1%"] < row["fallback_1%"]:
                why.append("fewer within 1% than the fallback")
            if t in TEXT_TAGS:
                ka = [f["kaleido"] for f in carriers if f.get("kaleido")]
                row["chrome_text"] = {
                    "figures": len(ka),
                    "anchors": sum(k.get("anchors", 0) for k in ka),
                    "over_0.5px": sum(k.get("over_05", 0) for k in ka),
                    "over_2px": sum(k.get("over_2", 0) for k in ka),
                    "largest_px": max((k.get("max", 0) for k in ka), default=0),
                }
            row["approved"] = not why
            row["why_not"] = why
            rows[t] = row
        now = {t for t, r in rows.items() if r["approved"]}
        if now == approved:
            return approved, rows
        approved = now


def kaleido_summary(d):
    """native_diff's per-figure Kaleido block -> counts, or None without one."""
    k = (d or {}).get("kaleido") or {}
    if not k or "error" in k:
        return None
    return {"anchors": k.get("anchors", 0), "over_05": k.get("over_0_5", 0),
            "over_2": k.get("over_2", 0), "max": k.get("max_delta", 0)}


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--report", action="append", default=[], required=True)
    ap.add_argument("--diff", action="append", default=[])
    ap.add_argument("--pixels", action="append", default=[])
    ap.add_argument("--auto", action="append", default=[])
    ap.add_argument("--md")
    ap.add_argument("--json")
    args = ap.parse_args()

    report = read_report(args.report)
    diffs = read_diffs(args.diff)
    pixels = read_pixels(args.pixels)
    calls = call_types()
    figs = {}
    for k, r in report.items():
        if not r.get("ok") or r.get("route") != "native":
            continue
        d = diffs.get(k)
        px = pixels.get(k)
        figs[k] = {
            "name": k[1],
            "corpus": k[0],
            "call": call_type(k, calls),
            "tags": r.get("features") or [],
            "diff": d,
            "mismatch": bool(d and d.get("outcome") == "compared" and d.get("diffs")),
            "native_error": bool(d and d.get("outcome") == "error"),
            "ref_native": ratio(px, "native"),
            "ref_fallback": ratio(px, "fallback"),
            "kaleido": kaleido_summary(d),
        }
    approved, rows = decide(figs)

    # eligible / approved / auto-routed, per corpus, call type and tag
    all_figs = collections.defaultdict(lambda: collections.Counter())
    for k, r in report.items():
        groups = [("corpus", k[0]), ("call", f"{k[0]}/{call_type(k, calls)}")]
        tags = r.get("features") or []
        native = r.get("ok") and r.get("route") == "native"
        # per tag: only figures that passed the gate have tags (or none: the base)
        if native:
            groups += [("tag", t) for t in tags] or [("tag", "(base)")]
        ok_auto = native and set(tags) <= approved
        for g in groups:
            c = all_figs[g]
            c["figures"] += 1
            c["eligible"] += native
            c["approved"] += bool(ok_auto)
    auto = read_report(args.auto) if args.auto else {}
    for k, r in auto.items():
        tags = r.get("features")
        groups = [("corpus", k[0]), ("call", f"{k[0]}/{call_type(k, calls)}")]
        if tags is not None:  # None: the gate refused it
            groups += [("tag", t) for t in tags] or [("tag", "(base)")]
        for g in groups:
            all_figs[g]["auto_figures"] += 1
            all_figs[g]["auto_native"] += r.get("ok") and r.get("route") == "native"

    order = [t for t in rows]
    md = ["## `auto` approvals by tag (phase 3, D11)", "",
          f"Approved: {', '.join(sorted(approved)) or 'none'}. Rule: `docs/plan/phase-03.md`, Decisions 1. "
          f"Evidence needs at least {MIN_FIGURES} figures with a reference picture from at least "
          f"{MIN_CORPORA} corpora, whose other tags are approved; fixtures never count.", "",
          "| Tag | Carriers | Compared, mismatched | Evidence (by corpus) | Within 0.1%: native / fallback "
          "| Within 1%: native / fallback | Decision |",
          "|---|---|---|---|---|---|---|"]
    for t in order:
        r = rows[t]
        ev = ", ".join(f"{c} {n}" for c, n in sorted(r["evidence_by_corpus"].items())) or "none"
        n = r["evidence"]
        md.append(
            f"| `{t}` | {r['carriers']} | {r['compared']}, {len(r['mismatches']) + len(r['native_errors'])} "
            f"| {n} ({ev}) | {r['native_0.1%']}/{n} / {r['fallback_0.1%']}/{n} "
            f"| {r['native_1%']}/{n} / {r['fallback_1%']}/{n} "
            f"| {'approved' if r['approved'] else 'not yet: ' + '; '.join(r['why_not'])} |")
    md.append("")
    text_rows = [rows[t] for t in TEXT_TAGS if t in rows and "chrome_text" in rows[t]]
    if text_rows:
        md += ["Text against Chrome (Kaleido SVG, realistic corpus), for tags that move text:", "",
               "| Tag | Figures | Anchors | Over 0.5 px | Over 2 px | Largest px |", "|---|---|---|---|---|---|"]
        for r in text_rows:
            c = r["chrome_text"]
            md.append(f"| `{r['tag']}` | {c['figures']} | {c['anchors']} | {c['over_0.5px']} | {c['over_2px']} "
                      f"| {c['largest_px']:.2f} |")
        md.append("")
    for kind, title in (("corpus", "Per corpus"), ("call", "Per call type"), ("tag", "Per tag")):
        note = (["Per tag counts only figures that passed the gate; a figure with several tags is in "
                 "each of their rows, and `(base)` is the phase-2 base, with no tags.", ""]
                if kind == "tag" else [])
        md += [f"### {title}", ""] + note + [
               "| | Figures | Gate-eligible | Approved for `auto` | `auto` drew natively |",
               "|---|---|---|---|---|"]
        for (k2, name), c in sorted(all_figs.items()):
            if k2 != kind:
                continue
            a = f"{c['auto_native']}/{c['auto_figures']}" if c["auto_figures"] else "not run"
            md.append(f"| {name} | {c['figures']} | {c['eligible']}/{c['figures']} "
                      f"| {c['approved']}/{c['figures']} | {a} |")
        md.append("")
    text = "\n".join(md)
    if args.md:
        open(args.md, "w", encoding="utf-8").write(text + "\n")
    else:
        print(text)
    out = {"approved": sorted(approved), "tags": rows,
           "groups": {f"{k}:{n}": dict(c) for (k, n), c in all_figs.items()}}
    if args.json:
        json.dump(out, open(args.json, "w", encoding="utf-8"), indent=1, sort_keys=True)


if __name__ == "__main__":
    main()
