#!/usr/bin/env bash
# AI query tool parity: every tool `MainWindow._ai_dispatch_one` answers
# without touching the view, as the model gets it back (validation, host
# plumbing and result wrapping included), Python (tools/ai_query_tools_dump.py)
# vs btf_core::ai::investigation::host (btf-ai-query-tools-dump).
#
#   tools/ai_query_tools_parity.sh                 # all traces in ../tracedata
#   tools/ai_query_tools_parity.sh trace.btf ...   # chosen traces
#   ONLY=causal,planner tools/ai_query_tools_parity.sh ...   # some groups only
#   TOOLS=verify_claim VERBOSE=1 tools/ai_query_tools_parity.sh ...   # see ai_query_tools_diff.py
#   PROFILE=debug tools/ai_query_tools_parity.sh ...   # use the debug build
#
# Each trace is tab A; tab B (for the compare tools) is the next trace in
# the list, the first for the last.
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
TD="${TRACEDATA:-$HERE/../tracedata}"
OUT="${AI_QUERY_TOOLS_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-ai-query-tools-parity.XXXXXX")}"
PROFILE="${PROFILE:-tools}"
mkdir -p "$OUT"
flag="--profile $PROFILE"; [ "$PROFILE" = debug ] && flag=
[ -n "${SKIP_BUILD:-}" ] || cargo build $flag --offline -q -p btf-core --features parity-tools --bin btf-ai-query-tools-dump --manifest-path "$HERE/Cargo.toml" || exit 1
RS="$HERE/target/$PROFILE/btf-ai-query-tools-dump"
if [ $# -gt 0 ]; then TRACES=("$@"); else
  TRACES=(); for f in "$TD"/*.btf "$TD"/*.btf.gz "$TD"/*.zip; do [ -f "$f" ] && TRACES+=("$f"); done
fi
only=(); [ -n "${ONLY:-}" ] && only=(--only "$ONLY")
one() {
  local tr="$1" b="$2" name py rs
  name="$(basename "$tr")"
  py="$OUT/$name.py.json"; rs="$OUT/$name.rs.json"
  python3 "$HERE/tools/ai_query_tools_dump.py" "$tr" --b "$b" ${only[@]+"${only[@]}"} -o "$py" 2>"$py.err" || { echo "PYERR $name ($(tail -1 "$py.err"))"; return 1; }
  "$RS" --spec "$py" ${only[@]+"${only[@]}"} -o "$rs" 2>"$rs.err" || { echo "RSERR $name ($(tail -1 "$rs.err"))"; return 1; }
  python3 "$HERE/tools/ai_query_tools_diff.py" "$py" "$rs" "$name"
}
fail=0; pids=()
n=${#TRACES[@]}
for i in "${!TRACES[@]}"; do
  tr="$(cd "$(dirname "${TRACES[$i]}")" && pwd)/$(basename "${TRACES[$i]}")"
  nb="${TRACES[$(( (i + 1) % n ))]}"
  b="$(cd "$(dirname "$nb")" && pwd)/$(basename "$nb")"
  one "$tr" "$b" > "$OUT/$(basename "$tr").log" 2>&1 &
  pids+=($!)
  # at most ${JOBS:-6} traces at a time
  if [ "${#pids[@]}" -ge "${JOBS:-6}" ]; then wait "${pids[0]}" || fail=1; pids=("${pids[@]:1}"); fi
done
for p in ${pids[@]+"${pids[@]}"}; do wait "$p" || fail=1; done
for tr in "${TRACES[@]}"; do cat "$OUT/$(basename "$tr").log"; done
exit $fail
