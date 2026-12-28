"""Regression tests for the 2026-12 web/desktop review fixes (desktop side).

* Shift+right-click clears cursors without opening the context menu.
* API-key blobs survive a hostname change and are never erased by a
  round-tripped empty value.
* The rc file is replaced atomically, never truncated in place.
"""
from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import tests  # noqa: F401,E402 — keeps the settings of the user out
from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import QCoreApplication, QEvent, QPoint, Qt  # noqa: E402
from PySide6.QtGui import QContextMenuEvent  # noqa: E402
from PySide6.QtWidgets import QApplication, QMenu  # noqa: E402

import btf_viewer_pkg.rc_secrets as rc  # noqa: E402
from btf_viewer_pkg import stats as _stats  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf  # noqa: E402
from btf_viewer_pkg.view import TimelineView  # noqa: E402


_REAL_MACHINE_MATERIAL = rc._machine_material


def _legacy_blob(text: str) -> str:
    """Encrypt *text* the way pre-fix builds did (hostname in the key)."""
    legacy = _REAL_MACHINE_MATERIAL(include_host=True)
    blob = rc._encrypt_rc_blob(text, legacy, rc._PREFIX)
    rc._machine_material_cache.clear()
    return blob


class _RecordingMenu(QMenu):
    """QMenu whose exec() records instead of blocking (patched into view)."""
    exec_calls: list = []

    def exec(self, *args, **kwargs):  # noqa: A003 - Qt name
        _RecordingMenu.exec_calls.append(args)
        return None


class ShiftRightClickTests(unittest.TestCase):
    _app: QApplication | None = None

    @classmethod
    def setUpClass(cls) -> None:
        cls._app = QApplication.instance() or QApplication([])

    def _view(self) -> TimelineView:
        example = Path(__file__).resolve().parents[2] / "tracedata" / "example.btf.gz"
        if not example.is_file():
            self.skipTest(f"missing trace fixture: {example}")
        view = TimelineView()
        view.resize(900, 600)
        view.show()
        view.load_trace(_parse_btf(str(example)))
        self._app.processEvents()
        self.addCleanup(self._dispose, view)
        return view

    def _dispose(self, view) -> None:
        # Leaving views (and the patched menu's deleteLater) for interpreter
        # shutdown crashes later Qt-heavy test modules.
        view.close()
        view.deleteLater()
        QCoreApplication.sendPostedEvents(None, QEvent.Type.DeferredDelete)
        self._app.processEvents()

    def _open_menu(self, view, modifiers) -> int:
        """Send a mouse context-menu event; return how many menus opened."""
        _RecordingMenu.exec_calls = []
        with mock.patch("btf_viewer_pkg.view.QMenu", _RecordingMenu):
            view.contextMenuEvent(self._context_event(view, modifiers))
            QCoreApplication.sendPostedEvents(None, QEvent.Type.DeferredDelete)
        return len(_RecordingMenu.exec_calls)

    def _context_event(self, view, modifiers) -> QContextMenuEvent:
        pos = QPoint(view._scene._label_width + 120, 80)
        return QContextMenuEvent(
            QContextMenuEvent.Reason.Mouse, pos, view.mapToGlobal(pos), modifiers)

    def test_shift_right_click_clears_without_menu(self) -> None:
        view = self._view()
        view._scene.clear_cursors()
        view._scene.add_cursor(view._scene._trace.time_min + 1000)
        view._scene.add_cursor(view._scene._trace.time_min + 5000)
        self.assertEqual(len(view._scene.cursor_times()), 2)
        pre = []
        view.pre_change.connect(lambda: pre.append(1))
        self.assertEqual(self._open_menu(view, Qt.KeyboardModifier.ShiftModifier), 0)
        self.assertEqual(view._scene.cursor_times(), [])
        self.assertEqual(pre, [1])

    def test_shift_right_click_without_cursors_adds_no_undo_step(self) -> None:
        view = self._view()
        view._scene.clear_cursors()
        pre = []
        view.pre_change.connect(lambda: pre.append(1))
        self.assertEqual(self._open_menu(view, Qt.KeyboardModifier.ShiftModifier), 0)
        self.assertEqual(pre, [])

    def test_plain_right_click_still_opens_menu(self) -> None:
        view = self._view()
        self.assertEqual(self._open_menu(view, Qt.KeyboardModifier.NoModifier), 1)


