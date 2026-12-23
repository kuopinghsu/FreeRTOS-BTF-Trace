#!/usr/bin/env bash
# AI panel Evidence & Validation / next-step parity: the real Python
# AiAssistantPanel driven offscreen (tools/ai_evidence_dump.py) vs
# btf_core::ai::evidence::EvidenceTracker (btf-ai-evidence-dump). Synthetic
# result matrix once (every response language, pure-function checks), then
# every trace: real ai_tools.py results on the full trace and on a cursor
# scope (20 %..45 %). Nothing leaves 127.0.0.1; *_API_KEY vars are unset.
#
#   tools/ai_evidence_parity.sh                 # all traces in ../tracedata
#   tools/ai_evidence_parity.sh trace.btf ...   # chosen traces
#   VERBOSE=1 tools/ai_evidence_parity.sh ...   # unified diff per mismatch
set -u
for v in $(env | sed -n 's/^\([A-Za-z0-9_]*_API_KEY\)=.*/\1/p'); do unset "$v"; done
export QT_QPA_PLATFORM=offscreen
HERE="$(cd "$(dirname "$0")/.." && pwd)"
TD="${TRACEDATA:-$HERE/../tracedata}"
OUT="${AI_EVIDENCE_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-ai-evidence-parity.XXXXXX")}"
mkdir -p "$OUT"
[ -n "${SKIP_BUILD:-}" ] || cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-ai-evidence-dump --bin btf-stats-csv --manifest-path "$HERE/Cargo.toml" || exit 1
RS="$HERE/target/tools/btf-ai-evidence-dump"
CSV="$HERE/target/tools/btf-stats-csv"
if [ $# -gt 0 ]; then TRACES=("$@"); else
  TRACES=(); for f in "$TD"/*.btf "$TD"/*.btf.gz "$TD"/*.zip; do [ -f "$f" ] && TRACES+=("$f"); done
fi
fail=0
py="$OUT/synthetic.py.json"; rs="$OUT/synthetic.rs.json"
if python3 "$HERE/tools/ai_evidence_dump.py" --synthetic -o "$py" 2>"$py.err"; then
  if "$RS" --spec "$py" -o "$rs"; then
    python3 "$HERE/tools/ai_evidence_diff.py" "$py" "$rs" "synthetic" || fail=1
  else echo "RSERR synthetic"; fail=1; fi
else echo "PYERR synthetic ($(tail -1 "$py.err"))"; fail=1; fi
for tr in "${TRACES[@]}"; do
  tr="$(cd "$(dirname "$tr")" && pwd)/$(basename "$tr")"
  name="$(basename "$tr")"
  read -r LO HI < <("$CSV" "$tr" --range-frac 0.2 0.45)
  for scope in full scoped; do
    args=(); [ "$scope" = scoped ] && args=(--lo "$LO" --hi "$HI")
    py="$OUT/$name.$scope.py.json"; rs="$OUT/$name.$scope.rs.json"
    python3 "$HERE/tools/ai_evidence_dump.py" "$tr" ${args[@]+"${args[@]}"} -o "$py" 2>"$py.err" || { echo "PYERR $name $scope ($(tail -1 "$py.err"))"; fail=1; continue; }
    "$RS" --spec "$py" -o "$rs" || { echo "RSERR $name $scope"; fail=1; continue; }
    python3 "$HERE/tools/ai_evidence_diff.py" "$py" "$rs" "$name [$scope]" || fail=1
  done
done
exit $fail
