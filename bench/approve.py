#!/usr/bin/env python3
"""Decides which native feature tags `auto` may use (phase 3, D11; phase 4, D6).

Applies the rule in `docs/plan/phase-03.md` ("Decisions", item 1), with the
phase-4 additions in `docs/plan/phase-04.md` (D6, Decisions 1), to
measurements that the other bench scripts already wrote:

    python3 bench/approve.py \\
        --report  native.jsonl     # plotkiln batch --route native --report (tags per figure)
        --diff    nd_*.json        # bench/native_diff.py --json (anchors and geometry)
        --pixels  px_*.json        # bench/native_pixels.py --baselines ... --json
        [--auto   auto.jsonl]      # plotkiln batch --route auto --report (what auto did)
        --md out.md --json out.json

A tag T is approved when all of these hold, given the set A of tags already
approved (the phase-2 base, with no tags, always is):

* No mismatch: every figure that carries T was compared by native_diff
  and has zero anchor and geometry differences against plotly.js, and
  none failed on the native route. A carrier that was not compared fails
  the tag (phase-3 review: it used to pass). A native error in any input
  (batch report, native_diff, native_pixels) counts; one whose tags are
  unknown fails every tag.
* Evidence: the figures that carry T, whose other tags are all in A, and
  that have a reference picture (plotly.js's baselines for the mocks,
  Kaleido for the proxy and realistic corpora and the evidence set). A
  route whose picture could not be compared with it (size mismatch,
  missing, error) counts as outside both limits, so a bad native picture
  cannot drop out of the evidence. The native test fixtures never count:
  they were written for the gate; nor do figures from outside the known
  corpora. Carriers without a reference picture are counted per tag.
* Twin rule (phase 4, D6 (b)): a proxy figure `tmpl_X` is plotly.js mock
  `X` with plotly.py's template set (bench/corpus/make_proxy.py), so the
  two are one source, and that source belongs to the mocks. `px_` proxy
  figures and realistic figures are sources of their own. Evidence is
  counted in sources ("twin-free").
* Evidence set (phase 4, D6 (c), bench/corpus/evidence/): its figures
  count, but at most MAX_FROM_SET of them, and the set is never a corpus.
* At least 10 evidence sources (twin-free sources from the mocks, proxy
  and realistic corpora, plus at most MAX_FROM_SET evidence-set figures),
  with the twin-free sources from at least two of those three corpora.
* Native's share within 0.1% of the reference, and within 1%, is each at
  least the fallback's (pixelmatch at threshold 0.4, counted k/n).

Approving a tag can make other figures count as evidence, so the rule is
applied again until nothing changes (at most MAX_ROUNDS rounds; a rule
that does not settle is an error). Tags that move text (`rich_text`,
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
MAX_ROUNDS = 20
CORPORA = ("mocks", "proxy", "realistic")  # the corpora the two-corpus rule counts
EVIDENCE_SET = "evidence"  # phase 4, D6 (c): counts, capped, never a corpus
EVIDENCE_CORPORA = CORPORA + (EVIDENCE_SET,)
MAX_FROM_SET = 4
NO_REF = float("inf")
EVIDENCE_MANIFEST = os.path.join(ROOT, "bench", "corpus", "evidence.json")


def corpus_of(path):
    p = path.replace(os.sep, "/")
    if "/tests/figures/native/" in p or p.startswith("crates/plotkiln/tests/figures/native/"):
        return "fixtures"
    if "bench/corpus/realistic/" in p:
        return "realistic"
    if "bench/corpus/proxy/" in p:
        return "proxy"
    if "bench/corpus/evidence/" in p:
        return EVIDENCE_SET
    # native_pixels.py names a figure outside the repo by its last two parts
    if "/test/image/mocks/" in p or p.startswith("mocks/"):
        return "mocks"
    return "other"


def key(path):
    """A figure's identity across scripts: corpus and file name."""
    return corpus_of(path), os.path.splitext(os.path.basename(path))[0]


