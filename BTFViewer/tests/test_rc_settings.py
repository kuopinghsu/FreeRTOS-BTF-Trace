"""The settings file: several windows share it, and a damaged one is no reason
not to start."""
from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

BTF_ROOT = Path(__file__).resolve().parent.parent
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

import tests  # noqa: F401,E402 — keeps the settings of the user out
from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import stats as _stats  # noqa: E402
from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.parser import TraceBookmark  # noqa: E402


class RcFileTests(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.rc = Path(tmp.name) / "btf_viewer.rc"
        patch = mock.patch.object(_stats._RcSettings, "RC_PATH", str(self.rc))
        patch.start()
        self.addCleanup(patch.stop)

    def _window(self) -> SimpleNamespace:
        """What MainWindow's marks code needs of a window."""
        win = SimpleNamespace(_settings=_stats._RcSettings(), _trace=None,
                              _rebuild_bookmark_list=lambda: None,
                              _rebuild_annotation_list=lambda: None)
        for name in ("_trace_state_key", "_persist_trace_state", "_load_trace_state"):
            setattr(win, name, getattr(MainWindow, name).__get__(win))
        return win

    @staticmethod
    def _mark(win, path: str, *labels: str) -> None:
        marks = [TraceBookmark(i, i * 10, t) for i, t in enumerate(labels, 1)]
        win._persist_trace_state(path, marks, [], [], len(marks) + 1)

    @staticmethod
    def _marks(win, path: str) -> list:
        win._load_trace_state(path)
        return [b.label for b in win._bookmarks]

    def test_two_windows_keep_each_others_marks_and_settings(self) -> None:
        first, second = self._window(), self._window()
        self._mark(first, "/a.btf", "note")
        second._settings.set("view", "theme", "light")
        self.assertEqual(self._marks(self._window(), "/a.btf"), ["note"])
        # The first one still has the old theme, and does not put it back.
        first._settings.set("view", "theme", "dark")
        self.assertEqual(_stats._RcSettings().get("view", "theme"), "light")
        # A trace opened later in the second window shows the marks as well.
        self.assertEqual(self._marks(second, "/a.btf"), ["note"])
        self._mark(second, "/b.btf", "other")
        third = self._window()
        self.assertEqual((self._marks(third, "/a.btf"), self._marks(third, "/b.btf")),
                         (["note"], ["other"]))

    def test_the_icon_of_a_damaged_or_hand_edited_file(self) -> None:
        """main() looks up the icon before the settings are read and repaired."""
        from btf_viewer_pkg import config
        folder = self.rc.parent
        icon = folder / "100%.png"
        icon.write_bytes(b"x")
        good = "[app]\nicon_path = 100%.png\n"
        with mock.patch.object(config, "_APP_DIR", str(folder)), \
                mock.patch.object(config, "_APP_ICON_CANDIDATES", ()), \
                mock.patch.dict(os.environ, {"BTF_VIEWER_ICON": ""}):
            for raw, want in (
                    (good.encode(), str(icon)),
                    (b"\xef\xbb\xbf" + good.encode(), str(icon)),
                    (b"[view]\na = 1\n[view]\nb = 2\n", None),
                    (b"no section\n", None),
                    (b"[app]\nicon_path = \xff\n", None)):
                self.rc.write_bytes(raw)
                self.assertEqual(config._resolve_app_icon_path(), want, raw)

    def test_removed_keys_and_sections_go_from_the_file(self) -> None:
        one, two = _stats._RcSettings(), _stats._RcSettings()
        one.set("stats", "a", "1")
        one.set("ai", "extra_model", "m")
        two.set("stats", "b", "2")
        one.align_section_keys("ai", {"enabled"})
        one.clear_section("stats")
        again = _stats._RcSettings()
        self.assertEqual(again.get("ai", "extra_model", "gone"), "gone")
        self.assertEqual(again.section_keys("stats"), ["b"], "the other window's stays")

    def test_marks_of_a_trace_in_use_are_not_pushed_out(self) -> None:
        win = self._window()
        self._mark(win, "/a.btf", "keep")
        for i in range(30):
            self._mark(win, f"/plain{i}.btf")  # opened, but no marks
        self.assertEqual(self._marks(win, "/a.btf"), ["keep"])
        for i in range(12):
            self._marks(win, "/a.btf")  # opened again in between
            self._mark(win, f"/marked{i}.btf", "m")
        again = self._window()
        self.assertEqual(self._marks(again, "/a.btf"), ["keep"])
        self.assertEqual(len(again._settings.section_keys("trace_state")), 8)
        self.assertEqual(self._marks(again, "/marked3.btf"), [])
        self._mark(win, "/a.btf")  # the last mark was deleted
        self.assertEqual(self._marks(self._window(), "/a.btf"), [])

    def test_a_damaged_file_is_read_as_far_as_possible(self) -> None:
        good = "[view]\ntheme = light\n[trace_state]\ntrace_1 = {}\n"
        cases = {
            "key twice": b"[view]\ntheme = dark\ntheme = light\n",
            "section twice": b"[view]\nx = 1\n[view]\ntheme = light\n",
            "no equals sign": b"[view]\ntheme = light\nwhat is this\n",
            "no section": b"theme = dark\n[view]\ntheme = light\n",
            "not UTF-8": b"[view]\ntheme = light\nfont = caf\xe9\n",
        }
        for name, raw in cases.items():
            with self.subTest(name):
                self.rc.write_bytes(raw)
                rc = _stats._RcSettings()
                self.assertEqual(rc.get("view", "theme"), "light")
                self.assertIn("btf_viewer.rc.bad", rc.take_notice())
                self.assertEqual(rc.take_notice(), "")
                self.assertEqual((self.rc.parent / "btf_viewer.rc.bad").read_bytes(), raw)
                # The next start finds a whole file again.
                self.assertEqual(_stats._RcSettings().take_notice(), "")
        self.rc.write_bytes(b"\xef\xbb\xbf" + good.replace("\n", "\r\n").encode())
        rc = _stats._RcSettings()  # as Windows' Notepad saves it: nothing wrong
        self.assertEqual((rc.get("view", "theme"), rc.take_notice()), ("light", ""))
        self.assertEqual(rc.get("trace_state", "trace_1"), "{}")

    def test_an_unreadable_file_is_left_alone(self) -> None:
        self.rc.mkdir()
        rc = _stats._RcSettings()
        rc.set("view", "theme", "light")
        self.assertTrue(self.rc.is_dir() and rc.last_error())

    def test_a_lock_left_by_a_crash_does_not_block(self) -> None:
        rc = _stats._RcSettings()
        lock = Path(str(self.rc.resolve()) + ".lock")
        lock.touch()
        os.utime(lock, (1, 1))
        rc.set("view", "theme", "light")
        self.assertFalse(lock.exists())
        self.assertEqual(_stats._RcSettings().get("view", "theme"), "light")

    def test_tabs_still_to_be_restored_stay_in_the_session(self) -> None:
        tab = SimpleNamespace(path="/a.btf")
        win = SimpleNamespace(
            _active_tab=None, _tabs=[tab], _persist_tab_view_state=lambda _t: None,
            _tab_widget=SimpleNamespace(currentIndex=lambda: 0), _settings=_stats._RcSettings(),
            _session_restore_active_idx=2, _session_restore_path="/b.btf",
            _session_restore_queue=["/c.btf", "/d.btf"])
        MainWindow._persist_open_tabs(win)
        self.assertEqual(win._settings.get("files", "open_tabs_json"),
                         '["/a.btf", "/b.btf", "/c.btf", "/d.btf"]')
        self.assertEqual(win._settings.get_int("files", "active_tab_index"), 2)
        win._session_restore_active_idx = -1
        win._session_restore_queue = []
        MainWindow._persist_open_tabs(win)
        self.assertEqual(win._settings.get("files", "open_tabs_json"), '["/a.btf"]')


class TestsLeaveTheUserAloneTests(unittest.TestCase):
    def test_every_test_that_opens_a_window_loads_the_shared_setup(self) -> None:
        for path in sorted(Path(__file__).parent.glob("test_*.py")):
            text = path.read_text(encoding="utf-8")
            if "MainWindow(" in text or "_RcSettings(" in text:
                self.assertRegex(text, r"(?m)^\s*(import tests|from tests import)", path.name)
        self.assertNotEqual(Path(os.environ["BTF_VIEWER_RC"]).parent, BTF_ROOT / "btf_viewer_pkg")


if __name__ == "__main__":
    unittest.main()
