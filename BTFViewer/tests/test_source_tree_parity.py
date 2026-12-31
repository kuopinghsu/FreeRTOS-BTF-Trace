"""Desktop ↔ web guards for the full source-tree parity review.

Each test pins one pair that had drifted: numeric UI tokens, the STI
auto-colour palette, IDLE grey shades, the CPU-load pane cap, the Export
dialog's "none in scope" / "empty" notes and the Task Health deadline keys.
"""
from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg.ui_theme import UI_THEME  # noqa: E402

WEB = BTF_ROOT / "web" / "src"


def _js(rel: str) -> str:
    return (WEB / rel).read_text(encoding="utf-8")


class NumericThemeTokenParity(unittest.TestCase):
    def test_numeric_tokens_match_web(self) -> None:
        js = _js("utils/uiTheme.js")
        for mode, table in UI_THEME.items():
            for key, value in table.items():
                if isinstance(value, bool) or not isinstance(value, (int, float)):
                    continue
                if key in ("ctrl_h", "radius_ctrl", "radius_card"):
                    continue    # those of the Rust app: test_ui_theme_parity
                found = re.findall(rf"\b{re.escape(key)}:\s*([-\d.]+)", js)
                with self.subTest(mode=mode, key=key):
                    self.assertTrue(found, f"{key} missing from uiTheme.js")
                    for v in found:
                        self.assertEqual(float(v), float(value))


class StiPaletteParity(unittest.TestCase):
    def test_web_palette_is_desktop_palette(self) -> None:
        from btf_viewer_pkg.timeline_util import _STI_PALETTE
        js = _js("utils/colors.js")
        m = re.search(r"const STI_PALETTE = \[(.*?)\]", js, re.S)
        self.assertIsNotNone(m)
        web = re.findall(r"'(#[0-9A-Fa-f]{6})'", m.group(1))
        desk = [c if isinstance(c, str) else c.name().upper() for c in _STI_PALETTE]
        self.assertEqual([c.upper() for c in web], [c.upper() for c in desk])


class IdleGreyParity(unittest.TestCase):
    def test_idle_greys_and_index_rule(self) -> None:
        from btf_viewer_pkg.timeline_util import _task_color
        js = _js("utils/colors.js")
        m = re.search(r"const IDLE_GREYS = \[([^\]]*)\]", js)
        self.assertIsNotNone(m)
        greys = [int(x) for x in m.group(1).split(",")]
        self.assertEqual(greys, [180, 160, 140, 120, 100, 80])
        self.assertIn("taskId != null ? taskId : idleTaskIndex(name)", js)
        for name, idx in (("IDLE0", 0), ("IDLE1", 1), ("IDLE7", 7), ("[0/3]IDLE1", 3)):
            with self.subTest(name=name):
                c = _task_color(name)
                v = greys[idx % len(greys)]
                rgb = (c.red(), c.green(), c.blue()) if hasattr(c, "red") else tuple(c)[:3]
                self.assertEqual(rgb, (v, v, v))


class CpuLoadPaneCapParity(unittest.TestCase):
    def test_cap_is_eight_rows_at_current_row_height(self) -> None:
        from btf_viewer_pkg import mainwindow as mw
        self.assertIn("CPU_LOAD_MAX_VISIBLE_ROWS = 8", _js("config.js"))
        self.assertEqual(mw.CPU_LOAD_MAX_VISIBLE_ROWS, 8)
        for row_h in (20, 30, 45):
            with self.subTest(row_h=row_h):
                cap = mw._cpu_load_pane_max_h(row_h)
                self.assertEqual(cap, mw.CPU_LOAD_TITLE_H + 8 * (row_h + mw.CPU_LOAD_ROW_GAP) + 6)
        # Scales with the row height instead of a fixed 480 px.
        self.assertLess(mw._cpu_load_pane_max_h(20), mw._cpu_load_pane_max_h(45))