def source_of(corpus, name):
    """The independent source a figure stands for (twin rule, phase 4 D6 (b)):
    proxy `tmpl_X` is mock `X` (make_proxy.py writes `tmpl_<mock stem>`), so
    both map to ("mocks", X); every other figure is its own source."""
    if corpus == "proxy" and name.startswith("tmpl_"):
        return ("mocks", name[len("tmpl_"):])
    return (corpus, name)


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
    """Batch report lines -> {key: line} (later files win)."""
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
    """A route's diff ratio against the reference picture: None without a
    reference, infinity when that route's picture could not be compared
    (size mismatch, missing, error)."""
    if not px or "baseline" not in px:
        return None
    v = px["baseline"].get(route, {})
    return v.get("diff_ratio") if v.get("status") in ("match", "diff") else NO_REF


def decide(figs, untagged_errors, use_set=True, planned=()):
    """Applies the rule until it settles. Returns (approved, rows).

    use_set=False leaves the evidence set out of the evidence (its carriers
    must still be compared and clean). `planned` adds rows for tags that no
    figure carries natively yet."""
    tags = sorted({t for f in figs.values() for t in f["tags"]} | set(planned))
    approved = set()
    for _ in range(MAX_ROUNDS):
        rows = {}
        for t in tags:
            carriers = [f for f in figs.values() if t in f["tags"]]
            compared = [f for f in carriers if f["compared"]]
            not_compared = [f for f in carriers if not f["compared"] and not f["native_error"]]
            bad = [f for f in compared if f["mismatch"]]
            errors = [f for f in carriers if f["native_error"]]
            pool = EVIDENCE_CORPORA if use_set else CORPORA
            real = [f for f in carriers if f["corpus"] in pool]
            evidence = [f for f in real
                        if set(f["tags"]) - {t} <= approved
                        and f["ref_fallback"] is not None and not f["native_error"]]
            sources = {source_of(f["corpus"], f["name"]) for f in evidence if f["corpus"] in CORPORA}
            from_set = sum(1 for f in evidence if f["corpus"] == EVIDENCE_SET)
            set_counted = min(from_set, MAX_FROM_SET)
            counted = len(sources) + set_counted
            # a source's corpus: a tmpl_ twin belongs to the mocks
            corpora = collections.Counter(c for c, _ in sources)
            share = lambda route, lim: sum(1 for f in evidence if f["ref_" + route] <= lim)
            row = {
                "tag": t,
                "carriers": len(carriers),
                "carriers_by_corpus": dict(collections.Counter(f["corpus"] for f in carriers)),
                "compared": len(compared),
                "mismatches": [f["name"] for f in bad],
                "native_errors": [f["name"] for f in errors],
                "not_compared": [f["name"] for f in not_compared],
                "without_reference": sum(1 for f in real if f["ref_fallback"] is None),
                "evidence": len(evidence),
                "evidence_by_corpus": dict(collections.Counter(f["corpus"] for f in evidence)),
                "twin_free": len(sources),
                "sources_by_corpus": dict(corpora),
                "evidence_set": from_set,
                "evidence_set_counted": set_counted,
                "counted": counted,
                "evidence_set_figures": sorted(f["name"] for f in evidence if f["corpus"] == EVIDENCE_SET),
                "native_0.1%": share("native", 0.001),
                "fallback_0.1%": share("fallback", 0.001),
                "native_1%": share("native", 0.01),
                "fallback_1%": share("fallback", 0.01),
            }
            why = []
            if not carriers:
                why.append("no figure carries it natively (the gate refuses it)")
            if bad or errors:
                why.append(f"{len(bad) + len(errors)} figure(s) differ or fail")
            if not_compared:
                why.append(f"{len(not_compared)} figure(s) not compared")
            if untagged_errors:
                why.append(f"{len(untagged_errors)} native error(s) with unknown tags")
            if counted < MIN_FIGURES:
                why.append(f"{counted} evidence sources ({len(sources)} twin-free, {set_counted} from the "
                           f"evidence set; needs {MIN_FIGURES})")
            if len(corpora) < MIN_CORPORA:
                why.append(f"{len(corpora)} corpus (needs {MIN_CORPORA}; the evidence set is not one)")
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
    raise SystemExit(f"approve.py: the rule did not settle in {MAX_ROUNDS} rounds")


