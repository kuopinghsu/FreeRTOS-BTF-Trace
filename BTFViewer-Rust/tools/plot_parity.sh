#!/usr/bin/env bash
# Metrics-plot parity: tools/plot_dump.py (Python `_build_plot_points`,
# notes, histogram model) vs Rust btf-plot-dump, full trace and a cursor
# scope (20 %..45 % of the span).
#
#   tools/plot_parity.sh                    # all traces in ../tracedata
#   tools/plot_parity.sh trace.btf ...      # chosen traces
#   KINDS="exec|block" tools/plot_parity.sh # only these plot kinds (regex)
#   VERBOSE=1 tools/plot_parity.sh ...      # more failing requests per kind
#   TAGS='{"format": "int32"}' tools/plot_parity.sh  # settings of every tag channel
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
TD="${TRACEDATA:-$HERE/../tracedata}"
OUT="${PLOT_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-plot-parity.XXXXXX")}"
mkdir -p "$OUT"
[ -n "${SKIP_BUILD:-}" ] || cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-plot-dump --bin btf-stats-csv --manifest-path "$HERE/Cargo.toml" || exit 1
RS="$HERE/target/tools/btf-plot-dump"
CSV="$HERE/target/tools/btf-stats-csv"
if [ $# -gt 0 ]; then TRACES=("$@"); else
  TRACES=(); for f in "$TD"/*.btf "$TD"/*.btf.gz "$TD"/*.zip; do [ -f "$f" ] && TRACES+=("$f"); done
fi
kargs=(); [ -n "${KINDS:-}" ] && kargs=(--kinds "$KINDS")
targs=(); [ -n "${TAGS:-}" ] && targs=(--tags "$TAGS")
vargs=(); [ -n "${VERBOSE:-}" ] && vargs=(--verbose)
fail=0
for tr in "${TRACES[@]}"; do
  tr="$(cd "$(dirname "$tr")" && pwd)/$(basename "$tr")"
  name="$(basename "$tr")"
  read -r LO HI < <("$CSV" "$tr" --range-frac 0.2 0.45)
  for scope in full scoped; do
    args=(); [ "$scope" = scoped ] && args=(--lo "$LO" --hi "$HI")
    py="$OUT/$name.$scope.py.jsonl"; rs="$OUT/$name.$scope.rs.jsonl"
    python3 "$HERE/tools/plot_dump.py" "$tr" "$py" ${args[@]+"${args[@]}"} ${kargs[@]+"${kargs[@]}"} ${targs[@]+"${targs[@]}"} || { echo "PYERR $name $scope"; fail=1; continue; }
    "$RS" "$tr" --keys "$py" -o "$rs" ${args[@]+"${args[@]}"} ${targs[@]+"${targs[@]}"} || { echo "RSERR $name $scope"; fail=1; continue; }
    python3 "$HERE/tools/plot_diff.py" "$py" "$rs" "$name [$scope]" ${vargs[@]+"${vargs[@]}"} || fail=1
  done
done
exit $fail
