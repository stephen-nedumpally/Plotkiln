#!/usr/bin/env python3
"""Checks the inputs of bench/collect_approvals.sh (phase-4 build review, B8
and B9). Standard library only.

    python3 bench/check_inputs.py reports --list figs.lst --report native.jsonl
        One report line per figure in the list, and none for a figure not in
        it. Exits 1 and lists the missing and extra figures otherwise.

    python3 bench/check_inputs.py refs bench/corpus/proxy_refs.json bench/corpus/proxy_refs
        Every reference picture named by the committed manifest is in the
        directory with the manifest's sha256 (PNG as written; SVG with
        plotly.js's random ids replaced, as bench/kaleido_worker.py hashes
        it). Exits 1 and lists the missing and changed files otherwise.
"""

import argparse
import hashlib
import json
import os
import re
import sys


def stable_svg(data):
    """bench/kaleido_worker.py's stable_svg (copied: that module imports
    kaleido): plotly.js's random plot and trace ids replaced by `uid<n>` in
    order of first appearance."""
    ids = []
    for pat in (rb'id="defs-([0-9a-f]{6})"', rb"\btrace([0-9a-f]{6})\b", rb"-cb([0-9a-f]{6,})\b"):
        for m in re.finditer(pat, data):
            if m.group(1) not in ids:
                ids.append(m.group(1))
    for i, uid in enumerate(ids):
        data = data.replace(uid, b"uid%03d" % i)
    return data


def reports(args):
    with open(args.list) as fh:
        want = [os.path.realpath(line.strip()) for line in fh if line.strip()]
    have = []
    if os.path.exists(args.report):
        with open(args.report) as fh:
            for line in fh:
                if line.strip():
                    try:
                        have.append(os.path.realpath(json.loads(line)["input"]))
                    except (ValueError, KeyError):
                        have.append("(unreadable line)")
    missing = sorted(set(want) - set(have))
    extra = sorted(set(have) - set(want))
    doubled = len(have) - len(set(have))
    if not missing and not extra and not doubled:
        return 0
    print(f"{args.report}: {len(have)} lines for {len(want)} figures in {args.list}", file=sys.stderr)
    for p in missing:
        print(f"  no report line: {p}", file=sys.stderr)
    for p in extra:
        print(f"  not in the list: {p}", file=sys.stderr)
    if doubled:
        print(f"  {doubled} figure(s) reported more than once", file=sys.stderr)
    return 1


def refs(args):
    with open(args.manifest) as fh:
        manifest = json.load(fh)
    bad = []
    checked = 0
    for path, entry in sorted(manifest["figures"].items()):
        name = os.path.splitext(os.path.basename(path))[0]
        for fmt in ("png", "svg"):
            want = entry.get(fmt)
            if not want:  # Kaleido failed on this figure; the manifest says so
                continue
            disk = os.path.join(args.dir, f"{name}.{fmt}")
            if not os.path.exists(disk):
                bad.append(f"missing {disk}")
                continue
            with open(disk, "rb") as fh:
                data = fh.read()
            if fmt == "svg":
                data = stable_svg(data)
            checked += 1
            if hashlib.sha256(data).hexdigest() != want:
                bad.append(f"differs from {args.manifest}: {disk}")
    if bad:
        print(f"{args.dir}: {len(bad)} of the references in {args.manifest} missing or changed "
              "(regenerate them with the command in the corpus README):", file=sys.stderr)
        for b in bad:
            print("  " + b, file=sys.stderr)
        return 1
    print(f"{args.dir}: {checked} references match {args.manifest}")
    return 0


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("reports")
    r.add_argument("--list", required=True)
    r.add_argument("--report", required=True)
    f = sub.add_parser("refs")
    f.add_argument("manifest")
    f.add_argument("dir")
    args = ap.parse_args()
    sys.exit(reports(args) if args.cmd == "reports" else refs(args))


if __name__ == "__main__":
    main()