class ExportDialogNotesParity(unittest.TestCase):
    def test_notes_match_web(self) -> None:
        vue = (WEB / "components" / "ExportDialog.vue").read_text(encoding="utf-8")
        self.assertIn("— none in scope", vue)
        self.assertIn("— empty", vue)
        from btf_viewer_pkg._imports import QApplication
        from btf_viewer_pkg.mainwindow import _ExportDialog
        from btf_viewer_pkg._imports import QLabel
        _app = QApplication.instance() or QApplication([])  # noqa: F841

        def summary(**kw):
            dlg = _ExportDialog(None, **kw)
            texts = [w.text() for w in dlg.findChildren(QLabel)]
            dlg.deleteLater()
            return next(t for t in texts if "Analysis findings" in t)

        empty = summary(has_findings=False, has_investigation=False)
        self.assertIn("Analysis findings — none in scope", empty)
        self.assertIn("Investigation notebook — empty", empty)
        full = summary(has_findings=True, has_investigation=True)
        self.assertNotIn("none in scope", full)
        self.assertNotIn("— empty", full)


class WebSourceParityGuards(unittest.TestCase):
    """Text guards for web-side fixes whose desktop side is the reference."""

    def test_exec_harvest_skips_open_at_end(self) -> None:
        self.assertIn("if (segOpenAtEnd(seg, trace)) continue", _js("utils/uxExplore.js"))

    def test_sync_issue_count_includes_global_issues(self) -> None:
        self.assertIn("syncIssues: syncObjectIssueRows(trace, lo, hi)",
                      _js("utils/workflowAnalysis.js"))

    def test_plot_variability_kinds_match_desktop(self) -> None:
        vue = (WEB / "components" / "StatisticsPanel.vue").read_text(encoding="utf-8")
        m = re.search(r"const PLOT_VARIABILITY_KINDS = new Set\(\[(.*?)\]\)", vue, re.S)
        self.assertIsNotNone(m)
        web = set(re.findall(r"'([a-z_]+)'", m.group(1)))
        py = (BTF_ROOT / "btf_viewer_pkg" / "stats.py").read_text(encoding="utf-8")
        self.assertEqual(web, {
            "exec", "block", "inter", "response", "dispatch", "switch_overhead",
            "irq_latency", "activation", "ready_gap", "idle", "sync_hold",
            "mutex_wait", "concurrency",
        })
        for kind in web:
            self.assertIn(f'"{kind}"', py)

    def test_python_round_sites_use_half_even_on_web(self) -> None:
        self.assertNotIn("Math.round(", _js("utils/timingLatency.js"))
        self.assertIn("roundHalfEven(dwellSamples", _js("utils/migrationAnalysis.js"))
        self.assertIn("roundHalfEven(n / 5)", _js("utils/loadingState.js"))

    def test_svg_export_named_after_trace(self) -> None:
        app = (WEB / "App.vue").read_text(encoding="utf-8")
        self.assertIn("exportBaseName(activeTab.value?.name, 'trace')}.svg", app)
        self.assertNotIn("timeline-export.svg", app)

    def test_f1_opens_shortcuts_on_web(self) -> None:
        app = (WEB / "App.vue").read_text(encoding="utf-8")
        self.assertIn("(e.key === 'F1' && !e.shiftKey", app)
        self.assertIn("? / F1", app)


if __name__ == "__main__":
    unittest.main()


