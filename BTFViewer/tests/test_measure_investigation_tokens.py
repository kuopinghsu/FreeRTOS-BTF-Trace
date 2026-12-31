"""scripts/measure_start_investigation_tokens.py runs and adds up its buckets once."""
from __future__ import annotations

import contextlib
import importlib.util
import io
import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

BTF_ROOT = Path(__file__).resolve().parents[1]
SCRIPT = BTF_ROOT / "scripts" / "measure_start_investigation_tokens.py"

TRACE = """#version 2.2.0
#timeScale ns
0,Core_0,0,T,A,0,resume,
100,Core_0,0,T,A,0,preempt,
100,Core_0,0,T,B,0,resume,
200,Core_0,0,T,B,0,preempt,
"""


class MeasureInvestigationTokensTests(unittest.TestCase):
    def test_runs_and_counts_the_system_prompt_once(self) -> None:
        spec = importlib.util.spec_from_file_location("measure_start_investigation_tokens", SCRIPT)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "builds").mkdir()
            trace = root / "t.btf"
            trace.write_text(TRACE, encoding="utf-8")
            with mock.patch.object(mod, "ROOT", root), contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(mod.main(["measure", str(trace)]), 0)
            report = json.loads(
                (root / "builds" / "start_investigation_token_breakdown.json").read_text(encoding="utf-8"))
        self.assertEqual(set(report["modes"]), {"compact", "balanced", "full"})
        for mode in report["modes"].values():
            schemas = mode["round0"]["tool_schema_tok"]
            for row in mode["per_tool"]:
                self.assertEqual(row["request_tok_est"], row["chat_tok"] + schemas)


if __name__ == "__main__":
    unittest.main()
