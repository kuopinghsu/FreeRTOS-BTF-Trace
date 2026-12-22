#!/usr/bin/env python3
"""Export the Python AI panel's UI constants to crates/btf-core/src/ai/assets/ai_ui_spec.json.

Labels, template ranking tables, plan steps, tool-usage categories and status
copy used by the AI panel chrome (kept apart from ai_spec.json, which carries
what is sent to the model). Re-run after the Python AI panel changes:

    python3 tools/gen_ai_ui_spec.py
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
from btf_viewer_pkg import ai_tool_usage as U  # noqa: E402
from btf_viewer_pkg import empty_state as E  # noqa: E402
from btf_viewer_pkg import ui_theme as UT  # noqa: E402


def main() -> None:
    spec = {
        "role_label_user": A.AI_ROLE_LABEL_USER,
        "role_label_assistant": A.AI_ROLE_LABEL_ASSISTANT,
        # Keyed like EVIDENCE_PANEL_LABELS (normalize_response_language maps onto these).
        "evidence_panel_labels": {k: dict(v) for k, v in I.EVIDENCE_PANEL_LABELS.items()},
        "template_mru_max": A.AI_TEMPLATE_MRU_MAX,
        "start_investigation_id": A.AI_START_INVESTIGATION_ID,
        "default_template_order": list(A.AI_DEFAULT_TEMPLATE_ORDER),
        "template_history_version": A.AI_TEMPLATE_HISTORY_VERSION,
        "plan_steps": [list(r) for r in I.INVESTIGATION_PLAN_STEPS],
        "tool_step_map": {k: list(v) for k, v in I._TOOL_STEP_MAP.items()},
        "tool_usage_categories": list(U.AI_TOOL_USAGE_CATEGORIES),
        "tool_usage_evidence": list(U.AI_TOOL_USAGE_EVIDENCE_TOOLS),
        "tool_usage_verification": list(U.AI_TOOL_USAGE_VERIFICATION_TOOLS),
        "tool_usage_viewer": list(U.AI_TOOL_USAGE_VIEWER_TOOLS),
        "status_cues": dict(UT.STATUS_CUES),
        "empty_no_ai": E.empty_state_message("no_ai"),
        "request_context_link_label": C.REQUEST_CONTEXT_LINK_LABEL,
        "request_context_missing_note": C.REQUEST_CONTEXT_MISSING_NOTE,
        "auth_mode_labels": [list(r) for r in A.AI_AUTH_MODE_LABELS],
        "verify_hint": C.VERIFY_HINT,
        "estimate_banner": C.ESTIMATE_BANNER,
    }
    out = os.path.join(HERE, "..", "crates", "btf-core", "src", "ai", "assets", "ai_ui_spec.json")
    with open(out, "w", encoding="utf-8") as fh:
        json.dump(spec, fh, ensure_ascii=False, indent=1)
        fh.write("\n")
    print(f"wrote {os.path.normpath(out)} ({os.path.getsize(out)} bytes)")


if __name__ == "__main__":
    main()