class AiRuntimeParity(unittest.TestCase):
    """Same inputs through desktop and web AI helpers (needs node)."""

    def _node(self, source: str, payload) -> object:
        import json
        import shutil
        import subprocess
        node = shutil.which("node")
        if not node:
            self.skipTest("node is required for Desktop/Web runtime parity")
        proc = subprocess.run(
            [node, "--input-type=module", "-e", source, json.dumps(payload)],
            cwd=BTF_ROOT / "web", capture_output=True, text=True, timeout=60, check=False)
        if proc.returncode != 0:
            self.fail(proc.stderr.strip() or "node failed")
        return json.loads(proc.stdout.strip().splitlines()[-1])

    def test_tool_arg_coercion(self) -> None:
        from btf_viewer_pkg.ai_tools import validate_tool_call
        cases = [
            ["investigate", {"depth": None}], ["investigate", {"depth": "2.5"}],
            ["investigate", {"depth": [3]}], ["investigate", {"depth": "x"}],
            ["detect_anomalies", {"limit": ""}], ["detect_anomalies", {"limit": {}}],
            ["find_similar_investigations", {"limit": "7abc"}],
            ["find_similar_investigations", {"limit": ""}],
            ["generate_experiment_plan", {"limit": "q"}],
            ["investigation_memory", {"limit": [4]}],
            ["find_related_findings", {"window": [], "limit": "4"}],
            ["analyze_periodicity", {"expected": "abc"}],
        ]
        js = self._node(
            "import { validateToolCall } from './src/utils/aiTools.js';"
            "const c = JSON.parse(process.argv[1]);"
            "console.log(JSON.stringify(c.map(([n, a]) => {"
            " const r = validateToolCall(n, a); return [r.args, r.error] })))", cases)
        for (name, args), want in zip(cases, js):
            with self.subTest(name=name, args=args):
                got, err = validate_tool_call(name, args)
                self.assertEqual([got, err], want)

    def test_tool_labels(self) -> None:
        import btf_viewer_pkg.ai_tools as t
        names = sorted({getattr(t, n) for n in dir(t)
                        if n.startswith("AI_TOOL_") and isinstance(getattr(t, n), str)})
        js = self._node(
            "import { summariseToolCall } from './src/utils/aiTools.js';"
            "console.log(JSON.stringify(JSON.parse(process.argv[1]).map(n => summariseToolCall(n, {}))))",
            names)
        for name, want in zip(names, js):
            with self.subTest(name=name):
                self.assertEqual(t.summarise_tool_call(name, {}), want)

    def test_what_if_parse(self) -> None:
        from btf_viewer_pkg.ai_investigation import parse_what_if_change
        texts = ["pin CS[7] to core 1", "pin CS[7] on c3", "pin to 2",
                 "raise priority of MX[27]", "lower priority of group",
                 "reduce mutex contention 30%", "bind CS[7]",
                 "reduce spinlock contention 50% for Net[3]", "raise priority of Ping[5]",
                 "reduce migrations by 80%", "pin Worker-2 to core 1",
                 "pin X from core 0 to core 1", "pin 9 to preferred core",
                 "pin CS[7] and cut its load to 50%", "raise the clock speed"]
        js = self._node(
            "import { parseWhatIfChange } from './src/utils/aiInvestigation.js';"
            "console.log(JSON.stringify(JSON.parse(process.argv[1]).map(t => parseWhatIfChange(t))))",
            texts)
        for text, want in zip(texts, js):
            with self.subTest(text=text):
                self.assertEqual(parse_what_if_change(text), want)
        self.assertEqual(parse_what_if_change("pin CS[7] to core 1")["core"], 1)

    def test_distribution_message_numbers(self) -> None:
        from btf_viewer_pkg.ai_causal import analyze_distribution
        vals = [1.5, 2.25, 3.125, 1000000.0, 2346000.5, 0.6079227138001045, 12345]
        js = self._node(
            "import { analyzeDistribution } from './src/utils/aiCausal.js';"
            "console.log(JSON.stringify(analyzeDistribution(JSON.parse(process.argv[1])).message))",
            vals)
        self.assertEqual(analyze_distribution(values=vals)["message"], js)
        self.assertNotIn("e+", js)

    def test_mermaid_and_smp_omit_unknown(self) -> None:
        from btf_viewer_pkg.ai_case import mermaid_label_with_time
        js = self._node(
            "import { mermaidLabelWithTime } from './src/utils/aiCase.js';"
            "console.log(JSON.stringify([mermaidLabelWithTime('N', null),"
            " mermaidLabelWithTime('N', ''), mermaidLabelWithTime('N', 12.5)]))", None)
        self.assertEqual(js, [mermaid_label_with_time("N", None),
                              mermaid_label_with_time("N", ""),
                              mermaid_label_with_time("N", 12.5)])
        self.assertNotIn("jump:0", js[0])

    def test_tool_result_json_is_compact_utf8(self) -> None:
        from btf_viewer_pkg.ai_tools import format_tool_result_content
        payload = {"ok": True, "message": "Task × Core — 繁體", "n": [1, 2]}
        js = self._node(
            "import { formatToolResultContent } from './src/utils/aiTools.js';"
            "console.log(JSON.stringify(formatToolResultContent(JSON.parse(process.argv[1]))))",
            payload)
        self.assertEqual(format_tool_result_content(payload), js)

    def test_task_aliases_are_order_stable(self) -> None:
        from btf_viewer_pkg.ai_case import anonymize_text
        names = ["Med[267]", "Low[266]", "Hi[265]"]
        js = self._node(
            "import { anonymizeText } from './src/utils/aiCase.js';"
            "const n = JSON.parse(process.argv[1]);"
            "console.log(JSON.stringify(anonymizeText(n.join(' '), n).text))", names)
        res = anonymize_text(" ".join(names), names)
        text = res["text"] if isinstance(res, dict) else res[0]
        self.assertEqual(text, js)


