#!/usr/bin/env python3
"""Decides which native feature tags `auto` may use (phase 3, D11; phase 4, D6).

Applies the rule in `docs/plan/phase-03.md` ("Decisions", item 1), with the
phase-4 additions in `docs/plan/phase-04.md` (D6, Decisions 1) and the
phase-4 build review's fixes (B1, B3 to B7, B9, B11, B14), to measurements
that the other bench scripts already wrote:

    python3 bench/approve.py \\
        --report  native.jsonl     # plotkiln batch --route native --report (tags per figure)
        --diff    nd_*.json        # bench/native_diff.py --json (anchors and geometry)
        --pixels  px_*.json        # bench/native_pixels.py --baselines ... --json
        [--auto   auto.jsonl]      # plotkiln batch --route auto --report (what auto did)
        [--info   info.json]       # plotkiln info: its auto_native_tags against the result
        --md out.md --json out.json

A set S of tags is approved when every tag T in S passes, counting as
evidence the figures whose other tags are all in S (the phase-2 base, with
no tags, always passes). The approved set is the largest such S, so tags
that always come together (`colorscale` and `colorbar`) can pass as a group
(review B1); a tag that passes only with others is shown as approved jointly.
T passes when all of these hold:

* No mismatch: every figure that carries T was compared by native_diff
  and has zero anchor and geometry differences against plotly.js, and
  none failed on the native route. A carrier that was not compared fails
  the tag. A native error in any input (batch report, native_diff,
  native_pixels) counts; its tags come from the native report, else from
  the `auto` report of the same figure (B7); one whose tags are still
  unknown fails every tag.
* Evidence: the figures that carry T, whose other tags are all in S, and
  whose fallback picture was compared with a reference picture (match or
  diff; plotly.js's baselines for the mocks, Kaleido for the proxy and
  realistic corpora and the evidence set). A figure whose fallback picture
  could not be compared (size mismatch, missing, error) is no evidence (B5).
  The native test fixtures never count: they were written for the gate; nor
  do figures from outside the known corpora. Carriers without a reference
  picture are counted per tag.
* Twin rule (phase 4, D6 (b)): a proxy figure `tmpl_X` is plotly.js mock
  `X` with plotly.py's template set (bench/corpus/make_proxy.py), so the
  two are one source, and that source belongs to the mocks. `px_` proxy
  figures and realistic figures are sources of their own. Evidence is
  counted in sources ("twin-free").
* Evidence set (phase 4, D6 (c), bench/corpus/evidence/): its figures
  count, but at most MAX_FROM_SET of them, and the set is never a corpus.
  Each set file is hashed against bench/corpus/evidence.json and the list
  bench/corpus/evidence.txt must equal the manifest (B9); a set figure that
  is missing, changed, unlisted or in no batch report is a carrier of its
  intended tag that was not compared.
* At least 10 evidence sources (twin-free sources from the mocks, proxy
  and realistic corpora, plus at most MAX_FROM_SET evidence-set figures),
  with the twin-free sources from at least two of those three corpora.
* Pixels, per figure (B4): on every carrier whose fallback picture was
  compared with the reference, the native picture is comparable too and is
  within 0.1% (and within 1%) of the reference whenever the fallback's is
  (pixelmatch at threshold 0.4). This does not depend on S. The shares
  within 0.1% and 1% over those carriers are reported.

Reported, not gating: a twin- and duplicate-free count (figures whose
`data` is identical joined as well, B6), carriers and evidence per trace
type (B3), and, for tags that move text (`rich_text`, `legend_position`),
native-against-Chrome text deltas.

Standard library only. Counts are written as k/n.
"""

import argparse
import collections
import hashlib
import json
import os
import re

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TEXT_TAGS = ("rich_text", "legend_position")
MIN_FIGURES = 10
MIN_CORPORA = 2
CORPORA = ("mocks", "proxy", "realistic")  # the corpora the two-corpus rule counts
EVIDENCE_SET = "evidence"  # phase 4, D6 (c): counts, capped, never a corpus
EVIDENCE_CORPORA = CORPORA + (EVIDENCE_SET,)
MAX_FROM_SET = 4
NO_REF = float("inf")
EVIDENCE_MANIFEST = os.path.join(ROOT, "bench", "corpus", "evidence.json")
EVIDENCE_LIST = os.path.join(ROOT, "bench", "corpus", "evidence.txt")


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


