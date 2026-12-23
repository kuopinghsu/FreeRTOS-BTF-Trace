"""Desktop Qt stylesheets use the corner-radius scale of the desktop apps (Rust theme.rs)."""
from __future__ import annotations

import ast
import re
import sys
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

PKG = BTF_ROOT / "btf_viewer_pkg"
# Exported HTML reports (html_report.py, stats_html.py, parser.py) keep their own look.
QT_MODULES = ("ai_assistant.py", "stats.py", "mainwindow.py", "demo_inapp.py",
              "graphics_items.py", "config.py", "cli.py", "timeline_util.py")
EXPORT_FUNCS = {"write_statistics_html_report"}
RADIUS = re.compile(r"border(?:-(?:top|bottom)-(?:left|right))?-radius\s*:\s*([^;\"'}]+)")


def _config_consts() -> dict[str, int]:
    tree = ast.parse((PKG / "config.py").read_text(encoding="utf-8"))
    out = {}
    for node in tree.body:
        if isinstance(node, ast.Assign) and isinstance(node.value, ast.Constant):
            for t in node.targets:
                if isinstance(t, ast.Name) and t.id.startswith("UI_RADIUS_"):
                    out[t.id] = node.value.value
    return out


class RadiusScaleTests(unittest.TestCase):
    def test_scale_matches_the_rust_app(self) -> None:
        consts = _config_consts()
        theme = (BTF_ROOT.parent / "BTFViewer-Rust/crates/btf-viewer/src/theme.rs").read_text(encoding="utf-8")
        for name, rust in (("SM", "R_SM"), ("MD", "R_MD"), ("LG", "R_LG"), ("XL", "R_WIN")):
            self.assertRegex(theme, rf"const {rust}: f32 = {consts[f'UI_RADIUS_{name}']}\.0;")

    def test_qt_stylesheet_radii_are_on_the_scale(self) -> None:
        # Also half the height of what is round: grips, bars, boxes and handles.
        allowed = {0, 2, 4, 8, 15, *_config_consts().values()}
        offenders = []
        for name in QT_MODULES:
            src = (PKG / name).read_text(encoding="utf-8")
            skip = [(n.lineno, n.end_lineno) for n in ast.walk(ast.parse(src))
                    if isinstance(n, ast.FunctionDef) and n.name in EXPORT_FUNCS]
            for i, line in enumerate(src.splitlines(), 1):
                if any(a <= i <= b for a, b in skip):
                    continue
                for m in RADIUS.finditer(line):
                    for px in re.findall(r"(\d+(?:\.\d+)?)px", m.group(1)):
                        if float(px) not in allowed:
                            offenders.append(f"{name}:{i}: {m.group(0).strip()}")
        self.assertEqual(offenders, [])

    def test_theme_tokens_on_the_scale(self) -> None:
        from btf_viewer_pkg.ui_theme import UI_THEME
        allowed = set(_config_consts().values())
        for theme in UI_THEME.values():
            self.assertIn(theme["radius_ctrl"], allowed)
            self.assertIn(theme["radius_card"], allowed)


if __name__ == "__main__":
    unittest.main()
