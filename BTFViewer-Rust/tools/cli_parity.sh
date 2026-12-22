#!/usr/bin/env bash
# Command line parity: `btf-viewer-rs report …`, `compare …` and so on vs the
# Python app: what is printed, the exit code and every file written. Pictures
# are compared by their size only; `ai-test` has tools/ai_test_parity.sh.
# Nothing leaves the machine: `analyze --ai` asks a server on 127.0.0.1.
#
#   tools/cli_parity.sh                  # every case, about a minute
#   ONLY=verify tools/cli_parity.sh      # cases whose name contains the text
#   VERBOSE=1 tools/cli_parity.sh        # longer differences
#   CLI_PARITY_OUT=dir                   # keep the files (default: a temp folder)
#   JOBS=4                               # cases at the same time (default 8)
#   TRACEDATA=dir PY_ROOT=.../BTFViewer  # other places
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
[ -n "${SKIP_BUILD:-}" ] || cargo build --release -q --offline -p btf-viewer --bin btf-viewer-rs --manifest-path "$HERE/Cargo.toml" || exit 1
exec python3 "$HERE/tools/cli_parity.py" "$HERE/target/release/btf-viewer-rs"
