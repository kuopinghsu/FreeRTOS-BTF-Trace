"""The Python, web and Rust apps carry the same version."""
from __future__ import annotations

import json
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


class AppVersionTests(unittest.TestCase):
    def test_all_apps_have_the_same_version(self) -> None:
        def find(path: str, pattern: str) -> str:
            m = re.search(pattern, (ROOT / path).read_text(encoding="utf-8"), re.M)
            self.assertIsNotNone(m, path)
            return m.group(1)

        web = json.loads((ROOT / "BTFViewer/web/package.json").read_text(encoding="utf-8"))["version"]
        self.assertEqual({
            "web, HTML reports": find("BTFViewer/web/src/utils/htmlReport.js",
                                      r"^export const APP_VERSION = '([^']+)'"),
            "Python": find("BTFViewer/btf_viewer_pkg/config.py", r'^_APP_VERSION = "([^"]+)"'),
            "Rust": find("BTFViewer-Rust/Cargo.toml", r'^version = "([^"]+)"'),
        }, dict.fromkeys(("web, HTML reports", "Python", "Rust"), web))


if __name__ == "__main__":
    unittest.main()
