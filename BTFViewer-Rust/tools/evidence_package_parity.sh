#!/usr/bin/env bash
# AI evidence package parity: the real Python trace_health.py /
# investigation_findings.py / ai_evidence_package.py
# (tools/evidence_package_dump.py) vs btf_core::{trace_health,
# investigation_findings, evidence_package} (btf-evidence-package-dump).
# A synthetic corpus (small BTF files tripping every health check, a raw
# finding corpus, measured-value texts, hand-made packages), then every
# trace: health (full, 20 %..45 %, formatted), the summary snapshot, the real
# Analysis Findings through normalise / dedupe / rank / export, and the
# Notebook's "Evidence package…" path for several cursor / Statistics-scope /
# redaction / investigation combinations. Nothing leaves the machine;
# *_API_KEY vars are unset.
#
#   tools/evidence_package_parity.sh                 # synthetic + all traces in ../tracedata
#   tools/evidence_package_parity.sh trace.btf ...   # synthetic + chosen traces
#   VERBOSE=1 tools/evidence_package_parity.sh ...   # show both sides of each mismatch
set -u
for v in $(env | sed -n 's/^\([A-Za-z0-9_]*_API_KEY\)=.*/\1/p'); do unset "$v"; done
export QT_QPA_PLATFORM=offscreen
HERE="$(cd "$(dirname "$0")/.." && pwd)"
TD="${TRACEDATA:-$HERE/../tracedata}"
OUT="${EVIDENCE_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-evidence-parity.XXXXXX")}"
mkdir -p "$OUT"
[ -n "${SKIP_BUILD:-}" ] || cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-evidence-package-dump --manifest-path "$HERE/Cargo.toml" || exit 1
RS="$HERE/target/tools/btf-evidence-package-dump"
if [ $# -gt 0 ]; then TRACES=("$@"); else
  TRACES=(); for f in "$TD"/*.btf "$TD"/*.btf.gz "$TD"/*.zip; do [ -f "$f" ] && TRACES+=("$f"); done
fi
fail=0
run_case() {  # label, py, rs, python-args...
  local label="$1" py="$2" rs="$3"; shift 3
  python3 "$HERE/tools/evidence_package_dump.py" "$@" -o "$py" 2>"$py.err" \
    || { echo "PYERR $label ($(tail -1 "$py.err"))"; fail=1; return; }
  "$RS" --input "$py" -o "$rs" || { echo "RSERR $label"; fail=1; return; }
  python3 "$HERE/tools/evidence_package_diff.py" "$py" "$rs" "$label" || fail=1
}
run_case synthetic "$OUT/synthetic.py.json" "$OUT/synthetic.rs.json" --synthetic "$OUT/synth"
for tr in "${TRACES[@]}"; do
  tr="$(cd "$(dirname "$tr")" && pwd)/$(basename "$tr")"
  name="$(basename "$tr")"
  run_case "$name" "$OUT/$name.py.json" "$OUT/$name.rs.json" --trace "$tr"
done
exit $fail
