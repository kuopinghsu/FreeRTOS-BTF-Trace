#!/usr/bin/env bash
# Trace Compare parity: Python `python -m btf_viewer_pkg compare` vs Rust
# `btf-viewer compare` (CSV + HTML byte for byte), and tools/compare_dump.py vs
# `btf-compare-dump` (every table cell / str() / sort key, evidence, charts,
# Notable Changes, summary strip, chart rows, migration view filters, trend
# rows), for a matrix of trace pairs, full span and a cursor scope (each
# trace 20 %..45 % of its own span).
#
#   tools/compare_parity.sh                 # the default pair matrix
#   tools/compare_parity.sh "a.btf b.btf" "pair.zip" ...   # chosen pairs
#   STRESS=0 tools/compare_parity.sh        # skip stress-128 vs example-128cores
#   VERBOSE=1 tools/compare_parity.sh       # more failing rows per record
#   TRACEDATA=dir COMPARE_PARITY_OUT=dir    # trace folder / keep the outputs
#   PY_ROOT=.../BTFViewer                   # Python package location
#
# Nothing is masked: the compare report has no time-dependent text (no
# generation timestamp), so the files must be identical. One Python
# nondeterminism is handled: `recurring_patterns_across` iterates a set, so
# shared patterns with equal (count, duration) come out in string-hash order
# (it changes with PYTHONHASHSEED). On a mismatch the Python side is re-run
# under PYTHONHASHSEED=1..$SEEDS and the Rust output is accepted when it is
# byte-identical to one of those legitimate Python outputs (reported as
# "hash-order tie").
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
TD="${TRACEDATA:-$HERE/../tracedata}"
PY_ROOT="${PY_ROOT:-$HERE/../BTFViewer}"
export PY_ROOT
OUT="${COMPARE_PARITY_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/btf-compare-parity.XXXXXX")}"
mkdir -p "$OUT"
[ -n "${SKIP_BUILD:-}" ] || { cargo build --release -q -p btf-viewer --manifest-path "$HERE/Cargo.toml" && cargo build --profile tools -q -p btf-core --features parity-tools --bin btf-compare-dump --manifest-path "$HERE/Cargo.toml"; } || exit 1
RS=("$HERE/target/release/btf-viewer" compare)
RSD="$HERE/target/tools/btf-compare-dump"
if [ $# -gt 0 ]; then PAIRS=("$@"); else
  PAIRS=(
    "tickless-8cores.zip"
    "example-4cores.btf.gz example-8cores.btf.gz"
    "example-2cores.btf.gz example-4cores.btf.gz"
    "example.btf.gz example-2cores.btf.gz"
    "example-4cores.btf.gz example-4cores.btf.gz"
    "example-16cores.btf.gz example-128cores.btf.gz"
    "example-50k.btf.gz example-8cores.btf.gz"
  )
  [ "${STRESS:-1}" != 0 ] && PAIRS+=("stress-128.btf.gz example-128cores.btf.gz")
fi
vargs=(); [ -n "${VERBOSE:-}" ] && vargs=(--verbose)
SEEDS="${SEEDS:-12}"
fail=0; oks=0; bad=0
ok() { echo "OK $*"; oks=$((oks + 1)); }
ko() { echo "FAIL $*"; bad=$((bad + 1)); fail=1; }
show_byte_diff() {  # first differing region of two files
  python3 - "$1" "$2" <<'EOF'
import sys
a, b = open(sys.argv[1], "rb").read(), open(sys.argv[2], "rb").read()
i = next((k for k in range(min(len(a), len(b))) if a[k] != b[k]), min(len(a), len(b)))
lo = max(0, i - 120)
print(f"    sizes py={len(a)} rs={len(b)}; first difference at byte {i}")
print("    py: " + a[lo:i + 160].decode("utf-8", "replace").replace("\n", "\\n"))
print("    rs: " + b[lo:i + 160].decode("utf-8", "replace").replace("\n", "\\n"))
EOF
}
for pair in "${PAIRS[@]}"; do
  read -r -a parts <<<"$pair"
  traces=()
  for p in "${parts[@]}"; do
    case "$p" in /*) traces+=("$p") ;; *) [ -f "$p" ] && traces+=("$(cd "$(dirname "$p")" && pwd)/$(basename "$p")") || traces+=("$TD/$p") ;; esac
  done
  tag="$(printf '%s' "$pair" | tr ' /' '_-')"
  read -r LOA HIA LOB HIB < <("$RSD" "${traces[@]}" --print-ranges 0.2 0.45) || { ko "$tag: cannot read traces"; continue; }
  for scope in full scoped; do
    args=(); [ "$scope" = scoped ] && args=(--lo-a "$LOA" --hi-a "$HIA" --lo-b "$LOB" --hi-b "$HIB")
    base="$OUT/$tag.$scope"
    t0=$(date +%s)
    (cd "$PY_ROOT" && python3 -m btf_viewer_pkg compare "${traces[@]}" -o "$base.py" --format both ${args[@]+"${args[@]}"} >/dev/null) \
      || { ko "$tag [$scope]: python compare failed"; continue; }
    t1=$(date +%s)
    "${RS[@]}" "${traces[@]}" -o "$base.rs" --format both ${args[@]+"${args[@]}"} >/dev/null || { ko "$tag [$scope]: rust compare failed"; continue; }
    t2=$(date +%s)
    for ext in csv html; do
      if cmp -s "$base.py.$ext" "$base.rs.$ext"; then
        ok "$tag [$scope] $ext ($(wc -c <"$base.py.$ext" | tr -d ' ') bytes; py $((t1 - t0))s rs $((t2 - t1))s)"
        continue
      fi
      seed_ok=""
      for seed in $(seq 1 "$SEEDS"); do
        [ -f "$base.py.s$seed.$ext" ] || (cd "$PY_ROOT" && PYTHONHASHSEED=$seed python3 -m btf_viewer_pkg compare \
          "${traces[@]}" -o "$base.py.s$seed" --format both ${args[@]+"${args[@]}"} >/dev/null) || break
        if cmp -s "$base.py.s$seed.$ext" "$base.rs.$ext"; then seed_ok=$seed; break; fi
      done
      if [ -n "$seed_ok" ]; then
        ok "$tag [$scope] $ext ($(wc -c <"$base.rs.$ext" | tr -d ' ') bytes; hash-order tie: identical to the PYTHONHASHSEED=$seed_ok output)"
      else
        ko "$tag [$scope] $ext differs"; show_byte_diff "$base.py.$ext" "$base.rs.$ext"
      fi
    done
    python3 "$HERE/tools/compare_dump.py" "${traces[@]}" "$base.py.jsonl" ${args[@]+"${args[@]}"} || { ko "$tag [$scope]: python dump failed"; continue; }
    "$RSD" "${traces[@]}" "$base.rs.jsonl" ${args[@]+"${args[@]}"} || { ko "$tag [$scope]: rust dump failed"; continue; }
    if python3 "$HERE/tools/compare_diff.py" "$base.py.jsonl" "$base.rs.jsonl" "$tag [$scope] dump" ${vargs[@]+"${vargs[@]}"} >"$base.diff.txt"; then
      cat "$base.diff.txt"; oks=$((oks + 1)); continue
    fi
    alts=()
    for seed in $(seq 1 "$SEEDS"); do
      PYTHONHASHSEED=$seed python3 "$HERE/tools/compare_dump.py" "${traces[@]}" "$base.py.s$seed.jsonl" ${args[@]+"${args[@]}"} && alts+=("$base.py.s$seed.jsonl")
    done
    if python3 "$HERE/tools/compare_diff.py" "$base.py.jsonl" "$base.rs.jsonl" "$tag [$scope] dump" ${vargs[@]+"${vargs[@]}"} --alt ${alts[@]+"${alts[@]}"}; then
      oks=$((oks + 1))
    else
      bad=$((bad + 1)); fail=1
    fi
  done
done
echo "compare parity: $oks OK, $bad failed (outputs in $OUT)"
exit $fail
