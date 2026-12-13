#!/bin/sh
# Rebuilds the inputs of bench/approve.py and runs it (phase 3, D11; kept
# after the phase-3 review so the approvals can be reproduced).
#
#     cargo build --release -p plotkiln-cli
#     PLOTLY_JS=/path/to/plotly.js bench/collect_approvals.sh <work dir>
#
# PLOTLY_JS is a plotly.js checkout (its test/image/mocks and
# test/image/baselines; see bench/README.md for the commit). The work dir
# gets the batch reports, native_diff and native_pixels results (about
# 3.3 MB, not committed); approvals.md and approvals.json are written to
# bench/results/phase3/. Takes about 25 minutes on 4 CPUs, most of it the
# fallback renders of the mocks.
set -eu
: "${PLOTLY_JS:?set PLOTLY_JS to a plotly.js checkout}"
[ $# -eq 1 ] || { echo "usage: $0 <work dir>" >&2; exit 2; }
ROOT=$(cd "$(dirname "$0")/.." && pwd)
W=$(mkdir -p "$1" && cd "$1" && pwd)
B="$ROOT/target/release/plotkiln"
MOCKS="$PLOTLY_JS/test/image/mocks"
cd "$ROOT"

ls "$MOCKS"/*.json > "$W/mocks.lst"
ls "$ROOT"/crates/plotkiln/tests/figures/native/*.json > "$W/fixtures.lst"
sed "s|^|$ROOT/|" bench/corpus/proxy.txt > "$W/proxy.lst"
sed "s|^|$ROOT/|" bench/corpus/realistic.txt > "$W/realistic.lst"

# what the gate accepts and which tags each figure carries; what auto did
for c in mocks fixtures proxy realistic; do
    "$B" batch --list "$W/$c.lst" --no-write --route native --report "$W/native_$c.jsonl" >/dev/null 2>&1 || true
done
for c in mocks proxy realistic; do
    "$B" batch --list "$W/$c.lst" --no-write --route auto --report "$W/auto_$c.jsonl" >/dev/null 2>&1 || true
done

# anchors and geometry against plotly.js
python3 bench/native_diff.py crates/plotkiln/tests/figures/native --md "$W/nd_fixtures.md" --json "$W/nd_fixtures.json"
python3 bench/native_diff.py "$MOCKS" --md "$W/nd_mocks.md" --json "$W/nd_mocks.json"
python3 bench/native_diff.py --list bench/corpus/proxy.txt --md "$W/nd_proxy.md" --json "$W/nd_proxy.json"
python3 bench/native_diff.py --list bench/corpus/realistic.txt --kaleido bench/corpus/realistic_refs --md "$W/nd_realistic.md" --json "$W/nd_realistic.json"

# pixels of both routes against the reference pictures
python3 bench/native_pixels.py "$MOCKS" --threshold 0 --baselines "$PLOTLY_JS/test/image/baselines" \
    --md "$W/px_mocks.md" --json "$W/px_mocks.json"
python3 bench/native_pixels.py --list bench/corpus/realistic.txt --threshold 0 --baselines bench/corpus/realistic_refs \
    --md "$W/px_realistic.md" --json "$W/px_realistic.json"
python3 bench/native_pixels.py --list bench/corpus/proxy.txt --threshold 0 \
    --md "$W/px_proxy.md" --json "$W/px_proxy.json"

set --
for c in mocks fixtures proxy realistic; do set -- "$@" --report "$W/native_$c.jsonl" --diff "$W/nd_$c.json"; done
for c in mocks proxy realistic; do set -- "$@" --pixels "$W/px_$c.json" --auto "$W/auto_$c.jsonl"; done
python3 bench/approve.py "$@" \
    --md bench/results/phase3/approvals.md --json bench/results/phase3/approvals.json
