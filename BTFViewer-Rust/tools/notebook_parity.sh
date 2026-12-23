#!/usr/bin/env bash
# Investigation Notebook parity: the real Python investigation_notebook.py /
# investigation_ai.py (tools/notebook_dump.py) vs btf_core::notebook
# (btf-notebook-dump). One synthetic corpus (seeded random edit sequences,
# history, malformed / old-schema loads, AI reply texts, generated
# proposals), then every trace: trace identity, broken-reference detection
# against real tasks / cores / span, and the real Analysis Findings (full
# trace + a 20 %..45 % Statistics scope) through the seeding / AI helpers.
# Both sides replay the same corpus; every step is one case. Nothing leaves
# the machine; *_API_KEY vars are unset.
#
#   tools/notebook_parity.sh                  # synthetic + all traces in ../tracedata
#   tools/notebook_parity.sh trace.btf ...    # synthetic + chosen traces
#   VERBOSE=1 tools/notebook_parity.sh ...    # show both sides of each mismatch
#   NOTEBOOK_SEQS=500 NOTEBOOK_SEED=20000 tools/notebook_parity.sh  # wider / other random sweep (default 36 from 1000)
set -u
for v in $(env | sed -n 's/^\([A-Za-z0-9_]*_API_KEY\)=.*/\1/p'); do unset "$v"; done
export QT_QPA_PLATFORM=offscreen
HERE="$(cd "$(dirname "$0")/.." && pwd)"
TD="${TRACEDATA:-$HERE/../tracedata}"
OUT="${NOTEBOOK_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-notebook-parity.XXXXXX")}"
mkdir -p "$OUT"
[ -n "${SKIP_BUILD:-}" ] || cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-notebook-dump --manifest-path "$HERE/Cargo.toml" || exit 1
RS="$HERE/target/tools/btf-notebook-dump"
if [ $# -gt 0 ]; then TRACES=("$@"); else
  TRACES=(); for f in "$TD"/*.btf "$TD"/*.btf.gz "$TD"/*.zip; do [ -f "$f" ] && TRACES+=("$f"); done
fi
fail=0
run_case() {  # label, corpus, py, rs, python-args...
  local label="$1" corpus="$2" py="$3" rs="$4"; shift 4
  python3 "$HERE/tools/notebook_dump.py" "$@" --corpus "$corpus" -o "$py" 2>"$py.err" \
    || { echo "PYERR $label ($(tail -1 "$py.err"))"; fail=1; return; }
  "$RS" --corpus "$corpus" -o "$rs" || { echo "RSERR $label"; fail=1; return; }
  python3 "$HERE/tools/notebook_diff.py" "$corpus" "$py" "$rs" "$label" || fail=1
}
run_case synthetic "$OUT/synthetic.corpus.json" "$OUT/synthetic.py.json" "$OUT/synthetic.rs.json" --synthetic
for tr in "${TRACES[@]}"; do
  tr="$(cd "$(dirname "$tr")" && pwd)/$(basename "$tr")"
  name="$(basename "$tr")"
  run_case "$name" "$OUT/$name.corpus.json" "$OUT/$name.py.json" "$OUT/$name.rs.json" --trace "$tr"
done
exit $fail
