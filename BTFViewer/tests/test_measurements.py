"""Measurements: a Ctrl+drag stays on the timeline until it is deleted.

Kept next to cursors, bookmarks and annotations: listed in the Marks panel,
part of undo, of the marks CSV, of session files and workspaces, and of the
marks remembered per trace.
"""
from __future__ import annotations

import csv
import json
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

from PySide6.QtCore import QEvent, QPointF, Qt  # noqa: E402
from PySide6.QtGui import QKeyEvent, QMouseEvent  # noqa: E402
from PySide6.QtWidgets import (  # noqa: E402
    QApplication,
    QGraphicsRectItem, QGraphicsSimpleTextItem,
    QLabel, QLineEdit,
)

from btf_viewer_pkg.mainwindow import MainWindow  # noqa: E402
from btf_viewer_pkg.parser import (  # noqa: E402
    TraceBookmark,
    TraceMeasurement,
    _parse_btf,
    _measure_task_name,
    _task_merge_key,
)
from btf_viewer_pkg.stats import _RcSettings  # noqa: E402

EXAMPLE = BTF_ROOT.parent / "tracedata" / "example-2cores.btf.gz"
CTRL = Qt.KeyboardModifier.ControlModifier


class MeasurementTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls._app = QApplication.instance() or QApplication([])
        if not EXAMPLE.is_file():
            raise unittest.SkipTest(f"missing {EXAMPLE}")
        cls.trace = _parse_btf(str(EXAMPLE))
        cls._rc_path = Path(_RcSettings.RC_PATH)
        cls._rc_backup = cls._rc_path.read_bytes() if cls._rc_path.is_file() else None

        # One window for every test: opening it takes longer than the tests.
        cls.win = MainWindow()
        cls.win.resize(1300, 800)
        cls.win.show()
        cls.tab = cls.win._add_trace_tab(str(EXAMPLE), cls.trace)
        cls.view = cls.tab.view
        cls.view.load_trace(cls.trace)
        cls.win._tab_widget.setCurrentIndex(0)
        cls.sc = cls.view._scene

    @classmethod
    def tearDownClass(cls) -> None:
        cls.win.close()
        cls.win.deleteLater()
        if cls._rc_backup is not None:
            cls._rc_path.write_bytes(cls._rc_backup)
        elif cls._rc_path.is_file():
            cls._rc_path.unlink()

    def setUp(self) -> None:
        self.sc.set_horizontal(True)
        self.sc.set_view_mode("task")
        self.view.zoom_fit()
        self._pump()
        for marks in (self.win._bookmarks, self.win._annotations, self.win._measurements):
            marks.clear()
        self.win._undo_stack = []
        self.win._redo_stack = []
        self.win._rebuild_marks_list()

    def _pump(self) -> None:
        for _ in range(4):
            self._app.processEvents()

    def _mouse(self, kind, x: float, y: float, mods=CTRL) -> QMouseEvent:
        pos = QPointF(x, y)
        moving = kind == QEvent.Type.MouseMove
        return QMouseEvent(
            kind, pos, self.view.viewport().mapToGlobal(pos),
            Qt.MouseButton.NoButton if moving else Qt.MouseButton.LeftButton,
            Qt.MouseButton.NoButton if kind == QEvent.Type.MouseButtonRelease
            else Qt.MouseButton.LeftButton, mods)

    def _drag(self, x0: float, x1: float, across: float, release: bool = True) -> None:
        """Ctrl+drag along the time axis, *across* px into the rows."""
        lw = self.sc._label_width
        at = (lambda t: (lw + t, across)) if self.sc._horizontal else (
            lambda t: (across, lw + t))
        self.view.mousePressEvent(self._mouse(QEvent.Type.MouseButtonPress, *at(x0)))
        self.view.mouseMoveEvent(self._mouse(QEvent.Type.MouseMove, *at(x1)))
        if release:
            self.view.mouseReleaseEvent(
                self._mouse(QEvent.Type.MouseButtonRelease, *at(x1)))

    def _badges(self) -> list:
        return [i.text() for i in self.sc._measurement_items
                if isinstance(i, QGraphicsSimpleTextItem)]

    # -- drawing on the timeline -------------------------------------------

    def test_release_keeps_the_measurement_on_its_row(self) -> None:
        self._drag(300, 120, 100)          # right to left
        (m,) = self.win._measurements
        self.assertLess(m.ns, m.end)
        key, center = self.sc.measure_row_at(
            self.view.mapToScene(0, 100).y())
        self.assertEqual(m.row, key)
        self.assertTrue(m.row.startswith("task:"), m.row)
        self.assertEqual(self.sc.measure_row_center(m.row), center)
        self.assertEqual(len(self._badges()), 1)
        self.assertTrue(self._badges()[0].startswith("Δ "))
        self.assertEqual(self.sc._measure_items, [])       # the dragged one is gone
        self.sc.rebuild()
        self.assertEqual(len(self._badges()), 1)           # and the kept one stays

    def test_a_click_or_releasing_ctrl_first_keeps_nothing(self) -> None:
        self._drag(100, 102, 100)
        self._drag(100, 300, 100, release=False)
        self.assertTrue(self.sc._measure_items)
        self.view.keyReleaseEvent(QKeyEvent(
            QEvent.Type.KeyRelease, Qt.Key.Key_Control, Qt.KeyboardModifier.NoModifier))
        self.assertEqual(self.sc._measure_items, [])
        self.assertEqual(self.win._measurements, [])

    def test_vertical_layout(self) -> None:
        self.win._set_orientation(False)
        self.addCleanup(self.win._set_orientation, True)
        self._pump()
        self._drag(60, 200, 150)
        (m,) = self.win._measurements
        self.assertLess(m.ns, m.end)
        self.assertIsNotNone(self.sc.measure_row_center(m.row))
        self.assertEqual(len(self._badges()), 1)

    def test_row_is_found_again_in_the_other_view(self) -> None:
        core = self.trace.core_names[0]
        name = _measure_task_name(_task_merge_key(self.trace.core_task_order[core][0]))
        self.assertNotIn("\x00", name)
        sub = f"sub:{core}:{name}"
        self.assertEqual(self.sc.measure_row_center(sub),
                         self.sc.measure_row_center(f"task:{name}"))
        self.assertIsNone(self.sc.measure_row_center(f"core:{core}"))
        self.sc.set_view_mode("core")
        self.sc.set_all_cores_expanded(True)
        opened = self.sc.measure_row_center(sub)
        self.assertNotEqual(opened, self.sc.measure_row_center(f"core:{core}"))
        self.sc.set_core_expanded(core, False)
        self.assertEqual(self.sc.measure_row_center(sub),
                         self.sc.measure_row_center(f"core:{core}"))

    def test_rows_match_what_the_scene_lays_out(self) -> None:
        for horizontal in (True, False):
            self.sc.set_horizontal(horizontal)
            for mode in ("task", "core"):
                self.sc.set_view_mode(mode)
                rows = {k: (a, b) for k, a, b in self.sc._orth_rows()}
                for ch in self.trace.sti_channels:
                    self.assertEqual(rows[f"tag:{ch}"], self.sc.sti_channel_orth_scene_span(ch))
                for iid in self.trace.interval_ids:
                    self.assertEqual(rows[f"interval:{iid}"],
                                     self.sc.interval_orth_scene_span(iid))
                if mode == "task":
                    for t in self.trace.tasks:
                        self.assertEqual(rows[f"task:{_measure_task_name(t)}"], self.sc.task_orth_scene_span(t))

    def test_shown_even_when_its_row_is_filtered_out(self) -> None:
        mid = (self.trace.time_min + self.trace.time_max) // 2
        self.win._add_measurement(self.trace.time_min, mid, "task:no such task")
        self.assertEqual(len(self._badges()), 1)

    def test_measurements_on_one_row_do_not_cover_each_other(self) -> None:
        row = self.sc._orth_rows()[2][0]
        span = self.trace.time_max - self.trace.time_min
        lo = self.trace.time_min + span // 4
        self.win._add_measurement(lo, lo + span // 2, row)
        self.win._add_measurement(lo, lo + span // 4, row)
        ys = {i.y() for i in self.sc._measurement_items
              if isinstance(i, QGraphicsSimpleTextItem)}
        self.assertEqual(len(ys), 2)

    # -- moving one that is kept -------------------------------------------

    def _hold(self, part: str, across_too: float = 0.0, by: float = 0.0,
              mods=Qt.KeyboardModifier.NoModifier, release: bool = True) -> None:
        """Drag *part* of the only measurement *by* px in time, *across_too* px
        over the rows."""
        (_id, shape, orth, _left), = self.sc._measurement_shapes
        t = {"start": shape["lo"], "end": shape["hi"],
             "body": shape["badge"] + shape["along"] / 2}[part]
        point = (lambda t, o: QPointF(t, o)) if self.sc._horizontal else (
            lambda t, o: QPointF(o, t))
        p0, p1 = (self.view.mapFromScene(point(t + dt, orth + do))
                  for dt, do in ((0, 0), (by, across_too)))
        self.view.mousePressEvent(
            self._mouse(QEvent.Type.MouseButtonPress, p0.x(), p0.y(), mods))
        self.view.mouseMoveEvent(self._mouse(QEvent.Type.MouseMove, p1.x(), p1.y(), mods))
        if release:
            self.view.mouseReleaseEvent(
                self._mouse(QEvent.Type.MouseButtonRelease, p1.x(), p1.y(), mods))

    def _span(self) -> tuple:
        (m,) = self.win._measurements
        return m.ns, m.end, m.row

    def test_dragged_marks_and_cursors_leave_no_pointer_line_behind(self) -> None:
        """The pointer's own time line stayed where the drag began."""
        plain, sc = Qt.KeyboardModifier.NoModifier, self.sc
        self.addCleanup(self.view.clear_cursors)
        ns = sc.scene_to_ns(sc._label_width + 200)
        for place, where in (
                (lambda: self.win._add_bookmark_at_ns(ns), lambda: self.win._bookmarks[0].ns),
                (lambda: self.win._add_annotation_at_ns(ns), lambda: self.win._annotations[0].ns),
                (lambda: sc.add_cursor(ns), lambda: sc.cursor_times()[0])):
            self.setUp()
            place()
            self._pump()
            x0, y = sc.ns_to_scene_coord(where()), 150
            x0 = self.view.mapFromScene(QPointF(x0, y)).x()
            self.view.mouseMoveEvent(QMouseEvent(
                QEvent.Type.MouseMove, QPointF(x0, y), self.view.viewport().mapToGlobal(QPointF(x0, y)),
                Qt.MouseButton.NoButton, Qt.MouseButton.NoButton, plain))
            self.assertIsNotNone(sc._hover_line_ns)
            before = where()
            self.view.mousePressEvent(self._mouse(QEvent.Type.MouseButtonPress, x0, y, plain))
            self.view.mouseMoveEvent(self._mouse(QEvent.Type.MouseMove, x0 + 60, y, plain))
            self.assertIsNone(sc._hover_line_ns)
            self.assertEqual(sc._hover_items, [])
            self.view.mouseReleaseEvent(
                self._mouse(QEvent.Type.MouseButtonRelease, x0 + 60, y, plain))
            self.assertGreater(where(), before)
            self.assertAlmostEqual(sc._hover_line_ns, where(), delta=5 * sc._timescale_per_px)

    def test_drag_moves_it_along_the_time_and_to_another_row(self) -> None:
        for horizontal in (True, False):
            with self.subTest(horizontal=horizontal):
                self.setUp()
                self.sc.set_horizontal(horizontal)
                self.view.zoom_fit()
                self._pump()
                self._drag(100, 300, 100)
                ns, end, row = self._span()
                self._hold("body", by=80)
                ns2, end2, row2 = self._span()
                self.assertEqual((end2 - ns2, row2), (end - ns, row))
                self.assertAlmostEqual(ns2 - ns, 80 * self.sc._timescale_per_px,
                                       delta=2 * self.sc._timescale_per_px)
                rows = self.sc._orth_rows()
                at = [r[0] for r in rows].index(row)
                self._hold("body", across_too=rows[at + 2][1] - rows[at][1])
                self.assertEqual(self._span(), (ns2, end2, rows[at + 2][0]))
                self.assertEqual(self.sc.cursor_times(), [])
                self.win._cmd_undo()
                self.win._cmd_undo()
                self.assertEqual(self._span(), (ns, end, row))

    def test_an_end_moves_on_its_own_and_past_the_other(self) -> None:
        self._drag(100, 300, 100)
        ns, end, row = self._span()
        self._hold("end", by=60, across_too=40)
        self.assertEqual((self._span()[0], self._span()[2]), (ns, row))
        self.assertGreater(self._span()[1], end)
        far = self._span()[1]
        self._hold("start", by=400)
        self.assertEqual(self._span()[0], far)
        self.assertGreater(self._span()[1], far)

    def test_it_stays_within_the_trace(self) -> None:
        self._drag(100, 300, 100)
        ns, end, _row = self._span()
        self._hold("body", by=-2000)
        self.assertEqual(self._span()[:2], (self.trace.time_min, self.trace.time_min + end - ns))
        self._hold("end", by=5000)
        self.assertEqual(self._span()[:2], (self.trace.time_min, self.trace.time_max))

    def test_shift_drag_snaps_an_end_to_a_segment(self) -> None:
        self._drag(100, 300, 100)
        edge = self._span()[0] + 7
        with mock.patch.object(self.view, "_snap_to_boundary", side_effect=lambda ns: edge):
            self._hold("start", by=30, mods=Qt.KeyboardModifier.ShiftModifier)
        self.assertEqual(self._span()[0], edge)

    def test_dragged_measurement_is_listed_live_and_stored_when_let_go(self) -> None:
        self._drag(100, 300, 100)
        with mock.patch.object(self.win, "_persist_trace_state") as stored:
            self._hold("end", by=60, release=False)
            width = self._span()[1] - self._span()[0]
            times = [self.win._marks_list.itemWidget(self.win._marks_list.item(i))
                     for i in range(self.win._marks_list.count())]
            self.assertEqual(len(times), 1)
            shown = " ".join(lab.text() for lab in times[0].findChildren(QLabel))
            self.assertIn(self._badges()[0].split("  ")[0].replace("Δ ", "")[:4], shown)
            self.assertGreater(width, 0)
            self.assertFalse(stored.called)
            self.view.mouseReleaseEvent(self._mouse(
                QEvent.Type.MouseButtonRelease, 500, 100, Qt.KeyboardModifier.NoModifier))
            self.assertTrue(stored.called)

    def test_a_click_on_it_still_does_what_a_click_does(self) -> None:
        self._drag(100, 300, 100)
        before = self._span()
        with mock.patch.object(self.view, "_hit_segment_at", return_value=None):
            self._hold("body")
        self.assertEqual(self._span(), before)
        self.assertEqual(len(self.sc.cursor_times()), 1)
        self.sc.clear_cursors()

    def test_short_one_can_be_moved_and_resized(self) -> None:
        self._drag(100, 112, 100)
        (_id, shape, orth, _left), = self.sc._measurement_shapes
        mid = (shape["lo"] + shape["hi"]) / 2
        hit = lambda t: self.sc.measurement_at(QPointF(t, orth))[1]
        self.assertEqual([hit(shape["lo"]), hit(mid), hit(shape["hi"])], ["start", "body", "end"])
        self.assertEqual(hit(shape["badge"] + 3), "body")
        self.assertIsNone(self.sc.measurement_at(QPointF(mid, orth + 30)))

    def test_pointer_shows_what_would_move(self) -> None:
        self._drag(100, 300, 100)
        (_id, shape, orth, _left), = self.sc._measurement_shapes
        seen = []
        with mock.patch.object(self.view, "_set_view_hover_cursor", side_effect=seen.append):
            for t in (shape["lo"], shape["badge"] + 2, shape["hi"]):
                p = self.view.mapFromScene(QPointF(t, orth))
                pos = QPointF(p)
                self.view.mouseMoveEvent(QMouseEvent(
                    QEvent.Type.MouseMove, pos, self.view.viewport().mapToGlobal(pos),
                    Qt.MouseButton.NoButton, Qt.MouseButton.NoButton,
                    Qt.KeyboardModifier.NoModifier))
        side = Qt.CursorShape.SizeHorCursor
        self.assertEqual(seen, [side, Qt.CursorShape.SizeAllCursor, side])

    def test_badges_of_neighbouring_rows_stay_apart(self) -> None:
        span = self.trace.time_max - self.trace.time_min
        lo = self.trace.time_min + span // 4
        for horizontal in (True, False):
            self.win._set_orientation(horizontal)
            self.addCleanup(self.win._set_orientation, True)
            self._pump()
            self.win._measurements.clear()
            for row in self.sc._orth_rows()[2:5]:
                self.win._add_measurement(lo, lo + span // 2, row[0])
            badges = [i.sceneBoundingRect() for i in self.sc._measurement_items
                      if isinstance(i, QGraphicsRectItem)]
            self.assertEqual(len(badges), 3)
            for i, r in enumerate(badges):
                self.assertFalse(any(r.intersects(o) for o in badges[i + 1:]))

    # -- Marks panel ---------------------------------------------------------

    def test_marks_panel_lists_labels_and_deletes(self) -> None:
        win = self.win
        self._drag(100, 300, 100)
        self.assertEqual(win._marks_list.count(), 1)
        self.assertEqual(win._marks_card_marks._count.text(), "1")
        self.assertTrue(win._marks_export_btn.isEnabled())
        self.assertTrue(win._marks_clear_m_btn.isEnabled())
        self.assertFalse(win._marks_clear_b_btn.isEnabled())
        row = win._marks_list.itemWidget(win._marks_list.item(0))
        self.assertEqual(row.kind, "measurement")
        edit = row.findChild(QLineEdit)
        edit.setText("ISR to task")
        edit.editingFinished.emit()
        self.assertEqual(win._measurements[0].label, "ISR to task")
        self.assertIn("ISR to task", self._badges()[0])
        win._marks_list.setCurrentRow(0)
        win._delete_selected_mark()
        self.assertEqual(win._measurements, [])
        self.assertEqual(self._badges(), [])
        win._cmd_undo()
        self.assertEqual(win._measurements[0].label, "ISR to task")
        self.assertEqual(len(self._badges()), 1)
        win._cmd_redo()
        self.assertEqual(self._badges(), [])

    def test_clear_buttons_only_clear_their_own_kind(self) -> None:
        win = self.win
        win._bookmarks.append(TraceBookmark(1, self.trace.time_min, "b"))
        self._drag(100, 300, 100)
        win._clear_all_bookmarks()
        self.assertEqual(len(win._measurements), 1)
        win._clear_all_measurements()
        self.assertEqual(win._measurements, [])
        self._drag(100, 300, 100)
        win._clear_all_marks()
        self.assertEqual(win._measurements, [])

    def test_jump_shows_the_whole_measurement(self) -> None:
        win = self.win
        span = self.trace.time_max - self.trace.time_min
        lo, hi = self.trace.time_min + span // 4, self.trace.time_min + span // 2
        self.sc.zoom_to_range(self.trace.time_min, self.trace.time_min + span // 100, 900)
        win._add_measurement(lo, hi, self.sc._orth_rows()[-1][0])
        win._on_mark_row_jump(win._marks_list.item(0), lo)
        self._pump()
        a, b = self.view._visible_time_ns_range()
        self.assertLessEqual(a, lo)
        self.assertGreaterEqual(b, hi)
        self.assertEqual(len(self._badges()), 1)

    # -- files ----------------------------------------------------------------

    def _measure(self) -> TraceMeasurement:
        span = self.trace.time_max - self.trace.time_min
        self.win._add_measurement(self.trace.time_min + span // 2,
                                  self.trace.time_min + span // 4,
                                  self.sc._orth_rows()[1][0])
        m = self.win._measurements[0]
        m.label = 'wake, "late"'
        return m

    def test_marks_csv_round_trip(self) -> None:
        win, m = self.win, self._measure()
        win._add_bookmark_at_ns(m.ns)
        with tempfile.TemporaryDirectory() as td:
            path = os.path.join(td, "marks.csv")
            with mock.patch("btf_viewer_pkg.mainwindow.QFileDialog.getSaveFileName",
                            return_value=(path, "")):
                win._export_marks_csv()
            with open(path, encoding="utf-8-sig", newline="") as fh:
                rows = list(csv.reader(fh))
            self.assertEqual(rows[0], ["type", "time", self.trace.time_scale, "label",
                                       "end", "duration", "row"])
            kinds = {r[0]: r for r in rows[1:]}
            self.assertEqual(kinds["measurement"][2:5], [str(m.ns), m.label, str(m.end)])
            self.assertEqual(kinds["measurement"][6], m.row)
            self.assertEqual(kinds["bookmark"][4:], ["", "", ""])
            win._clear_all_marks()
            for _ in range(2):          # the second import adds nothing
                with mock.patch("btf_viewer_pkg.mainwindow.QFileDialog.getOpenFileName",
                                return_value=(path, "")):
                    win._import_marks_csv()
                (got,) = win._measurements
                self.assertEqual((got.ns, got.end, got.label, got.row),
                                 (m.ns, m.end, m.label, m.row))
                self.assertEqual(len(win._bookmarks), 1)

    def test_marks_csv_keeps_labels_like_formulas(self) -> None:
        win, m = self.win, self._measure()
        m.label = "=1+1"
        with tempfile.TemporaryDirectory() as td:
            path = os.path.join(td, "marks.csv")
            with mock.patch("btf_viewer_pkg.mainwindow.QFileDialog.getSaveFileName",
                            return_value=(path, "")):
                win._export_marks_csv()
            self.assertIn("\"'=1+1\"", Path(path).read_text(encoding="utf-8-sig"))
            win._clear_all_marks()
            with mock.patch("btf_viewer_pkg.mainwindow.QFileDialog.getOpenFileName",
                            return_value=(path, "")):
                win._import_marks_csv()
            self.assertEqual([x.label for x in win._measurements], ["=1+1"])

    def test_session_round_trip(self) -> None:
        win, m = self.win, self._measure()
        payload = json.loads(json.dumps(win._build_portable_session_payload()))
        # (The CPU load pane tells the visible times; it has no trace here.)
        lo, hi = self.view._visible_time_ns_range()
        payload["timelineViewport"].update(timeStart=lo, timeEnd=hi)
        self.assertEqual(payload["marks"], [{
            "id": m.id, "ns": m.ns, "end": m.end, "label": m.label,
            "type": "measurement", "row": m.row}])
        win._clear_all_marks()
        win._apply_portable_session_payload(payload)
        self.assertEqual(win._measurements, [m])
        self.assertEqual(win._bookmarks, [])
        self.assertEqual(len(self._badges()), 1)
        # One without an end is skipped, not turned into a bookmark.
        del payload["marks"][0]["end"]
        win._apply_portable_session_payload(payload)
        self.assertEqual((win._measurements, win._bookmarks), ([], []))

    def test_session_brings_back_the_part_that_was_shown(self) -> None:
        span = self.trace.time_max - self.trace.time_min
        lo = self.trace.time_min + span // 2
        hi = lo + span // 20
        payload = self.win._build_portable_session_payload()
        payload["timelineViewport"].update(timeStart=lo, timeEnd=hi)
        self.win._apply_portable_session_payload(payload)
        self._pump()
        a, b = self.view._visible_time_ns_range()
        self.assertAlmostEqual(a, lo, delta=span // 1000)
        self.assertAlmostEqual(b, hi, delta=span // 1000)

    def test_remembered_for_the_trace(self) -> None:
        win, m = self.win, self._measure()
        win._save_current_trace_state()
        win._measurements = []
        win._load_trace_state(str(EXAMPLE))
        self.assertEqual(win._measurements, [m])
        self.assertGreater(win._mark_next_id, m.id)

    def test_ai_clear_and_undo(self) -> None:
        win, m = self.win, self._measure()
        snap = win._ai_capture_gui_snapshot()
        self.assertNotIn("measurements", win._ai_clear_marks("all"))
        self.assertEqual(win._measurements, [m])
        self.assertIn("measurements", win._ai_clear_marks("everything"))
        self.assertEqual(win._measurements, [])
        win._ai_restore_gui_snapshot(snap)
        self.assertEqual(win._measurements, [m])

    def test_times_beyond_32_bits_reach_the_window(self) -> None:
        # A trace of a few seconds in ns; Qt's int has 32 bits.
        big = 5_000_000_000
        got = []
        self.view.measurement_requested.connect(lambda a, b, r: got.append((a, b)))
        self.view.bookmark_requested.connect(got.append)
        with mock.patch.object(self.win, "_push_undo_snapshot"):
            self.view.measurement_requested.emit(big, big + 7, "")
            self.view.bookmark_requested.emit(big)
        self.assertEqual(got, [(big, big + 7), big])


if __name__ == "__main__":
    unittest.main()
