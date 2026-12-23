#!/usr/bin/env bash
# Compare Python vs Rust parser summaries on every trace in ../tracedata.
set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DATA="${1:-$ROOT/../tracedata}"
OUT="${TMPDIR:-/tmp}/btf-parity"
mkdir -p "$OUT"
[ -n "${SKIP_BUILD:-}" ] || cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-dump --manifest-path "$ROOT/Cargo.toml" || exit 1
fail=0
for f in "$DATA"/*.btf "$DATA"/*.btf.gz "$DATA"/*.zip; do
  [ -e "$f" ] || continue
  b="$(basename "$f")"
  python3 "$ROOT/tools/parity_dump.py" "$f" > "$OUT/$b.py.json" 2>"$OUT/$b.py.err" || { echo "PY-ERR $b"; fail=1; continue; }
  "$ROOT/target/tools/btf-dump" "$f" > "$OUT/$b.rs.json" 2>"$OUT/$b.rs.err" || { echo "RS-ERR $b"; fail=1; continue; }
  if python3 - "$OUT/$b.py.json" "$OUT/$b.rs.json" <<'PY'
import json, sys
a = json.load(open(sys.argv[1])); b = json.load(open(sys.argv[2]))
bad = [k for k in a if a[k] != b.get(k)]
if bad:
    print("   differing keys:", ", ".join(bad)); sys.exit(1)
PY
  then echo "OK   $b"; else echo "DIFF $b"; fail=1; fi
done
exit $fail
