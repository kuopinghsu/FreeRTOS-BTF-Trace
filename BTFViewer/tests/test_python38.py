"""The viewer supports Python 3.8: nothing that came with 3.9 or later."""
from __future__ import annotations

import ast
import sys
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg.ai_tools import parse_btf_stats_href  # noqa: E402

# Methods of str and pathlib.Path that Python 3.8 does not have.
NEW_METHODS = {"removeprefix", "removesuffix", "is_relative_to", "with_stem"}


class Python38Tests(unittest.TestCase):
    def test_no_newer_syntax_or_methods(self) -> None:
        for path in sorted((BTF_ROOT / "btf_viewer_pkg").glob("*.py")):
            tree = ast.parse(path.read_text(encoding="utf-8"), str(path), feature_version=(3, 8))
            found = [f"{path.name}:{node.lineno} {node.attr}" for node in ast.walk(tree)
                     if isinstance(node, ast.Attribute) and node.attr in NEW_METHODS]
            self.assertEqual(found, [])

    def test_stats_link_with_a_page_title(self) -> None:
        self.assertEqual(parse_btf_stats_href("btfstats:Ready Gap"), "Ready Gap")
        self.assertEqual(parse_btf_stats_href("btfstats:section/Ready Gap"), "Ready Gap")
        self.assertEqual(parse_btf_stats_href("btfstats:section/exec"), "exec")


if __name__ == "__main__":
    unittest.main()
