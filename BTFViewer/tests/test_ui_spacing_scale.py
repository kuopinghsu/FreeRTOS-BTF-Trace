"""Desktop Qt stylesheet spacing uses the shared scale (web --sp-* parity)."""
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
SPACING = re.compile(r"(?<![\w-])(?:padding|margin|spacing)(?:-(?:top|right|bottom|left))?\s*:\s*([0-9][^;\"'}]*)")


def _scale() -> dict[str, int]:
    tree = ast.parse((PKG / "config.py").read_text(encoding="utf-8"))
    return {t.id: n.value.value for n in tree.body if isinstance(n, ast.Assign)
            and isinstance(n.value, ast.Constant)
            for t in n.targets if isinstance(t, ast.Name) and t.id.startswith("UI_SP_")}


class SpacingScaleTests(unittest.TestCase):
    def test_scale_matches_web_tokens(self) -> None:
        app = (BTF_ROOT / "web/src/App.vue").read_text(encoding="utf-8")
        scale = _scale()
        self.assertEqual(len(scale), 10)
        for name, px in scale.items():
            self.assertRegex(app, rf"--sp-{name[len('UI_SP_'):].lower()}:\s*{px}px;")

    def test_qt_stylesheet_spacing_is_on_the_scale(self) -> None:
        allowed = set(_scale().values())
        offenders = []
        for name in QT_MODULES:
            src = (PKG / name).read_text(encoding="utf-8")
            skip = [(n.lineno, n.end_lineno) for n in ast.walk(ast.parse(src))
                    if isinstance(n, ast.FunctionDef) and n.name in EXPORT_FUNCS]
            for i, line in enumerate(src.splitlines(), 1):
                if any(a <= i <= b for a, b in skip):
                    continue
                for m in SPACING.finditer(line):
                    for px in re.findall(r"(?<![\d.-])(\d+(?:\.\d+)?)px", m.group(1)):
                        if 1 < float(px) <= 32 and float(px) not in allowed:
                            offenders.append(f"{name}:{i}: {m.group(0).strip()}")
        self.assertEqual(offenders, [])

    def test_qt_layout_margins_are_on_the_scale(self) -> None:
        """setContentsMargins / setSpacing literals use the same scale (0/1 allowed)."""
        calls = {"setContentsMargins", "setSpacing", "setHorizontalSpacing",
                 "setVerticalSpacing", "addSpacing", "setMargin"}
        allowed = {0, 1, *_scale().values()}
        offenders = []
        for path in sorted([*PKG.glob("*.py"), *PKG.glob("*/*.py")]):
            for n in ast.walk(ast.parse(path.read_text(encoding="utf-8"))):
                if (isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute)
                        and n.func.attr in calls):
                    for a in n.args:
                        if (isinstance(a, ast.Constant) and type(a.value) is int
                                and a.value <= 32 and a.value not in allowed):
                            offenders.append(f"{path.name}:{n.lineno}: {n.func.attr}({a.value})")
        self.assertEqual(offenders, [])

    def test_theme_spacing_tokens_on_the_scale(self) -> None:
        from btf_viewer_pkg.ui_theme import UI_THEME
        allowed = set(_scale().values())
        for theme in UI_THEME.values():
            for k, v in theme.items():
                if k.startswith("sp_"):
                    self.assertIn(v, allowed, k)


if __name__ == "__main__":
    unittest.main()
