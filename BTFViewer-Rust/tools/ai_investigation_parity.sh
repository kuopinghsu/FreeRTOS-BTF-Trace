#!/usr/bin/env bash
# Findings-based AI tool parity: investigate / detect_anomalies /
# suggest_scope / challenge_conclusion / summarize_investigation_context as
# the Python ai_tools.py wrappers return them (tools/ai_investigation_dump.py)
# vs btf_core::ai::investigation (btf-ai-investigation-dump). Synthetic finding
# lists once, then every trace: full trace and a cursor scope (20 %..45 %).
#
#   tools/ai_investigation_parity.sh                 # all traces in ../tracedata
#   tools/ai_investigation_parity.sh trace.btf ...   # chosen traces
#   VERBOSE=1 tools/ai_investigation_parity.sh ...   # unified diff per failing tool
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
TD="${TRACEDATA:-$HERE/../tracedata}"
OUT="${AI_INVESTIGATION_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-ai-inv-parity.XXXXXX")}"
mkdir -p "$OUT"
[ -n "${SKIP_BUILD:-}" ] || cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-ai-investigation-dump --bin btf-stats-csv --manifest-path "$HERE/Cargo.toml" || exit 1
RS="$HERE/target/tools/btf-ai-investigation-dump"
CSV="$HERE/target/tools/btf-stats-csv"
if [ $# -gt 0 ]; then TRACES=("$@"); else
  TRACES=(); for f in "$TD"/*.btf "$TD"/*.btf.gz "$TD"/*.zip; do [ -f "$f" ] && TRACES+=("$f"); done
fi
fail=0
py="$OUT/synthetic.py.json"; rs="$OUT/synthetic.rs.json"
if python3 "$HERE/tools/ai_investigation_dump.py" --synthetic -o "$py" 2>"$py.err"; then
  if "$RS" --spec "$py" -o "$rs"; then
    python3 "$HERE/tools/ai_investigation_diff.py" "$py" "$rs" "synthetic" || fail=1
  else echo "RSERR synthetic"; fail=1; fi
else echo "PYERR synthetic ($(tail -1 "$py.err"))"; fail=1; fi
for tr in "${TRACES[@]}"; do
  tr="$(cd "$(dirname "$tr")" && pwd)/$(basename "$tr")"
  name="$(basename "$tr")"
  read -r LO HI < <("$CSV" "$tr" --range-frac 0.2 0.45)
  for scope in full scoped; do
    args=(); [ "$scope" = scoped ] && args=(--lo "$LO" --hi "$HI")
    py="$OUT/$name.$scope.py.json"; rs="$OUT/$name.$scope.rs.json"
    python3 "$HERE/tools/ai_investigation_dump.py" "$tr" ${args[@]+"${args[@]}"} -o "$py" 2>"$py.err" || { echo "PYERR $name $scope ($(tail -1 "$py.err"))"; fail=1; continue; }
    "$RS" "$tr" --spec "$py" ${args[@]+"${args[@]}"} -o "$rs" || { echo "RSERR $name $scope"; fail=1; continue; }
    python3 "$HERE/tools/ai_investigation_diff.py" "$py" "$rs" "$name [$scope]" || fail=1
  done
done
exit $fail
