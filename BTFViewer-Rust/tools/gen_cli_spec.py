#!/usr/bin/env python3
"""Generate crates/btf-core/src/cli/spec.json from btf_viewer_pkg/cli.py: the
options, usage lines and help pages of the command line. Run from
BTFViewer-Rust/: python3 tools/gen_cli_spec.py
"""
import argparse, json, os, sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "BTFViewer"))
# What argparse uses when it does not write to a terminal.
os.environ["COLUMNS"] = "80"
os.environ["NO_COLOR"] = "1"
import btf_viewer_pkg._bootstrap as b; b.install()
from btf_viewer_pkg import cli

PROG = "btf-viewer-rs"
_init = argparse.ArgumentParser.__init__


def init(self, *a, **k):
    if k.get("prog"):
        k["prog"] = k["prog"].replace("btf_viewer.py", PROG)
    _init(self, *a, **k)


argparse.ArgumentParser.__init__ = init
top, subs = cli._make_arg_parser()

# There is no Qt here, and no Python file to run.
WORDS = [("(desktop only — no GUI, no Qt window)", "(no window is opened)")]


def words(s):
    for a, c in WORDS:
        s = s.replace(a, c)
    assert "btf_viewer.py" not in s and "Qt" not in s, s
    return s


def action(a):
    d = {"dest": a.dest, "flags": a.option_strings, "required": bool(a.required)}
    if isinstance(a, argparse._HelpAction):
        d["kind"] = "help"
    elif isinstance(a, cli._ListMetricsAction):
        d["kind"] = "metrics"
    elif isinstance(a, argparse._StoreTrueAction):
        d["kind"] = "true"
    elif isinstance(a, argparse._StoreFalseAction):
        d["kind"] = "false"
    else:
        assert isinstance(a, argparse._StoreAction) and a.nargs in (None, "+"), a
        d["kind"] = "int" if a.type is int else "str"
        if a.nargs:
            d["nargs"] = a.nargs
        if a.choices:
            d["choices"] = list(a.choices)
        if a.default is not None:
            d["default"] = a.default
        d["name"] = "/".join(a.option_strings) or a.metavar or a.dest
    return d


spec = {"prog": PROG, "help": words(top.format_help()), "commands": {}}
for name, p in subs.items():
    spec["commands"][name] = {
        "usage": p.format_usage(), "help": words(p.format_help()),
        "args": [action(a) for a in p._actions],
    }
out = os.path.join(HERE, "..", "crates", "btf-core", "src", "cli", "spec.json")
os.makedirs(os.path.dirname(out), exist_ok=True)
with open(out, "w", encoding="utf-8") as fh:
    json.dump(spec, fh, ensure_ascii=False, indent=1)
    fh.write("\n")
print(os.path.relpath(out), os.path.getsize(out))
