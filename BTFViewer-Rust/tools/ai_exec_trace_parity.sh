#!/usr/bin/env bash
# AI trace-reading tool parity: Python ai_tools.query_raw_metric /
# search_timeline_hits (tools/ai_exec_trace_dump.py) vs
# btf_core::ai::exec_trace (btf-ai-exec-dump), full trace and a cursor scope
# (20 %..45 % of the span).
#
#   tools/ai_exec_trace_parity.sh                 # all traces in ../tracedata + synthetic
#   tools/ai_exec_trace_parity.sh trace.btf ...   # chosen traces
#   SYNTH=0 tools/ai_exec_trace_parity.sh         # skip the tools/ai_exec_trace_synth.py traces
#   VERBOSE=1 tools/ai_exec_trace_parity.sh ...   # print every failing case
#   TRACEDATA=dir AI_EXEC_PARITY_OUT=dir          # trace folder / keep the dumps
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
TD="${TRACEDATA:-$HERE/../tracedata}"
OUT="${AI_EXEC_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-ai-exec-parity.XXXXXX")}"
mkdir -p "$OUT"
[ -n "${SKIP_BUILD:-}" ] || cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-ai-exec-dump --bin btf-stats-csv --manifest-path "$HERE/Cargo.toml" || exit 1
RS="$HERE/target/tools/btf-ai-exec-dump"
CSV="$HERE/target/tools/btf-stats-csv"
if [ $# -gt 0 ]; then TRACES=("$@"); else
  TRACES=(); for f in "$TD"/*.btf "$TD"/*.btf.gz "$TD"/*.zip; do [ -f "$f" ] && TRACES+=("$f"); done
  if [ "${SYNTH:-1}" != 0 ]; then
    python3 "$HERE/tools/ai_exec_trace_synth.py" "$OUT/synth" || exit 1
    for f in "$OUT"/synth/*.btf; do TRACES+=("$f"); done
  fi
fi
fail=0
for tr in "${TRACES[@]}"; do
  tr="$(cd "$(dirname "$tr")" && pwd)/$(basename "$tr")"
  name="$(basename "$tr")"
  read -r LO HI < <("$CSV" "$tr" --range-frac 0.2 0.45)
  py="$OUT/$name.py.json"; rs="$OUT/$name.rs.json"
  python3 "$HERE/tools/ai_exec_trace_dump.py" "$tr" --lo "$LO" --hi "$HI" -o "$py" 2>"$py.err" \
    || { echo "PYERR $name ($(tail -1 "$py.err"))"; fail=1; continue; }
  "$RS" "$tr" --spec "$py" -o "$rs" || { echo "RSERR $name"; fail=1; continue; }
  python3 "$HERE/tools/ai_exec_trace_diff.py" "$py" "$rs" "$name" || fail=1
done
exit $fail
