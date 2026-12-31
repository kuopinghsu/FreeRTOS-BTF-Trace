"""Export ▸ Anonymize actually rewrites the embedded / sliced ``.btf`` text.

Regression: the desktop alias map was keyed on the decorated display name
(``Runner[1]``) which never matches the raw BTF token (``[0/0001]Runner``), so
the embedded trace kept its real task names.  It must key on the **bare** name,
same as the web ``traceTaskAliasMap``.
"""
from __future__ import annotations

import sys
import tempfile
import types
import unittest
import zipfile
from pathlib import Path
from unittest.mock import create_autospec, patch

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

import tests  # noqa: F401,E402 — keeps the settings of the user out
from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.anonymize_export import anonymize_btf_text  # noqa: E402
from btf_viewer_pkg.view import TimelineView  # noqa: E402
from btf_viewer_pkg.workspace import open_workspace  # noqa: E402

APP = (BTF_ROOT / "web" / "src" / "App.vue").read_text("utf-8")
SP = (BTF_ROOT / "web" / "src" / "components" / "StatisticsPanel.vue").read_text("utf-8")
PY = (BTF_ROOT / "btf_viewer_pkg" / "anonymize_export.py").read_text("utf-8")
JS = (BTF_ROOT / "web" / "src" / "utils" / "anonymizeExport.js").read_text("utf-8")

# task_repr holds decorated raw reprs; the alias map must reduce them to bare
# names (Runner, Worker, CS) — IDLE / TICK excluded.
_TASK_REPR = {
    "k1": "[0/0001]Runner",
    "k2": "Worker[7]",
    "k3": "Sensor(0x9)",
    "k4": "[1/0002]IDLE0",
    "k5": "TICK",
}


class AliasMapKeysBareNamesTests(unittest.TestCase):
    def _map(self):
        fake = types.SimpleNamespace(_trace=types.SimpleNamespace(task_repr=_TASK_REPR))
        return MainWindow._export_task_alias_map(fake)

    def test_keys_are_bare_names_sorted(self):
        self.assertEqual(self._map(), {
            "Runner": "Task-1", "Sensor": "Task-2", "Worker": "Task-3",
        })

    def test_tasks_that_never_ran_are_aliased_last(self):
        note = types.SimpleNamespace(target="task", note="delete Gone[8]")
        fake = types.SimpleNamespace(_trace=types.SimpleNamespace(
            task_repr=_TASK_REPR,
            task_create_repr={"k1": "[0/0001]Runner", "k9": "[0/0009]Assistant"},
            sti_events=[note]))
        amap = MainWindow._export_task_alias_map(fake)
        self.assertEqual(amap, {**self._map(), "Assistant": "Task-4", "Gone": "Task-5"})

    def test_rewrites_the_raw_btf_token_forms(self):
        amap = self._map()
        line = (
            "1013196,Core_0,0,T,[0/0001]Runner,0,preempt,create pri:4\n"
            "1013200,Core_0,0,T,Worker[7],0,resume,\n"
            "1013300,Core_0,0,T,[1/0002]IDLE0,0,preempt,\n"
        )
        out = anonymize_btf_text(line, amap)
        self.assertIn("[0/0001]Task-1,", out)   # name gone, ids kept
        self.assertIn("Task-3[7]", out)
        self.assertIn("IDLE0", out)             # idle untouched
        self.assertNotIn("Runner", out)
        self.assertNotIn("Worker", out)


class WorkspaceExportTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.trace = self.root / "trace.btf"
        self.raw = b"0,Core_0,0,T,Runner,0,resume,\n"
        self.trace.write_bytes(self.raw)
        self.window = types.SimpleNamespace(
            _trace=types.SimpleNamespace(),
            _current_file=str(self.trace),
            _active_tab=None,
            _load_in_progress=False,
            _export_task_alias_map=lambda: {"Runner": "Task-1"},
            _workspace_view_state=lambda tab: {"findQuery": "Runner"},
            statusBar=lambda: types.SimpleNamespace(showMessage=lambda *args: None),
        )

    def export(self, embed=True, anonymize=False):
        path = self.root / "export.btfw"
        with patch("btf_viewer_pkg.mainwindow.QFileDialog.getSaveFileName",
                   return_value=(str(path), "")):
            MainWindow._run_workspace_export(self.window, embed, anonymize=anonymize)
        return path

    def test_anonymized_view_state_uses_trace_aliases(self):
        workspace = open_workspace(self.export(anonymize=True))
        self.assertIn(b"Task-1", workspace["trace_bytes"])
        self.assertEqual(workspace["view_state"]["findQuery"], "Task-1")

    def test_ai_panel_is_told_when_names_are_replaced(self):
        for anonymize in (True, False):
            with self.subTest(anonymize=anonymize):
                self.window._ai_panel = types.SimpleNamespace(
                    workspace_ai_case=lambda *, anonymize: {"said": f"Runner {anonymize}"})
                case = open_workspace(self.export(anonymize=anonymize))["ai_case"]
                self.assertEqual(
                    case["said"], "Task-1 True" if anonymize else "Runner False")

    def test_report_keeps_labels_whole_only_when_names_are_replaced(self):
        for anonymize in (True, False):
            with self.subTest(anonymize=anonymize):
                stats = types.SimpleNamespace(
                    build_statistics_html=lambda *, full_labels: f"<p>Runner {full_labels}</p>")
                self.window._stats_panel = stats
                report = open_workspace(self.export(anonymize=anonymize))["report_html"]
                self.assertEqual(
                    report, "<p>Task-1 True</p>" if anonymize else "<p>Runner False</p>")

    def test_export_embeds_only_the_selected_zip_member(self):
        archive = self.root / "traces.btf.zip"
        with zipfile.ZipFile(archive, "w") as zf:
            zf.writestr("other.btf", self.raw.replace(b"Runner", b"Other"))
            zf.writestr("nested/selected.btf", self.raw)
        self.window._current_file = f"{archive}::nested/selected.btf"
        workspace = open_workspace(self.export())
        self.assertTrue(workspace["trace_embedded"])
        self.assertEqual(workspace["trace_bytes"], self.raw)

    def test_referenced_workspace_stages_state_for_its_trace(self):
        path = self.export(embed=False)
        opened = []
        self.window._open_file = opened.append
        MainWindow._open_workspace_file(self.window, str(path))
        # The temp folder may be a symlink (macOS: /var -> /private/var).
        self.assertEqual([Path(p).resolve() for p in opened], [self.trace.resolve()])
        self.assertEqual(self.window._pending_workspace["view_state"]["findQuery"], "Runner")
        self.assertEqual(Path(self.window._pending_workspace_path).resolve(), self.trace.resolve())


class PerfettoViewportTests(unittest.TestCase):
    """Regression: the viewport scope raised AttributeError before saving."""

    def test_exports_the_visible_range_of_the_timeline(self):
        view = create_autospec(TimelineView, instance=True)
        view._scene = object()
        view._visible_time_ns_range.return_value = (120, 480)
        window = create_autospec(MainWindow, instance=True)
        window._trace, window._view, window._current_file = object(), view, "t.btf"
        with patch("btf_viewer_pkg.mainwindow.QFileDialog.getSaveFileName",
                   return_value=("out.json", "")), \
                patch("btf_viewer_pkg.mainwindow.export_perfetto") as export:
            MainWindow._run_perfetto_export(window, "viewport")
            export.assert_called_once_with(window._trace, "out.json", lo=120, hi=480)
            # The names are replaced before anything is written.
            window._export_task_alias_map.return_value = {"Runner": "Task-1"}
            MainWindow._run_perfetto_export(window, "viewport", anonymize=True)
        export.assert_called_with(
            window._trace, "out.json", lo=120, hi=480, alias_map={"Runner": "Task-1"})


class WebParityTests(unittest.TestCase):
    def test_both_sides_key_on_the_bare_task_name(self):
        self.assertIn("_parse_task_name(str(raw))[2]", PY)
        self.assertIn("parseTaskName(String(raw)).name", JS)

    def test_web_exports_share_one_map(self):
        # A report numbered differently from the trace beside it would mislead.
        self.assertEqual(APP.count("traceTaskAliasMap(trace.value)"), 2)
        # (The slice is of the trace it started with, also when the tab changes.)
        self.assertEqual(APP.count("traceTaskAliasMap(tr)"), 1)
        self.assertIn("reportTextAnonymizer(traceTaskAliasMap(props.trace))", SP)

    def test_web_workspace_aliases_the_view_state(self):
        # Find text, mark labels and the highlighted task can all hold a name.
        self.assertIn("viewState: anon(viewState)", APP)


if __name__ == "__main__":
    unittest.main()
