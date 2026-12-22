#!/usr/bin/env python3
"""The command line of the Python app for `cli_parity.py`: called
`btf-viewer-rs`, and with the settings file named in BTF_VIEWER_RC."""
import argparse
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.environ.get("PY_ROOT") or os.path.join(HERE, "..", "..", "BTFViewer"))
from btf_viewer_pkg.platform import _configure_qt_startup, _platform_preflight  # noqa: E402

_platform_preflight()
# Without a command the app would open a window, and says so when it cannot.
_configure_qt_startup(["btf_viewer.py", "info"])
from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()
from btf_viewer_pkg import cli, stats  # noqa: E402

stats._RcSettings.RC_PATH = os.environ["BTF_VIEWER_RC"]
_init = argparse.ArgumentParser.__init__


def init(self, *a, **k):
    if k.get("prog"):
        k["prog"] = k["prog"].replace("btf_viewer.py", "btf-viewer-rs")
    _init(self, *a, **k)


argparse.ArgumentParser.__init__ = init
if __name__ == "__main__":
    # The Rust app's help says it without Qt.
    out, sys.stdout.write = sys.stdout.write, lambda s: out(s.replace("(desktop only — no GUI, no Qt window)", "(no window is opened)"))
    cli.main()
