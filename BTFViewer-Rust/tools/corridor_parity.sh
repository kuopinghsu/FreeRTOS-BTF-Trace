#!/usr/bin/env bash
# Migration & Corridor Inspector parity: tools/corridor_dump.py (Python
# `_build_corridor_inspector_model` and friends) vs Rust btf-corridor-dump,
# full trace and a cursor scope (20 %..45 % of the span).
#
#   tools/corridor_parity.sh                 # all traces in ../tracedata + synthetic
#   tools/corridor_parity.sh trace.btf ...   # chosen traces
#   SYNTH=0 tools/corridor_parity.sh         # skip the tools/corridor_synth.py traces
#   VERBOSE=1 tools/corridor_parity.sh ...   # more failing records per family
#   TRACEDATA=dir CORRIDOR_PARITY_OUT=dir    # trace folder / keep the dumps
#   PY_ROOT=.../BTFViewer                    # Python package location
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
TD="${TRACEDATA:-$HERE/../tracedata}"
OUT="${CORRIDOR_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-corridor-parity.XXXXXX")}"
mkdir -p "$OUT"
[ -n "${SKIP_BUILD:-}" ] || cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-corridor-dump --bin btf-stats-csv --manifest-path "$HERE/Cargo.toml" || exit 1
RS="$HERE/target/tools/btf-corridor-dump"
CSV="$HERE/target/tools/btf-stats-csv"
if [ $# -gt 0 ]; then TRACES=("$@"); else
  TRACES=(); for f in "$TD"/*.btf "$TD"/*.btf.gz "$TD"/*.zip; do [ -f "$f" ] && TRACES+=("$f"); done
  if [ "${SYNTH:-1}" != 0 ]; then
    python3 "$HERE/tools/corridor_synth.py" "$OUT/synth" || exit 1
    for f in "$OUT"/synth/*.btf; do TRACES+=("$f"); done
  fi
fi
vargs=(); [ -n "${VERBOSE:-}" ] && vargs=(--verbose)
fail=0
for tr in "${TRACES[@]}"; do
  tr="$(cd "$(dirname "$tr")" && pwd)/$(basename "$tr")"
  name="$(basename "$tr")"
  read -r LO HI < <("$CSV" "$tr" --range-frac 0.2 0.45)
  for scope in full scoped; do
    args=(); [ "$scope" = scoped ] && args=(--lo "$LO" --hi "$HI")
    py="$OUT/$name.$scope.py.jsonl"; rs="$OUT/$name.$scope.rs.jsonl"
    python3 "$HERE/tools/corridor_dump.py" "$tr" "$py" ${args[@]+"${args[@]}"} || { echo "PYERR $name $scope"; fail=1; continue; }
    "$RS" "$tr" --keys "$py" -o "$rs" ${args[@]+"${args[@]}"} || { echo "RSERR $name $scope"; fail=1; continue; }
    python3 "$HERE/tools/corridor_diff.py" "$py" "$rs" "$name [$scope]" ${vargs[@]+"${vargs[@]}"} || fail=1
  done
done
exit $fail
