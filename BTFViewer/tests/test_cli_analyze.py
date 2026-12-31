"""``analyze`` on the command line: the AI switches and the range options."""
from __future__ import annotations

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import cli  # noqa: E402

_TRACE = """\
#version 1.0.0
#timeScale us
1000,Core_0,0,T,[0/1]Worker,1,resume
1500,Core_0,0,T,[0/1]Worker,1,preempt
2000,Core_0,0,T,[0/1]Worker,1,resume
2600,Core_0,0,T,[0/1]Worker,1,terminate
"""


class CliAnalyzeTests(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        self.trace = self.tmp / "mini.btf"
        self.trace.write_text(_TRACE, encoding="utf-8")

    def _run(self, main, argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = main(argv)
        return code, out.getvalue(), err.getvalue()

    def _analyze_ai(self, cfg):
        with mock.patch.object(cli, "_cli_ai_rc_cfg", return_value=cfg), \
                mock.patch.object(cli, "ai_chat_completion",
                                  return_value={"content": "All fine."}) as chat:
            code, out, err = self._run(cli._cli_analyze_main, [
                str(self.trace), "--baseline", str(self.trace), "--ai"])
        self.assertEqual(code, 0)
        return chat.call_count, out, err

    def test_ai_narrative_obeys_the_settings(self) -> None:
        cloud = {"preset": "openai", "openai_base_url": "https://ai.example/v1"}
        local = {"preset": "ollama", "ollama_base_url": "http://127.0.0.1:11434/v1"}
        for cfg, calls, note in (
                ({}, 1, ""),
                (cloud, 1, ""),
                ({**cloud, "trace_sensitive": "false", "enabled": "true"}, 1, ""),
                ({**cloud, "trace_sensitive": "true"}, 0, "Cloud AI disabled"),
                ({**local, "trace_sensitive": "true"}, 1, ""),
                ({**local, "enabled": "false"}, 0, "AI is disabled in Settings")):
            count, out, err = self._analyze_ai(cfg)
            self.assertEqual(count, calls, cfg)
            self.assertEqual("--- AI narrative ---" in out, bool(calls), cfg)
            if note:
                self.assertIn(f"(AI narrative skipped: {note}", err)

    def test_baseline_with_a_byte_order_mark(self) -> None:
        base = self.tmp / "base.json"
        self._run(cli._cli_analyze_main, [str(self.trace), "--save-baseline", str(base)])
        base.write_text(base.read_text(encoding="utf-8"), encoding="utf-8-sig")
        code, _out, err = self._run(
            cli._cli_analyze_main, [str(self.trace), "--baseline", str(base)])
        self.assertEqual((code, err), (0, ""))

    def test_half_a_range_names_the_options(self) -> None:
        t = str(self.trace)
        out = str(self.tmp / "c.html")
        for main, argv, names in (
                (cli._cli_info_main, [t, "--lo", "5"], "(--lo and --hi)"),
                (cli._cli_compare_main, [t, t, "-o", out, "--lo-a", "5"], "(--lo-a and --hi-a)"),
                (cli._cli_compare_main, [t, t, "-o", out, "--hi-b", "5"], "(--lo-b and --hi-b)"),
                (cli._cli_analyze_main, [t, "--baseline", t, "--lo-b", "5"],
                 "(--lo-b and --hi-b)")):
            code, _out, err = self._run(main, argv)
            self.assertEqual(code, 1, argv)
            self.assertIn(names, err)


if __name__ == "__main__":
    unittest.main()
