# BTFViewer-Rust — build, run, test and compare with the Python app
#
#   make -C BTFViewer-Rust                    # release build → target/release/btf-viewer
#   make -C BTFViewer-Rust run TRACE=my.btf   # build and open a trace
#   make -C BTFViewer-Rust test               # unit tests
#   make -C BTFViewer-Rust package            # package for this computer → target/package
#   make -C BTFViewer-Rust package-linux-docker # Linux packages, tools from Docker
#   make -C BTFViewer-Rust parity-stats       # one comparison with the Python app
#   make -C BTFViewer-Rust -j4 parity         # all of them

# Windows: recipes are POSIX sh, so pin Git for Windows' sh (see BTFViewer/Makefile).
ifeq ($(OS),Windows_NT)
GIT_SH ?= C:/Program Files/Git/bin/sh.exe
SHELL := $(GIT_SH)
endif

CARGO ?= cargo
DOCKER ?= docker
LINUX_IMAGE ?= btfviewer-rust-linux
# Trace opened by `make run`, relative to this folder.
TRACE ?= ../tracedata/example-8cores.btf.gz
# Traces for `make parity-…`; empty = all of ../tracedata. The parser, compare,
# snapshot, demo, AI report and AI panel (session, settings, testconn) checks
# use fixed input.
TRACES ?=

# tools/ai_evidence_parity.sh → parity-ai-evidence, …
PARITY_SH := $(addprefix parity-,$(subst _,-,$(patsubst tools/%_parity.sh,%,$(wildcard tools/*_parity.sh))))
PARITY_AI := parity-ai-session parity-ai-settings parity-ai-testconn
PARITY := parity-parser $(PARITY_SH) $(PARITY_AI) parity-demo-api

.DEFAULT_GOAL := all

.PHONY: all help build tools debug run check test package package-linux-docker parity $(PARITY) clean

help:
	@echo "BTFViewer-Rust — make targets"
	@echo ""
	@echo "  make              Release build → target/release/btf-viewer"
	@echo "  make debug        Debug build → target/debug/btf-viewer"
	@echo "  make run          Release build, then open TRACE"
	@echo "  make check        Type-check everything, tests included, without building"
	@echo "  make test         Unit tests"
	@echo "  make package      The app and the files it needs → target/package (.zip or .tar.gz)"
	@echo "  make package-linux-docker  Linux .tar.gz and .AppImage; needs Docker only"
	@echo "  make parity       Compare every feature with the Python app (slow; try -j4)"
	@echo "  make clean        Remove target/"
	@echo "  make help         Show this help"
	@echo ""
	@echo "One comparison at a time (needs python3 with PySide6):"
	@for t in $(PARITY); do echo "  make $$t"; done
	@echo ""
	@echo "Variables:"
	@echo "  TRACE=$(TRACE)"
	@echo "  TRACES=\"a.btf b.btf\"  Traces to compare (default: all of ../tracedata;"
	@echo "                    parser, compare, snapshot, demo, AI report and AI panel"
	@echo "                    checks ignore it)"
	@echo "  CARGO=$(CARGO)"

all: build

build:
	$(CARGO) build --release -p btf-viewer

# What only the comparisons with the Python app need → target/tools/btf-*.
tools:
	$(CARGO) build --profile tools -p btf-core --features parity-tools --bins

debug:
	$(CARGO) build -p btf-viewer

run:
	$(CARGO) run --release -p btf-viewer -- "$(TRACE)"

check:
	$(CARGO) check --workspace --all-targets --features btf-core/parity-tools

test:
	$(CARGO) test --release --workspace

package:
	packaging/package.sh

# Made in an old Linux (packaging/linux.Dockerfile), so that they start on any
# newer one. DOCKER_DEFAULT_PLATFORM=linux/amd64 or linux/arm64 picks the
# processor; without it, they are for the one of this computer.
package-linux-docker:
	$(DOCKER) build -t $(LINUX_IMAGE) -f packaging/linux.Dockerfile packaging
	MSYS_NO_PATHCONV=1 $(DOCKER) run --rm --user "$$(id -u):$$(id -g)" \
		--mount "type=bind,source=$(CURDIR)/..,target=/work" -w /work/BTFViewer-Rust $(LINUX_IMAGE)

parity: $(PARITY)

# cargo replaces its programs on every build, also unchanged ones, so with -j
# one check could remove a program another is about to start: build them once
# here and keep the scripts from doing it again.
$(PARITY): build tools
$(PARITY): export SKIP_BUILD = 1

parity-parser:
	tools/parity_check.sh

$(PARITY_SH): parity-%:
	tools/$(subst -,_,$*)_parity.sh $(if $(filter compare snapshot ai-report,$*),,$(TRACES))

# These talk to a mock server on 127.0.0.1 only.
parity-ai-session:
	python3 tools/ai_session_parity.py ../tracedata/example-4cores.btf.gz --trace-b ../tracedata/example-8cores.btf.gz

parity-ai-settings parity-ai-testconn: parity-%:
	python3 tools/$(subst -,_,$*)_parity.py

# Sends the same demo actions to both apps; the Rust window shows on screen.
parity-demo-api:
	python3 tools/demo_api_parity.py

clean:
	$(CARGO) clean