class MatchDesktopFollowUp(unittest.TestCase):
    """Web now follows desktop for these behaviours (needs node)."""

    _node = AiRuntimeParity._node

    def test_jump_time_parser_matches(self) -> None:
        from btf_viewer_pkg.stats import _parse_time_input
        texts = ["1234", "1.5 us", "200ns", "2.5 ms", "0.001 s", "1e3", "1.5e-3 s",
                 "5u", "3m", "7n", "2 µs", "2µ", "-4", "1.", "abc", "2 sec",
                 "1.5 US", "2.5", "0.5", "1.5", " 12 ms ", "+3us", "1,5"]
        js = self._node(
            "import { parseTimeInput } from './src/utils/jumpTime.js';"
            "console.log(JSON.stringify(JSON.parse(process.argv[1]).map(parseTimeInput)))",
            texts)
        for text, want in zip(texts, js):
            with self.subTest(text=text):
                self.assertEqual(_parse_time_input(text), want)
        self.assertEqual(_parse_time_input("2 µs"), 2000)

    def test_format_time_matches(self) -> None:
        from btf_viewer_pkg.timeline_util import _format_time, _format_time_web
        cases = [[480, "us"], [42, "ns"], [0.5, "us"], [1062500, "ns"], [2, "s"],
                 [0.30000000000000004, "us"], [999.9996, "ns"], [-5, "us"], [7, "ms"]]
        js = self._node(
            "import { formatTime } from './src/utils/timeFormat.js';"
            "console.log(JSON.stringify(JSON.parse(process.argv[1]).map(([t, s]) => formatTime(t, s))))",
            cases)
        for (t, scale), want in zip(cases, js):
            with self.subTest(t=t, scale=scale):
                self.assertEqual(_format_time(t, scale), want)
                self.assertEqual(_format_time_web(t, scale), want)

    def test_web_sources_follow_desktop(self) -> None:
        app = (WEB / "App.vue").read_text(encoding="utf-8")
        self.assertIn("cursors.value = removeCursorSlot(cursors.value, idx)", app)
        self.assertEqual(app.count("const cursorNs = (cursors.value || []).find(c => c != null) ?? null"), 2)
        self.assertIn("return 'annotated-snapshot.png'", app)
        tb = (WEB / "components" / "Toolbar.vue").read_text(encoding="utf-8")
        self.assertEqual(tb.count('title="Open BTF trace file  (Ctrl+O)"'), 2)
        self.assertIn("`Zoom to ${formatTimescalePerPx(tspx, 'ns').replace('/px', '/pixel')}`", tb)
        py = (BTF_ROOT / "btf_viewer_pkg" / "mainwindow.py").read_text(encoding="utf-8")
        self.assertIn('"Open BTF trace file  (Ctrl+O)"', py)
        self.assertIn('replace("/px", "/pixel")', py)
        ih = (WEB / "renderer" / "InteractionHandler.js").read_text(encoding="utf-8")
        self.assertIn("this._cursors = compactCursorSlots(cursors, mc)", ih)
        self.assertNotIn("cursors[bestIdx] = null", ih)
        # Click (no drag past 6 px) near a cursor removes it, as desktop view.py.
        self.assertIn("const CURSOR_CLICK_THRESHOLD_PX = 6", ih)
        # Core Time Breakdown row click: Core View + expand + scroll, as desktop
        # _on_stats_core_clicked (a plain highlight matched no task row).
        sp = (WEB / "components" / "StatisticsPanel.vue").read_text(encoding="utf-8")
        self.assertEqual(sp.count("emit('coreClick', row.core)"), 3)
        self.assertIn('@core-click="onAiHighlight"', app)
        self.assertIn("!this._cursorDragMoved) {\n      // Desktop view.mouseReleaseEvent", ih)


