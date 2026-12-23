#!/usr/bin/env bash
# AI report export parity: the export_report / export_investigation tools
# (HTML report, CSV report, JSON investigation package) and their pieces
# (Markdown -> HTML, Mermaid -> SVG, tool cards, conversation transcript) as
# the real Python panel writes them (tools/ai_report_dump.py) vs
# btf_core::ai::report (btf-ai-report-dump). The corpus is
# tools/ai_report_cases*.py; no trace is needed.
#
#   tools/ai_report_parity.sh                 # every case
#   VERBOSE=1 tools/ai_report_parity.sh       # unified diff per failing case
#   ONLY=md/ VERBOSE=1 tools/ai_report_parity.sh   # cases whose id contains the text
#   AI_REPORT_PARITY_OUT=dir                  # keep the dumps (default: a temp folder)
#   PROFILE=debug                             # use the debug build
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${AI_REPORT_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-ai-report-parity.XXXXXX")}"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
PROFILE="${PROFILE:-tools}"
FLAG=(--features parity-tools); [ "$PROFILE" = debug ] || FLAG+=(--profile "$PROFILE")
[ -n "${SKIP_BUILD:-}" ] || cargo build ${FLAG[@]+"${FLAG[@]}"} -q --offline -p btf-core --bin btf-ai-report-dump --manifest-path "$HERE/Cargo.toml" || exit 1
RS="$HERE/target/$PROFILE/btf-ai-report-dump"
py="$OUT/report.py.json"; rs="$OUT/report.rs.json"
python3 "$HERE/tools/ai_report_dump.py" --scratch "$OUT/scratch" -o "$py" 2>"$py.err" || { echo "PYERR ($(tail -1 "$py.err"))"; exit 1; }
"$RS" --spec "$py" --scratch "$OUT/scratch" -o "$rs" || { echo "RSERR"; exit 1; }
python3 "$HERE/tools/ai_report_diff.py" "$py" "$rs" "ai-report"
