"""In-app desktop demo: parse, skip policy, pack discovery (Web lockstep)."""
from __future__ import annotations

import os
import re
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg.demo_inapp import (  # noqa: E402
    SKIP_TAGS,
    DemoPointerOverlay,
    build_variables,
    discover_demo_pack,
    expand_vars,
    load_demo_xml,
    parse_defaults,
    parse_languages,
    parse_steps,
    parse_targets,
    should_hide_native_cursor,
    should_hide_simulated_cursor_on_move,
    should_skip_step,
    silence_demo_media_logs,
    truthy,
    voice_path_candidates,
)
from btf_viewer_pkg.platform import _stderr_line_is_noise  # noqa: E402
from btf_viewer_pkg.parser import _BTF_OPEN_FILTER  # noqa: E402

DEMO_XML = BTF_ROOT / "demos" / "demo_8cores" / "demo" / "script.xml"
WEB_RUNNER = BTF_ROOT / "web" / "src" / "utils" / "demoRunner.js"
WEB_APP = BTF_ROOT / "web" / "src" / "App.vue"
WEB_POINTER = BTF_ROOT / "web" / "src" / "utils" / "demoPointer.js"
DESKTOP_INAPP = BTF_ROOT / "btf_viewer_pkg" / "demo_inapp.py"
DESKTOP_MW = BTF_ROOT / "btf_viewer_pkg" / "mainwindow.py"

_PY_TAG_EQ = re.compile(r'tag == "([^"]+)"')
_PY_TAG_IN = re.compile(r'tag in \(([^)]+)\)')
_JS_TAG_EQ = re.compile(r"tag === '([^']+)'")


def _python_run_action_tags(src: str) -> set[str]:
    m = re.search(r"def _run_action\(self.*?\n    def run\(", src, re.S)
    body = m.group(0) if m else src
    tags = set(_PY_TAG_EQ.findall(body))
    for inner in _PY_TAG_IN.findall(body):
        tags.update(re.findall(r'"([^"]+)"', inner))
    return tags


def _js_run_action_tags(src: str) -> set[str]:
    m = re.search(r"async function runAction\(el\).*?\n  async function run\(", src, re.S)
    body = m.group(0) if m else src
    return set(_JS_TAG_EQ.findall(body))

SAMPLE = """<?xml version="1.0" encoding="UTF-8"?>
<demo name="sample" version="1">
  <meta>
    <title>Sample demo</title>
    <trace>${XML_DIR}/demo.btf.gz</trace>
    <languages default="en">
      <language id="en" label="English"/>
      <language id="zh-tw" label="中文"/>
    </languages>
  </meta>
  <defaults after_voice="1.5" pause="0.8" ai_wait="35" audio_block="false"/>
  <targets>
    <point name="timeline" x="0.42" y="0.42"/>
  </targets>
  <macros>
    <macro name="fit">
      <hotkey keys="mod+0"/>
    </macro>
  </macros>
  <steps>
    <step id="1" title="Open" tags="intro">
      <audio file="${XML_DIR}/voice/01.mp3"/>
      <macro ref="fit"/>
      <view_mode mode="core"/>
      <move target="timeline" duration="0"/>
    </step>
    <step id="2" title="AI" tags="ai" optional="true">
      <confirm prompt="Click template"/>
      <wait ai="true" seconds="35"/>
    </step>
  </steps>
</demo>
"""


