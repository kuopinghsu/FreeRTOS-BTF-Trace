#!/usr/bin/env bash
# Perfetto / BTF slice / anonymizer parity: the Python app's export functions
# vs btf_core::export (btf-export), byte for byte.
#
#   tools/export_parity.sh                 # all traces in ../tracedata
#   tools/export_parity.sh trace.btf ...   # chosen traces
#   JOBS=2 tools/export_parity.sh          # fewer checks at a time (default 10)
set -u
for v in $(env | sed -n 's/^\([A-Za-z0-9_]*_API_KEY\)=.*/\1/p'); do unset "$v"; done
export QT_QPA_PLATFORM=offscreen
HERE="$(cd "$(dirname "$0")/.." && pwd)"
TD="${TRACEDATA:-$HERE/../tracedata}"
OUT="${EXPORT_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-export-parity.XXXXXX")}"
mkdir -p "$OUT"
[ -n "${SKIP_BUILD:-}" ] || cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-export --manifest-path "$HERE/Cargo.toml" || exit 1
if [ $# -gt 0 ]; then TRACES=("$@"); else
  TRACES=(); for f in "$TD"/*.btf "$TD"/*.btf.gz "$TD"/*.zip; do [ -f "$f" ] && TRACES+=("$f"); done
fi
# One process per trace, part and time window, JOBS at a time, each with its own folder.
export HERE OUT
for tr in "${TRACES[@]}"; do for part in perfetto perfetto-anon:{0,1,2} slice:{0,1,2}; do printf '%s\0%s\0' "$part" "$tr"; done; done |
  xargs -0 -n2 -P "${JOBS:-10}" bash -c '
  d="$OUT/$(basename "$2").$1"; mkdir -p "$d"
  python3 "$HERE/tools/export_parity.py" "$d" "$1" "$2"' _
st=$?
echo "$([ $st = 0 ] && echo PARITY OK || echo PARITY FAILED) (${SECONDS}s)"
exit $st
