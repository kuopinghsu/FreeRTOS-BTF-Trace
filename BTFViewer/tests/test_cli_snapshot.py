"""The files and messages of `snapshot`, and `slice` of a damaged file."""
from __future__ import annotations

import contextlib
import io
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

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtGui import QImage  # noqa: E402

from btf_viewer_pkg.cli import _CLI_COMMANDS  # noqa: E402

TRACE = BTF_ROOT.parent / "tracedata" / "example-2cores.btf.gz"


class TestCliSnapshot(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name)

    def cli(self, command: str, *args: str) -> tuple[int, str, str]:
        out, err = io.StringIO(), io.StringIO()
        argv = [str(a) for a in args]
        # The app draws off screen only when its arguments name a command.
        with mock.patch.object(sys, "argv", ["btf_viewer.py", command, *argv]), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = _CLI_COMMANDS[command](argv)
        return code, out.getvalue(), err.getvalue()

    def shoot(self, name: str, *args: str) -> QImage:
        path = self.dir / name
        code, out, err = self.cli("snapshot", TRACE, "-o", path, *args)
        self.assertEqual((code, out), (0, f"{path}\n"), err)
        image = QImage(str(path))
        self.assertFalse(image.isNull())
        return image

    def test_pictures_have_the_size_asked_for(self) -> None:
        for name, args, size in (
            ("t.png", ("--view", "timeline", "--width", "700", "--height", "420"), (700, 420)),
            ("s.png", ("--view", "timeline", "--width", "90", "--height", "30"), (90, 30)),
            # Of a plot window the two plots, without its margins and buttons.
            ("p.png", ("--view", "plot", "--metric", "tick"), (804, 538)),
            ("q.png", ("--view", "plot", "--metric", "tick", "--width", "1300", "--height", "700"), (1284, 618)),
            ("c.png", ("--view", "chord"), (1000, 680)),
        ):
            image = self.shoot(name, *args)
            self.assertEqual((image.width(), image.height()), size, name)

    def test_light_timeline_has_no_dark_lines_between_the_rows(self) -> None:
        image = self.shoot("l.png", "--view", "timeline", "--theme", "light",
                           "--width", "700", "--height", "500")
        dark = [y for y in range(image.height())
                if sum(image.pixelColor(x, y).lightness() < 100
                       for x in range(0, image.width(), 5)) > image.width() / 5 * 0.4]
        self.assertEqual(dark, [])

    def test_the_path_drilled_into_shows_its_tasks_and_the_scope(self) -> None:
        plain = self.shoot("h.png", "--view", "heatmap")
        drilled = self.shoot("d.png", "--view", "heatmap", "--drill-row", "0",
                             "--lo", "1050000", "--hi", "1150000")
        self.assertNotEqual(plain, drilled)

    def test_a_size_below_zero_is_an_error(self) -> None:
        for view in ("timeline", "chord"):
            code, out, err = self.cli("snapshot", TRACE, "--view", view, "--width", "-5",
                                      "-o", self.dir / "x.png")
            self.assertEqual((code, out), (1, ""))
            self.assertEqual(err, "error: --width and --height must be positive\n")
        self.assertEqual(list(self.dir.iterdir()), [])

    def test_a_folder_that_does_not_exist_is_an_error(self) -> None:
        for name in ("x.png", "x.svg"):
            code, out, err = self.cli("snapshot", TRACE, "--view", "timeline",
                                      "-o", self.dir / "no" / name)
            self.assertEqual((code, out), (1, ""))
            self.assertTrue(err.startswith("error: "), err)

    def test_slice_of_a_damaged_file_is_an_error(self) -> None:
        whole = TRACE.read_bytes()
        for name, data in (("a.zip", b"not a zip"), ("b.btf.gz", whole[:len(whole) // 2])):
            path = self.dir / name
            path.write_bytes(data)
            code, out, err = self.cli("slice", path, "--lo", "1", "--hi", "2",
                                      "-o", self.dir / "x.btf")
            self.assertEqual((code, out), (1, ""))
            self.assertTrue(err.startswith("error: "), err)


if __name__ == "__main__":
    unittest.main()
