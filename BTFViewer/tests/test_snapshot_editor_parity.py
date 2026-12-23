"""The Snapshot Editors of the desktop and the web app say and show the same."""
from __future__ import annotations

import json
import os
import shutil
import subprocess
import unittest
from pathlib import Path

try:
    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    from btf_viewer_pkg._bootstrap import install

    install()
    from btf_viewer_pkg import config
    from btf_viewer_pkg.stats import SnapshotEditorDialog as Editor
    _HAS_QT = True
except (ImportError, ModuleNotFoundError):
    _HAS_QT = False

UTILS = Path(__file__).resolve().parents[1] / "web/src/utils"
READ = """
const text = await import(process.argv[1] + '/snapshotEditorText.js')
const { SNAP_ICONS } = await import(process.argv[1] + '/snapshotEditorIcons.js')
console.log(JSON.stringify({ ...text, SNAP_ICONS }))
"""


@unittest.skipUnless(_HAS_QT, "PySide6 required")
@unittest.skipUnless(shutil.which("node"), "node required")
class SnapshotEditorParityTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        out = subprocess.run(["node", "--input-type=module", "-e", READ, UTILS.as_uri()],
                             capture_output=True, text=True, encoding="utf-8", check=True)
        cls.web = json.loads(out.stdout)

    def test_tools(self) -> None:
        keys = {tool: chr(key) for key, tool in Editor._TOOL_KEYS.items()}
        self.assertEqual(
            [(t["id"], t["key"], t["name"], t["hint"]) for t in self.web["TOOLS"]],
            [(t, keys[t], Editor._TOOL_NAMES[t], Editor._TOOL_HINTS[t]) for t in Editor._TOOLS])
        self.assertEqual(tuple(self.web["TOOL_GROUPS"]), Editor._RAIL_SEPS)

    def test_hints_of_the_shapes(self) -> None:
        self.assertEqual(self.web["SHAPE_HINTS"], Editor._SHAPE_HINTS)

    def test_shortcuts(self) -> None:
        self.assertEqual(self.web["SHORTCUTS"], json.loads(json.dumps(Editor._SHORTCUTS)))

    def test_colors(self) -> None:
        self.assertEqual(self.web["COLORS"], [
            [config._SNAP_PRESET_COLORS[i], config._SNAP_COLOR_NAMES[i]] for i in config._SNAP_COLOR_ORDER])

    def test_icons(self) -> None:
        self.assertEqual(self.web["SNAP_ICONS"], config._SNAP_ICONS)


if __name__ == "__main__":
    unittest.main()
