#!/usr/bin/env python3
"""Per-trace-type accuracy and speed for one benchmark run.

Usage: python3 bench/by_trace.py bench/results/<run>  (writes markdown to stdout)

Reads results.jsonl (pixel scores for both contenders) and plotkiln_warm.jsonl
(trace types and warm times). A figure with several trace types counts under
each of them. Used to choose which trace types go native first.
"""
import json, sys, statistics as st, collections as C
d = sys.argv[1]
pix = {}
for l in open(d + "/results.jsonl"):
    r = json.loads(l)
    p = r.get("pixels") or {}
    pix[(r["name"], r["contender"])] = p.get("diff_ratio")
types, ms = {}, {}
for l in open(d + "/plotkiln_warm.jsonl"):
    r = json.loads(l)
    n = r["input"].rsplit("/", 1)[1][:-5]
    types[n] = r["trace_types"]; ms[n] = r["ms_total"]
agg = C.defaultdict(lambda: {"n": 0, "pk01": 0, "ka01": 0, "pk1": 0, "ms": []})
for n, ts in types.items():
    if (n, "plotkiln") not in pix: continue
    for t in set(ts):
        a = agg[t]; a["n"] += 1; a["ms"].append(ms[n])
        pr = pix[(n, "plotkiln")]; kr = pix.get((n, "kaleido"))
        a["pk01"] += pr is not None and pr <= 0.001
        a["pk1"] += pr is not None and pr <= 0.01
        a["ka01"] += kr is not None and kr <= 0.001
print("| Trace type | Figures | Plotkiln within 0.1% | Kaleido within 0.1% | Plotkiln within 1% | Plotkiln warm median ms |")
print("|---|---|---|---|---|---|")
for t, a in sorted(agg.items(), key=lambda x: -x[1]["n"]):
    f = lambda k: f"{100*a[k]/a['n']:.0f}%"
    print(f"| {t} | {a['n']} | {f('pk01')} | {f('ka01')} | {f('pk1')} | {st.median(a['ms']):.0f} |")
# where plotkiln is much worse than kaleido
worse = sorted(((pix[(n,'plotkiln')] or 0) - (pix.get((n,'kaleido')) or 0), n) for n in types if (n,'plotkiln') in pix)
print("\nworst gaps vs kaleido:", [(n, round(g*100,2)) for g,n in worse[-12:]])
slow = sorted(ms.items(), key=lambda x: -x[1])[:10]
print("slowest:", [(n, round(v)) for n,v in slow])
