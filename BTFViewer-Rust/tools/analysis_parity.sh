#!/usr/bin/env bash
# Analysis Findings parity: sorting, filters, queues, incident groups,
# recommended scope, timeline evidence, story / text / evidence pack exports of
# the real Python modules (tools/analysis_dump.py) vs btf_core::analysis
# (btf-analysis-dump). Made-up findings first, then every trace, full and
# limited to a range.
#
#   tools/analysis_parity.sh                 # made-up + all traces in ../tracedata
#   tools/analysis_parity.sh trace.btf ...   # made-up + chosen traces
#   VERBOSE=1 tools/analysis_parity.sh ...   # show both sides of each mismatch
set -u
for v in $(env | sed -n 's/^\([A-Za-z0-9_]*_API_KEY\)=.*/\1/p'); do unset "$v"; done
export QT_QPA_PLATFORM=offscreen
HERE="$(cd "$(dirname "$0")/.." && pwd)"
TD="${TRACEDATA:-$HERE/../tracedata}"
OUT="$(mktemp -d "${TMPDIR:-/tmp}/btf-analysis-parity.XXXXXX")"
[ -n "${SKIP_BUILD:-}" ] || cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-analysis-dump --manifest-path "$HERE/Cargo.toml" || exit 1
RS="$HERE/target/tools/btf-analysis-dump"
if [ $# -gt 0 ]; then TRACES=("$@"); else
  TRACES=(); for f in "$TD"/*.btf "$TD"/*.btf.gz "$TD"/*.zip; do [ -f "$f" ] && TRACES+=("$f"); done
fi
fail=0
run_case() {  # label, python-args...
  local label="$1" py="$OUT/$1.py.json" rs="$OUT/$1.rs.json"; shift
  python3 "$HERE/tools/analysis_dump.py" "$@" -o "$py" 2>"$py.err" \
    || { echo "PYERR $label ($(tail -1 "$py.err"))"; fail=1; return; }
  "$RS" --input "$py" -o "$rs" || { echo "RSERR $label"; fail=1; return; }
  python3 "$HERE/tools/evidence_package_diff.py" "$py" "$rs" "$label" || fail=1
}
run_case made-up
for tr in "${TRACES[@]}"; do
  run_case "$(basename "$tr")" --trace "$(cd "$(dirname "$tr")" && pwd)/$(basename "$tr")"
done
exit $fail
