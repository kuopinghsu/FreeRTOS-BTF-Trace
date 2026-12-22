#!/usr/bin/env python3
"""Export the Python AI layer's static data to crates/btf-core/src/ai/assets/ai_spec.json.

Prompts, templates, the model-visible tool catalog, presets and the context-mode
tables are copied verbatim, so the Rust request builder sends byte-identical text.
Re-run after the Python AI modules change:

    python3 tools/gen_ai_spec.py
"""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "BTFViewer"))

from btf_viewer_pkg import ai_assistant as A  # noqa: E402
from btf_viewer_pkg import ai_case as C  # noqa: E402
from btf_viewer_pkg import ai_investigation as I  # noqa: E402
from btf_viewer_pkg import ai_tools as T  # noqa: E402
from btf_viewer_pkg import config as CFG  # noqa: E402


def _pairs(rows):
    return [list(r) for r in rows]


def main() -> None:
    spec = {
        "prompts": {
            "core": A.AI_CORE_PROMPT,
            "tool": T.AI_TOOL_PROMPT,
            "context": dict(C.AI_CONTEXT_PROMPTS),
            "language_template": C.AI_LANGUAGE_PROMPT_TEMPLATE,
            "language_traditional_chinese": C.AI_LANGUAGE_TRADITIONAL_CHINESE_NOTE,
            "language_simplified_chinese": C.AI_LANGUAGE_SIMPLIFIED_CHINESE_NOTE,
            "language_korean": C.AI_LANGUAGE_KOREAN_NOTE,
            "language_reminder_marker": C.AI_LANGUAGE_REMINDER_MARKER,
            "tool_round_limit": C.AI_TOOL_ROUND_LIMIT_PROMPT,
            "empty_reply_nudge": C.AI_EMPTY_REPLY_NUDGE,
            "malformed_function_call_nudge": T.AI_MALFORMED_FUNCTION_CALL_NUDGE,
            "ask_event": A.ASK_EVENT_PROMPT,
            "api_key_required": A.AI_API_KEY_REQUIRED,
        },
        "languages": list(A.AI_RESPONSE_LANGUAGES),
        "default_language": A.DEFAULT_AI_RESPONSE_LANGUAGE,
        "templates": _pairs(A.AI_TEMPLATE_QUESTIONS),
        "template_default_order": list(A.AI_DEFAULT_TEMPLATE_ORDER),
        "template_menu_groups": [[g, list(ids)] for g, ids in A.AI_TEMPLATE_MENU_GROUPS],
        "template_intent_groups": [[g, list(ids)] for g, ids in A.AI_TEMPLATE_INTENT_GROUPS],
        "smp_only_templates": sorted(A.AI_SMP_ONLY_TEMPLATE_IDS),
        "compare_template": A.AI_COMPARE_TEMPLATE_ID,
        "start_investigation_template": A.AI_START_INVESTIGATION_ID,
        "agent_templates": sorted(I._AGENT_TEMPLATE_IDS),
        "evidence_stage_templates": sorted(I._EVIDENCE_STAGE_TEMPLATES),
        "presets": _pairs(A.AI_PRESETS),
        "default_preset": A.DEFAULT_AI_PRESET,
        "preset_api_key_env": dict(A.AI_PRESET_API_KEY_ENV),
        "preset_key_urls": dict(A.AI_PRESET_KEY_URLS),
        "preset_signin_labels": dict(A.AI_PRESET_SIGNIN_LABELS),
        "extra_preset_labels": dict(A.AI_EXTRA_PRESET_LABELS),
        "import_preset_aliases": dict(A.AI_IMPORT_PRESET_ALIASES),
        "auth_mode_labels": _pairs(A.AI_AUTH_MODE_LABELS),
        "local_hosts": list(A.LOCAL_AI_HOSTS),
        "api_key_env_names": list(A.AI_API_KEY_ENV_NAMES),
        "context_modes": list(C.AI_CONTEXT_MODES),
        "context_mode_labels": dict(C.AI_CONTEXT_MODE_LABELS),
        "context_mode_settings_lines": dict(C.AI_CONTEXT_MODE_SETTINGS_LINES),
        "context_mode_settings_tooltip": C.AI_CONTEXT_MODE_SETTINGS_TOOLTIP,
        "guided_stages": list(C.GUIDED_STAGES),
        "guided_stage_labels": dict(C.GUIDED_STAGE_LABELS),
        "stage_tools": {k: list(v) for k, v in C.AI_CONTEXT_STAGE_TOOLS.items()},
        "always_tools": list(C.AI_CONTEXT_ALWAYS_TOOLS),
        "balanced_extra_tools": list(C.AI_CONTEXT_BALANCED_EXTRA_TOOLS),
        "full_extra_tools": list(C.AI_CONTEXT_FULL_EXTRA_TOOLS),
        "on_request_tools": {k: list(v) for k, v in C.AI_CONTEXT_ON_REQUEST_TOOLS.items()},
        "model_hidden_tools": list(C._AI_TOOL_MODEL_HIDDEN_NAMES),
        "context_tool_row_keys": list(C._CONTEXT_TOOL_ROW_KEYS),
        "tool_catalog": T.ai_viewer_tools(),
        "viewer_tool_names": list(T.AI_VIEWER_TOOL_NAMES),
        "tool_canonical_aliases": dict(T.AI_TOOL_CANONICAL_ALIASES),
        "tool_name_prefix_junk": list(T._TOOL_NAME_PREFIX_JUNK),
        "tool_nextstep_prefixes": list(T._NEXTSTEP_PREFIXES),
        "tool_name_aliases": dict(T._TOOL_NAME_ALIASES),
        "tool_capabilities": dict(T._AI_TOOL_CAPABILITY_BY_NAME),
        "bookmark_kinds": list(T.AI_BOOKMARK_KINDS),
        "find_modes": list(T.AI_FIND_MODES),
        "clear_marks_targets": list(T.AI_CLEAR_MARKS_TARGETS),
        "tool_reasons": dict(C._TOOL_REASONS),
        "available_statistics_pages": list(C.AVAILABLE_STATISTICS_PAGES),
        "raw_metric_names": list(T.AI_RAW_METRIC_NAMES),
        "raw_metric_aliases": dict(T._RAW_METRIC_ALIASES),
        "dist_metric_aliases": dict(T._DIST_METRIC_ALIASES),
        "dist_unsupported_metrics": sorted(T._DIST_UNSUPPORTED_METRICS),
        "stats_sections": [[sid, CFG.stats_section_title(sid), CFG.STATS_SECTION_CATEGORY.get(sid, "")]
                           for sid in CFG.STATS_PINNABLE_SECTIONS],
        "stats_section_titles": dict(CFG.STATS_SECTION_TITLES),
        "stats_categories": [[c, CFG.STATS_CATEGORY_LABELS.get(c, c)] for c in CFG.STATS_SECTION_CATEGORIES],
        "stats_section_ref_prefixes": list(CFG._STATS_SECTION_REF_PREFIXES),
        "role_labels": {
            "user": A.AI_ROLE_LABEL_USER,
            "assistant": A.AI_ROLE_LABEL_ASSISTANT,
            "evidence": A.AI_ROLE_LABEL_EVIDENCE,
        },
    }
    out = os.path.join(ROOT, "BTFViewer-Rust", "crates", "btf-core", "src", "ai",
                       "assets", "ai_spec.json")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "w", encoding="utf-8") as fh:
        json.dump(spec, fh, ensure_ascii=False, indent=1)
        fh.write("\n")
    print(f"wrote {out} ({os.path.getsize(out)} bytes, "
          f"{len(spec['tool_catalog'])} tools, {len(spec['templates'])} templates)")


if __name__ == "__main__":
    main()