class RequestContextParity(unittest.TestCase):
    """"View request context" under each assistant reply, on both apps (needs node)."""

    _node = AiRuntimeParity._node

    def test_formatter_matches_web(self) -> None:
        from btf_viewer_pkg.ai_case import (
            REQUEST_CONTEXT_LINK_LABEL, REQUEST_CONTEXT_MISSING_NOTE,
            format_request_context_text,
        )
        cases = [
            {"mode": "Compact", "language": "English", "scope": "C1–C2",
             "filters": ["Task: A", "Core: 1"], "findingCount": 2,
             "traceTimeUnit": "us", "privacy": "🟢 Local",
             "endpoint": "Ollama · Local", "template": "investigate",
             "summary": "Leading: mutex hold"},
            {"mode": "Balanced", "filters": [], "findingCount": 0},
            {},
            None,
            [1, 2],
        ]
        js = self._node(
            "import { formatRequestContextText, REQUEST_CONTEXT_LINK_LABEL,"
            " REQUEST_CONTEXT_MISSING_NOTE } from './src/utils/aiCase.js';"
            "console.log(JSON.stringify({labels: [REQUEST_CONTEXT_LINK_LABEL,"
            " REQUEST_CONTEXT_MISSING_NOTE], out: JSON.parse(process.argv[1])"
            ".map(formatRequestContextText)}))",
            cases)
        self.assertEqual(js["labels"], [REQUEST_CONTEXT_LINK_LABEL,
                                        REQUEST_CONTEXT_MISSING_NOTE])
        for ctx, want in zip(cases, js["out"]):
            with self.subTest(ctx=ctx):
                self.assertEqual(format_request_context_text(ctx), want)
                if isinstance(ctx, dict):
                    # Desktop stores snake_case keys; same text either way.
                    snake = dict(ctx)
                    for camel, sk in (("findingCount", "finding_count"),
                                      ("traceTimeUnit", "trace_time_unit")):
                        if camel in snake:
                            snake[sk] = snake.pop(camel)
                    self.assertEqual(format_request_context_text(snake), want)

    def test_both_apps_render_and_snapshot(self) -> None:
        panel = (WEB / "components" / "AiAssistantPanel.vue").read_text(encoding="utf-8")
        self.assertIn("window.alert(formatRequestContextText(ctx))", panel)
        self.assertIn("{{ REQUEST_CONTEXT_LINK_LABEL }}", panel)
        desk = (BTF_ROOT / "btf_viewer_pkg" / "ai_assistant.py").read_text(encoding="utf-8")
        # Same snapshot fields as web lastRequestContext, taken at send time.
        for key in ("mode", "language", "scope", "filters", "finding_count",
                    "trace_time_unit", "privacy", "endpoint", "template", "summary"):
            self.assertIn(f'"{key}":', desk.split("self._last_request_context = {", 1)[1]
                          .split("}", 1)[0])
        # Both the final reply and tool-batch replies carry it (web: both pushes).
        self.assertEqual(desk.count("**self._request_context_extra()"), 2)
        self.assertIn('if scheme == "btfctx":', desk)
