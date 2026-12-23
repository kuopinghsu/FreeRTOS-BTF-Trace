#!/usr/bin/env bash
# `ai-test` parity: the AI benchmark command of the Python app vs
# btf_core::ai::benchmark (btf-ai-test-dump), offline and against a mock
# server on 127.0.0.1. No trace is needed and no real host is asked.
#
#   tools/ai_test_parity.sh                  # every case
#   VERBOSE=1 tools/ai_test_parity.sh        # unified diff per failing case
#   ONLY=live tools/ai_test_parity.sh        # cases whose name contains the text
#   AI_TEST_PARITY_OUT=dir                   # keep the files (default: a temp folder)
#   PROFILE=debug                            # use the debug build
#   PY_ROOT=.../BTFViewer                    # Python package location
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
PROFILE="${PROFILE:-tools}"
FLAG=(--features parity-tools); [ "$PROFILE" = debug ] || FLAG+=(--profile "$PROFILE")
[ -n "${SKIP_BUILD:-}" ] || cargo build ${FLAG[@]+"${FLAG[@]}"} -q --offline -p btf-core --bin btf-ai-test-dump --manifest-path "$HERE/Cargo.toml" || exit 1
exec python3 "$HERE/tools/ai_test_parity.py" "$HERE/target/$PROFILE/btf-ai-test-dump"
