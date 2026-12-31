"""What the AI client sends to a server, and what it makes of its errors."""
from __future__ import annotations

import io
import json
import os
import sys
import unittest
import urllib.error
from pathlib import Path
from unittest.mock import patch

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

from btf_viewer_pkg.ai_assistant import (  # noqa: E402
    AI_API_KEY_REQUIRED,
    ai_chat_completion,
    ai_test_connection,
)

_LAN = "http://192.168.1.5:11434/v1"


class _Server:
    """Stands in for ``urlopen``; *refuse* returns (code, error text) or None."""

    def __init__(self, refuse=None) -> None:
        self.bodies = []
        self._refuse = refuse

    def __call__(self, req, timeout=None, **_kw):  # noqa: ANN001
        if req.data is None:
            return io.BytesIO(b'{"data":[{"id":"m"}]}')
        body = json.loads(req.data.decode("utf-8"))
        self.bodies.append(body)
        err = self._refuse(body) if self._refuse else None
        if err:
            raise urllib.error.HTTPError(
                req.full_url, err[0], "Refused", None, io.BytesIO(err[1].encode("utf-8")))
        return io.BytesIO(
            b'{"choices":[{"message":{"role":"assistant","content":"done"}}]}')


def _reasoning_model(body):
    if "max_tokens" not in body:
        return None
    return 400, json.dumps({"error": {
        "message": "Unsupported parameter: 'max_tokens' is not supported with this "
                   "model. Use 'max_completion_tokens' instead.",
        "type": "invalid_request_error", "param": "max_tokens",
        "code": "unsupported_parameter"}})


class AiHttpTests(unittest.TestCase):
    def _serve(self, refuse=None) -> _Server:
        srv = _Server(refuse)
        patcher = patch("btf_viewer_pkg.ai_assistant.urllib.request.urlopen", srv)
        patcher.start()
        self.addCleanup(patcher.stop)
        # A key in the environment of the person who runs the tests.
        env = patch.dict(os.environ)
        env.start()
        self.addCleanup(env.stop)
        for name in ("OPENAI_API_KEY", "GEMINI_API_KEY", "OLLAMA_API_KEY"):
            os.environ.pop(name, None)
        return srv

    def test_model_that_refuses_max_tokens(self) -> None:
        srv = self._serve(_reasoning_model)
        turn = ai_chat_completion(
            "q", base_url=_LAN, model="m", api_key="k", max_tokens=500)
        self.assertEqual(turn["content"], "done")
        self.assertEqual(["max_tokens" in b for b in srv.bodies], [True, False])

        srv.bodies.clear()
        msg = ai_test_connection(_LAN, "m", api_key="k")
        self.assertIn("Connected", msg)
        # Both probes, the chat and the tools, are repeated without the limit.
        self.assertEqual(
            [("max_tokens" in b, "tools" in b) for b in srv.bodies],
            [(True, False), (False, False), (True, True), (False, True)])

    def test_model_that_refuses_max_tokens_and_tools(self) -> None:
        def refuse(body):
            if "tools" in body:
                return 400, '{"error":"m does not support tools"}'
            return _reasoning_model(body)

        srv = self._serve(refuse)
        turn = ai_chat_completion(
            "q", base_url=_LAN, model="m", api_key="k", max_tokens=500,
            tools=[{"type": "function", "function": {"name": "t"}}])
        self.assertEqual(turn["content"], "done")
        self.assertEqual(len(srv.bodies), 3)

    def test_other_400_is_not_repeated(self) -> None:
        srv = self._serve(lambda body: (400, '{"error":"unknown model"}'))
        with self.assertRaises(RuntimeError) as ctx:
            ai_chat_completion("q", base_url=_LAN, model="m", api_key="k", max_tokens=9)
        self.assertIn("HTTP 400: unknown model", str(ctx.exception))
        self.assertEqual(len(srv.bodies), 1)

    def test_long_provider_error_is_shown(self) -> None:
        text = "You exceeded your current quota. " + "See the rate limits. " * 40
        body = json.dumps([{"error": {
            "code": 429, "message": text, "status": "RESOURCE_EXHAUSTED"}}], indent=2)
        self._serve(lambda _body: (429, body))
        for call in (
            lambda: ai_chat_completion("q", base_url=_LAN, model="m", api_key="k"),
            lambda: ai_test_connection(_LAN, "m", api_key="k"),
        ):
            with self.assertRaises(RuntimeError) as ctx:
                call()
            self.assertIn(
                "HTTP 429: You exceeded your current quota.", str(ctx.exception))
            self.assertLess(len(str(ctx.exception)), 900)

    def test_authentication_none_needs_no_key_in_the_lan(self) -> None:
        srv = self._serve()
        for kw in ({"auth_mode": "none"}, {"auth_mode": "none", "preset": "custom"}):
            turn = ai_chat_completion("q", base_url=_LAN, model="m", **kw)
            self.assertEqual(turn["content"], "done")
        self.assertIn("Connected", ai_test_connection(_LAN, "m", auth_mode="none"))
        srv.bodies.clear()
        for mode in ("", "api_key", "browser"):
            with self.assertRaises(RuntimeError) as ctx:
                ai_chat_completion(
                    "q", base_url=_LAN, model="m", preset="openai", auth_mode=mode)
            self.assertEqual(str(ctx.exception), AI_API_KEY_REQUIRED)
            with self.assertRaises(RuntimeError):
                ai_test_connection(_LAN, "m", preset_id="openai", auth_mode=mode)
        self.assertEqual(srv.bodies, [])


if __name__ == "__main__":
    unittest.main()