class SecretHostnameTests(unittest.TestCase):
    def setUp(self) -> None:
        uses_keychain = mock.patch.object(rc, "_uses_keychain", return_value=False)
        uses_keychain.start()
        self.addCleanup(uses_keychain.stop)
        rc._machine_material_cache.clear()
        self.addCleanup(rc._machine_material_cache.clear)

    def test_new_blobs_ignore_hostname(self) -> None:
        blob = rc.encrypt_secret("sk-stable")
        rc._machine_material_cache.clear()
        with mock.patch.object(rc.platform, "node", return_value="renamed-host"):
            self.assertEqual(rc.decrypt_secret_status(blob), ("sk-stable", rc.SECRET_OK))

    def test_legacy_blob_decrypts_and_is_flagged(self) -> None:
        blob = _legacy_blob("sk-legacy")
        self.assertEqual(rc.decrypt_secret_status(blob), ("sk-legacy", rc.SECRET_LEGACY))

    def test_unreadable_blob_is_flagged(self) -> None:
        blob = _legacy_blob("sk-lost")
        with mock.patch.object(rc.platform, "node", return_value="renamed-host"):
            self.assertEqual(rc.decrypt_secret_status(blob), ("", rc.SECRET_UNDECRYPTABLE))
            self.assertTrue(rc.is_undecryptable_secret(blob))


