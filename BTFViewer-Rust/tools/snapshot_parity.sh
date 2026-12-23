#!/usr/bin/env bash
# Snapshot Editor parity: the real Python SnapshotEditorDialog
# (tools/snapshot_dump.py drives its canvas handlers and slots) vs
# btf_core::snapshot (btf-snapshot-dump replays the same steps). Scripted
# scenarios cover every tool, labels, snapping, handles, the inspector,
# keyboard shortcuts, text editing, zoom, the eyedropper, crop and the 100-step
# history; FUZZ random gesture sequences follow. Every step's editor state
# must match exactly; the final canvas (paintEvent at the screen's DPR) and
# exported image are compared per pixel. A primitive probe checks the
# QCosmeticStroker port pixel-exactly. Nothing leaves the machine.
#
#   tools/snapshot_parity.sh            # 15 scenarios + 40 fuzz cases
#   FUZZ=200 tools/snapshot_parity.sh   # more random cases
set -u
for v in $(env | sed -n 's/^\([A-Za-z0-9_]*_API_KEY\)=.*/\1/p'); do unset "$v"; done
HERE="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${SNAPSHOT_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-snapshot-parity.XXXXXX")}"
mkdir -p "$OUT/prims"
[ -n "${SKIP_BUILD:-}" ] || cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-snapshot-dump --manifest-path "$HERE/Cargo.toml" || exit 1
RS="$HERE/target/tools/btf-snapshot-dump"
fail=0
(cd "$HERE/../BTFViewer" && python3 -W ignore "$HERE/tools/snapshot_dump.py" "$OUT" --fuzz "${FUZZ:-40}") >"$OUT/py.log" 2>&1 \
  || { echo "PYERR $(tail -1 "$OUT/py.log")"; exit 1; }
"$RS" "$OUT/py.json" "$OUT" >/dev/null || { echo "RSERR"; exit 1; }
python3 -W ignore "$HERE/tools/snapshot_compare.py" "$OUT" "$OUT" ${VERBOSE:+-v} || fail=1
python3 "$HERE/tools/snapshot_prims.py" "$OUT/prims" >/dev/null 2>&1 || { echo "PYERR prims"; fail=1; }
"$RS" --prims "$OUT/prims/prims.json" "$OUT/prims" || fail=1
python3 - "$OUT/prims" <<'PY' || fail=1
import sys, glob, os
from PIL import Image, ImageChops
d = sys.argv[1]; bad = 0
# cases 0-3: cosmetic (1 px) lines, polygons, rects, ellipses, dashes, txscale 0.5
for i in range(4):
    a = Image.open(f"{d}/py-prim-{i}.png").convert("RGB"); b = Image.open(f"{d}/rs-prim-{i}.png").convert("RGB")
    diff = ImageChops.difference(a, b)
    # case 1 also fills polygons (gray-raster vs tiny-skia AA): allow edge noise
    tol = 8 if i == 1 else 0
    n = sum(1 for px in diff.getdata() if max(px) > tol)
    if n > (4 if i == 1 else 0):
        print(f"PRIM {i}: {n} pixels differ"); bad = 1
print("cosmetic stroker probe:", "exact" if not bad else "MISMATCH")
sys.exit(bad)
PY
echo "out: $OUT"
[ $fail -eq 0 ] && echo "PARITY OK" || echo "PARITY FAIL"
exit $fail