def usable(v):
    """A route's ratio that came from a real comparison (match or diff)."""
    return v is not None and v != NO_REF


def pixel_worse(f):
    """Per figure (phase-4 review B4): with a usable fallback comparison, the
    native picture must be within 0.1% (and within 1%) of the reference
    whenever the fallback's is, and must itself be comparable."""
    fb, nv = f.get("ref_fallback"), f.get("ref_native")
    if not usable(fb):
        return False
    if not usable(nv):
        return True
    return (fb <= 0.001 < nv) or (fb <= 0.01 < nv)


def dup_free(evidence):
    """Twin- and duplicate-free count (phase-4 review B6, report only): evidence
    figures joined when they are one source (twin rule) or their `data` is
    identical; classes with a corpus figure count, classes of evidence-set
    figures alone count up to MAX_FROM_SET."""
    parent = {}

    def find(x):
        parent.setdefault(x, x)
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x

    for f in evidence:
        me = ("fig", f["corpus"], f["name"])
        links = []
        if f["corpus"] in CORPORA:
            links.append(("src",) + source_of(f["corpus"], f["name"]))
        if f.get("data_hash"):
            links.append(("data", f["data_hash"]))
        for link in links:
            parent[find(link)] = find(me)
    classes = collections.defaultdict(set)
    for f in evidence:
        classes[find(("fig", f["corpus"], f["name"]))].add(f["corpus"])
    real = sum(1 for cs in classes.values() if cs & set(CORPORA))
    only_set = sum(1 for cs in classes.values() if not cs & set(CORPORA))
    return real + min(only_set, MAX_FROM_SET)


