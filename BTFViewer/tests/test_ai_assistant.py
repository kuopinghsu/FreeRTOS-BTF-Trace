"""AI assistant helpers (no Ollama network required)."""
from __future__ import annotations

import json
import os
import re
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

from btf_viewer_pkg.ai_assistant import (  # noqa: E402
    AI_AUTH_API_KEY,
    AI_AUTH_BROWSER,
    AI_AUTH_NONE,
    AI_PRESET_CUSTOM,
    AI_PRESET_GEMINI,
    AI_PRESET_OLLAMA,
    AI_PRESET_OPENAI,
    AI_CHAT_TIMEOUT_S,
    AI_LIVE_RETRY_ATTEMPTS,
    AI_LIVE_RETRY_DELAY_S,
    ai_error_is_retryable,
    call_ai_with_retries,
    AI_TEMPLATE_MENU_GROUPS,
    AI_DEFAULT_TEMPLATE_ORDER,
    AI_START_INVESTIGATION_ID,
    AI_TEMPLATE_MRU_MAX,
    AI_TEMPLATE_QUESTIONS,
    DEFAULT_AI_BASE_URL,
    DEFAULT_AI_PRESET,
    _ai_log_document_html,
    _format_ai_log_html,
    ai_chat_completion,
    live_benchmark_chat,
    append_ai_mcp_log,
    append_explain_region_bounds,
    apply_ai_preset,
    build_ai_settings_json,
    build_ai_system_prompt,
    build_ai_user_message,
    ai_jump_annotation_note,
    ask_ai_selection_can_ask,
    ask_ai_selection_menu_label,
    ASK_AI_SELECTION_PREVIEW_CHARS,
    cursor_region_bounds,
    extract_jump_times,
    dump_ai_template_usage,
    dump_recent_ai_templates,
    parse_ai_template_usage,
    parse_recent_ai_templates,
    record_ai_template_use,
    sanitize_ai_template_usage,
    sanitize_recent_ai_templates,
    suggest_primary_ai_template,
    visible_ai_templates,
    format_ai_conversation_html,
    format_ai_conversation_markdown,
    format_ai_conversation_text,
    is_local_ai_host,
    markdown_to_safe_html,
    match_model_name,
    migrate_ai_settings,
    normalize_ai_base_url,
    normalize_ai_context,
    normalize_ai_preset,
    parse_ai_settings_json,
    parse_btf_fold_href,
    strip_ai_settings_jsonc,
    resolve_ai_settings,
    _btf_fold_href,
    _ev_fold_id,
)
from btf_viewer_pkg.ui_theme import UI_THEME  # noqa: E402
from btf_viewer_pkg.ai_tools import (  # noqa: E402
    GEMINI_SKIP_THOUGHT_SIGNATURE,
    ai_viewer_tools,
)


