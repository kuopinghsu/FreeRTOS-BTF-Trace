#!/usr/bin/env bash
# Statistics HTML report parity: the real Python
# _StatsPanel.write_statistics_html_report (tools/html_report_dump.py) vs
# btf_core::report (btf-html-report), byte for byte with a fixed clock. Every
# trace is rendered in full, for a cursor range (20 %..45 %), redacted, with
# CPU budget + deadlines, with tag settings, with an Investigation Notebook, and with all of
# them at once. Nothing leaves the machine; *_API_KEY vars are unset.
#
#   tools/html_report_parity.sh                 # synthetic + all traces in ../tracedata
#   tools/html_report_parity.sh trace.btf ...   # chosen traces
#   CASES=full,scoped tools/html_report_parity.sh ...
#   VERBOSE=1 tools/html_report_parity.sh ...   # print every differing line
set -u
for v in $(env | sed -n 's/^\([A-Za-z0-9_]*_API_KEY\)=.*/\1/p'); do unset "$v"; done
export QT_QPA_PLATFORM=offscreen PYTHONDONTWRITEBYTECODE=1
HERE="$(cd "$(dirname "$0")/.." && pwd)"
TD="${TRACEDATA:-$HERE/../tracedata}"
OUT="${HTML_REPORT_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-html-report-parity.XXXXXX")}"
CASES="${CASES:-full,scoped,anon,limits,tags,notebook,combo}"
mkdir -p "$OUT"
[ -n "${SKIP_BUILD:-}" ] || cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-html-report --manifest-path "$HERE/Cargo.toml" || exit 1
RS="$HERE/target/tools/btf-html-report"
if [ $# -gt 0 ]; then TRACES=("$@"); else
  python3 "$HERE/tools/html_report_synth.py" "$OUT/synth" && python3 "$HERE/tools/corridor_synth.py" "$OUT/synth" || exit 1
  TRACES=(); for f in "$OUT"/synth/*.btf "$TD"/*.btf "$TD"/*.btf.gz "$TD"/*.zip; do [ -f "$f" ] && TRACES+=("$f"); done
fi
fail=0
for tr in "${TRACES[@]}"; do
  tr="$(cd "$(dirname "$tr")" && pwd)/$(basename "$tr")"
  name="$(basename "$tr")"
  dir="$OUT/$name"
  mkdir -p "$dir"
  rm -f "$dir/cases.json"
  python3 "$HERE/tools/html_report_dump.py" "$tr" -d "$dir" --cases "$CASES" 2>"$dir/py.err" \
    || { echo "PYERR $name ($(tail -1 "$dir/py.err"))"; fail=1; continue; }
  "$RS" --cases "$dir" || { echo "RSERR $name"; fail=1; continue; }
  python3 "$HERE/tools/html_report_diff.py" "$dir" "$name" || fail=1
done
exit $fail