class RcSettingsFixTests(unittest.TestCase):
    def setUp(self) -> None:
        uses_keychain = mock.patch.object(rc, "_uses_keychain", return_value=False)
        uses_keychain.start()
        self.addCleanup(uses_keychain.stop)
        rc._machine_material_cache.clear()
        self.addCleanup(rc._machine_material_cache.clear)
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.rc_path = os.path.join(self.tmp.name, "btf_viewer.rc")
        old = _stats._RcSettings.RC_PATH
        _stats._RcSettings.RC_PATH = self.rc_path
        self.addCleanup(setattr, _stats._RcSettings, "RC_PATH", old)

    def _write_rc(self, ai_lines: str) -> None:
        with open(self.rc_path, "w", encoding="utf-8") as fh:
            fh.write("[ai]\n" + ai_lines)

    def test_legacy_blob_is_reencrypted_on_load(self) -> None:
        legacy = _legacy_blob("sk-migrate")
        self._write_rc(f"gemini_api_key = {legacy}\n")
        cfg = _stats._RcSettings()
        stored = cfg._cfg.get("ai", "gemini_api_key")
        self.assertNotEqual(stored, legacy)
        self.assertEqual(rc.decrypt_secret_status(stored), ("sk-migrate", rc.SECRET_OK))

    def test_empty_write_keeps_undecryptable_blob(self) -> None:
        legacy = _legacy_blob("sk-keep")
        with mock.patch.object(rc.platform, "node", return_value="renamed-host"):
            self._write_rc(f"gemini_api_key = {legacy}\n")
            cfg = _stats._RcSettings()
            self.assertEqual(cfg.get("ai", "gemini_api_key"), "")
            cfg.set("ai", "gemini_api_key", "")
            cfg.set_many("ai", {"gemini_api_key": ""})
            self.assertEqual(cfg._cfg.get("ai", "gemini_api_key"), legacy)
        # Back on the original hostname the key is still there.
        rc._machine_material_cache.clear()
        self.assertEqual(_stats._RcSettings().get("ai", "gemini_api_key"), "sk-keep")

    def test_new_key_replaces_undecryptable_blob(self) -> None:
        legacy = _legacy_blob("sk-old")
        with mock.patch.object(rc.platform, "node", return_value="renamed-host"):
            self._write_rc(f"gemini_api_key = {legacy}\n")
            cfg = _stats._RcSettings()
            cfg.set("ai", "gemini_api_key", "sk-new")
            self.assertEqual(cfg.get("ai", "gemini_api_key"), "sk-new")

    def test_readable_key_can_still_be_cleared(self) -> None:
        cfg = _stats._RcSettings()
        cfg.set("ai", "gemini_api_key", "sk-x")
        cfg.set("ai", "gemini_api_key", "")
        self.assertEqual(cfg._cfg.get("ai", "gemini_api_key"), "")

    def test_failed_write_leaves_previous_file_intact(self) -> None:
        cfg = _stats._RcSettings()
        cfg.set("view", "theme", "dark")
        with open(self.rc_path, encoding="utf-8") as fh:
            before = fh.read()
        with mock.patch.object(_stats.configparser.ConfigParser, "write",
                               side_effect=OSError("disk full")):
            cfg.set("view", "theme", "light")
        self.assertEqual(cfg.last_error(), "Unable to write settings file")
        with open(self.rc_path, encoding="utf-8") as fh:
            self.assertEqual(fh.read(), before)
        self.assertEqual(
            [n for n in os.listdir(self.tmp.name) if n.endswith(".tmp")], [])

    @unittest.skipUnless(hasattr(os, "symlink"), "requires symlinks")
    def test_atomic_save_updates_link_target(self) -> None:
        os.mkdir(os.path.join(self.tmp.name, "managed"))
        relative = os.path.join("managed", "viewer.rc")
        target = os.path.join(self.tmp.name, relative)
        try:
            os.symlink(relative, self.rc_path)
        except OSError as exc:
            self.skipTest(str(exc))
        _stats._RcSettings().set("view", "ui_font_size", 18)
        self.assertEqual(os.readlink(self.rc_path), relative)
        with open(target, encoding="utf-8") as fh:
            self.assertIn("ui_font_size = 18", fh.read())

    def test_macos_migrates_both_enc1_variants_to_keychain(self) -> None:
        original = _legacy_blob("sk-old")
        stable = rc.encrypt_secret("sk-stable")
        self._write_rc(f"openai_api_key = {original}\ngemini_api_key = {stable}\n")
        with mock.patch.object(rc, "_uses_keychain", return_value=True), \
                mock.patch.object(rc, "_macos_keychain_material", return_value=b"a" * 32):
            cfg = _stats._RcSettings()
            self.assertTrue(cfg._cfg.get("ai", "openai_api_key").startswith("enc2:"))
            self.assertTrue(cfg._cfg.get("ai", "gemini_api_key").startswith("enc2:"))
            self.assertEqual(cfg.get("ai", "openai_api_key"), "sk-old")
            self.assertEqual(cfg.get("ai", "gemini_api_key"), "sk-stable")

    def test_unavailable_keychain_preserves_legacy_key_and_rejects_batch(self) -> None:
        blob = rc.encrypt_secret("sk-keep")
        self._write_rc(f"gemini_api_key = {blob}\n")
        with mock.patch.object(rc, "_uses_keychain", return_value=True), \
                mock.patch.object(rc, "_macos_keychain_material", side_effect=OSError):
            cfg = _stats._RcSettings()
            self.assertFalse(cfg.set_many("ai", {"gemini_model": "new", "gemini_api_key": "sk-new"}))
            self.assertIn("Keychain", cfg.last_error())
            self.assertEqual(cfg.get("ai", "gemini_model"), "")
            self.assertEqual(cfg.get("ai", "gemini_api_key"), "sk-keep")
            self.assertEqual(cfg._cfg.get("ai", "gemini_api_key"), blob)


if __name__ == "__main__":
    unittest.main()