class AiAssistantHelpersTests(unittest.TestCase):
    def test_templates_nonempty(self) -> None:
        self.assertGreaterEqual(len(AI_TEMPLATE_QUESTIONS), 5)
        ids = [t[0] for t in AI_TEMPLATE_QUESTIONS]
        self.assertEqual(ids[0], "findings")
        self.assertEqual(AI_TEMPLATE_QUESTIONS[0][1], "Analysis Findings")
        self.assertEqual(ids[1], "explain_region")
        self.assertEqual(AI_TEMPLATE_QUESTIONS[1][1], "Explain region")
        self.assertEqual(ids[2], "investigate")
        self.assertEqual(AI_TEMPLATE_QUESTIONS[2][1], "Investigate")
        self.assertEqual(ids[3], "verify")
        self.assertEqual(AI_TEMPLATE_QUESTIONS[3][1], "Verify finding")
        self.assertEqual(ids[4], "root_cause")
        self.assertEqual(AI_TEMPLATE_QUESTIONS[4][1], "Test leading explanation")
        self.assertEqual(ids[5], "compare")
        self.assertEqual(AI_TEMPLATE_QUESTIONS[5][1], "Trace Compare")
        self.assertIn("triage", ids)
        self.assertIn("task_profile", ids)
        self.assertIn("diagnostic_report", ids)
        self.assertIn("what_if", ids)
        self.assertIn("optimize", ids)
        self.assertIn("migrations", ids)
        self.assertEqual(AI_TEMPLATE_QUESTIONS[6][1], "Triage findings")
        self.assertIn("auto_investigate", ids)
        self.assertEqual(AI_TEMPLATE_QUESTIONS[-1][0], "auto_investigate")
        self.assertEqual(AI_TEMPLATE_QUESTIONS[-1][1], "Auto investigate")
        self.assertNotIn("tooldemo", ids)

    def test_templates_match_web_ai_client(self) -> None:
        """Keep AI_TEMPLATE_QUESTIONS in sync with web/src/utils/aiClient.js."""
        import re

        js = (BTF_ROOT / "web/src/utils/aiClient.js").read_text(encoding="utf-8")
        start = js.index("export const AI_TEMPLATE_QUESTIONS = [")
        chunk = js[start:]
        web = []
        for m in re.finditer(
            r"id:\s*(?:'([^']+)'|AI_COMPARE_TEMPLATE_ID)\s*,\s*label:\s*'([^']+)'\s*,\s*"
            r"prompt:\s*((?:'[^']*'\s*\+\s*)*'[^']*')",
            chunk,
        ):
            tid = m.group(1) or "compare"
            label, expr = m.group(2), m.group(3)
            prompt = "".join(re.findall(r"'([^']*)'", expr))
            web.append((tid, label, prompt))
            if tid == "auto_investigate":
                break
        self.assertEqual(list(AI_TEMPLATE_QUESTIONS), web)

    def test_template_mru_and_more_groups_cover_all(self) -> None:
        """More groups cover every template; MRU helpers match aiClient.js."""
        import re

        all_ids = [t[0] for t in AI_TEMPLATE_QUESTIONS]
        menu_ids = [tid for _g, ids in AI_TEMPLATE_MENU_GROUPS for tid in ids]
        self.assertEqual(sorted(menu_ids), sorted(all_ids))
        self.assertEqual(len(menu_ids), len(set(menu_ids)))
        self.assertEqual(AI_TEMPLATE_MRU_MAX, 3)
        self.assertEqual(AI_START_INVESTIGATION_ID, "auto_investigate")
        self.assertIn("investigate", AI_DEFAULT_TEMPLATE_ORDER)

        recent, usage = record_ai_template_use(
            AI_START_INVESTIGATION_ID, [], {})
        self.assertEqual(recent, [])
        self.assertEqual(usage, {})
        recent, usage = record_ai_template_use(
            "migrations", ["investigate"], {"investigate": 2})
        self.assertEqual(recent, ["migrations", "investigate"])
        self.assertEqual(usage["migrations"], 1)
        self.assertEqual(usage["investigate"], 2)
        self.assertEqual(
            sanitize_recent_ai_templates(
                ["migrations", "auto_investigate", "bogus", "migrations"]),
            ["migrations"],
        )
        self.assertEqual(
            sanitize_ai_template_usage(
                {"investigate": 3, "bogus": 9, "migrations": 0}),
            {"investigate": 3},
        )
        self.assertEqual(
            parse_recent_ai_templates(dump_recent_ai_templates(recent)),
            recent,
        )
        self.assertEqual(
            parse_ai_template_usage(dump_ai_template_usage(usage)),
            usage,
        )
        self.assertEqual(
            visible_ai_templates(recent=[], usage={}),
            [
                tid for tid in AI_DEFAULT_TEMPLATE_ORDER[:AI_TEMPLATE_MRU_MAX]
                if tid != AI_START_INVESTIGATION_ID
            ],
        )
        self.assertEqual(
            visible_ai_templates(
                recent=["migrations", "compare"],
                usage={"verify": 9},
                is_applicable=lambda tid: tid != "compare",
            ),
            ["migrations", "verify", "investigate", "explain_finding", "triage"][
                :AI_TEMPLATE_MRU_MAX],
        )

        js = (BTF_ROOT / "web/src/utils/aiClient.js").read_text(encoding="utf-8")
        self.assertIn("export function visibleAiTemplates", js)
        self.assertIn("export function recordAiTemplateUse", js)
        self.assertIn("export const AI_DEFAULT_TEMPLATE_ORDER", js)
        self.assertNotIn("AI_TEMPLATE_PRIMARY_IDS", js)
        self.assertNotIn("aiTemplatePrimaryRows", js)

        self.assertEqual(suggest_primary_ai_template(finding_id="F1"), "verify")
        self.assertEqual(
            suggest_primary_ai_template(
                finding_id="F1", guide_stage="investigate"),
            "explain_finding",
        )
        self.assertEqual(suggest_primary_ai_template(cursor_count=2), "investigate")

        groups = re.search(
            r"export const AI_TEMPLATE_MENU_GROUPS = \[([\s\S]*?)\]\s*\n\n", js)
        self.assertIsNotNone(groups)
        web_groups = []
        for gm in re.finditer(
            r"label:\s*'([^']+)'\s*,\s*ids:\s*\[([^\]]+)\]", groups.group(1)
        ):
            web_groups.append(
                (gm.group(1), tuple(re.findall(r"'([^']+)'", gm.group(2))))
            )
        self.assertEqual(list(AI_TEMPLATE_MENU_GROUPS), web_groups)

    def test_normalize_ai_base_url(self) -> None:
        self.assertEqual(
            normalize_ai_base_url("http://localhost:11434"),
            "http://localhost:11434/v1",
        )
        self.assertEqual(
            normalize_ai_base_url("http://localhost:11434/api"),
            "http://localhost:11434/v1",
        )
        self.assertEqual(
            normalize_ai_base_url("https://api.openai.com/v1/chat/completions"),
            "https://api.openai.com/v1",
        )
        self.assertEqual(normalize_ai_base_url(""), DEFAULT_AI_BASE_URL)

    def test_a_chat_url_below_api_is_kept(self) -> None:
        """Open WebUI: …/api is the OpenAI-compatible root there."""
        url = "http://localhost:3000/api/chat/completions"
        self.assertEqual(normalize_ai_base_url(url), "http://localhost:3000/api")
        # Imported settings are normalized again when they are used.
        patch = parse_ai_settings_json({"preset": "custom", "base_url": url})
        self.assertEqual(
            normalize_ai_base_url(patch["custom_base_url"]), "http://localhost:3000/api")
        self.assertEqual(
            parse_ai_settings_json({"preset": "custom", "base_url": "http://h:1/v1/"})[
                "custom_base_url"], "http://h:1/v1")

    def test_normalize_ai_preset(self) -> None:
        self.assertEqual(normalize_ai_preset(None), DEFAULT_AI_PRESET)
        self.assertEqual(normalize_ai_preset("ollama"), AI_PRESET_OLLAMA)
        self.assertEqual(normalize_ai_preset("gemini"), AI_PRESET_GEMINI)
        self.assertEqual(normalize_ai_preset("openai"), AI_PRESET_OPENAI)
        self.assertEqual(normalize_ai_preset("chatgpt"), AI_PRESET_OPENAI)
        # Unknown vendor names stay as extra presets (Import adds them).
        self.assertEqual(normalize_ai_preset("deepseek"), "deepseek")
        self.assertEqual(normalize_ai_preset("grok"), "grok")

    def test_apply_ai_preset(self) -> None:
        ollama = apply_ai_preset(AI_PRESET_OLLAMA)
        self.assertEqual(ollama["preset"], AI_PRESET_OLLAMA)
        self.assertEqual(ollama["base_url"], "http://localhost:11434/v1")
        gem = apply_ai_preset(AI_PRESET_GEMINI)
        self.assertIn("generativelanguage", gem["base_url"])
        self.assertEqual(gem["model"], "gemini-flash-lite-latest")
        oai = apply_ai_preset(AI_PRESET_OPENAI)
        self.assertEqual(oai["base_url"], "https://api.openai.com/v1")
        self.assertTrue(oai["model"])

    def test_resolve_ai_settings_per_preset(self) -> None:
        cfg = {
            "preset": AI_PRESET_GEMINI,
            "ollama_model": "llama3.2:3b",
            "gemini_api_key": "k",
        }
        active = resolve_ai_settings(cfg)
        self.assertEqual(active["preset"], AI_PRESET_GEMINI)
        self.assertEqual(active["api_key"], "k")
        self.assertEqual(active["model"], "gemini-flash-lite-latest")
        self.assertEqual(active["auth_mode"], AI_AUTH_API_KEY)
        other = resolve_ai_settings(cfg, AI_PRESET_OLLAMA)
        self.assertEqual(other["model"], "llama3.2:3b")
        self.assertEqual(other["api_key"], "")
        self.assertEqual(other["auth_mode"], AI_AUTH_NONE)

    def test_migrate_legacy_ai_settings(self) -> None:
        patch = migrate_ai_settings({
            "provider": "openai_compatible",
            "openai_preset": "gemini",
            "openai_base_url": "https://generativelanguage.googleapis.com/v1beta/openai",
            "openai_model": "gemini-3.6-flash",
            "openai_api_key": "cloud-key",
            "ollama_url": "http://localhost:11434",
            "ollama_model": "phi4-mini:3.8b",
        })
        self.assertEqual(patch["preset"], AI_PRESET_GEMINI)
        self.assertEqual(patch["gemini_model"], "gemini-3.6-flash")
        self.assertEqual(patch["gemini_api_key"], "cloud-key")
        self.assertEqual(patch["ollama_base_url"], "http://localhost:11434/v1")
        # The retired openai_* fields held Gemini values, so they are cleared.
        self.assertEqual(patch["openai_model"], "")
        self.assertEqual(patch["openai_api_key"], "")
        # A settings dict already in the new shape needs no patch, even though
        # its openai_* keys look like the old ones.
        self.assertEqual(migrate_ai_settings({
            "preset": AI_PRESET_OPENAI,
            "openai_base_url": "https://api.openai.com/v1",
            "openai_api_key": "sk-keep",
        }), {})
        # An old OpenAI setup keeps its fields under the OpenAI preset.
        legacy_openai = migrate_ai_settings({
            "provider": "openai_compatible",
            "openai_preset": "openai",
            "openai_base_url": "https://api.openai.com/v1",
            "openai_api_key": "sk-keep",
        })
        self.assertEqual(legacy_openai["preset"], AI_PRESET_OPENAI)
        self.assertEqual(legacy_openai["openai_base_url"], "https://api.openai.com/v1")
        self.assertNotIn("openai_api_key", legacy_openai)
        # An old xAI setup becomes Custom and vacates the openai_* keys.
        legacy_xai = migrate_ai_settings({
            "provider": "openai_compatible",
            "openai_preset": "xai",
            "openai_base_url": "https://api.x.ai/v1",
            "openai_api_key": "xai-key",
        })
        self.assertEqual(legacy_xai["preset"], AI_PRESET_CUSTOM)
        self.assertEqual(legacy_xai["custom_base_url"], "https://api.x.ai/v1")
        self.assertEqual(legacy_xai["custom_api_key"], "xai-key")
        self.assertEqual(legacy_xai["openai_base_url"], "")
        self.assertEqual(legacy_xai["openai_api_key"], "")

    def test_parse_ai_settings_json(self) -> None:
        patch = parse_ai_settings_json(
            '{"preset": "gemini",'
            ' "base_url": "https://generativelanguage.googleapis.com/v1beta/openai",'
            ' "model": "gemini-flash-lite-latest", "api_key": "",'
            ' "response_language": "English"}'
        )
        self.assertEqual(patch["preset"], AI_PRESET_GEMINI)
        self.assertEqual(patch["gemini_model"], "gemini-flash-lite-latest")
        self.assertEqual(patch["response_language"], "English")
        # An empty key means "fall back to the environment", so nothing is written.
        self.assertNotIn("gemini_api_key", patch)

    def test_parse_ai_settings_json_shapes(self) -> None:
        # camelCase keys import too.
        openai = parse_ai_settings_json({
            "preset": "openai",
            "baseUrl": "https://api.openai.com",
            "model": "gpt-4o-mini",
            "apiKey": "Bearer sk-test",
        })
        self.assertEqual(openai["preset"], AI_PRESET_OPENAI)
        self.assertEqual(openai["openai_base_url"], "https://api.openai.com/v1")
        self.assertEqual(openai["openai_api_key"], "sk-test")
        # A vendor name that is not a builtin becomes an extra preset.
        xai = parse_ai_settings_json({
            "preset": "xai",
            "base_url": "https://api.x.ai/v1",
            "model": "grok-2",
        })
        self.assertEqual(xai["preset"], "xai")
        self.assertEqual(xai["xai_model"], "grok-2")
        extras = json.loads(xai["extra_presets"])
        self.assertEqual(extras[0]["id"], "xai")
        # No preset given: inferred from the base URL.
        local = parse_ai_settings_json({"base_url": "http://localhost:11434"})
        self.assertEqual(local["preset"], AI_PRESET_OLLAMA)
        self.assertEqual(local["ollama_base_url"], "http://localhost:11434/v1")
        # Several endpoints in one file.
        multi = parse_ai_settings_json({
            "preset": "ollama",
            "presets": {"gemini": {"api_key": "k"}, "ollama": {"model": "m"}},
        })
        self.assertEqual(multi["preset"], AI_PRESET_OLLAMA)
        self.assertEqual(multi["gemini_api_key"], "k")
        self.assertEqual(multi["ollama_model"], "m")

    def test_parse_ai_settings_json_checkboxes(self) -> None:
        patch = parse_ai_settings_json({
            "preset": "ollama",
            "model": "qwen3.5:9b",
            "enabled": False,
            "redact_task_names": True,
            "trace_sensitive": True,
            "mcp_log": True,
        })
        self.assertEqual(patch["enabled"], "false")
        self.assertEqual(patch["redact_task_names"], "true")
        self.assertEqual(patch["trace_sensitive"], "true")
        self.assertEqual(patch["mcp_log"], "true")
        # Omitted flags are not written, so the dialog leaves them alone.
        skipped = parse_ai_settings_json({
            "preset": "ollama",
            "model": "qwen3.5:9b",
        })
        self.assertNotIn("enabled", skipped)

    def test_parse_ai_settings_json_errors(self) -> None:
        for bad in (
            "not json",
            "[]",
            '{"preset": "claude"}',
            '{"model": ""}',
            '{"preset": "custom", "model": "m"}',
            '{"base_url": "ftp://example.com"}',
        ):
            with self.assertRaises(ValueError):
                parse_ai_settings_json(bad)

    def test_build_ai_settings_json_exports_every_preset_with_defaults(self) -> None:
        preset_values = {
            AI_PRESET_GEMINI: {
                "base_url": "", "model": "gemini-flash-lite-latest",
                "api_key": "secret", "auth_mode": "api_key",
            },
            AI_PRESET_OPENAI: {
                "base_url": "", "model": "", "api_key": "sk-live", "auth_mode": "",
            },
        }
        doc = build_ai_settings_json(
            AI_PRESET_GEMINI, preset_values, [],
            response_language="English", enabled=True,
            redact_task_names=True, trace_sensitive=False,
            context_mode="compact", mcp_log=False,
        )
        self.assertEqual(doc["preset"], AI_PRESET_GEMINI)
        self.assertEqual(doc["response_language"], "English")
        self.assertTrue(doc["enabled"])
        self.assertTrue(doc["redact_task_names"])
        self.assertFalse(doc["trace_sensitive"])
        self.assertEqual(doc["context_mode"], "compact")
        self.assertFalse(doc["mcp_log"])
        # Every builtin preset is present, not just the active one.
        self.assertEqual(
            sorted(doc["presets"].keys()),
            sorted([AI_PRESET_CUSTOM, AI_PRESET_OLLAMA, AI_PRESET_OPENAI, AI_PRESET_GEMINI]),
        )
        self.assertEqual(doc["presets"][AI_PRESET_GEMINI]["model"], "gemini-flash-lite-latest")
        self.assertEqual(doc["presets"][AI_PRESET_GEMINI]["auth_mode"], "api_key")
        self.assertEqual(doc["presets"][AI_PRESET_GEMINI]["api_key"], "")
        self.assertNotIn("sk-live", json.dumps(doc))
        # Untouched presets fall back to their built-in default base URL / model.
        self.assertEqual(doc["presets"][AI_PRESET_OLLAMA]["base_url"], "http://localhost:11434/v1")
        self.assertEqual(doc["presets"][AI_PRESET_OLLAMA]["model"], "qwen3.5:9b")
        self.assertEqual(doc["presets"][AI_PRESET_OLLAMA]["api_key"], "")
        self.assertEqual(doc["presets"][AI_PRESET_CUSTOM]["base_url"], "")
        self.assertNotIn("label", doc["presets"][AI_PRESET_GEMINI])
        # api_key_env is not a secret — always emitted, falling back to each
        # builtin's default even when the user never set one explicitly.
        self.assertEqual(doc["presets"][AI_PRESET_GEMINI]["api_key_env"], "GEMINI_API_KEY")
        self.assertEqual(doc["presets"][AI_PRESET_OPENAI]["api_key_env"], "OPENAI_API_KEY")
        self.assertEqual(doc["presets"][AI_PRESET_OLLAMA]["api_key_env"], "OLLAMA_API_KEY")
        self.assertEqual(doc["presets"][AI_PRESET_CUSTOM]["api_key_env"], "")

    def test_build_ai_settings_json_api_key_env_round_trips_through_import(self) -> None:
        preset_values = {
            "openrouter": {
                "base_url": "https://openrouter.ai/api/v1", "model": "openai/gpt-5",
                "api_key": "or-secret", "api_key_env": "OPENROUTER_API_KEY",
                "auth_mode": "api_key",
            },
        }
        doc = build_ai_settings_json(
            "openrouter", preset_values, [{"id": "openrouter", "label": "OpenRouter"}])
        self.assertEqual(doc["presets"]["openrouter"]["api_key_env"], "OPENROUTER_API_KEY")
        self.assertEqual(doc["presets"]["openrouter"]["api_key"], "")
        self.assertNotIn("or-secret", json.dumps(doc))

        patch = parse_ai_settings_json(json.dumps(doc))
        self.assertEqual(patch["openrouter_api_key_env"], "OPENROUTER_API_KEY")
        self.assertNotIn("openrouter_api_key", patch)

    def test_build_ai_settings_json_labels_extras_and_round_trips(self) -> None:
        preset_values = {
            "xai": {
                "base_url": "https://api.x.ai/v1", "model": "grok-2",
                "api_key": "secret", "auth_mode": "api_key",
            },
        }
        doc = build_ai_settings_json(
            "xai", preset_values, [{"id": "xai", "label": "xAI"}])
        self.assertEqual(doc["preset"], "xai")
        self.assertEqual(doc["presets"]["xai"]["label"], "xAI")
        self.assertEqual(doc["presets"]["xai"]["base_url"], "https://api.x.ai/v1")
        self.assertEqual(doc["presets"]["xai"]["model"], "grok-2")
        self.assertEqual(doc["presets"]["xai"]["api_key"], "")

        patch = parse_ai_settings_json(json.dumps(doc))
        self.assertEqual(patch["preset"], "xai")
        self.assertEqual(patch["xai_base_url"], "https://api.x.ai/v1")
        self.assertEqual(patch["xai_model"], "grok-2")
        # Redacted key means re-importing leaves the current key unchanged.
        self.assertNotIn("xai_api_key", patch)

    def test_example_ai_settings_files_import(self) -> None:
        here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        expected = {
            "gemini.json": (AI_PRESET_GEMINI, "api_key"),
            "openai.json": (AI_PRESET_OPENAI, "api_key"),
            "ollama.json": (AI_PRESET_OLLAMA, "none"),
            "deepseek.json": ("deepseek", "api_key"),
            "grok.json": ("grok", "api_key"),
        }
        for name, (preset, auth) in expected.items():
            path = os.path.join(here, "examples", "ai", name)
            with open(path, encoding="utf-8") as fh:
                text = fh.read()
            patch = parse_ai_settings_json(text)
            self.assertEqual(patch["preset"], preset, name)
            self.assertTrue(patch[f"{preset}_base_url"], name)
            self.assertTrue(patch[f"{preset}_model"], name)
            self.assertEqual(patch[f"{preset}_auth_mode"], auth, name)
            self.assertIn("// auth_mode:", text, name)
            self.assertEqual(patch["enabled"], "true", name)
            self.assertEqual(patch["redact_task_names"], "false", name)
            self.assertEqual(patch["trace_sensitive"], "false", name)
            self.assertEqual(patch["mcp_log"], "false", name)
        multi_path = os.path.join(here, "examples", "ai", "presets.json")
        with open(multi_path, encoding="utf-8") as fh:
            multi_text = fh.read()
        self.assertIn("// auth_mode:", multi_text)
        multi = parse_ai_settings_json(multi_text)
        self.assertEqual(multi["preset"], AI_PRESET_OLLAMA)
        self.assertEqual(multi["ollama_auth_mode"], "none")
        self.assertEqual(multi["gemini_auth_mode"], "api_key")
        self.assertTrue(multi["openai_model"])
        self.assertTrue(multi["deepseek_base_url"])
        self.assertTrue(multi["grok_base_url"])
        self.assertEqual(multi["enabled"], "true")
        extras = {row["id"] for row in json.loads(multi["extra_presets"])}
        self.assertEqual(extras, {"deepseek", "grok"})

    def test_ai_chat_requires_key_for_remote(self) -> None:
        from unittest.mock import patch

        from btf_viewer_pkg.ai_assistant import ai_chat

        env = {
            "OPENAI_API_KEY": "",
            "GEMINI_API_KEY": "",
            "OLLAMA_API_KEY": "",
        }
        with patch.dict(os.environ, env, clear=False):
            with self.assertRaises(RuntimeError) as ctx:
                ai_chat("hi", base_url="https://api.openai.com/v1", api_key="")
        self.assertIn("API key required", str(ctx.exception))

    def test_resolve_ai_api_key_settings_then_env(self) -> None:
        from unittest.mock import patch

        from btf_viewer_pkg.ai_assistant import resolve_ai_api_key

        empty = {
            "OPENAI_API_KEY": "",
            "GEMINI_API_KEY": "",
            "OLLAMA_API_KEY": "",
        }
        with patch.dict(os.environ, empty, clear=False):
            self.assertEqual(resolve_ai_api_key("sk-settings"), "sk-settings")
            self.assertEqual(resolve_ai_api_key(""), "")
        # No preset_id/api_key_env given: legacy generic chain, preserved for
        # callers that don't know the preset (e.g. resolve_benchmark_api_key's
        # no-env= fallback in ai_case.py).
        with patch.dict(
            os.environ,
            {**empty, "OPENAI_API_KEY": "sk-openai", "GEMINI_API_KEY": "sk-gemini"},
            clear=False,
        ):
            self.assertEqual(resolve_ai_api_key(""), "sk-openai")
        with patch.dict(
            os.environ,
            {**empty, "GEMINI_API_KEY": "sk-gemini", "OLLAMA_API_KEY": "sk-ollama"},
            clear=False,
        ):
            self.assertEqual(resolve_ai_api_key(""), "sk-gemini")
        with patch.dict(
            os.environ,
            {**empty, "CURSOR_API_KEY": "cursor-secret"},
            clear=False,
        ):
            self.assertEqual(resolve_ai_api_key(""), "")

    def test_resolve_ai_api_key_is_preset_specific(self) -> None:
        """AI_SETTINGS_TODO.md item 4: a Gemini preset must never borrow
        OPENAI_API_KEY, even though it's set and Gemini's own key is not."""
        from unittest.mock import patch

        from btf_viewer_pkg.ai_assistant import resolve_ai_api_key

        empty = {"OPENAI_API_KEY": "", "GEMINI_API_KEY": "", "OLLAMA_API_KEY": ""}
        with patch.dict(os.environ, {**empty, "OPENAI_API_KEY": "sk-openai"}, clear=False):
            self.assertEqual(
                resolve_ai_api_key("", preset_id=AI_PRESET_GEMINI), "")
            self.assertEqual(
                resolve_ai_api_key("", preset_id=AI_PRESET_OPENAI), "sk-openai")
        with patch.dict(os.environ, {**empty, "GEMINI_API_KEY": "sk-gemini"}, clear=False):
            self.assertEqual(
                resolve_ai_api_key("", preset_id=AI_PRESET_GEMINI), "sk-gemini")
            # A saved key always wins over the env var.
            self.assertEqual(
                resolve_ai_api_key("sk-saved", preset_id=AI_PRESET_GEMINI), "sk-saved")
        # An explicit api_key_env (imported/custom preset) overrides the default.
        with patch.dict(os.environ, {**empty, "MY_KEY": "sk-custom"}, clear=False):
            self.assertEqual(
                resolve_ai_api_key(
                    "", preset_id="openrouter", api_key_env="MY_KEY"), "sk-custom")
            self.assertEqual(resolve_ai_api_key("", preset_id="openrouter"), "")

    def test_ai_preset_api_key_env_defaults(self) -> None:
        from btf_viewer_pkg.ai_assistant import AI_PRESET_API_KEY_ENV, ai_preset_api_key_env

        self.assertEqual(ai_preset_api_key_env(AI_PRESET_OPENAI), "OPENAI_API_KEY")
        self.assertEqual(ai_preset_api_key_env(AI_PRESET_GEMINI), "GEMINI_API_KEY")
        self.assertEqual(ai_preset_api_key_env(AI_PRESET_OLLAMA), "OLLAMA_API_KEY")
        self.assertEqual(ai_preset_api_key_env(AI_PRESET_CUSTOM), "")
        self.assertEqual(ai_preset_api_key_env("openrouter"), "")
        self.assertEqual(ai_preset_api_key_env("openrouter", "OPENROUTER_KEY"), "OPENROUTER_KEY")
        # An explicit override wins even for a builtin preset.
        self.assertEqual(ai_preset_api_key_env(AI_PRESET_OPENAI, "MY_OPENAI_KEY"), "MY_OPENAI_KEY")
        self.assertNotIn(AI_PRESET_CUSTOM, AI_PRESET_API_KEY_ENV)

    def test_resolve_ai_credential_reports_source(self) -> None:
        from unittest.mock import patch

        from btf_viewer_pkg.ai_assistant import resolve_ai_credential

        empty = {"OPENAI_API_KEY": "", "GEMINI_API_KEY": "", "OLLAMA_API_KEY": ""}
        with patch.dict(os.environ, empty, clear=False):
            cred = resolve_ai_credential("", AI_PRESET_GEMINI)
            self.assertEqual(cred, {
                "key": "", "source": "none",
                "env_name": "GEMINI_API_KEY", "env_available": False,
            })
        with patch.dict(os.environ, {**empty, "GEMINI_API_KEY": "sk-gemini"}, clear=False):
            cred = resolve_ai_credential("", AI_PRESET_GEMINI)
            self.assertEqual(cred, {
                "key": "sk-gemini", "source": "environment",
                "env_name": "GEMINI_API_KEY", "env_available": True,
            })
            # Saved key wins, but reports the env var it's shadowing.
            cred = resolve_ai_credential("sk-saved", AI_PRESET_GEMINI)
            self.assertEqual(cred, {
                "key": "sk-saved", "source": "saved",
                "env_name": "GEMINI_API_KEY", "env_available": True,
            })
        with patch.dict(os.environ, empty, clear=False):
            cred = resolve_ai_credential("sk-saved", AI_PRESET_GEMINI)
            self.assertEqual(cred["source"], "saved")
            self.assertFalse(cred["env_available"])
        self.assertEqual(
            resolve_ai_credential("", AI_PRESET_CUSTOM)["env_name"], "")

    def test_normalize_api_key(self) -> None:
        from btf_viewer_pkg.ai_assistant import ai_request_headers, normalize_api_key
        self.assertEqual(normalize_api_key("  Bearer AIzaSyAbc  "), "AIzaSyAbc")
        self.assertEqual(normalize_api_key('"AIzaSyAbc"'), "AIzaSyAbc")
        self.assertEqual(normalize_api_key("GEMINI_API_KEY"), "")
        # Smart quotes / CJK junk must not reach HTTP headers (web fetch).
        self.assertEqual(normalize_api_key("“AIzaSyAbc”"), "AIzaSyAbc")
        self.assertEqual(normalize_api_key("AIza密鑰SyAbc"), "AIzaSyAbc")
        headers = ai_request_headers(
            "AIzaSyAbc",
            base_url="https://generativelanguage.googleapis.com/v1beta/openai",
        )
        self.assertEqual(headers["Authorization"], "Bearer AIzaSyAbc")
        self.assertNotIn("x-goog-api-key", headers)

    def test_no_key_of_another_provider_is_sent(self) -> None:
        from btf_viewer_pkg.ai_assistant import ai_request_headers
        with patch.dict(os.environ, {"OPENAI_API_KEY": "sk-openai"}):
            headers = ai_request_headers(
                "", base_url="https://generativelanguage.googleapis.com/v1beta/openai")
        self.assertEqual(headers, {"Content-Type": "application/json"})

    def test_normalize_ai_auth_mode_and_status(self) -> None:
        from btf_viewer_pkg.ai_assistant import (
            ai_auth_status,
            ai_preset_signin_label,
            ai_preset_signin_url,
            default_ai_auth_mode,
            normalize_ai_auth_mode,
        )
        self.assertEqual(default_ai_auth_mode(AI_PRESET_OLLAMA), AI_AUTH_NONE)
        self.assertEqual(default_ai_auth_mode(AI_PRESET_GEMINI), AI_AUTH_API_KEY)
        self.assertEqual(normalize_ai_auth_mode("sign-in"), AI_AUTH_BROWSER)
        self.assertEqual(normalize_ai_auth_mode("oauth"), AI_AUTH_BROWSER)
        self.assertEqual(
            normalize_ai_auth_mode("", preset_id=AI_PRESET_OLLAMA), AI_AUTH_NONE)
        empty = {
            "OPENAI_API_KEY": "",
            "GEMINI_API_KEY": "",
            "OLLAMA_API_KEY": "",
        }
        with patch.dict(os.environ, empty, clear=False):
            st = ai_auth_status(
                auth_mode=AI_AUTH_API_KEY, api_key="", preset_id=AI_PRESET_GEMINI,
                base_url="https://generativelanguage.googleapis.com/v1beta/openai")
            self.assertTrue(st["needs_auth"])
            self.assertEqual(st["label"], "Needs API key")
            self.assertEqual(st["source"], "none")
            self.assertEqual(st["env_name"], "GEMINI_API_KEY")
            self.assertFalse(st["env_available"])
        with patch.dict(os.environ, {**empty, "GEMINI_API_KEY": "sk-gemini"}, clear=False):
            env_st = ai_auth_status(
                auth_mode=AI_AUTH_API_KEY, api_key="", preset_id=AI_PRESET_GEMINI)
            self.assertFalse(env_st["needs_auth"])
            self.assertEqual(env_st["source"], "environment")
            self.assertTrue(env_st["env_available"])
            saved_st = ai_auth_status(
                auth_mode=AI_AUTH_API_KEY, api_key="sk-saved", preset_id=AI_PRESET_GEMINI)
            self.assertEqual(saved_st["source"], "saved")
            self.assertTrue(saved_st["env_available"])
        signed = ai_auth_status(
            auth_mode=AI_AUTH_BROWSER, api_key="tok", preset_id=AI_PRESET_GEMINI)
        self.assertTrue(signed["signed_in"])
        self.assertIn("aistudio.google.com", ai_preset_signin_url(AI_PRESET_GEMINI))
        self.assertIn("Google", ai_preset_signin_label(AI_PRESET_GEMINI))

    def test_parse_ai_settings_json_auth_mode(self) -> None:
        patch = parse_ai_settings_json({
            "preset": "gemini",
            "base_url": "https://generativelanguage.googleapis.com/v1beta/openai",
            "authMode": "sign_in",
        })
        self.assertEqual(patch["gemini_auth_mode"], AI_AUTH_BROWSER)

    def test_parse_ai_settings_json_strips_line_comments(self) -> None:
        src = (
            '{\n'
            '  // auth_mode: none = local (no key); api_key = paste a provider key\n'
            '  "preset": "gemini",\n'
            '  "base_url": "https://generativelanguage.googleapis.com/v1beta/openai",\n'
            '  "auth_mode": "api_key"\n'
            '}\n'
        )
        self.assertIn("// auth_mode:", src)
        stripped = strip_ai_settings_jsonc(src)
        self.assertNotIn("// auth_mode:", stripped)
        self.assertIn("https://", stripped)
        patch = parse_ai_settings_json(src)
        self.assertEqual(patch["gemini_auth_mode"], AI_AUTH_API_KEY)

    def test_parse_ai_tls_verify(self) -> None:
        import ssl
        from unittest.mock import patch

        from btf_viewer_pkg.ai_assistant import (
            _ai_ssl_error_tip,
            ai_ssl_context,
            ai_urlopen,
            format_ai_tls_verify,
            parse_ai_settings_json,
            parse_ai_tls_verify,
            resolve_ai_settings,
        )

        self.assertTrue(parse_ai_tls_verify(""))
        self.assertFalse(parse_ai_tls_verify("false"))
        self.assertFalse(parse_ai_tls_verify(False))
        self.assertEqual(format_ai_tls_verify(False), "false")
        self.assertEqual(resolve_ai_settings({})["tls_verify"], "true")
        self.assertEqual(
            resolve_ai_settings({"custom_tls_verify": "false"}, "custom")["tls_verify"],
            "false",
        )
        patch_json = parse_ai_settings_json({
            "preset": "custom",
            "base_url": "https://gateway.internal/v1",
            "tls_verify": False,
        })
        self.assertEqual(patch_json["custom_tls_verify"], "false")
        insecure = parse_ai_settings_json({
            "preset": "custom",
            "base_url": "https://gateway.internal/v1",
            "insecure_tls": True,
        })
        self.assertEqual(insecure["custom_tls_verify"], "false")
        self.assertIsNone(ai_ssl_context(True))
        ctx = ai_ssl_context(False)
        self.assertEqual(ctx.verify_mode, ssl.CERT_NONE)
        self.assertFalse(ctx.check_hostname)
        captured: dict = {}

        def _urlopen(req, timeout=None, context=None):  # noqa: ANN001
            captured["timeout"] = timeout
            captured["context"] = context
            return object()

        with patch("btf_viewer_pkg.ai_assistant.urllib.request.urlopen", _urlopen):
            ai_urlopen("req", 5.0, tls_verify=False)
            self.assertEqual(captured["timeout"], 5.0)
            self.assertEqual(captured["context"].verify_mode, ssl.CERT_NONE)
            ai_urlopen("req", 3.0, tls_verify=True)
            self.assertIsNone(captured["context"])
        tip = _ai_ssl_error_tip(
            OSError("CERTIFICATE_VERIFY_FAILED self-signed certificate"),
            tls_verify=True,
        )
        self.assertIn("Allow self-signed TLS", tip)

    def test_timeout_tip_explains_models_vs_chat(self) -> None:
        from btf_viewer_pkg.ai_assistant import (
            _ai_is_timeout_error,
            _ai_timeout_error_tip,
        )

        err = TimeoutError("The read operation timed out")
        self.assertTrue(_ai_is_timeout_error(err))
        tip = _ai_timeout_error_tip(err, timeout_s=120)
        self.assertIn("120s", tip)
        self.assertIn("GET /models", tip)
        self.assertIn("curl", tip)
        self.assertIn("stream", tip)

    def test_http_401_tip_mentions_sign_in(self) -> None:
        from btf_viewer_pkg.ai_assistant import _ai_http_error_tip
        tip = _ai_http_error_tip(401, "unauthorized")
        self.assertIn("Sign in", tip)
        self.assertIn("API key", tip)

    def test_openai_http_429_tip(self) -> None:
        from btf_viewer_pkg.ai_assistant import _ai_http_error_tip
        tip = _ai_http_error_tip(
            429, "RESOURCE_EXHAUSTED",
            base_url="https://generativelanguage.googleapis.com/v1beta/openai",
        )
        self.assertIn("quota", tip.lower())
        self.assertIn("gemini-flash-lite-latest", tip)

    def test_format_ai_http_error_uses_vendor_message(self) -> None:
        from btf_viewer_pkg.ai_assistant import format_ai_http_error

        gemini_503 = """[{
          "error": {
            "code": 503,
            "message": "This model is currently experiencing high demand. Spikes in demand are usually temporary. Please try again later.",
            "status": "UNAVAILABLE"
          }
        }]"""
        text = format_ai_http_error(503, gemini_503)
        self.assertEqual(
            text,
            "HTTP 503: This model is currently experiencing high demand. "
            "Spikes in demand are usually temporary. Please try again later.",
        )
        self.assertNotIn("generativelanguage", text)
        self.assertNotIn("UNAVAILABLE", text)
        ollama = format_ai_http_error(404, '{"error":"model \\"foo\\" not found"}')
        self.assertEqual(ollama, 'HTTP 404: model "foo" not found')
        plain = format_ai_http_error(401, "unauthorized", tip=" Check authentication.")
        self.assertTrue(plain.startswith("HTTP 401: unauthorized"))
        self.assertIn("Check authentication", plain)

    def test_match_model_name(self) -> None:
        served = ["qwen2.5:14b", "deepseek-r1:14b", "llama3.2:latest"]
        self.assertEqual(match_model_name("qwen2.5:14b", served), "qwen2.5:14b")
        self.assertEqual(match_model_name("qwen2.5", served), "qwen2.5:14b")
        self.assertIsNone(match_model_name("missing", served))

    def test_match_model_name_gemini_namespace(self) -> None:
        # Gemini lists ids as models/<id>; the chat API takes either form.
        served = ["models/gemini-flash-lite-latest", "models/gemini-2.5-pro"]
        self.assertEqual(
            match_model_name("gemini-flash-lite-latest", served),
            "models/gemini-flash-lite-latest",
        )
        self.assertEqual(
            match_model_name("models/gemini-2.5-pro", served),
            "models/gemini-2.5-pro",
        )
        self.assertIsNone(match_model_name("gemini-9.9-pro", served))

    def test_user_message_includes_findings(self) -> None:
        msg = build_ai_user_message(
            "Why thrash?",
            findings_text="1. [WARNING] Thrashing\n   CS[22] migrates heavily",
            span="2.358 s",
            cores=8,
            scope="(cursor range)",
        )
        self.assertIn("Thrashing", msg)
        self.assertIn("Why thrash?", msg)
        self.assertIn("2.358 s", msg)
        self.assertIn("(cursor range)", msg)

    def test_user_message_includes_cursor_region(self) -> None:
        msg = build_ai_user_message(
            "Explain region",
            findings_text="none",
            cursors=[1060000, 1120000],
        )
        self.assertIn("C1=jump:1060000", msg)
        self.assertIn("C2=jump:1120000", msg)
        self.assertIn("Cursor region window: jump:1060000 … jump:1120000", msg)
        # C1 is the cursor that was placed first, as on the timeline.
        msg = build_ai_user_message("Around C1?", cursors=[1120000, 1060000])
        self.assertIn("C1=jump:1120000, C2=jump:1060000", msg)
        self.assertIn("Cursor region window: jump:1060000 … jump:1120000", msg)
        self.assertEqual(cursor_region_bounds([1120000, 1060000]), (1060000.0, 1120000.0))
        bounded = append_explain_region_bounds("Explain.", [1060000, 1120000])
        self.assertIn("jump:1060000 … jump:1120000", bounded)
        self.assertIn("ONLY cite jump:TIME", bounded)

    def test_extract_jump_times(self) -> None:
        self.assertEqual(extract_jump_times("see jump:1805120 and jump:99.5"), [1805120.0, 99.5])
        self.assertEqual(extract_jump_times("no jumps here"), [])

    def test_ai_jump_annotation_note(self) -> None:
        self.assertEqual(ai_jump_annotation_note(1386000), "AI jump:1386000")
        self.assertEqual(ai_jump_annotation_note(1386000.0), "AI jump:1386000")
        self.assertEqual(ai_jump_annotation_note(99.5), "AI jump:99.5")

    def test_ask_ai_selection_menu_label(self) -> None:
        self.assertEqual(ask_ai_selection_menu_label(""), "Ask AI…")
        self.assertEqual(ask_ai_selection_menu_label("   "), "Ask AI…")
        self.assertEqual(ask_ai_selection_menu_label("hello"), "Ask AI…")
        self.assertEqual(ask_ai_selection_menu_label("Low[266]"), "Ask AI…")
        self.assertFalse(ask_ai_selection_can_ask(""))
        self.assertFalse(ask_ai_selection_can_ask("hello"))
        self.assertFalse(ask_ai_selection_can_ask("Low[266]"))
        self.assertFalse(ask_ai_selection_can_ask("優化"))
        self.assertTrue(ask_ai_selection_can_ask("Why is Low[266] blocked?"))
        self.assertTrue(ask_ai_selection_can_ask("Mutex Blocking"))
        self.assertTrue(ask_ai_selection_can_ask("若需進一步優化"))
        long_zh = (
            "若需進一步優化，建議檢視該任務在系統全域範圍內的 Mutex Blocking "
            "統計資料，以找出導致反轉的具體臨界區間（Critical Section）"
        )
        collapsed = " ".join(long_zh.split())
        self.assertEqual(
            ask_ai_selection_menu_label(long_zh),
            f"Ask AI ({collapsed[:ASK_AI_SELECTION_PREVIEW_CHARS]}...)",
        )
        self.assertTrue(ask_ai_selection_menu_label(long_zh).startswith(
            "Ask AI (若需進一步優化，建議檢視"))
        self.assertEqual(
            ask_ai_selection_menu_label("  Why   is\nLow[266]  "),
            "Ask AI (Why is Low[266])",
        )

    def test_format_ai_log_html_links(self) -> None:
        html_out = _format_ai_log_html("assistant", "Open jump:1805120 next")
        self.assertIn('href="btfjump:time/1805120"', html_out)
        self.assertIn(">jump:1805120</a>", html_out)
        self.assertIn("AI Assistant", html_out)
        self.assertIn('class="ai-turn"', html_out)
        # User text is escaped (no raw tags).
        esc = _format_ai_log_html("user", "<script>x</script>")
        self.assertIn("&lt;script&gt;", esc)
        self.assertNotIn("<script>", esc)
        self.assertIn("Your prompt", esc)

    def test_format_ai_log_html_separates_turns(self) -> None:
        """Each turn is its own table so a new prompt cannot glue onto the last reply."""
        user = _format_ai_log_html("user", "What is wrong?")
        asst = _format_ai_log_html("assistant", "Nothing much.")
        self.assertIn("ai-bubble", user)
        self.assertIn("ai-bubble", asst)
        self.assertIn("Your prompt", user)
        self.assertNotIn("AI Assistant", user)
        self.assertIn("AI Assistant", asst)
        doc = _ai_log_document_html([
            ("user", "Prompt one"),
            ("assistant", "Reply one"),
            ("user", "Prompt two"),
        ])
        self.assertEqual(doc.count('class="ai-turn"'), 3)
        self.assertEqual(doc.count('class="ai-turn-sep"'), 2)
        self.assertIn("Prompt two", doc)
        self.assertLess(doc.index("Reply one"), doc.index("Prompt two"))

    def test_completed_query_collapses_to_one_response_block(self) -> None:
        # user -> "Analysis completed · N.N s" -> collapsed "Tool Usage · X
        # calls / Y tools" -> final answer, with the model's interstitial
        # narration hidden.
        convo = [
            {"role": "user", "text": "Investigate the stall.",
             "turn_complete": True, "analysis_elapsed_s": 10.14},
            {"role": "assistant", "text": "I will query the trace.",
             "tools": [{"name": "correlate_events", "arguments": {"task": "Med[267]"},
                        "status": "applied", "result": "40 events"}],
             "batch_id": "b1"},
            {"role": "assistant", "text": "Let me verify this.",
             "tools": [{"name": "verify_claim", "arguments": {}, "status": "applied",
                        "result": "inconclusive"}],
             "batch_id": "b2"},
            {"role": "assistant", "text": "Root cause: mutex CS[12]."},
        ]
        doc = _ai_log_document_html(convo)
        self.assertIn("Analysis completed · 10.1 s", doc)
        self.assertIn("Tool Usage · 2 calls / 2 tools", doc)
        self.assertIn("Root cause: mutex CS[12].", doc)
        # interstitial narration is gone from the transcript
        self.assertNotIn("I will query the trace.", doc)
        self.assertNotIn("Let me verify this.", doc)
        # user + one merged response block -> exactly one separator
        self.assertEqual(doc.count('class="ai-turn-sep"'), 1)
        # expand -> grouped "name ×N"
        fold_id = re.search(r"btffold:open/(\w+)", doc).group(1)
        opened = _ai_log_document_html(convo, open_folds={fold_id})
        self.assertIn("correlate_events ×1", opened)
        self.assertIn("verify_claim ×1", opened)

        # A second answer with the same counts has a fold of its own.
        again = [dict(e) for e in convo]
        for e in again:
            if e.get("batch_id"):
                e["batch_id"] += "1"
        both = _ai_log_document_html(convo + again)
        ids = re.findall(r"btffold:open/(\w+)", both)
        self.assertEqual(len(set(ids)), 2, ids)
        self.assertEqual(ids[0], fold_id)
        one = _ai_log_document_html(convo + again, open_folds={fold_id})
        self.assertEqual(one.count("correlate_events ×1"), 1)

        # A query still running: no status line yet, and per-round tool-only
        # turns are NOT shown in the chat (GUI actions auto-apply).
        running = _ai_log_document_html([
            {"role": "user", "text": "q"},
            {"role": "assistant", "text": "",
             "tools": [{"name": "set_cursors", "arguments": {"timestamps": [1]},
                        "status": "pending"}],
             "batch_id": "b3"},
            {"role": "assistant", "text": "Working on it…"},
        ])
        self.assertNotIn("Analysis completed", running)
        self.assertNotIn("Set cursors", running)
        self.assertNotIn("(pending)", running)
        self.assertIn("Working on it…", running)

        # Zero-tool completed query: status line, no Tool Usage section.
        zero = _ai_log_document_html([
            {"role": "user", "text": "q", "turn_complete": True,
             "analysis_elapsed_s": 1.8},
            {"role": "assistant", "text": "Short answer, no tools needed."},
        ])
        self.assertIn("Analysis completed · 1.8 s", zero)
        self.assertNotIn("Tool Usage ·", zero)

    def test_format_ai_log_html_evidence_panel_collapse(self) -> None:
        from btf_viewer_pkg.ai_investigation import (
            EVIDENCE_SUBFOLDS_ALL,
            evidence_panel_inner_fold_ids,
        )

        md = (
            "**Verdict:** Correlated · **Coverage:** Partial\n\n"
            "**Leading explanation**\nHit near cursor\n\n"
            '<details class="ai-ev-fold">\n'
            "<summary>Checks · 2</summary>\n\n"
            "| Check | Status |\n| --- | --- |\n| Timeline | Observed |\n\n"
            "</details>\n"
        )
        inner = evidence_panel_inner_fold_ids(md)
        self.assertEqual(len(inner), 1)
        collapsed = _format_ai_log_html(
            "evidence", md, open_folds=set(), closed_folds=set(inner))
        # Live chat embeds Expand/Collapse as a viewport-fixed button, not HTML.
        self.assertNotIn("⊞", collapsed)
        self.assertNotIn("ai-ev-panel-toggle", collapsed)
        self.assertIn("padding-right:40px", collapsed)
        self.assertIn("Evidence", collapsed)
        self.assertIn(f"color:{UI_THEME['dark']['fg_dim']}", collapsed)
        self.assertIn("table-layout:fixed", collapsed)
        self.assertIn("Verdict:", collapsed)
        self.assertIn("Leading explanation", collapsed)
        self.assertIn("ai-bubble", collapsed)
        self.assertIn("ai-ev-fold-box", collapsed)
        self.assertNotIn("Timeline", collapsed)
        embedded = _format_ai_log_html(
            "evidence", md, open_folds=set(), closed_folds=set(inner),
            embed_ev_toggle=True)
        self.assertIn('title="Expand all"', embedded)
        self.assertIn("⊞", embedded)
        self.assertIn("ai-ev-panel-toggle", embedded)
        opened = _format_ai_log_html(
            "evidence",
            md,
            open_folds={EVIDENCE_SUBFOLDS_ALL},
            closed_folds=set(),
            embed_ev_toggle=True,
        )
        self.assertIn('title="Collapse all"', opened)
        self.assertIn("⊟", opened)
        self.assertIn("Timeline", opened)
        self.assertIn(
            f"btffold:close/{EVIDENCE_SUBFOLDS_ALL}", opened)
        light = _format_ai_log_html(
            "evidence", md, is_dark=False,
            open_folds=set(), closed_folds=set(inner))
        self.assertIn(f"color:{UI_THEME['light']['fg_dim']}", light)
        zh = _format_ai_log_html(
            "evidence",
            md,
            response_language="Traditional Chinese (繁體中文)",
            open_folds=set(),
            closed_folds=set(inner),
            embed_ev_toggle=True,
        )
        self.assertIn("證據與驗證", zh)
        self.assertIn('title="全部展開"', zh)

    def test_tool_card_apply_href_avoids_extra_colon(self) -> None:
        html_out = _format_ai_log_html(
            "assistant",
            "Placing cursors.",
            [{"name": "set_cursors", "arguments": {"timestamps": [1, 2]}, "status": "pending"}],
            "b1",
        )
        self.assertIn('href="btfaction:apply/b1"', html_out)
        self.assertNotIn("btfaction:apply:b1", html_out)

    def test_format_ai_log_html_tool_card_outside_assistant_bubble(self) -> None:
        """Calculation cards sit below the written reply, matching Web."""
        html_out = _format_ai_log_html(
            "assistant",
            "Verdict: mutex stall.",
            [{
                "name": "query_raw_metric",
                "arguments": {"metric": "blocking"},
                "status": "applied",
            }],
            "b1",
        )
        self.assertIn("Verdict: mutex stall.", html_out)
        self.assertIn("ai-tool-card", html_out)
        # A finished round is one "Tool calls · N" fold.
        self.assertIn("Tool calls · 1", html_out)
        self.assertNotIn("(applied)", html_out)
        bubble_at = html_out.find('class="ai-bubble"')
        self.assertGreaterEqual(bubble_at, 0)
        bubble_end = html_out.find("</td>", bubble_at)
        self.assertGreater(bubble_end, bubble_at)
        tool_at = html_out.find("ai-tool-card")
        self.assertGreater(tool_at, bubble_end)
        self.assertIn('class="ai-tool-cards"', html_out)
        bubble_html = html_out[bubble_at:bubble_end]
        self.assertIn("Verdict: mutex stall.", bubble_html)
        self.assertNotIn("ai-tool-card", bubble_html)
        self.assertNotIn("Suggest next steps", bubble_html)

    def test_chat_completion_sends_tools_and_parses_btftool(self) -> None:
        captured: list = []

        class _FakeResp:
            def __init__(self, body: bytes) -> None:
                self._body = body

            def read(self, n: int = -1) -> bytes:
                if not self._body:
                    return b""
                if n is None or n < 0:
                    out, self._body = self._body, b""
                    return out
                out, self._body = self._body[:n], self._body[n:]
                return out

            def close(self) -> None:
                return None

        def _urlopen(req, timeout=None, **_kw):  # noqa: ANN001
            captured.append(json.loads(req.data.decode("utf-8")))
            payload = {
                "choices": [{
                    "message": {
                        "role": "assistant",
                        "content": (
                            "Placing cursors.\n"
                            "```btftool\n"
                            '{"name": "set_cursors", "arguments": {"timestamps": [10, 20]}}\n'
                            "```\n"
                        ),
                    },
                }],
            }
            return _FakeResp(json.dumps(payload).encode("utf-8"))

        with patch("btf_viewer_pkg.ai_assistant.urllib.request.urlopen", _urlopen):
            turn = ai_chat_completion(
                query="put cursors at 10 and 20",
                tools=ai_viewer_tools(),
                base_url="http://127.0.0.1:11434/v1",
                model="phi4-mini:3.8b",
            )
        self.assertEqual(len(captured), 1)
        self.assertIn("tools", captured[0])
        self.assertNotIn("tool_choice", captured[0])
        self.assertEqual(turn["tool_calls"][0]["name"], "set_cursors")
        self.assertEqual(turn["tool_calls"][0]["arguments"]["timestamps"], [10.0, 20.0])
        self.assertNotIn("btftool", turn["content"])

    def test_append_ai_mcp_log_and_chat_completion_flag(self) -> None:
        import tempfile

        class _FakeResp:
            def __init__(self, body: bytes) -> None:
                self._body = body

            def read(self, n: int = -1) -> bytes:
                if not self._body:
                    return b""
                if n is None or n < 0:
                    out, self._body = self._body, b""
                    return out
                out, self._body = self._body[:n], self._body[n:]
                return out

            def close(self) -> None:
                return None

        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "ai_mcp_messages.log")
            append_ai_mcp_log("request", {"hello": 1}, path=path)
            append_ai_mcp_log("response", {"ok": True}, path=path)
            text = Path(path).read_text(encoding="utf-8")
            self.assertIn(" request ", text)
            self.assertIn('"hello": 1', text)
            self.assertIn(" response ", text)
            self.assertIn('"ok": true', text)

            def _urlopen(req, timeout=None, **_kw):  # noqa: ANN001, ARG001
                return _FakeResp(
                    b'{"choices":[{"message":{"role":"assistant","content":"pong"}}]}'
                )

            with patch("btf_viewer_pkg.ai_assistant.urllib.request.urlopen", _urlopen), \
                    patch("btf_viewer_pkg.ai_assistant.ai_mcp_log_path", return_value=path):
                turn = ai_chat_completion(
                    query="ping",
                    messages=[{"role": "user", "content": "ping"}],
                    base_url="http://127.0.0.1:11434/v1",
                    model="test",
                    log_mcp=True,
                )
            self.assertEqual(turn["content"], "pong")
            logged = Path(path).read_text(encoding="utf-8")
            self.assertIn("/chat/completions", logged)
            self.assertIn('"content": "ping"', logged)
            self.assertIn("pong", logged)

    def test_test_connection_logs_when_enabled(self) -> None:
        import tempfile

        class _FakeResp:
            def __init__(self, body: bytes) -> None:
                self._body = body

            def read(self, n: int = -1) -> bytes:
                if not self._body:
                    return b""
                if n is None or n < 0:
                    out, self._body = self._body, b""
                    return out
                out, self._body = self._body[:n], self._body[n:]
                return out

            def close(self) -> None:
                return None

            def __enter__(self):
                return self

            def __exit__(self, *args) -> None:
                self.close()

        calls = {"n": 0}

        def _urlopen(req, timeout=None, **_kw):  # noqa: ANN001, ARG001
            calls["n"] += 1
            url = str(getattr(req, "full_url", "") or req.get_full_url())
            if url.endswith("/models"):
                return _FakeResp(b'{"data":[{"id":"probe-model"}]}')
            return _FakeResp(
                b'{"choices":[{"message":{"role":"assistant","content":"OK"}}]}'
            )

        from btf_viewer_pkg.ai_assistant import (
            ai_test_connection,
            set_ai_mcp_log_enabled,
        )

        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "ai_mcp_messages.log")
            set_ai_mcp_log_enabled(False)
            with patch("btf_viewer_pkg.ai_assistant.urllib.request.urlopen", _urlopen), \
                    patch("btf_viewer_pkg.ai_assistant.ai_mcp_log_path", return_value=path):
                msg = ai_test_connection(
                    base_url="http://127.0.0.1:11434/v1",
                    model="probe-model",
                    log_mcp=True,
                )
            self.assertIn("Connected", msg)
            logged = Path(path).read_text(encoding="utf-8")
            self.assertIn("/models", logged)
            self.assertIn("/chat/completions", logged)
            self.assertIn("Reply with JSON only", logged)
            self.assertGreaterEqual(calls["n"], 2)

    def test_chat_completion_keeps_tools_on_generic_400(self) -> None:
        import io
        import urllib.error

        def _urlopen(req, timeout=None, **_kw):  # noqa: ANN001
            raise urllib.error.HTTPError(
                "http://127.0.0.1:11434/v1/chat/completions",
                400,
                "Bad Request",
                hdrs=None,
                fp=io.BytesIO(b'{"error":"unknown model foo"}'),
            )

        with patch("btf_viewer_pkg.ai_assistant.urllib.request.urlopen", _urlopen):
            with self.assertRaises(RuntimeError) as ctx:
                ai_chat_completion(
                    query="hi",
                    tools=ai_viewer_tools(),
                    base_url="http://127.0.0.1:11434/v1",
                    model="missing",
                )
        self.assertIn("HTTP 400", str(ctx.exception))
        self.assertNotIn("does not support tools", str(ctx.exception).lower())

    def test_chat_completion_fills_gemini_tool_result_names(self) -> None:
        captured = []

        class _FakeResp:
            def __init__(self, body: bytes) -> None:
                self._body = body

            def read(self, n: int = -1) -> bytes:
                if not self._body:
                    return b""
                if n is None or n < 0:
                    out, self._body = self._body, b""
                    return out
                out, self._body = self._body[:n], self._body[n:]
                return out

            def close(self) -> None:
                return None

        def _urlopen(req, timeout=None, **_kw):  # noqa: ANN001, ARG001
            captured.append(json.loads(req.data.decode("utf-8")))
            return _FakeResp(
                b'{"choices":[{"message":{"role":"assistant","content":"ok"}}]}'
            )

        messages = [
            {"role": "user", "content": "fix inversion"},
            {
                "role": "assistant",
                "content": "Applying.",
                "tool_calls": [
                    {
                        "id": "c1",
                        "type": "function",
                        "function": {
                            "name": "set_cursors",
                            "arguments": '{"timestamps":[1,2]}',
                        },
                    },
                    {
                        "id": "c2",
                        "type": "function",
                        "function": {
                            "name": "highlight_task",
                            "arguments": '{"task_name_or_id":"PS[228]"}',
                        },
                    },
                ],
            },
            {"role": "tool", "tool_call_id": "c1", "content": '{"ok":true}'},
            {"role": "tool", "tool_call_id": "c2", "content": '{"ok":true}'},
        ]
        with patch("btf_viewer_pkg.ai_assistant.urllib.request.urlopen", _urlopen):
            ai_chat_completion(
                query="",
                messages=messages,
                tools=ai_viewer_tools(),
                base_url="http://127.0.0.1:11434/v1",
                model="gemini-2.5-flash",
            )
        sent = captured[0]["messages"]
        tools = [m for m in sent if m.get("role") == "tool"]
        self.assertEqual(
            [m.get("name") for m in tools],
            ["set_cursors", "highlight_task"],
        )
        asst = next(m for m in sent if m.get("role") == "assistant")
        self.assertNotIn("extra_content", (asst.get("tool_calls") or [{}])[0])

    def test_chat_completion_rewrites_empty_gemini_tool_call_ids(self) -> None:
        captured = []

        class _FakeResp:
            def __init__(self, body: bytes) -> None:
                self._body = body

            def read(self, n: int = -1) -> bytes:
                if not self._body:
                    return b""
                if n is None or n < 0:
                    out, self._body = self._body, b""
                    return out
                out, self._body = self._body[:n], self._body[n:]
                return out

            def close(self) -> None:
                return None

        def _urlopen(req, timeout=None, **_kw):  # noqa: ANN001, ARG001
            captured.append(json.loads(req.data.decode("utf-8")))
            return _FakeResp(
                b'{"choices":[{"message":{"role":"assistant","content":"ok"}}]}'
            )

        messages = [
            {"role": "user", "content": "Why is CS[22] bouncing?"},
            {
                "role": "assistant",
                "content": None,
                "tool_calls": [
                    {
                        "id": "",
                        "type": "function",
                        "function": {"name": "investigate", "arguments": "{}"},
                    },
                    {
                        "id": "",
                        "type": "function",
                        "function": {
                            "name": "query_raw_metric",
                            "arguments": "{}",
                        },
                    },
                    {
                        "id": "",
                        "type": "function",
                        "function": {
                            "name": "correlate_events",
                            "arguments": "{}",
                        },
                    },
                ],
            },
            {"role": "tool", "tool_call_id": "", "content": '{"ok":true}'},
            {"role": "tool", "content": '{"ok":true}'},
            {"role": "tool", "content": '{"ok":true}'},
        ]
        with patch("btf_viewer_pkg.ai_assistant.urllib.request.urlopen", _urlopen):
            ai_chat_completion(
                query="",
                messages=messages,
                tools=ai_viewer_tools(),
                base_url="https://generativelanguage.googleapis.com/v1beta/openai",
                model="gemini-3.5-flash-lite",
                preset="gemini",
                api_key="test-key",
            )
        sent = captured[0]["messages"]
        asst = next(m for m in sent if m.get("role") == "assistant")
        self.assertEqual(
            [c.get("id") for c in asst.get("tool_calls") or []],
            ["call_0", "call_1", "call_2"],
        )
        tools = [m for m in sent if m.get("role") == "tool"]
        self.assertEqual([m.get("name") for m in tools], [
            "investigate", "query_raw_metric", "correlate_events",
        ])
        self.assertEqual(
            [m.get("tool_call_id") for m in tools],
            ["call_0", "call_1", "call_2"],
        )

    def test_chat_completion_echoes_gemini_thought_signatures(self) -> None:
        captured = []

        class _FakeResp:
            def __init__(self, body: bytes) -> None:
                self._body = body

            def read(self, n: int = -1) -> bytes:
                if not self._body:
                    return b""
                if n is None or n < 0:
                    out, self._body = self._body, b""
                    return out
                out, self._body = self._body[:n], self._body[n:]
                return out

            def close(self) -> None:
                return None

        def _urlopen(req, timeout=None, **_kw):  # noqa: ANN001, ARG001
            captured.append(json.loads(req.data.decode("utf-8")))
            return _FakeResp(
                b'{"choices":[{"message":{"role":"assistant","content":"ok"}}]}'
            )

        sig = "CvcQAdHtimRealSignature=="
        messages = [
            {"role": "user", "content": "Highest latency"},
            {
                "role": "assistant",
                "content": "Applying.",
                "tool_calls": [
                    {
                        "id": "c1",
                        "type": "function",
                        "function": {
                            "name": "zoom_to_range",
                            "arguments": '{"start_time":1,"end_time":2}',
                        },
                        "extra_content": {
                            "google": {"thought_signature": sig},
                        },
                    },
                    {
                        "id": "c2",
                        "type": "function",
                        "function": {
                            "name": "highlight_task",
                            "arguments": '{"task_name_or_id":"PS[228]"}',
                        },
                    },
                ],
            },
            {"role": "tool", "tool_call_id": "c1", "name": "zoom_to_range",
             "content": '{"ok":true}'},
            {"role": "tool", "tool_call_id": "c2", "name": "highlight_task",
             "content": '{"ok":true}'},
        ]
        with patch("btf_viewer_pkg.ai_assistant.urllib.request.urlopen", _urlopen):
            ai_chat_completion(
                query="",
                messages=messages,
                tools=ai_viewer_tools(),
                base_url="https://generativelanguage.googleapis.com/v1beta/openai",
                model="gemini-flash-lite-latest",
                preset="gemini",
                api_key="test-key",
            )
        asst = next(
            m for m in captured[0]["messages"] if m.get("role") == "assistant")
        calls = asst["tool_calls"]
        self.assertEqual(
            calls[0]["extra_content"]["google"]["thought_signature"], sig)
        self.assertNotIn("extra_content", calls[1])

        captured.clear()
        nameless = [
            {"role": "user", "content": "Highest latency"},
            {
                "role": "assistant",
                "content": "Applying.",
                "tool_calls": [{
                    "id": "c1",
                    "type": "function",
                    "function": {
                        "name": "highlight_task",
                        "arguments": '{"task_name_or_id":"PS[228]"}',
                    },
                }],
            },
            {"role": "tool", "tool_call_id": "c1", "name": "highlight_task",
             "content": '{"ok":true}'},
        ]
        with patch("btf_viewer_pkg.ai_assistant.urllib.request.urlopen", _urlopen):
            ai_chat_completion(
                query="",
                messages=nameless,
                tools=ai_viewer_tools(),
                base_url="https://generativelanguage.googleapis.com/v1beta/openai",
                model="gemini-flash-lite-latest",
                preset="gemini",
                api_key="test-key",
            )
        asst = next(
            m for m in captured[0]["messages"] if m.get("role") == "assistant")
        self.assertEqual(
            asst["tool_calls"][0]["extra_content"]["google"]["thought_signature"],
            GEMINI_SKIP_THOUGHT_SIGNATURE,
        )

    def test_chat_completion_default_timeout(self) -> None:
        self.assertEqual(AI_CHAT_TIMEOUT_S, 120.0)
        captured = []

        def _urlopen(req, timeout=None, **_kw):  # noqa: ANN001
            captured.append(timeout)
            raise TimeoutError("slow")

        with patch("btf_viewer_pkg.ai_assistant.urllib.request.urlopen", _urlopen):
            with self.assertRaises(RuntimeError) as ctx:
                ai_chat_completion(
                    query="hi",
                    base_url="http://127.0.0.1:11434/v1",
                    model="phi4-mini:3.8b",
                )
        self.assertEqual(captured, [AI_CHAT_TIMEOUT_S])
        self.assertIn("timed out", str(ctx.exception).lower())

    def test_chat_completion_retries_empty_gemini_reply(self) -> None:
        calls = {"n": 0}

        class _FakeResp:
            def __init__(self, body: bytes) -> None:
                self._body = body

            def read(self, n: int = -1) -> bytes:
                if not self._body:
                    return b""
                if n is None or n < 0:
                    out, self._body = self._body, b""
                    return out
                out, self._body = self._body[:n], self._body[n:]
                return out

            def close(self) -> None:
                return None

        def _urlopen(req, timeout=None, **_kw):  # noqa: ANN001
            calls["n"] += 1
            if calls["n"] == 1:
                payload = {
                    "choices": [{
                        "finish_reason": "stop",
                        "index": 0,
                        "message": {"role": "assistant"},
                    }],
                    "model": "models/gemini-3.1-flash-lite",
                    "usage": {"completion_tokens": 0, "prompt_tokens": 100},
                }
            else:
                payload = {
                    "choices": [{
                        "finish_reason": "stop",
                        "message": {"role": "assistant", "content": "Retry worked."},
                    }],
                }
            return _FakeResp(json.dumps(payload).encode("utf-8"))

        with patch("btf_viewer_pkg.ai_assistant.urllib.request.urlopen", _urlopen):
            turn = ai_chat_completion(
                query="hi",
                base_url="https://generativelanguage.googleapis.com/v1beta/openai",
                model="gemini-3.1-flash-lite",
                api_key="test-key",
            )
        self.assertEqual(calls["n"], 2)
        self.assertEqual(turn["content"], "Retry worked.")

    def test_chat_completion_retries_malformed_function_call_without_tools(self) -> None:
        """Gemini functioncallfilter: retry once with tools stripped."""
        from btf_viewer_pkg.ai_tools import AI_MALFORMED_FUNCTION_CALL_NUDGE

        captured = []

        class _FakeResp:
            def __init__(self, body: bytes) -> None:
                self._body = body

            def read(self, n: int = -1) -> bytes:
                if not self._body:
                    return b""
                if n is None or n < 0:
                    out, self._body = self._body, b""
                    return out
                out, self._body = self._body[:n], self._body[n:]
                return out

            def close(self) -> None:
                return None

        def _urlopen(req, timeout=None, **_kw):  # noqa: ANN001
            captured.append(json.loads(req.data.decode("utf-8")))
            if len(captured) == 1:
                payload = {
                    "choices": [{
                        "finish_reason": "functioncallfilter: malformedfunctioncall",
                        "index": 0,
                        "message": {"role": "assistant"},
                    }],
                    "model": "models/gemini-3.5-flash-lite",
                    "usage": {"completion_tokens": 47, "prompt_tokens": 8000},
                }
            else:
                payload = {
                    "choices": [{
                        "finish_reason": "stop",
                        "message": {"role": "assistant", "content": "Mutex stall."},
                    }],
                }
            return _FakeResp(json.dumps(payload).encode("utf-8"))

        with patch("btf_viewer_pkg.ai_assistant.urllib.request.urlopen", _urlopen):
            turn = ai_chat_completion(
                query="investigate",
                tools=ai_viewer_tools(),
                base_url="https://generativelanguage.googleapis.com/v1beta/openai",
                model="gemini-3.5-flash-lite",
                api_key="test-key",
            )
        self.assertEqual(len(captured), 2)
        self.assertTrue(captured[0].get("tools"))
        self.assertNotIn("tools", captured[1])
        self.assertEqual(
            captured[1]["messages"][-1]["content"],
            AI_MALFORMED_FUNCTION_CALL_NUDGE,
        )
        self.assertEqual(turn["content"], "Mutex stall.")

    def test_live_benchmark_chat_follows_tool_only_turn(self) -> None:
        n = {"n": 0}

        def fake_chat(*_a, **kwargs):
            n["n"] += 1
            if n["n"] == 1:
                self.assertTrue(kwargs.get("tools"))
                return {
                    "content": "",
                    "tool_calls": [{
                        "id": "call_1",
                        "name": "investigate",
                        "arguments": {},
                    }],
                    "message": {
                        "role": "assistant",
                        "content": None,
                        "tool_calls": [{
                            "id": "call_1",
                            "type": "function",
                            "function": {
                                "name": "investigate",
                                "arguments": "{}",
                            },
                        }],
                    },
                }
            self.assertFalse(kwargs.get("tools"))
            roles = [m.get("role") for m in (kwargs.get("messages") or [])]
            self.assertIn("tool", roles)
            blob = json.dumps(kwargs.get("messages") or [])
            self.assertNotIn("finding_types", blob)
            return {
                "content": (
                    "CS[22] shows migration thrash around jump:1083000. "
                    "Confidence: Medium."
                ),
                "tool_calls": [],
            }

        with patch("btf_viewer_pkg.ai_assistant.ai_chat_completion", fake_chat):
            turn = live_benchmark_chat(
                "Why is CS[22] bouncing?",
                findings_text="Known tasks: CS[22]",
                model="gemini-3.6-flash",
                case={
                    "id": "migration_thrash",
                    "catalog": {"tasks": ["CS[22]"], "times": [1083000]},
                },
                tools=[{
                    "type": "function",
                    "function": {"name": "investigate", "parameters": {}},
                }],
                api_key="test-key",
                preset="gemini",
            )
        self.assertEqual(n["n"], 2)
        self.assertIn("CS[22]", turn["content"])
        self.assertEqual(turn["tool_calls"][0]["name"], "investigate")
        self.assertNotIn("error", turn)

    def test_live_benchmark_chat_rewrites_empty_gemini_tool_call_ids(self) -> None:
        n = {"n": 0}
        follow = {"messages": []}

        def fake_chat(*_a, **kwargs):
            n["n"] += 1
            if n["n"] == 1:
                return {
                    "content": "",
                    "tool_calls": [{
                        "id": "",
                        "name": "investigate",
                        "arguments": {},
                    }, {
                        "id": "",
                        "name": "query_raw_metric",
                        "arguments": {"metric": "sync"},
                    }, {
                        "id": "",
                        "name": "correlate_events",
                        "arguments": {"task": "CS[22]"},
                    }],
                    "message": {
                        "role": "assistant",
                        "content": None,
                        "tool_calls": [
                            {
                                "id": "",
                                "type": "function",
                                "function": {
                                    "name": "investigate",
                                    "arguments": "{}",
                                },
                            },
                            {
                                "id": "",
                                "type": "function",
                                "function": {
                                    "name": "query_raw_metric",
                                    "arguments": '{"metric":"sync"}',
                                },
                            },
                            {
                                "id": "",
                                "type": "function",
                                "function": {
                                    "name": "correlate_events",
                                    "arguments": '{"task":"CS[22]"}',
                                },
                            },
                        ],
                    },
                }
            follow["messages"] = list(kwargs.get("messages") or [])
            return {
                "content": "CS[22] thrashes. Confidence: Medium.",
                "tool_calls": [],
            }

        with patch("btf_viewer_pkg.ai_assistant.ai_chat_completion", fake_chat):
            turn = live_benchmark_chat(
                "Why is CS[22] bouncing?",
                findings_text="Known tasks: CS[22]",
                model="gemini-3.5-flash-lite",
                case={"id": "migration_thrash", "catalog": {"tasks": ["CS[22]"]}},
                tools=[{
                    "type": "function",
                    "function": {"name": "investigate", "parameters": {}},
                }],
                api_key="test-key",
                preset="gemini",
            )
        self.assertEqual(n["n"], 2)
        self.assertNotIn("error", turn)
        asst = next(m for m in follow["messages"] if m.get("role") == "assistant")
        ids = [c.get("id") for c in (asst.get("tool_calls") or [])]
        self.assertEqual(ids, ["call_0", "call_1", "call_2"])
        self.assertTrue(all(ids))
        tools = [m for m in follow["messages"] if m.get("role") == "tool"]
        self.assertEqual([m.get("name") for m in tools], [
            "investigate", "query_raw_metric", "correlate_events",
        ])
        self.assertEqual(
            [m.get("tool_call_id") for m in tools],
            ["call_0", "call_1", "call_2"],
        )

    def test_live_benchmark_chat_compact_mode(self) -> None:
        seen = {"system": "", "max_tokens": None, "tools": 0}

        def fake_chat(*_a, **kwargs):
            msgs = kwargs.get("messages") or []
            if msgs and str(msgs[0].get("role") or "") == "system":
                seen["system"] = str(msgs[0].get("content") or "")
            seen["max_tokens"] = kwargs.get("max_tokens")
            seen["tools"] = len(kwargs.get("tools") or [])
            return {
                "content": "Compact answer. Confidence: High.",
                "tool_calls": [],
                "usage": {"prompt_tokens": 400, "completion_tokens": 80, "total_tokens": 480},
            }

        full_catalog = [{
            "type": "function",
            "function": {"name": n, "parameters": {}},
        } for n in (
            "detect_anomalies", "cluster_findings", "suggest_scope",
            "search_timeline", "query_raw_metric", "summarize_investigation_context",
            "investigate", "what_if",
        )]
        with patch("btf_viewer_pkg.ai_assistant.ai_chat_completion", fake_chat):
            turn = live_benchmark_chat(
                "Why?",
                findings_text="1. [ERROR] id=a Bad\n   x\n\n2. [INFO] id=b Mild\n   y\n",
                model="qwen3.5:9b",
                tools=full_catalog,
                context_mode="compact",
            )
        self.assertIn("MODE: COMPACT", seen["system"])
        self.assertEqual(seen["max_tokens"], 500)
        self.assertLess(seen["tools"], len(full_catalog))
        self.assertEqual(turn["usage"]["total_tokens"], 480)
        self.assertEqual(turn["context_mode"], "compact")

    def test_live_benchmark_chat_skips_followup_when_text_present(self) -> None:
        n = {"n": 0}
        seen = {"system": "", "max_tokens": "missing"}

        def fake_chat(*_a, **kwargs):
            n["n"] += 1
            msgs = kwargs.get("messages") or []
            if msgs and str(msgs[0].get("role") or "") == "system":
                seen["system"] = str(msgs[0].get("content") or "")
            seen["max_tokens"] = kwargs.get("max_tokens")
            return {
                "content": "TASK_A[1] blocked. Confidence: High.",
                "tool_calls": [{"id": "c1", "name": "investigate", "arguments": {}}],
            }

        with patch("btf_viewer_pkg.ai_assistant.ai_chat_completion", fake_chat):
            turn = live_benchmark_chat(
                "Why did TASK_A[1] stall?",
                findings_text="Known tasks: TASK_A[1]",
                model="qwen3.5:9b",
                case={"id": "mutex_contention"},
                tools=[{"type": "function", "function": {"name": "investigate"}}],
            )
        self.assertEqual(n["n"], 1)
        self.assertIn("TASK_A[1]", turn["content"])
        self.assertIn("MODE: FULL EVIDENCE", seen["system"])
        self.assertIn(seen["max_tokens"], (None, "missing"))

    def test_live_benchmark_chat_follows_planning_text_plus_tools(self) -> None:
        n = {"n": 0}

        def fake_chat(*_a, **kwargs):
            n["n"] += 1
            if n["n"] == 1:
                return {
                    "content": (
                        "Let me start by calling investigate() without a "
                        "finding_id to understand TaskA[7] at jump:1500."
                    ),
                    "tool_calls": [{
                        "id": "call_1",
                        "name": "investigate",
                        "arguments": {},
                    }],
                }
            return {
                "content": (
                    "Inside the cursor window TaskA[7] hits a blocking "
                    "latency stall at jump:1500. Confidence: Medium."
                ),
                "tool_calls": [],
            }

        with patch("btf_viewer_pkg.ai_assistant.ai_chat_completion", fake_chat):
            turn = live_benchmark_chat(
                "What happened inside the C1–Cn cursor window?",
                findings_text="Known tasks: TaskA[7]",
                model="qwen3.5:27b",
                case={"id": "explain_region"},
                tools=[{"type": "function", "function": {"name": "investigate"}}],
            )
        self.assertEqual(n["n"], 2)
        self.assertIn("blocking", turn["content"].lower())
        self.assertNotIn("Let me start", turn["content"])

    def test_live_benchmark_retries_high_demand_then_succeeds(self) -> None:
        n = {"n": 0}

        def fake_chat(*_a, **_kwargs):
            n["n"] += 1
            if n["n"] < 3:
                err = RuntimeError(
                    "HTTP 503: This model is currently experiencing high demand. "
                    "Please try again later."
                )
                err.http_code = 503  # type: ignore[attr-defined]
                raise err
            return {
                "content": "CS[22] is fine. Confidence: High.",
                "tool_calls": [],
            }

        with patch("btf_viewer_pkg.ai_assistant.time.sleep"), patch(
            "btf_viewer_pkg.ai_assistant.ai_chat_completion", fake_chat,
        ):
            turn = live_benchmark_chat(
                "Why?",
                findings_text="Known tasks: CS[22]",
                model="gemini-flash-lite-latest",
                api_key="test-key",
            )
        self.assertEqual(n["n"], 3)
        self.assertEqual(AI_LIVE_RETRY_ATTEMPTS, 10)
        self.assertIn("CS[22]", turn["content"])
        self.assertNotIn("error", turn)

    def test_live_benchmark_does_not_retry_unauthorized(self) -> None:
        n = {"n": 0}

        def fake_chat(*_a, **_kwargs):
            n["n"] += 1
            err = RuntimeError("HTTP 401: unauthorized")
            err.http_code = 401  # type: ignore[attr-defined]
            raise err

        with patch("btf_viewer_pkg.ai_assistant.time.sleep"), patch(
            "btf_viewer_pkg.ai_assistant.ai_chat_completion", fake_chat,
        ):
            turn = live_benchmark_chat(
                "Why?",
                findings_text="Known tasks: CS[22]",
                model="gemini-flash-lite-latest",
                api_key="test-key",
            )
        self.assertEqual(n["n"], 1)
        self.assertIn("401", turn.get("error") or "")

    def test_ai_error_is_retryable_and_call_retries(self) -> None:
        n = {"n": 0}

        def boom():
            n["n"] += 1
            if n["n"] < 2:
                raise RuntimeError("timed out after 120s")
            return "ok"

        self.assertTrue(ai_error_is_retryable(RuntimeError(
            "HTTP 503: high demand. Please try again later.")))
        self.assertFalse(ai_error_is_retryable(RuntimeError("HTTP 401: no")))
        with patch("btf_viewer_pkg.ai_assistant.time.sleep"):
            self.assertEqual(call_ai_with_retries(boom, delay_s=0.0, log=False), "ok")
        self.assertEqual(n["n"], 2)

    def test_call_ai_with_retries_waits_fixed_delay_ten_times(self) -> None:
        """10 attempts, a fixed 10s pause between each (no escalating backoff)."""
        self.assertEqual(AI_LIVE_RETRY_ATTEMPTS, 10)
        self.assertEqual(AI_LIVE_RETRY_DELAY_S, 10.0)
        n = {"n": 0}

        def always_fails():
            n["n"] += 1
            raise RuntimeError("HTTP 503: high demand. Please try again later.")

        waits = []
        with patch(
            "btf_viewer_pkg.ai_assistant.time.sleep", side_effect=waits.append,
        ):
            with self.assertRaises(RuntimeError):
                call_ai_with_retries(always_fails, log=False)
        self.assertEqual(n["n"], AI_LIVE_RETRY_ATTEMPTS)
        self.assertEqual(waits, [AI_LIVE_RETRY_DELAY_S] * (AI_LIVE_RETRY_ATTEMPTS - 1))

    def test_call_ai_with_retries_logs_recovery_on_eventual_success(self) -> None:
        """A retry warning alone doesn't say the case passed — log a recovery
        line too, so a case that succeeds after retrying isn't mistaken for a
        silent drop between the retry warnings and the next case's log line."""
        n = {"n": 0}

        def flaky():
            n["n"] += 1
            if n["n"] < 3:
                raise RuntimeError("HTTP 503: high demand. Please try again later.")
            return "ok"

        with patch("btf_viewer_pkg.ai_assistant.time.sleep"):
            with patch("builtins.print") as mock_print:
                result = call_ai_with_retries(flaky, delay_s=0.0)
        self.assertEqual(result, "ok")
        logged = [str(c.args[0]) for c in mock_print.call_args_list]
        self.assertTrue(any("retry 1/10" in line for line in logged))
        self.assertTrue(any("retry 2/10" in line for line in logged))
        self.assertTrue(any("recovered after retry 3/10" in line for line in logged))

    def test_chat_completion_empty_reply_error_is_actionable(self) -> None:
        empty = {
            "choices": [{
                "finish_reason": "stop",
                "message": {"role": "assistant"},
            }],
            "model": "models/gemini-3.1-flash-lite",
            "usage": {"completion_tokens": 0, "prompt_tokens": 9051},
        }

        class _FakeResp:
            def __init__(self, body: bytes) -> None:
                self._body = body

            def read(self, n: int = -1) -> bytes:
                if not self._body:
                    return b""
                if n is None or n < 0:
                    out, self._body = self._body, b""
                    return out
                out, self._body = self._body[:n], self._body[n:]
                return out

            def close(self) -> None:
                return None

        def _urlopen(req, timeout=None, **_kw):  # noqa: ANN001
            return _FakeResp(json.dumps(empty).encode("utf-8"))

        with patch("btf_viewer_pkg.ai_assistant.urllib.request.urlopen", _urlopen):
            with self.assertRaises(RuntimeError) as ctx:
                ai_chat_completion(
                    query="hi",
                    tools=ai_viewer_tools(),
                    base_url="https://generativelanguage.googleapis.com/v1beta/openai",
                    model="gemini-3.1-flash-lite",
                    api_key="test-key",
                )
        msg = str(ctx.exception)
        self.assertIn("empty assistant message", msg.lower())
        self.assertIn("gemini", msg.lower())
        self.assertNotIn("Unexpected OpenAI-compatible response", msg)

    def test_markdown_marks_around_code_and_task_names(self) -> None:
        def line(text: str) -> str:
            return markdown_to_safe_html(text)[len("<p>"):-len("</p>")]

        # Bold that begins before a name in backticks and ends after it.
        self.assertEqual(
            line("**`Low[1]`** waits for **`High[2]`** here"),
            "<strong><code>Low[1]</code></strong> waits for "
            "<strong><code>High[2]</code></strong> here")
        self.assertEqual(
            line("**Task `Low[1]` blocked**"),
            "<strong>Task <code>Low[1]</code> blocked</strong>")
        self.assertEqual(line("`a ** b` and `c ** d`"),
                         "<code>a ** b</code> and <code>c ** d</code>")
        # A star is a mark only at the edge of a word.
        for plain in ("Load = 3 * 4 * 5 us", "3*4*5", "vTask* and xQueue* calls",
                      "vTask*, xQueue*", "char **argv and int **p here", "a ** b ** c"):
            self.assertEqual(line(plain), plain)
        self.assertEqual(line("f(char **a) and **bold** text"),
                         "f(char **a) and <strong>bold</strong> text")
        self.assertEqual(line("an *important* one, *two words*"),
                         "an <em>important</em> one, <em>two words</em>")
        self.assertEqual(line("這是*重要*的"), "這是<em>重要</em>的")
        # A link's text may hold a task's [id], or code.
        self.assertEqual(
            line("[Open Core Migrations → CS[7]](btfstats:section/migrations)"),
            '<a href="btfstats:section/migrations">Open Core Migrations → CS[7]</a>')
        self.assertIn(">Low[266]</a>", line("[Low[266]](btfhighlight:Low%5B266%5D)"))
        self.assertEqual(
            line("CS[7]: see [`jump:5`](btfjump:time/5)"),
            'CS[7]: see <a href="btfjump:time/5"><code>jump:5</code></a>')
        self.assertNotIn("<a ", line("[x](http://h/`a`)"))
        self.assertEqual(line("a\x00MD0\x00 `b`"), "aMD0 <code>b</code>")

    def test_markdown_details_on_one_line(self) -> None:
        def folds(text: str) -> str:
            return re.sub(r' class="[^"]*"', "",
                          markdown_to_safe_html(text, as_img=False))

        self.assertEqual(
            folds("<details><summary>Why</summary>The key fact</details>\n\nEnd"),
            "<details><summary>Why</summary><div><p>The key fact</p></div></details>"
            "<p>End</p>")
        self.assertEqual(
            folds("<details><summary>open it</summary>\n\nBody\nlast</details> End"),
            "<details><summary>open it</summary><div><p>Body<br>last</p></div></details>"
            "<p>End</p>")
        # Tags that are quoted do not count.
        self.assertIn(
            "<code>&lt;/details&gt;</code> tag",
            folds("<details open><summary>S</summary>\nThe `</details>` tag\n</details>"))

    def test_markdown_to_safe_html(self) -> None:
        html_out = markdown_to_safe_html(
            "## Title\n\n"
            "See **bold** and `code`, then jump:42.\n\n"
            "- item one\n"
            "- item two\n\n"
            "```\nraw <tag>\n```\n"
        )
        self.assertIn("<h2>", html_out)
        self.assertIn("<strong>bold</strong>", html_out)
        self.assertIn("<code>code</code>", html_out)
        self.assertIn('href="btfjump:time/42"', html_out)
        # Backtick-wrapped jump tokens must still be clickable links.
        coded_jump = markdown_to_safe_html("關注 `jump:1501325` 附近")
        self.assertIn('href="btfjump:time/1501325"', coded_jump)
        self.assertIn('class="ai-jump"', coded_jump)
        self.assertNotIn("<code>jump:1501325</code>", coded_jump)
        self.assertIn("<ul>", html_out)
        self.assertIn("&lt;tag&gt;", html_out)
        self.assertNotIn("<tag>", html_out)
        # Unsafe raw HTML is escaped.
        unsafe = markdown_to_safe_html("<script>alert(1)</script>")
        self.assertIn("&lt;script&gt;", unsafe)
        self.assertNotIn("<script>", unsafe)

        # Interrupted 1./2./3. runs must keep source numbers (not restart at 1).
        numbered = markdown_to_safe_html(
            "1. **First issue**\n\n"
            "Details about thrashing.\n\n"
            "- **Open:** Migration Heatmap\n\n"
            "2. **Second issue**\n\n"
            "Priority inversion risk.\n\n"
            "3. **Third issue**\n"
        )
        self.assertIn("<ol><li><strong>First issue</strong></li></ol>", numbered)
        self.assertIn(
            '<ol start="2"><li><strong>Second issue</strong></li></ol>',
            numbered,
        )
        self.assertIn(
            '<ol start="3"><li><strong>Third issue</strong></li></ol>',
            numbered,
        )
        self.assertIn(
            "<ul><li><strong>Open:</strong> Migration Heatmap</li></ul>",
            numbered,
        )

        table = markdown_to_safe_html(
            "| Task | CPU% |\n"
            "| --- | ---: |\n"
            "| Idle | 40 |\n"
            "| CS[1] | jump:1000 |\n"
        )
        self.assertIn('class="ai-md-table"', table)
        self.assertIn("<thead>", table)
        self.assertIn("<th ", table)
        self.assertIn("Idle", table)
        self.assertIn('href="btfjump:time/1000"', table)
        self.assertIn('align="right"', table)
        self.assertNotIn("| Task |", table)

        html_table = markdown_to_safe_html(
            '<table><tr><th onclick="x()">A</th></tr>'
            '<tr><td><script>alert(1)</script>ok</td></tr></table>'
        )
        self.assertIn('class="ai-md-table"', html_table)
        self.assertIn(">ok<", html_table)
        self.assertNotIn("<script>", html_table)
        self.assertNotIn("onclick", html_table)
        self.assertNotIn("alert(1)", html_table)

        fold_md = (
            '<details class="ai-ev-fold">\n'
            "<summary>Investigation details</summary>\n"
            "\n"
            "**Confidence:** High\n"
            "\n"
            "</details>\n"
        )
        chat_fold = markdown_to_safe_html(fold_md, as_img=True)
        self.assertIn("▸ Investigation details", chat_fold)
        self.assertIn("btffold:open/", chat_fold)
        self.assertIn('class="ai-fold-toggle ai-fold-toggle-l1"', chat_fold)
        self.assertNotIn(">Show</a>", chat_fold)
        self.assertNotIn(">Hide</a>", chat_fold)
        self.assertNotIn("Confidence", chat_fold)
        fold_id = _ev_fold_id(
            "Investigation details", "**Confidence:** High")
        chat_open = markdown_to_safe_html(
            fold_md, as_img=True, open_folds={fold_id})
        self.assertIn("Confidence", chat_open)
        self.assertIn("btffold:close/", chat_open)
        self.assertIn("▾ Investigation details", chat_open)
        self.assertNotIn(">Hide</a>", chat_open)
        export_fold = markdown_to_safe_html(fold_md, as_img=False)
        self.assertIn('ai-ev-fold-l1', export_fold)
        self.assertIn("<summary>Investigation details</summary>", export_fold)
        self.assertIn("Confidence", export_fold)
        open_fold = markdown_to_safe_html(
            '<details class="ai-ev-fold" open>\n'
            "<summary>Checks · 1</summary>\n"
            "\n"
            "| Check | Status |\n"
            "| --- | --- |\n"
            "| Timeline | Observed |\n"
            "\n"
            "</details>\n",
            as_img=True,
        )
        self.assertIn("Timeline", open_fold)
        self.assertIn("▾ Checks · 1", open_fold)
        action, fid = parse_btf_fold_href(_btf_fold_href("open", fold_id))
        self.assertEqual(action, "open")
        self.assertEqual(fid, fold_id)

    def test_normalize_ai_context_accepts_camel_case(self) -> None:
        ctx = normalize_ai_context({
            "findingsText": "hello",
            "span": "1 s",
            "cores": 2,
            "scope": "full",
            "cursors": [10, 20],
        })
        self.assertEqual(ctx["findings_text"], "hello")
        self.assertEqual(ctx["span"], "1 s")
        self.assertEqual(ctx["cores"], 2)
        self.assertEqual(ctx["cursors"], [10, 20])
        snake = normalize_ai_context({"findings_text": "x"})
        self.assertEqual(snake["findings_text"], "x")
        self.assertEqual(snake["cursors"], [])
        with_filters = normalize_ai_context({
            "scope": "C1–C2",
            "filters": ["Task: Foo", "Migration: bar"],
        })
        self.assertEqual(
            with_filters["filters"], ["Task: Foo", "Migration: bar"])
        self.assertEqual(normalize_ai_context({}).get("filters"), [])
        # Step 2.3 — the shared normalizer carries selected task/core, selected
        # finding, and workflow stage (snake_case or camelCase).
        std = normalize_ai_context({
            "selection": "CtrlTask[7]",
            "selectedFinding": "response_time_high",
            "workflow_stage": "verify",
        })
        self.assertEqual(std["selection"], "CtrlTask[7]")
        self.assertEqual(std["selected_finding"], "response_time_high")
        self.assertEqual(std["workflow_stage"], "verify")
        alias = normalize_ai_context({
            "selected_task": "T1", "finding_id": "f1", "guideStage": "scope"})
        self.assertEqual(alias["selection"], "T1")
        self.assertEqual(alias["selected_finding"], "f1")
        self.assertEqual(alias["workflow_stage"], "scope")
        empty = normalize_ai_context({})
        self.assertIsNone(empty["selection"])
        self.assertEqual(empty["selected_finding"], "")
        self.assertEqual(empty["workflow_stage"], "")

    def test_conversation_export_formats(self) -> None:
        entries = [
            ("user", "Why is CS[22] late?"),
            ("assistant", "## Answer\n\nIt migrates at jump:1805000."),
        ]
        md = format_ai_conversation_markdown(entries)
        self.assertTrue(md.startswith("# BTFViewer — AI Conversation"))
        self.assertIn("## Your prompt\n\nWhy is CS[22] late?", md)
        self.assertIn("## AI Assistant\n\n## Answer\n\nIt migrates at jump:1805000.", md)
        self.assertTrue(md.endswith("\n"))
        txt = format_ai_conversation_text(entries)
        self.assertIn("Your prompt:\nWhy is CS[22] late?", txt)
        self.assertIn("AI Assistant:\n## Answer\n\nIt migrates at jump:1805000.", txt)
        self.assertNotIn("<", txt)

    def test_conversation_export_html(self) -> None:
        """HTML export is a standalone document, not Qt's editor markup."""
        entries = [
            ("user", "Why is <CS[22]> late?"),
            ("assistant", "## Answer\n\nIt migrates at jump:1805000."),
        ]
        doc = format_ai_conversation_html(entries)
        self.assertTrue(doc.startswith("<!DOCTYPE html>"))
        self.assertIn("<title>BTFViewer — AI Conversation</title>", doc)
        self.assertIn('class="report-head"', doc)
        self.assertIn('class="brand-icon"', doc)
        self.assertIn('fill="#1C3A6E"', doc)  # embedded app SVG
        self.assertIn(">BTFViewer<", doc)
        self.assertIn('<section class="msg user"><h3>Your prompt</h3>', doc)
        self.assertIn('<section class="msg assistant"><h3>AI Assistant</h3>', doc)
        # Assistant Markdown is rendered; user text is escaped.
        self.assertIn("<h2>Answer</h2>", doc)
        self.assertIn("&lt;CS[22]&gt;", doc)
        self.assertIn('href="btfjump:time/1805000"', doc)
        # No duplicated role prefix from the log formatter.
        self.assertNotIn("<b>Assistant:</b>", doc)

    def test_conversation_export_html_evidence_fold_hierarchy(self) -> None:
        """Save As HTML keeps fold level CSS and a working Expand all control."""
        md = (
            "**Verdict:** Suspected\n\n"
            '<details class="ai-ev-fold ai-ev-fold-l1">\n'
            "<summary>Investigation details</summary>\n\n"
            '<details class="ai-ev-fold ai-ev-fold-l2">\n'
            "<summary>Tools used · 1</summary>\n\n"
            "- search_timeline: locate\n\n"
            "</details>\n\n"
            "</details>\n"
        )
        doc = format_ai_conversation_html([{"role": "evidence", "text": md}])
        self.assertIn("ai-ev-fold-l1", doc)
        self.assertIn("ai-ev-fold-l2", doc)
        self.assertIn("details.ai-ev-fold-l1 > summary", doc)
        self.assertIn("font-size: 12px", doc)
        self.assertIn("details.ai-ev-fold-l2 > summary", doc)
        self.assertIn("font-size: 11px", doc)
        self.assertIn('<button type="button" class="ai-ev-panel-toggle"', doc)
        self.assertIn('data-expand="Expand all"', doc)
        self.assertIn('data-collapse="Collapse all"', doc)
        self.assertIn(
            "querySelectorAll('.msg.evidence .ai-ev-panel-toggle')", doc)

    def test_is_local_ai_host(self) -> None:
        for url in (
            "http://localhost:11434/v1",
            "http://127.0.0.1:11434/v1",
            "http://0.0.0.0:11434/v1",
            "http://[::1]:11434/v1",
            "http://host.docker.internal:11434/v1",
            "localhost:11434/v1",
        ):
            self.assertTrue(is_local_ai_host(url), url)
        for url in (
            "https://api.openai.com/v1",
            "https://generativelanguage.googleapis.com/v1beta/openai",
            "http://localhost.example.com/v1",
        ):
            self.assertFalse(is_local_ai_host(url), url)

    def test_system_prompt_language(self) -> None:
        en = build_ai_system_prompt("English")
        self.assertIn("Always write your entire reply in English.", en)
        zh = build_ai_system_prompt("Traditional Chinese (繁體中文)")
        self.assertIn("Traditional Chinese (繁體中文)", zh)
        self.assertIn("結論、證據、置信度", zh)
        from btf_viewer_pkg.ai_case import (
            ai_language_reminder,
            with_ai_language_reminder,
        )
        rem = ai_language_reminder("Traditional Chinese (繁體中文)")
        self.assertIn("REPLY LANGUAGE (mandatory)", rem)
        self.assertIn("繁體中文", rem)
        self.assertEqual(ai_language_reminder("English"), "")
        msg = build_ai_user_message(
            "Why is Low slow?",
            findings_text="1. [WARNING] stall",
            reply_language="Traditional Chinese (繁體中文)",
        )
        self.assertIn("REPLY LANGUAGE (mandatory)", msg)
        self.assertIn(
            "REPLY LANGUAGE (mandatory)",
            with_ai_language_reminder("Summarize now.", "Traditional Chinese (繁體中文)"),
        )


if __name__ == "__main__":
    unittest.main()
