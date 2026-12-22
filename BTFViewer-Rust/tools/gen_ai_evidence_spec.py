#!/usr/bin/env python3
"""Export the Python Evidence & Validation constants to
crates/btf-core/src/ai/assets/ai_evidence_spec.json.

Tables read by btf_core::ai::evidence (the AI panel's Evidence & Validation /
next-step layer): the tools that refresh the evidence log, next-step tables,
investigation modes, scope options, tool reasons, the Statistics section map
and the empty sns wrap-up per reply language. Labels come from
ai_ui_spec.json (tools/gen_ai_ui_spec.py). Re-run after the Python AI panel
changes:

    python3 tools/gen_ai_evidence_spec.py
"""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "BTFViewer"))

from btf_viewer_pkg import ai_case as C  # noqa: E402
from btf_viewer_pkg import ai_investigation as I  # noqa: E402
from btf_viewer_pkg import config as CFG  # noqa: E402


def main() -> None:
    spec = {
        "evidence_panel_tools": list(I.EVIDENCE_PANEL_TOOLS),
        "finding_section_map": dict(CFG.FINDING_SECTION_MAP),
        "prose_stats_section_hints": [list(r) for r in I._PROSE_STATS_SECTION_HINTS],
        "evidence_status_keys": list(I._EVIDENCE_STATUS_KEYS),
        "evidence_prefix_keys": list(I._EVIDENCE_PREFIX_KEYS),
        "sns_empty_message": {k: I._sns_fallback_empty_message(k) for k in I.EVIDENCE_PANEL_LABELS},
        "hypothesis_statuses": list(C.HYPOTHESIS_STATUSES),
        "investigation_modes": list(C.INVESTIGATION_MODES),
        "investigation_mode_plans": {m: C.investigation_mode_plan(m) for m in C.INVESTIGATION_MODES},
        "investigation_scope_options": list(C.INVESTIGATION_SCOPE_OPTIONS),
        "known_metrics": sorted(C._KNOWN_METRICS),
        "tool_reasons": dict(C._TOOL_REASONS),
        "next_step_kinds": list(C.NEXT_STEP_KINDS),
        "next_step_limit_default": C.NEXT_STEP_LIMIT_DEFAULT,
        "next_step_limit_max": C.NEXT_STEP_LIMIT_MAX,
        "stats_next_hints": list(C._STATS_NEXT_HINTS),
        "experiment_tools": sorted(C._EXPERIMENT_TOOLS),
        "material_finding_sev": sorted(C._MATERIAL_FINDING_SEV),
        "historical_metric_keys": list(C._HISTORICAL_METRIC_KEYS),
        "case_schema": C.CASE_SCHEMA,
        "case_version": C.CASE_VERSION,
    }
    out = os.path.join(HERE, "..", "crates", "btf-core", "src", "ai", "assets", "ai_evidence_spec.json")
    with open(out, "w", encoding="utf-8") as fh:
        json.dump(spec, fh, ensure_ascii=False, indent=1)
        fh.write("\n")
    print(f"wrote {os.path.normpath(out)} ({os.path.getsize(out)} bytes)")


if __name__ == "__main__":
    main()
