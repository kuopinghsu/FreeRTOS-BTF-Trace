"""Icons and swatches have a pixel for each one of a HiDPI screen."""
from __future__ import annotations

import os
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtCore import QSize  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg import config  # noqa: E402

SQUARE = "M2 2h12v12H2z"
SVG = ('<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" '
       f'viewBox="0 0 16 16"><path fill="#ff0000" d="{SQUARE}"/></svg>')


class CrispIconTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])

    def test_pixmap_keeps_its_size_and_has_more_pixels(self) -> None:
        for ratio in (2.0, 3.0):
            with patch.object(config, "_screen_raster_ratio", return_value=ratio):
                pm = config._screen_svg_pixmap(SVG, 16)
            self.assertEqual(pm.devicePixelRatio(), ratio)
            self.assertEqual((pm.width(), pm.height()), (16 * ratio, 16 * ratio))
            self.assertEqual(pm.deviceIndependentSize().toSize(), QSize(16, 16))
            # The square fills the same part of it, not its corner.
            img = pm.toImage()
            for at, inside in ((1, False), (3, True), (13, True), (15, False)):
                p = int((at) * ratio)
                self.assertEqual(img.pixelColor(p, p).alpha() > 128, inside, (ratio, at))

    def test_icons_are_built_from_it(self) -> None:
        for icon in (config._svg_icon(SQUARE), config._svg_icon_markup(
                f'<path fill="#ff0000" d="{SQUARE}"/>')):
            self.assertGreaterEqual(icon.availableSizes()[0].width(), 32)
            size = icon.pixmap(QSize(16, 16)).deviceIndependentSize().toSize()
            self.assertEqual(size, QSize(16, 16))


if __name__ == "__main__":
    unittest.main()