def kaleido_summary(d):
    """native_diff's per-figure Kaleido block -> counts, or None without one."""
    k = (d or {}).get("kaleido") or {}
    if not k or "error" in k:
        return None
    return {"anchors": k.get("anchors", 0), "over_05": k.get("over_0_5", 0),
            "over_2": k.get("over_2", 0), "max": k.get("max_delta", 0)}


def read_manifest(path):
    """The evidence set's manifest: figure name -> intended tag, call."""
    if not path or not os.path.exists(path):
        return {}
    figs = json.load(open(path, encoding="utf-8"))["figures"]
    return {os.path.splitext(os.path.basename(p))[0]: e for p, e in figs.items()}


def outcome(r, d):
    """One figure's route outcome, for the evidence-set listing."""
    if r is None:
        return "not run"
    if r.get("ok") and r.get("route") == "native":
        cmp = (d or {}).get("outcome")
        clean = ("compared, no difference" if cmp == "compared" and not d.get("diffs")
                 else "compared, differs" if cmp == "compared" else f"native_diff: {cmp or 'not run'}")
        return f"native ({', '.join(r.get('features') or []) or 'base'}); {clean}"
    if r.get("error_kind") == "not_eligible":
        return f"refused: {r.get('route_reason')} ({r.get('route_detail')})"
    return f"error: {r.get('error_kind')}"


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--report", action="append", default=[], required=True)
    ap.add_argument("--diff", action="append", default=[])
    ap.add_argument("--pixels", action="append", default=[])
    ap.add_argument("--auto", action="append", default=[])
    ap.add_argument("--evidence-manifest", default=EVIDENCE_MANIFEST,
                    help="bench/corpus/evidence.json: the evidence set's intended tags")
    ap.add_argument("--md")
    ap.add_argument("--json")
    args = ap.parse_args()
    manifest = read_manifest(args.evidence_manifest)
    planned = sorted({e["tag"] for e in manifest.values()})

    report = read_report(args.report)
    diffs = read_diffs(args.diff)
    pixels = read_pixels(args.pixels)
    calls = call_types()
    figs = {}
    untagged_errors = []
    for k, r in report.items():
        d = diffs.get(k)
        px = pixels.get(k)
        native_ok = r.get("ok") and r.get("route") == "native"
        # a native failure that is not the gate saying no
        # (unsupported: neither route draws that trace type; the gate never ran)
        report_error = not r.get("ok") and r.get("error_kind") not in (None, "not_eligible", "unsupported")
        error = (report_error
                 or (d is not None and d.get("outcome") == "error")
                 or (px is not None and px.get("outcome") == "native_error"))
        if not native_ok and not report_error:
            continue
        if error and r.get("features") is None:
            untagged_errors.append(k[1])
            continue
        figs[k] = {
            "name": k[1],
            "corpus": k[0],
            "call": call_type(k, calls),
            "tags": r.get("features") or [],
            "diff": d,
            "compared": bool(d and d.get("outcome") == "compared"),
            "mismatch": bool(d and d.get("outcome") == "compared" and d.get("diffs")),
            "native_error": error,
            "ref_native": ratio(px, "native"),
            "ref_fallback": ratio(px, "fallback"),
            "kaleido": kaleido_summary(d),
        }
    approved, rows = decide(figs, untagged_errors, planned=planned)
    approved_wo, rows_wo = decide(figs, untagged_errors, use_set=False, planned=planned)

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
        tags = r.get("features") or []
        groups = [("corpus", k[0]), ("call", f"{k[0]}/{call_type(k, calls)}")]
        # past the gate: auto drew it natively, or held back an unapproved tag
        if r.get("route_reason") in ("auto_native", "auto_native_off"):
            groups += [("tag", t) for t in tags] or [("tag", "(base)")]
        for g in groups:
            all_figs[g]["auto_figures"] += 1
            all_figs[g]["auto_native"] += r.get("ok") and r.get("route") == "native"

    order = [t for t in rows]
    md = ["## `auto` approvals by tag (phase 4, D6)", "",
          f"Approved: {', '.join(sorted(approved)) or 'none'}. Without the evidence set: "
          f"{', '.join(sorted(approved_wo)) or 'none'}. Rule: `docs/plan/phase-03.md`, Decisions 1, with "
          "`docs/plan/phase-04.md` D6. Every carrier must be compared with no difference and no native error. "
          f"Evidence needs at least {MIN_FIGURES} sources with a reference picture, whose other tags are "
          "approved: twin-free sources (a proxy `tmpl_X` and mock `X` are one source, of the mocks) from at "
          f"least {MIN_CORPORA} of mocks, proxy and realistic, plus at most {MAX_FROM_SET} figures from the "
          "evidence set, which is never a corpus. Fixtures never count.", "",
          "| Tag | Carriers | Compared, mismatched or failed | No reference picture | Evidence figures (by corpus) "
          "| Twin-free sources (by corpus) | Evidence-set share | Within 0.1%: native / fallback "
          "| Within 1%: native / fallback | Decision | Without the set |",
          "|---|---|---|---|---|---|---|---|---|---|---|"]
    for t in order:
        r, w = rows[t], rows_wo[t]
        ev = ", ".join(f"{c} {n}" for c, n in sorted(r["evidence_by_corpus"].items())) or "none"
        src = ", ".join(f"{c} {n}" for c, n in sorted(r["sources_by_corpus"].items())) or "none"
        n = r["evidence"]
        dec = lambda x: "approved" if x["approved"] else "not yet: " + "; ".join(x["why_not"])
        md.append(
            f"| `{t}` | {r['carriers']} | {r['compared']}, {len(r['mismatches']) + len(r['native_errors'])} "
            f"| {r['without_reference']} | {n} ({ev}) | {r['twin_free']} ({src}) "
            f"| {r['evidence_set_counted']}/{r['counted']} ({r['evidence_set']} in the set) "
            f"| {r['native_0.1%']}/{n} / {r['fallback_0.1%']}/{n} "
            f"| {r['native_1%']}/{n} / {r['fallback_1%']}/{n} "
            f"| {dec(r)} | {'approved' if w['approved'] else 'not yet'} ({w['counted']} sources) |")
    md += ["", "Evidence-set share: evidence-set figures counted / sources counted (twin-free plus "
           f"evidence set, the set capped at {MAX_FROM_SET}). \"Without the set\" is the same rule with "
           "the evidence set left out of the evidence.", ""]
    if manifest:
        md += ["### Evidence set, every figure", "",
               "Each figure is a carrier of its intended tag (`bench/corpus/evidence/README.md`); "
               "none is dropped. \"Counted\" means it counted as evidence for that tag.", "",
               "| Figure | Intended tag | Route outcome | Counted |", "|---|---|---|---|"]
        for name in sorted(manifest, key=lambda x: (manifest[x]["tag"], x)):
            tag = manifest[name]["tag"]
            k = (EVIDENCE_SET, name)
            counted = name in rows.get(tag, {}).get("evidence_set_figures", [])
            md.append(f"| {name} | `{tag}` | {outcome(report.get(k), diffs.get(k))} | {'yes' if counted else 'no'} |")
        missing = [x for x in manifest if (EVIDENCE_SET, x) not in report]
        if missing:
            md += ["", f"Not in any batch report (each fails nothing but is listed): {', '.join(sorted(missing))}."]
    md.append("")
    if untagged_errors:
        md += [f"Native errors with unknown tags (these fail every tag): {', '.join(untagged_errors)}.", ""]
    text_rows = [rows[t] for t in TEXT_TAGS if t in rows and "chrome_text" in rows[t]]
    if text_rows:
        md += ["Text against Chrome (Kaleido SVG, every corpus with Kaleido references), for tags that move text:", "",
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
    out = {"approved": sorted(approved), "tags": rows, "untagged_native_errors": untagged_errors,
           "approved_without_evidence_set": sorted(approved_wo), "tags_without_evidence_set": rows_wo,
           "evidence_set": {n: {"tag": e["tag"], "outcome": outcome(report.get((EVIDENCE_SET, n)),
                                                                     diffs.get((EVIDENCE_SET, n)))}
                            for n, e in sorted(manifest.items())},
           "groups": {f"{k}:{n}": dict(c) for (k, n), c in all_figs.items()}}
    if args.json:
        json.dump(out, open(args.json, "w", encoding="utf-8"), indent=1, sort_keys=True)


if __name__ == "__main__":
    main()
