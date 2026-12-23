#!/usr/bin/env bash
# AI request parity: the chat messages + tool catalog the Python AI panel would
# send (tools/ai_dump.py) vs btf_core::ai (btf-ai-dump), full trace and a
# cursor scope (20 %..45 % of the span).
#
#   tools/ai_parity.sh                 # all traces in ../tracedata
#   tools/ai_parity.sh trace.btf ...   # chosen traces
#   VERBOSE=1 tools/ai_parity.sh ...   # unified diff of the first differing message
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
TD="${TRACEDATA:-$HERE/../tracedata}"
OUT="${AI_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-ai-parity.XXXXXX")}"
mkdir -p "$OUT"
[ -n "${SKIP_BUILD:-}" ] || cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-ai-dump --bin btf-stats-csv --manifest-path "$HERE/Cargo.toml" || exit 1
RS="$HERE/target/tools/btf-ai-dump"
CSV="$HERE/target/tools/btf-stats-csv"
if [ $# -gt 0 ]; then TRACES=("$@"); else
  TRACES=(); for f in "$TD"/*.btf "$TD"/*.btf.gz "$TD"/*.zip; do [ -f "$f" ] && TRACES+=("$f"); done
fi
fail=0
python3 "$HERE/tools/ai_tools_corpus.py" -o "$OUT/tools.py.json" || { echo "PYERR tools corpus"; fail=1; }
"$RS" --tools-corpus "$OUT/tools.py.json" -o "$OUT/tools.rs.json" || { echo "RSERR tools corpus"; fail=1; }
python3 "$HERE/tools/ai_tools_diff.py" "$OUT/tools.py.json" "$OUT/tools.rs.json" || fail=1
python3 "$HERE/tools/ai_chat_mock.py" --rs "$RS" | tail -1 || fail=1
for tr in "${TRACES[@]}"; do
  tr="$(cd "$(dirname "$tr")" && pwd)/$(basename "$tr")"
  name="$(basename "$tr")"
  read -r LO HI < <("$CSV" "$tr" --range-frac 0.2 0.45)
  for scope in full scoped; do
    args=(); [ "$scope" = scoped ] && args=(--lo "$LO" --hi "$HI")
    py="$OUT/$name.$scope.py.json"; rs="$OUT/$name.$scope.rs.json"
    python3 "$HERE/tools/ai_dump.py" "$tr" ${args[@]+"${args[@]}"} -o "$py" 2>"$py.err" || { echo "PYERR $name $scope ($(tail -1 "$py.err"))"; fail=1; continue; }
    "$RS" "$tr" --spec "$py" ${args[@]+"${args[@]}"} -o "$rs" || { echo "RSERR $name $scope"; fail=1; continue; }
    python3 "$HERE/tools/ai_diff.py" "$py" "$rs" "$name [$scope]" || fail=1
  done
done
exit $fail
