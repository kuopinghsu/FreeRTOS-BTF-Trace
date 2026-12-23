"""The single file ``builds/btf_viewer.py`` has every name it uses.

The bundler drops the imports of the modules and puts its own list in front. A
name that is missing there fails only when the line that uses it runs, and only
in the bundle: the package itself works.
"""
from __future__ import annotations

import ast
import builtins
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT / "scripts") not in sys.path:
    sys.path.insert(0, str(ROOT / "scripts"))

import bundle_viewer  # noqa: E402


def _imported(tree: ast.AST) -> set:
    return {(a.asname or a.name).split(".")[0] for n in ast.walk(tree)
            if isinstance(n, (ast.Import, ast.ImportFrom)) for a in n.names}


def _defined(tree: ast.AST) -> set:
    names = _imported(tree)
    for n in ast.walk(tree):
        if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            names.add(n.name)
        elif isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store):
            names.add(n.id)
        elif isinstance(n, ast.arg):
            names.add(n.arg)
        elif isinstance(n, ast.ExceptHandler) and n.name:
            names.add(n.name)
    return names


class BundleNamesTests(unittest.TestCase):
    def test_bundle_imports_what_the_package_imports(self) -> None:
        package = _imported(ast.parse((ROOT / "btf_viewer_pkg" / "_imports.py").read_text(encoding="utf-8")))
        bundle = _imported(ast.parse(bundle_viewer.SHARED_IMPORTS))
        self.assertEqual(sorted(package - bundle - {"annotations"}), [])

    def test_every_name_in_the_bundle_is_defined(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "btf_viewer.py"
            bundle_viewer.bundle(ROOT / "btf_viewer_pkg", out, ROOT / "builds" / "btf_viewer.py")
            tree = ast.parse(out.read_text(encoding="utf-8"))
        known = _defined(tree) | set(dir(builtins)) | {"__file__"}
        missing = {f"{n.id} (line {n.lineno})" for n in ast.walk(tree)
                   if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Load) and n.id not in known}
        self.assertEqual(sorted(missing), [])


if __name__ == "__main__":
    unittest.main()