class DemoInappParseTests(unittest.TestCase):
    def test_expand_nested_vars(self) -> None:
        vars_ = {"XML_DIR": "/pack", "voice": "${XML_DIR}/voice"}
        self.assertEqual(expand_vars("${voice}/01.mp3", vars_), "/pack/voice/01.mp3")

    def test_parse_sample_xml(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            xml = Path(tmp) / "demo.xml"
            xml.write_text(SAMPLE, encoding="utf-8")
            (Path(tmp) / "demo.btf.gz").write_bytes(b"\x1f\x8b")
            root = load_demo_xml(xml)
            vars_ = build_variables(root, xml)
            self.assertNotIn("languages", vars_)
            # resolve(): macOS TemporaryDirectory is /var/... which is
            # /private/var/... (same as Path.resolve() in build_variables).
            self.assertEqual(
                Path(vars_["trace"]), Path(tmp).resolve() / "demo.btf.gz")
            langs = parse_languages(root)
            self.assertEqual(langs["defaultId"], "en")
            self.assertEqual([x["id"] for x in langs["list"]], ["en", "zh-tw"])
            self.assertEqual(parse_defaults(root)["pause"], 0.8)
            self.assertFalse(bool(parse_defaults(root)["audio_block"]))
            self.assertEqual(parse_targets(root)["timeline"], (0.42, 0.42))
            steps = parse_steps(root)
            self.assertEqual(len(steps), 2)
            self.assertTrue(steps[1]["optional"])

    def test_should_skip_optional_and_tags(self) -> None:
        ai = {"optional": True, "tags": {"ai"}}
        self.assertTrue(should_skip_step(ai, skip_optional=True))
        self.assertTrue(should_skip_step(ai, skip_tags=["ai"]))
        self.assertFalse(should_skip_step(ai))

    def test_skip_tags_match_web(self) -> None:
        js = WEB_RUNNER.read_text(encoding="utf-8")
        m = re.search(r"const SKIP_TAGS = new Set\(\[([^\]]+)\]\)", js)
        self.assertIsNotNone(m)
        web = {
            t.strip().strip("'\"")
            for t in m.group(1).split(",")
            if t.strip()
        }
        self.assertEqual(web, set(SKIP_TAGS))

    def test_voice_path_candidates_strings(self) -> None:
        self.assertEqual(
            voice_path_candidates("voice/01_title.mp3", "zh-TW", "en"),
            [
                "voice/zh-tw/01_title.mp3",
                "voice/01_title.mp3",
                "voice/en/01_title.mp3",
            ],
        )

    def test_a_folder_above_the_demo_is_called_voice(self) -> None:
        self.assertEqual(
            voice_path_candidates("/me/Voice/tour/voice/01_title.mp3", "zh-TW", "en"),
            [
                "/me/Voice/tour/voice/zh-tw/01_title.mp3",
                "/me/Voice/tour/voice/01_title.mp3",
                "/me/Voice/tour/voice/en/01_title.mp3",
            ],
        )

    def test_a_demo_on_a_network_share(self) -> None:
        self.assertEqual(
            voice_path_candidates("\\\\srv\\share\\tour//voice/01_title.mp3", "zh-TW", "en"),
            [
                "//srv/share/tour/voice/zh-tw/01_title.mp3",
                "//srv/share/tour/voice/01_title.mp3",
                "//srv/share/tour/voice/en/01_title.mp3",
            ],
        )

    def test_variables_that_multiply_are_refused(self) -> None:
        meta = "<v0>xxxxxxxxxx</v0>" + "".join(
            f"<v{i}>{('${v%d}' % (i - 1)) * 10}</v{i}>" for i in range(1, 6))
        with tempfile.TemporaryDirectory() as tmp:
            xml = Path(tmp) / "demo.xml"
            xml.write_text(f"<demo><meta>{meta}</meta></demo>", encoding="utf-8")
            with self.assertRaises(ValueError):
                build_variables(load_demo_xml(xml), xml)
        # A long text of its own is fine.
        long = "y" * 200_000
        self.assertEqual(expand_vars(long + "${a}", {"a": "b"}), long + "b")

    def test_discover_demo_pack_xml_and_folder(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            xml = folder / "demo_8cores.xml"
            xml.write_text(SAMPLE, encoding="utf-8")
            btf = folder / "demo.btf.gz"
            btf.write_bytes(b"\x1f\x8b")
            got = discover_demo_pack(str(xml))
            self.assertIsNotNone(got)
            self.assertEqual(Path(got[0]), xml)
            self.assertEqual(Path(got[1]), btf)
            got_dir = discover_demo_pack(str(folder))
            self.assertEqual(got_dir, got)
            self.assertIsNone(discover_demo_pack(str(btf)))

    def test_open_filter_includes_xml_and_btfw(self) -> None:
        primary = _BTF_OPEN_FILTER.split(";;")[0]
        self.assertIn("*.btfw", primary)
        self.assertIn("*.xml", primary)
        self.assertNotIn("*.xtf", _BTF_OPEN_FILTER)

    def test_truthy_matches_web(self) -> None:
        self.assertFalse(truthy("false"))
        self.assertTrue(truthy("true"))
        self.assertTrue(truthy(None, True))


class DemoInappSourceParityTests(unittest.TestCase):
    def test_banner_copy_matches_web(self) -> None:
        app = WEB_APP.read_text(encoding="utf-8")
        py = DESKTOP_INAPP.read_text(encoding="utf-8")
        mw = DESKTOP_MW.read_text(encoding="utf-8")
        self.assertIn("Esc twice to stop", app)
        self.assertIn("Esc twice to stop", py)
        self.assertIn("Paused · Esc twice to stop", app)
        self.assertIn("Paused · Esc twice to stop", py)
        self.assertIn("demo-status-banner", app)
        self.assertIn("demo_status_banner", py)
        self.assertIn("_start_pending_demo", mw)
        self.assertIn("discover_demo_pack", mw)

    def test_runner_maps_same_api_tags(self) -> None:
        py = DESKTOP_INAPP.read_text(encoding="utf-8")
        js = WEB_RUNNER.read_text(encoding="utf-8")
        self.assertEqual(_python_run_action_tags(py), _js_run_action_tags(js))

    def test_notebook_demo_action_lockstep(self) -> None:
        """<notebook open/close/scaffold> drives the Investigation Notebook on
        both Desktop and Web (used by demo_8cores step 23)."""
        py_runner = DESKTOP_INAPP.read_text(encoding="utf-8")
        js_runner = WEB_RUNNER.read_text(encoding="utf-8")
        mw = DESKTOP_MW.read_text(encoding="utf-8")
        app = WEB_APP.read_text(encoding="utf-8")
        xml = DEMO_XML.read_text(encoding="utf-8")

        self.assertIn('tag in ("notebook", "investigation_notebook")', py_runner)
        self.assertIn("tag === 'notebook' || tag === 'investigation_notebook'", js_runner)
        self.assertIn('op in ("notebook", "investigation_notebook")', mw)
        self.assertIn("def _demo_notebook", mw)
        self.assertIn("dlg._add_from_findings_bulk()", mw)
        self.assertIn("openNotebook: async", app)
        self.assertIn("onScaffoldNotebook()", app)
        self.assertIn('"rail_notebook": "notebook"', mw)
        # The shipped tour uses it.
        self.assertIn('<notebook open="true"/>', xml)
        self.assertIn('<notebook scaffold="true"/>', xml)
        self.assertIn('<notebook close="true"/>', xml)

    def test_move_view_desktop_web_lockstep(self) -> None:
        """XML <move_view/> uses the same tags, time rules, and task-centering
        on Desktop and Web (expand one core; do not collapse the rest)."""
        py_runner = DESKTOP_INAPP.read_text(encoding="utf-8")
        js_runner = WEB_RUNNER.read_text(encoding="utf-8")
        mw = DESKTOP_MW.read_text(encoding="utf-8")
        app = WEB_APP.read_text(encoding="utf-8")
        view = (BTF_ROOT / "btf_viewer_pkg" / "view.py").read_text(encoding="utf-8")
        panel = (
            BTF_ROOT / "web" / "src" / "components" / "TimelinePanel.vue"
        ).read_text(encoding="utf-8")

        self.assertIn(
            'tag in ("move_view", "move_viewport", "pan_view")', py_runner)
        self.assertIn('"op": "move_view"', py_runner)
        self.assertIn('("time", "ns", "at")', py_runner)
        self.assertIn("time_omitted", py_runner)
        self.assertIn(
            'self._attr(el, "task", self._attr(el, "name"))', py_runner)

        self.assertIn(
            "tag === 'move_view' || tag === 'move_viewport' || tag === 'pan_view'",
            js_runner)
        self.assertIn("host.moveView", js_runner)
        self.assertIn("timeOmitted", js_runner)
        self.assertIn(
            "'time' in attrib || 'ns' in attrib || 'at' in attrib", js_runner)
        self.assertIn("attr(el, 'task', vars, attr(el, 'name', vars))", js_runner)

        idx = mw.find("def _demo_move_view")
        self.assertGreaterEqual(idx, 0)
        body = mw[idx:mw.find("def _demo_expand_core_for_task", idx)]
        self.assertIn("align_time_start", body)
        self.assertIn("align_row_start", body)
        self.assertIn("time_omitted", body)
        self.assertIn("min(int(s.start)", body)
        self.assertIn("ns <= int(self._trace.time_min)", body)
        self.assertIn("_scroll_view_to_task(mk, center=True)", body)
        self.assertIn("_demo_expand_core_for_task", body)

        aidx = app.find("moveView: async")
        self.assertGreaterEqual(aidx, 0)
        abody = app[aidx:app.find("setCursors: async", aidx)]
        self.assertIn("timeOmitted || emptyTime", abody)
        self.assertIn("minNs(segs.map(s => Number(s.start)))", abody)
        self.assertIn("ns <= tr.timeMin", abody)
        self.assertIn("expandCore", abody)
        self.assertNotIn("expandCoresForMergeKeys", abody)
        self.assertIn("timelinePanelRef.value?.moveView", abody)

        vidx = view.find("def align_row_start")
        self.assertGreaterEqual(vidx, 0)
        vbody = view[vidx:vidx + 400]
        self.assertIn("verticalScrollBar()", vbody)
        self.assertIn("bar.setValue(bar.minimum())", vbody)

        pidx = panel.find("function moveView")
        self.assertGreaterEqual(pidx, 0)
        pbody = panel[pidx:pidx + 900]
        self.assertIn("alignLeft", pbody)
        self.assertIn("viewport.scrollY = 0", pbody)
        self.assertIn("viewport.scrollX = 0", pbody)
        self.assertIn("jumpToNs", pbody)
        self.assertIn("scrollToTask(taskKey)", pbody)
        self.assertNotIn("expandCoresForMergeKeys", pbody)

    def test_show_message_desktop_web_lockstep(self) -> None:
        """XML <show_message/> shows a centered caption, waits, then clears."""
        py_runner = DESKTOP_INAPP.read_text(encoding="utf-8")
        js_runner = WEB_RUNNER.read_text(encoding="utf-8")
        mw = DESKTOP_MW.read_text(encoding="utf-8")
        app = WEB_APP.read_text(encoding="utf-8")

        self.assertIn('tag in ("show_message", "message", "show_msg")', py_runner)
        self.assertIn('"op": "show_message"', py_runner)
        self.assertIn('"op": "clear_message"', py_runner)
        self.assertIn('"animate": animate_clear', py_runner)
        self.assertIn("_wait_interruptible", py_runner)

        self.assertIn(
            "tag === 'show_message' || tag === 'message' || tag === 'show_msg'",
            js_runner)
        self.assertIn("host.showMessage", js_runner)
        self.assertIn("host.clearMessage", js_runner)
        self.assertIn("animateClear", js_runner)

        self.assertIn('op == "show_message"', mw)
        self.assertIn('op == "clear_message"', mw)
        self.assertIn("_demo_show_center_message", mw)
        self.assertIn("DemoMessageOverlay", mw)

        self.assertIn("showMessage: async", app)
        self.assertIn("clearMessage: async", app)
        self.assertIn("demoMessageText", app)
        self.assertIn("demo-message-overlay", app)
        self.assertIn("demo-message-enter-active", app)
        self.assertIn("DEMO_MESSAGE_FADE_MS", app)

        self.assertIn("class DemoMessageOverlay", (
            BTF_ROOT / "btf_viewer_pkg" / "demo_inapp.py"
        ).read_text(encoding="utf-8"))
        self.assertIn("_DEMO_MESSAGE_FADE_MS", (
            BTF_ROOT / "btf_viewer_pkg" / "demo_inapp.py"
        ).read_text(encoding="utf-8"))
        self.assertIn("QGraphicsOpacityEffect", (
            BTF_ROOT / "btf_viewer_pkg" / "demo_inapp.py"
        ).read_text(encoding="utf-8"))
        self.assertIn("demo_message_card", (
            BTF_ROOT / "btf_viewer_pkg" / "demo_inapp.py"
        ).read_text(encoding="utf-8"))
        self.assertIn("heightForWidth", (
            BTF_ROOT / "btf_viewer_pkg" / "demo_inapp.py"
        ).read_text(encoding="utf-8"))

    def test_toolbar_heatmap_live_target_lockstep(self) -> None:
        """<move target="rail_heatmap"/> resolves the activity-rail Heatmap
        button — Heatmap moved off the toolbar in the shell redesign."""
        mw = DESKTOP_MW.read_text(encoding="utf-8")
        app = (BTF_ROOT / "web" / "src" / "App.vue").read_text(encoding="utf-8")
        readme = (BTF_ROOT / "demos" / "README.md").read_text(encoding="utf-8")
        xml = DEMO_XML.read_text(encoding="utf-8")
        self.assertIn('"rail_heatmap": "heatmap"', mw)
        self.assertIn('data-demo-target="rail_heatmap"', app)
        self.assertIn("`rail_heatmap`", readme)
        self.assertIn('name="rail_heatmap"', xml)

    def test_hotkey_and_type_are_skipped(self) -> None:
        py = DESKTOP_INAPP.read_text(encoding="utf-8")
        js = WEB_RUNNER.read_text(encoding="utf-8")
        self.assertIn('"hotkey"', py)
        self.assertIn("'hotkey'", js)
        self.assertIn('"type"', py)
        self.assertIn("keys in (\"esc\", \"escape\")", py)
        self.assertIn("keys === 'esc'", js)

    def test_btfw_demo_open_starts_tour_on_desktop(self) -> None:
        mw = DESKTOP_MW.read_text(encoding="utf-8")
        self.assertIn("self._pending_demo = {", mw)
        self.assertIn("_start_pending_demo", mw)
        # A .btfw demo package routes through the unified workspace opener.
        self.assertIn("_open_workspace_file", mw)
        self.assertIn('ws.get("kind") == "demo"', mw)
        self.assertNotIn("is_xtf_open_path", mw)

    def test_hover_uses_non_deprecated_qhover_ctor(self) -> None:
        py = DESKTOP_INAPP.read_text(encoding="utf-8")
        self.assertIn("QPointF(gp)", py)
        self.assertIn("silence_demo_media_logs", py)
        self.assertIn("qt.multimedia.ffmpeg=false", py)
        self.assertIn("should_hide_simulated_cursor_on_move", py)
        js_ptr = WEB_POINTER.read_text(encoding="utf-8")
        self.assertIn("shouldHideSimulatedCursorOnMove", js_ptr)
        self.assertIn("A parked demo overlay hides as soon as the user moves", js_ptr)


class DemoInappAiCaseTests(unittest.TestCase):
    def test_discover_demo_ai_case_by_convention(self) -> None:
        from btf_viewer_pkg.demo_inapp import discover_demo_ai_case
        with tempfile.TemporaryDirectory(prefix="btf_demo_") as td:
            root = Path(td)
            xml = root / "demo_8cores.xml"
            xml.write_text(SAMPLE, encoding="utf-8")
            (root / "demo_8cores.btf.gz").write_bytes(b"\x1f\x8b")
            self.assertIsNone(discover_demo_ai_case(str(xml)))
            inv = root / "investigation"
            inv.mkdir()
            (inv / "ai_case.json").write_text('{"v": 1, "messages": []}', encoding="utf-8")
            case = discover_demo_ai_case(str(xml))
            self.assertEqual(case, {"v": 1, "messages": []})
            pack = discover_demo_pack(str(root))
            self.assertIsNotNone(pack)


class DemoPointerHideOnMoveTests(unittest.TestCase):
    def test_hide_rules_match_web(self) -> None:
        self.assertFalse(should_hide_native_cursor(["demo"]))
        self.assertFalse(should_hide_native_cursor(["record"]))
        self.assertTrue(
            should_hide_simulated_cursor_on_move({"isTrusted": True}, ["demo"]))
        self.assertFalse(
            should_hide_simulated_cursor_on_move({"isTrusted": False}, ["demo"]))
        self.assertFalse(
            should_hide_simulated_cursor_on_move({"isTrusted": True}, ["record"]))
        self.assertTrue(
            should_hide_simulated_cursor_on_move(
                {"isTrusted": True}, ["demo", "record"]))

    def test_overlay_hides_on_trusted_move_not_synthetic(self) -> None:
        from PySide6.QtCore import QEvent
        from PySide6.QtWidgets import QApplication, QWidget

        app = QApplication.instance() or QApplication(["btf-demo-overlay-test"])
        host = QWidget()
        host.show()
        ov = DemoPointerOverlay(host)
        ov._user_hidden = False
        ov.show()

        class TrustedMove:
            isTrusted = True

            def type(self):
                return QEvent.Type.MouseMove

        ov.eventFilter(host, TrustedMove())
        self.assertTrue(ov._user_hidden)
        self.assertFalse(ov.isVisible())

        ov._user_hidden = False
        ov.show()

        class Synthetic:
            isTrusted = False

            def type(self):
                return QEvent.Type.MouseMove

        ov.eventFilter(host, Synthetic())
        self.assertFalse(ov._user_hidden)
        self.assertTrue(ov.isVisible())
        ov.hide_pointer()
        host.deleteLater()
        _ = app


class DemoMediaLogSilenceTests(unittest.TestCase):
    def test_ffmpeg_pipewire_lines_are_noise(self) -> None:
        samples = (
            "qt.multimedia.ffmpeg: Using Qt multimedia with FFmpeg version 7.1.3 "
            "LGPL version 2.1 or later",
            "[W][15:49:10.560236] pw.conf      | [          conf.c: 1182 "
            "try_load_conf()] can't load config client.conf: No such file or directory",
            "[E][15:49:10.560527] pw.conf      | [          conf.c: 1215 "
            "pw_conf_load_conf_for_context()] can't load config client.conf: "
            "No such file or directory",
            "[aac @ 0x74bdd40015c0] Estimating duration from bitrate, "
            "this may be inaccurate",
            "Input #0, aac, from '/tmp/btf_xtf_zoy5no_u/voice/en/01_title.aac':",
            "  Duration: 00:00:33.56, bitrate: 52 kb/s",
            "  Stream #0:0: Audio: aac (LC), 24000 Hz, mono, fltp, 52 kb/s",
        )
        for line in samples:
            self.assertTrue(_stderr_line_is_noise(line.encode()), line)
        self.assertFalse(_stderr_line_is_noise(b"error: failed to open trace"))

    def test_silence_demo_media_logs_sets_pipewire(self) -> None:
        old_pw = os.environ.pop("PIPEWIRE_DEBUG", None)
        old_rules = os.environ.get("QT_LOGGING_RULES")
        try:
            silence_demo_media_logs()
            self.assertEqual(os.environ.get("PIPEWIRE_DEBUG"), "0")
            self.assertIn(
                "qt.multimedia.ffmpeg=false", os.environ.get("QT_LOGGING_RULES", ""))
        finally:
            if old_pw is None:
                os.environ.pop("PIPEWIRE_DEBUG", None)
            else:
                os.environ["PIPEWIRE_DEBUG"] = old_pw
            if old_rules is None:
                os.environ.pop("QT_LOGGING_RULES", None)
            else:
                os.environ["QT_LOGGING_RULES"] = old_rules


if __name__ == "__main__":
    unittest.main()
