#!/usr/bin/env bash
# Statistics CSV parity: Python CLI report vs Rust btf-stats-csv, full trace
# and a cursor scope (20 %..45 % of the span), compared section by section.
#
#   tools/stats_parity.sh                 # all traces in ../tracedata
#   tools/stats_parity.sh trace.btf ...   # chosen traces
#   SECTIONS="Core Migrations|Queue" tools/stats_parity.sh   # only these titles
#   VERBOSE=1 tools/stats_parity.sh ...   # print diffs of failing sections
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
PY_ROOT="${PY_ROOT:-$HERE/../BTFViewer}"
TD="${TRACEDATA:-$HERE/../tracedata}"
OUT="${STATS_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-stats-parity.XXXXXX")}"
mkdir -p "$OUT"
[ -n "${SKIP_BUILD:-}" ] || cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-stats-csv --manifest-path "$HERE/Cargo.toml" || exit 1
RS="$HERE/target/tools/btf-stats-csv"
if [ $# -gt 0 ]; then TRACES=("$@"); else
  TRACES=(); for f in "$TD"/*.btf "$TD"/*.btf.gz "$TD"/*.zip; do [ -f "$f" ] && TRACES+=("$f"); done
fi
fail=0
for tr in "${TRACES[@]}"; do
  tr="$(cd "$(dirname "$tr")" && pwd)/$(basename "$tr")"
  name="$(basename "$tr")"
  read -r LO HI < <("$RS" "$tr" --range-frac 0.2 0.45)
  for scope in full scoped; do
    args=(); [ "$scope" = scoped ] && args=(--lo "$LO" --hi "$HI")
    py="$OUT/$name.$scope.py.csv"; rs="$OUT/$name.$scope.rs.csv"
    (cd "$PY_ROOT" && python3 -m btf_viewer_pkg report "$tr" -o "$py" --format csv ${args[@]+"${args[@]}"} >/dev/null 2>&1) || { echo "PYERR $name $scope"; fail=1; continue; }
    "$RS" "$tr" -o "$rs" ${args[@]+"${args[@]}"} || { echo "RSERR $name $scope"; fail=1; continue; }
    python3 "$HERE/tools/stats_csv_diff.py" "$py" "$rs" "$name [$scope]" || fail=1
  done
done
exit $fail
