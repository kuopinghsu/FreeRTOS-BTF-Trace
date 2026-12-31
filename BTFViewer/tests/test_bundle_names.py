"""The single file ``builds/btf_viewer.py`` has every name it uses.

The bundler drops the imports of the modules and puts its own list in front. A
name that is missing there fails only when the line that uses it runs, and only
in the bundle: the package itself works.
"""
from __future__ import annotations

import ast
import builtins
import importlib.util
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT / "scripts") not in sys.path:
    sys.path.insert(0, str(ROOT / "scripts"))

if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

import bundle_viewer  # noqa: E402
from btf_viewer_pkg import ai_causal, ai_planner, investigation_findings, stats_html  # noqa: E402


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

    def test_name_clashes_are_found(self) -> None:
        clashes = bundle_viewer.name_clashes({
            "a": "def _same():\n    return 1\n\ndef _other():\n    return 1\n_X = 1\n",
            "b": "def _same():\n    return 1\n\ndef _other():\n    return 2\ntry:\n    _X = 2\nexcept OSError:\n    pass\n",
        })
        self.assertEqual(clashes, ["_X (a, b)", "_other (a, b)"])

    def test_bundle_gives_the_answers_of_the_package(self) -> None:
        """A helper of one module must not replace one of the same name elsewhere."""
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "btf_viewer.py"
            bundle_viewer.bundle(ROOT / "btf_viewer_pkg", out, ROOT / "builds" / "btf_viewer.py")
            spec = importlib.util.spec_from_file_location("btf_viewer_bundle_under_test", out)
            bundled = importlib.util.module_from_spec(spec)
            sys.modules[spec.name] = bundled
            self.addCleanup(sys.modules.pop, spec.name, None)
            spec.loader.exec_module(bundled)
        findings = [
            {"id": "1", "severity": "error", "title": "Mutex contention on 0x80",
             "text": "Control[9] waited 40 ms", "task": "Control[9]", "duration": 40.0},
            {"id": "2", "severity": "warning", "title": "Preemption by Logger[3]",
             "text": "Control[9] preempted 5 ms", "task": "Control[9]", "duration": 5.0},
        ]
        for module, name in ((ai_causal, "decompose_response_time"), (ai_causal, "rank_root_causes"),
                             (ai_planner, "assess_evidence_sufficiency"),
                             (ai_planner, "generate_experiment_plan")):
            self.assertEqual(getattr(bundled, name)(findings), getattr(module, name)(findings), name)
        twice = [
            {"id": "a", "rule_id": "r", "severity": "error", "title": "e", "entities": ["T[1]"]},
            {"id": "b", "rule_id": "r", "severity": "info", "title": "i", "entities": ["T[1]"]},
        ]
        self.assertEqual(bundled.dedupe_investigation_findings(twice),
                         investigation_findings.dedupe_investigation_findings(twice))
        self.assertEqual(bundled.html_kpi("n", 0), stats_html.html_kpi("n", 0))


if __name__ == "__main__":
    unittest.main()