def evaluate(figs, t, allowed, untagged_errors, use_set=True):
    """One tag's row, counting as evidence the figures whose other tags are all
    in `allowed`. Everything but the evidence count is independent of
    `allowed`, so the count only grows with it (the rule is monotone)."""
    carriers = [f for f in figs.values() if t in f["tags"]]
    compared = [f for f in carriers if f["compared"]]
    not_compared = [f for f in carriers if not f["compared"] and not f["native_error"]]
    bad = [f for f in compared if f["mismatch"]]
    errors = [f for f in carriers if f["native_error"]]
    pool = EVIDENCE_CORPORA if use_set else CORPORA
    real = [f for f in carriers if f["corpus"] in pool and not f.get("excluded")]
    # B5: a figure counts only when the fallback's picture was compared with
    # the reference (match or diff); a size mismatch, missing or failed
    # comparison on both routes is no evidence
    evidence = [f for f in real
                if set(f["tags"]) - {t} <= allowed
                and usable(f["ref_fallback"]) and not f["native_error"]]
    sources = {source_of(f["corpus"], f["name"]) for f in evidence if f["corpus"] in CORPORA}
    from_set = sum(1 for f in evidence if f["corpus"] == EVIDENCE_SET)
    set_counted = min(from_set, MAX_FROM_SET)
    counted = len(sources) + set_counted
    corpora = collections.Counter(c for c, _ in sources)
    # B4: pixels checked per figure over every carrier with a usable fallback
    # comparison, whatever its other tags
    scored = [f for f in carriers if usable(f.get("ref_fallback"))]
    worse = [f for f in scored if pixel_worse(f)]
    share = lambda route, lim: sum(1 for f in scored if usable(f["ref_" + route]) and f["ref_" + route] <= lim)
    by_trace = lambda fs: dict(collections.Counter(tt for f in fs for tt in (f.get("trace_types") or ["?"])))
    row = {
        "tag": t,
        "carriers": len(carriers),
        "carriers_by_corpus": dict(collections.Counter(f["corpus"] for f in carriers)),
        "carriers_by_trace": by_trace(carriers),
        "compared": len(compared),
        "mismatches": [f["name"] for f in bad],
        "native_errors": [f["name"] for f in errors],
        "not_compared": [f["name"] for f in not_compared],
        "without_reference": sum(1 for f in real if f["ref_fallback"] is None),
        "reference_not_comparable": sum(1 for f in real if f["ref_fallback"] == NO_REF),
        "evidence": len(evidence),
        "evidence_by_corpus": dict(collections.Counter(f["corpus"] for f in evidence)),
        "evidence_by_trace": by_trace(evidence),
        "twin_free": len(sources),
        "sources_by_corpus": dict(corpora),
        "evidence_set": from_set,
        "evidence_set_counted": set_counted,
        "counted": counted,
        "dup_free": dup_free(evidence),
        "evidence_set_figures": sorted(f["name"] for f in evidence if f["corpus"] == EVIDENCE_SET),
        "pixel_scored": len(scored),
        "pixel_worse": sorted(f["name"] for f in worse),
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
    if worse:
        why.append(f"{len(worse)} figure(s) further from the reference than the fallback "
                   "(0.1% or 1% limit, or native picture not comparable)")
    if t in TEXT_TAGS:
        ka = [f["kaleido"] for f in carriers if f.get("kaleido")]
        row["chrome_text"] = {
            "figures": len(ka),
            "anchors": sum(k.get("anchors", 0) for k in ka),
            "over_0.5px": sum(k.get("over_05", 0) for k in ka),
            "over_2px": sum(k.get("over_2", 0) for k in ka),
            "largest_px": max((k.get("max", 0) for k in ka), default=0),
        }
    row["passes"] = not why
    row["why_not"] = why
    return row


def decide(figs, untagged_errors, use_set=True, planned=()):
    """Applies the rule. Returns (approved, rows).

    Phase-4 review B1: tags are approved as a group. A set S of tags passes
    when every tag in S passes, counting as evidence the figures whose other
    tags are in S; the approved set is the largest such S (found by starting
    from every tag and dropping the tags that fail until none does). Every
    other part of a tag's rule (every carrier compared and clean, pixels per
    figure) does not depend on S, and the evidence count only grows with S,
    so the largest passing set is unique, holds every tag that would pass
    one round at a time, and the search ends in at most one round per tag.
    A tag approved only together with others is marked `joint_with`.

    use_set=False leaves the evidence set out of the evidence (its carriers
    must still be compared and clean). `planned` adds rows for tags that no
    figure carries natively yet."""
    tags = sorted({t for f in figs.values() for t in f["tags"]} | set(planned))
    approved = set(tags)
    for _ in range(len(tags) + 2):
        rows = {t: evaluate(figs, t, approved, untagged_errors, use_set) for t in tags}
        now = {t for t in approved if rows[t]["passes"]}
        if now == approved:
            break
        approved = now
    else:  # cannot happen: each round drops at least one tag
        raise SystemExit("approve.py: the rule did not settle")
    # the same rule one tag at a time (phase 3's rounds): what passes alone
    alone = set()
    for _ in range(len(tags) + 2):
        now = {t for t in tags if evaluate(figs, t, alone, untagged_errors, use_set)["passes"]}
        if now == alone:
            break
        alone = now
    # tags approved only jointly, grouped by the figures their evidence shares
    joint = approved - alone
    group = {t: {t} for t in joint}
    for t in joint:
        for f in figs.values():
            if t in f["tags"] and usable(f["ref_fallback"]):
                for u in set(f["tags"]) & joint:
                    if group[u] is not group[t]:
                        merged = group[t] | group[u]
                        for v in merged:
                            group[v] = merged
    for t, r in rows.items():
        r["approved"] = t in approved
        r["joint_with"] = sorted(group[t] - {t}) if t in joint else []
    return approved, rows


def kaleido_summary(d):
    """native_diff's per-figure Kaleido block -> counts, or None without one."""
    k = (d or {}).get("kaleido") or {}
    if not k or "error" in k:
        return None
    return {"anchors": k.get("anchors", 0), "over_05": k.get("over_0_5", 0),
            "over_2": k.get("over_2", 0), "max": k.get("max_delta", 0)}


def read_manifest(path):
    """The evidence set's manifest: figure name -> entry (intended tag, call,
    sha256, and its repository path as `path`)."""
    if not path or not os.path.exists(path):
        return {}
    with open(path, encoding="utf-8") as fh:
        figs = json.load(fh)["figures"]
    return {os.path.splitext(os.path.basename(p))[0]: dict(e, path=p) for p, e in figs.items()}


def _sha256(path):
    with open(path, "rb") as fh:
        return hashlib.sha256(fh.read()).hexdigest()


def check_evidence_set(manifest, list_path, root=ROOT):
    """Review B9: every manifest figure is on disk with its committed sha256
    and the list equals the manifest. Returns ({name: problem} for manifest
    figures, [names listed but not in the manifest])."""
    problems = {}
    listed = []
    if list_path and os.path.exists(list_path):
        with open(list_path, encoding="utf-8") as fh:
            listed = [os.path.splitext(os.path.basename(x.strip()))[0] for x in fh if x.strip()]
    for name, e in manifest.items():
        disk = os.path.join(root, e["path"])
        if not os.path.exists(disk):
            problems[name] = "file missing"
        elif _sha256(disk) != e.get("sha256"):
            problems[name] = "file differs from bench/corpus/evidence.json"
        elif name not in listed:
            problems[name] = "not in bench/corpus/evidence.txt"
    return problems, sorted(set(listed) - set(manifest))


def data_hash(path):
    """sha256 of a figure's `data` in canonical JSON, or None when unreadable."""
    try:
        with open(path, encoding="utf-8") as fh:
            d = json.load(fh)
    except (OSError, ValueError):
        return None
    data = d.get("data") if isinstance(d, dict) else None
    return hashlib.sha256(json.dumps(data, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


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


def collect(report, diffs, pixels, auto, calls, hashes=True):
    """Report, native_diff and native_pixels results -> ({key: figure}, [untagged native errors])."""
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
        tags = r.get("features")
        if tags is None and error:
            # B7: the native route drops the tags of a figure it gave up on
            # after the gate; `auto` keeps them
            tags = (auto.get(k) or {}).get("features")
        if error and tags is None:
            untagged_errors.append(k[1])
            continue
        figs[k] = {
            "name": k[1],
            "corpus": k[0],
            "call": call_type(k, calls),
            "tags": tags or [],
            "trace_types": r.get("trace_types") or [],
            "diff": d,
            "compared": bool(d and d.get("outcome") == "compared"),
            "mismatch": bool(d and d.get("outcome") == "compared" and d.get("diffs")),
            "native_error": error,
            "ref_native": ratio(px, "native"),
            "ref_fallback": ratio(px, "fallback"),
            "kaleido": kaleido_summary(d),
            "data_hash": data_hash(r["input"]) if hashes and k[0] in EVIDENCE_CORPORA else None,
        }
    return figs, untagged_errors


def mark_set_problems(figs, manifest, problems, unlisted):
    """B9: a set figure with a problem is a not-compared carrier of its
    intended tag and no evidence; an unlisted one is no evidence."""
    for name, why in problems.items():
        k = (EVIDENCE_SET, name)
        f = figs.get(k) or {
            "name": name, "corpus": EVIDENCE_SET, "call": EVIDENCE_SET, "tags": [], "trace_types": [],
            "diff": None, "native_error": False, "ref_native": None, "ref_fallback": None,
            "kaleido": None, "data_hash": None}
        f.update(compared=False, mismatch=False, excluded=True, set_problem=why)
        if manifest[name]["tag"] not in f["tags"]:
            f["tags"] = sorted(f["tags"] + [manifest[name]["tag"]])
        figs[k] = f
    for name in unlisted:
        if (EVIDENCE_SET, name) in figs:
            figs[(EVIDENCE_SET, name)].update(excluded=True, set_problem="not in bench/corpus/evidence.json")


def info_check(path, approved):
    """B14: `plotkiln info`'s auto_native_tags against the approved set, one line."""
    if not path:
        return None
    try:
        with open(path, encoding="utf-8") as fh:
            info = json.load(fh)
    except (OSError, ValueError) as e:
        return f"`plotkiln info` could not be read ({e}); auto_native_tags not checked."
    have = set(info.get("auto_native_tags") or [])
    if have == set(approved):
        return "`plotkiln info` auto_native_tags equals the approved set."
    return ("`plotkiln info` auto_native_tags differs from the approved set (updated by hand in D12; not a "
            f"failure): approved but not in the binary: {', '.join(sorted(set(approved) - have)) or 'none'}; "
            f"in the binary but not approved: {', '.join(sorted(have - set(approved))) or 'none'}.")


def decision(r):
    if r["approved"]:
        return "approved" + (f" jointly with {', '.join(r['joint_with'])}" if r["joint_with"] else "")
    return "not yet: " + "; ".join(r["why_not"])


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--report", action="append", default=[], required=True)
    ap.add_argument("--diff", action="append", default=[])
    ap.add_argument("--pixels", action="append", default=[])
    ap.add_argument("--auto", action="append", default=[])
    ap.add_argument("--info", help="`plotkiln info` output (JSON), to check its auto_native_tags")
    ap.add_argument("--evidence-manifest", default=EVIDENCE_MANIFEST,
                    help="bench/corpus/evidence.json: the evidence set's intended tags and hashes")
    ap.add_argument("--evidence-list", default=EVIDENCE_LIST,
                    help="bench/corpus/evidence.txt: must name exactly the manifest's figures")
    ap.add_argument("--md")
    ap.add_argument("--json")
    args = ap.parse_args()
    manifest = read_manifest(args.evidence_manifest)
    planned = sorted({e["tag"] for e in manifest.values()})

    report = read_report(args.report)
    diffs = read_diffs(args.diff)
    pixels = read_pixels(args.pixels)
    auto = read_report(args.auto) if args.auto else {}
    calls = call_types()
    figs, untagged_errors = collect(report, diffs, pixels, auto, calls)
    problems, unlisted = check_evidence_set(manifest, args.evidence_list)
    for name in manifest:
        if name not in problems and (EVIDENCE_SET, name) not in report:
            problems[name] = "in no batch report"
    mark_set_problems(figs, manifest, problems, unlisted)
    approved, rows = decide(figs, untagged_errors, planned=planned)
    approved_wo, rows_wo = decide(figs, untagged_errors, use_set=False, planned=planned)
    info_line = info_check(args.info, approved)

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
    for k, r in auto.items():
        tags = r.get("features")
        groups = [("corpus", k[0]), ("call", f"{k[0]}/{call_type(k, calls)}")]
        # B11: every line past the gate has tags (auto_native, auto_native_off,
        # native_bailed, native_deadline, a late gate refusal)
        if tags is not None:
            groups += [("tag", t) for t in tags] or [("tag", "(base)")]
        for g in groups:
            all_figs[g]["auto_figures"] += 1
            all_figs[g]["auto_native"] += bool(r.get("ok") and r.get("route") == "native")

    order = list(rows)
    joint = sorted(t for t in approved if rows[t]["joint_with"])
    md = ["## `auto` approvals by tag (phase 4, D6)", "",
          f"Approved: {', '.join(sorted(approved)) or 'none'}"
          + (f" ({', '.join(joint)} only jointly)" if joint else "")
          + f". Without the evidence set: {', '.join(sorted(approved_wo)) or 'none'}. Rule: "
          "`docs/plan/phase-03.md`, Decisions 1, with `docs/plan/phase-04.md` D6 and the phase-4 build review "
          "(`bench/approve.py`). Every carrier must be compared with no difference and no native error, and no "
          "carrier's native picture may be further from the reference than the fallback's (0.1% and 1% limits, "
          f"per figure). Evidence needs at least {MIN_FIGURES} sources whose fallback picture was compared with "
          "a reference picture and whose other tags are approved: twin-free sources (a proxy `tmpl_X` and mock "
          f"`X` are one source, of the mocks) from at least {MIN_CORPORA} of mocks, proxy and realistic, plus at "
          f"most {MAX_FROM_SET} figures from the evidence set, which is never a corpus. Tags that come together "
          "are approved as a group: a group passes when each of its tags passes counting the figures whose "
          "other tags are approved or in the group. Fixtures never count.", ""]
    if info_line:
        md += [info_line, ""]
    md += ["| Tag | Carriers | Compared, mismatched or failed | No reference / not comparable "
           "| Evidence figures (by corpus) | Twin-free sources (by corpus) | Twin- and duplicate-free (report only) "
           "| Evidence-set share | Within 0.1%: native / fallback | Within 1%: native / fallback | Decision "
           "| Without the set |",
           "|---|---|---|---|---|---|---|---|---|---|---|---|"]
    for t in order:
        r, w = rows[t], rows_wo[t]
        ev = ", ".join(f"{c} {n}" for c, n in sorted(r["evidence_by_corpus"].items())) or "none"
        src = ", ".join(f"{c} {n}" for c, n in sorted(r["sources_by_corpus"].items())) or "none"
        n = r["evidence"]
        p = r["pixel_scored"]
        md.append(
            f"| `{t}` | {r['carriers']} | {r['compared']}, {len(r['mismatches']) + len(r['native_errors'])} "
            f"| {r['without_reference']} / {r['reference_not_comparable']} | {n} ({ev}) | {r['twin_free']} ({src}) "
            f"| {r['dup_free']} "
            f"| {r['evidence_set_counted']}/{r['counted']} ({r['evidence_set']} in the set) "
            f"| {r['native_0.1%']}/{p} / {r['fallback_0.1%']}/{p} "
            f"| {r['native_1%']}/{p} / {r['fallback_1%']}/{p} "
            f"| {decision(r)} | {'approved' if w['approved'] else 'not yet'} ({w['counted']} sources) |")
    md += ["", "Evidence-set share: evidence-set figures counted / sources counted (twin-free plus "
           f"evidence set, the set capped at {MAX_FROM_SET}). \"Without the set\" is the same rule with "
           "the evidence set left out of the evidence. The pixel columns count every carrier whose fallback "
           "picture was compared with its reference, whatever its other tags. \"Twin- and duplicate-free\" "
           f"is the sources counted (twin-free plus at most {MAX_FROM_SET} evidence-set figures) with figures whose `data` "
           "is identical also joined (an evidence-set figure and a corpus figure, or two mocks); it is "
           "reported and does not gate (decision recorded in the phase-4 build review, B6).", ""]
    worse = {t: r["pixel_worse"] for t, r in rows.items() if r["pixel_worse"]}
    if worse:
        md += ["Native further from the reference than the fallback: "
               + "; ".join(f"`{t}`: {', '.join(v)}" for t, v in sorted(worse.items())) + ".", ""]
    # B3: which trace types each tag's evidence covers
    types = sorted({tt for r in rows.values() for tt in r["carriers_by_trace"]})
    if types:
        md += ["### Carriers by trace type", "",
               "Each cell: carriers (of them, evidence). A figure with several trace types is in each column.", "",
               "| Tag | " + " | ".join(types) + " |", "|---|" + "---|" * len(types)]
        for t in order:
            r = rows[t]
            cells = [f"{r['carriers_by_trace'][x]} ({r['evidence_by_trace'].get(x, 0)})"
                     if x in r["carriers_by_trace"] else "" for x in types]
            md.append(f"| `{t}` | " + " | ".join(cells) + " |")
        md.append("")
    if manifest:
        md += ["### Evidence set, every figure", "",
               "Each figure is a carrier of its intended tag (`bench/corpus/evidence/README.md`); "
               "none is dropped. Each file is checked against its sha256 in `bench/corpus/evidence.json`. "
               "\"Counted\" means it counted as evidence for that tag.", "",
               "| Figure | Intended tag | Route outcome | Counted |", "|---|---|---|---|"]
        for name in sorted(manifest, key=lambda x: (manifest[x]["tag"], x)):
            tag = manifest[name]["tag"]
            k = (EVIDENCE_SET, name)
            counted = name in rows.get(tag, {}).get("evidence_set_figures", [])
            out = outcome(report.get(k), diffs.get(k))
            if name in problems:
                out = f"{problems[name]} (fails `{tag}`: not compared); {out}"
            md.append(f"| {name} | `{tag}` | {out} | {'yes' if counted else 'no'} |")
        if unlisted:
            md += ["", f"In bench/corpus/evidence.txt but not in the manifest (no evidence): {', '.join(unlisted)}."]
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
                 "each of their rows, and `(base)` is the phase-2 base, with no tags. The `auto` column counts "
                 "every `auto` line with tags (drawn natively, held back for an unapproved tag, or given up "
                 "after the gate).", ""]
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
    if info_line:
        print(info_line)
    out = {"approved": sorted(approved), "approved_jointly": joint, "tags": rows,
           "untagged_native_errors": untagged_errors,
           "approved_without_evidence_set": sorted(approved_wo), "tags_without_evidence_set": rows_wo,
           "evidence_set": {n: {"tag": e["tag"], "problem": problems.get(n),
                                "outcome": outcome(report.get((EVIDENCE_SET, n)), diffs.get((EVIDENCE_SET, n)))}
                            for n, e in sorted(manifest.items())},
           "evidence_set_unlisted": unlisted, "info_check": info_line,
           "groups": {f"{k}:{n}": dict(c) for (k, n), c in all_figs.items()}}
    if args.json:
        json.dump(out, open(args.json, "w", encoding="utf-8"), indent=1, sort_keys=True)


if __name__ == "__main__":
    main()
