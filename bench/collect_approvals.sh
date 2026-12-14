#!/bin/sh
# Rebuilds the inputs of bench/approve.py and runs it (phase 3, D11; phase
# 4, D6 added the proxy references, the evidence set and the output
# directory).
#
#     cargo build --release -p plotkiln-cli
#     PLOTLY_JS=/path/to/plotly.js bench/collect_approvals.sh <work dir> [<out dir>]
#
# PLOTLY_JS is a plotly.js checkout (its test/image/mocks and
# test/image/baselines; see docs/BENCHMARKS.md for the commit). The work dir
# gets the batch reports, native_diff and native_pixels results (not
# committed); approvals.md and approvals.json are written to <out dir>
# (default bench/results/phase4; phase 3's are in bench/results/phase3 and
# were made by the phase-3 rule). PLOTKILN_BIN names the binary (default
# target/release/plotkiln); it is copied into the work dir first, so a
# rebuild during the run does not mix two builds.
#
# Kaleido references, made beforehand (commands in each corpus README):
# bench/corpus/realistic_refs, bench/corpus/proxy_refs and
# bench/corpus/evidence_refs. Took about 9 minutes on 4 CPUs on 2026-12-14, most of it
# the fallback renders of the mocks.
set -eu
: "${PLOTLY_JS:?set PLOTLY_JS to a plotly.js checkout}"
[ $# -ge 1 ] && [ $# -le 2 ] || { echo "usage: $0 <work dir> [<out dir>]" >&2; exit 2; }
ROOT=$(cd "$(dirname "$0")/.." && pwd)
W=$(mkdir -p "$1" && cd "$1" && pwd)
OUT=$(mkdir -p "${2:-$ROOT/bench/results/phase4}" && cd "${2:-$ROOT/bench/results/phase4}" && pwd)
cp "${PLOTKILN_BIN:-$ROOT/target/release/plotkiln}" "$W/plotkiln"
B="$W/plotkiln"
MOCKS="$PLOTLY_JS/test/image/mocks"
cd "$ROOT"
for c in proxy realistic evidence; do
    [ -d "bench/corpus/${c}_refs" ] || { echo "missing bench/corpus/${c}_refs (see bench/corpus/$c/README.md)" >&2; exit 2; }
done

ls "$MOCKS"/*.json > "$W/mocks.lst"
ls "$ROOT"/crates/plotkiln/tests/figures/native/*.json > "$W/fixtures.lst"
for c in proxy realistic evidence; do
    sed "s|^|$ROOT/|" "bench/corpus/$c.txt" > "$W/$c.lst"
done

# what the gate accepts and which tags each figure carries; what auto did
for c in mocks fixtures proxy realistic evidence; do
    "$B" batch --list "$W/$c.lst" --no-write --route native --report "$W/native_$c.jsonl" >/dev/null 2>&1 || true
done
for c in mocks proxy realistic evidence; do
    "$B" batch --list "$W/$c.lst" --no-write --route auto --report "$W/auto_$c.jsonl" >/dev/null 2>&1 || true
done

# anchors and geometry against plotly.js
python3 bench/native_diff.py --binary "$B" crates/plotkiln/tests/figures/native --md "$W/nd_fixtures.md" --json "$W/nd_fixtures.json"
python3 bench/native_diff.py --binary "$B" "$MOCKS" --md "$W/nd_mocks.md" --json "$W/nd_mocks.json"
for c in proxy realistic evidence; do
    python3 bench/native_diff.py --binary "$B" --list "bench/corpus/$c.txt" --kaleido "bench/corpus/${c}_refs" \
        --md "$W/nd_$c.md" --json "$W/nd_$c.json"
done

# pixels of both routes against the reference pictures
python3 bench/native_pixels.py --binary "$B" "$MOCKS" --threshold 0 --baselines "$PLOTLY_JS/test/image/baselines" \
    --md "$W/px_mocks.md" --json "$W/px_mocks.json"
for c in proxy realistic evidence; do
    python3 bench/native_pixels.py --binary "$B" --list "bench/corpus/$c.txt" --threshold 0 \
        --baselines "bench/corpus/${c}_refs" --md "$W/px_$c.md" --json "$W/px_$c.json"
done

set --
for c in mocks fixtures proxy realistic evidence; do set -- "$@" --report "$W/native_$c.jsonl" --diff "$W/nd_$c.json"; done
for c in mocks proxy realistic evidence; do set -- "$@" --pixels "$W/px_$c.json" --auto "$W/auto_$c.jsonl"; done
python3 bench/approve.py "$@" --md "$OUT/approvals.md" --json "$OUT/approvals.json"
