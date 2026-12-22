#!/usr/bin/env python3
"""Tool-layer parity corpus (see tools/ai_parity.sh).

    python3 tools/ai_tools_corpus.py -o py_tools.json

Writes inputs plus the Python results of validate_tool_call,
summarise_tool_call, canonical_tool_name, extract_tool_calls,
parse_tool_calls_from_text, merge_tool_calls, strip_parsed_tool_markup,
canonical_assistant_tool_message and normalize_tool_chat_messages.
`btf-ai-dump --tools-corpus py_tools.json -o rs_tools.json` must match.
"""
import argparse
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "BTFViewer"))

from btf_viewer_pkg import ai_tools as T  # noqa: E402

ARG_VARIANTS = [
    {},
    {"timestamps": [1000, "2000.5", [3000], True, "x"]},
    {"timestamps": [5, 4, 3, 2, 1, 6, 7, 8, 9, 10]},
    {"start_time": "900", "end_time": 100},
    {"start_time": 5, "end_time": 5},
    {"task_name_or_id": "  Low[266] (Core 0) "},
    {"mode": "Core", "orientation": "V"},
    {"mode": "task", "orientation": "diag"},
    {"core_from": "Core_0", "core_to": " c1 "},
    {"section": "Ready-Gap (Starvation)"},
    {"section_id": "btfstats:section/worst_events"},
    {"section": "migration"},
    {"section": "nope-nothing"},
    {"time": "1205000.5", "note": "x" * 300},
    {"time": None, "note": "a"},
    {"task": "", "metric": "irq"},
    {"task": "CS[22]", "metric": "Ready Gap"},
    {"task": "CS[22]", "metric": "bogus"},
    {"format": "HTM", "mode": "Technical"},
    {"format": "pdf"},
    {"what": "Cursor"},
    {"what": "planets"},
    {"query": "TASK_A", "mode": "tag"},
    {"query": "", "mode": "exact"},
    {"tab_a": 0, "tab_b": "B"},
    {"finding_id": " wcet_anomaly ", "depth": "9"},
    {"depth": "abc"},
    {"depth": [3]},
    {"depth": 2.7},
    {"limit": "0x10"},
    {"limit": "1_0"},
    {"limit": None},
    {"task": "CS[22]", "around_time": "1.5e3", "window": -4},
    {"task": "CS[22]", "around_time": "soon"},
    {"task": "CS[22]", "timestamp": [123], "window": "500"},
    {"report_type": "Regression", "finding_id": "f1"},
    {"budgets": {"CS[22]": 5}, "tasks": [{"name": "a"}, 3]},
    {"budgets": [1]},
    {"time": 7, "kind": "Root"},
    {"time": 7, "kind": "weird"},
    {"tools_run": ["a", "", None, 3], "evidence_times": [1, "2", "z"], "conclusion": " c "},
    {"tools_run": "a"},
    {"change": "", "task_id": "CS[9]"},
    {"change": ""},
    {"task": " T ", "limit": 50},
    {"baseline": {"x": 1}, "snapshot": "s"},
    {"task": "T", "window": "  "},
    {"task": "T", "window": "12.5", "metric": "Execution", "finding_id": "f"},
    {"task_a": "A", "task_b": "B", "metrics": ["Exec", "", None, " Block "]},
    {"task_a": "A"},
    {"level": "DEEP", "finding_id": "f"},
    {"level": "silly"},
    {"question": " why? "},
    {"expected": {"a": 1}, "actual": 3},
    {"hypothesis_id": "h1", "status": "Supported", "reason": " r "},
    {"hypothesis_id": "h1", "status": "maybe"},
    {"hypothesis": "h", "metrics": {"m": 1}},
    {"limit": " 7 items"},
    {"label_a": "", "label_b": " base "},
    {"change": "c", "predicted": "p", "actual": "a", "quality": "q"},
    {"tools_run": ["x"], "elapsed_s": "3.5", "confidence": "Medium-High"},
    {"elapsed_s": "fast"},
    {"statement": "CS[22] blocks", "evidence": [{"time": 1}]},
    {"subject": "A", "target": "B", "claim_type": ""},
    {"evidence": "e", "claim": "c"},
    {"action": "", "record": {"r": 1}, "limit": "3"},
    {"window_ns": "2e6"},
    {"window_ns": "wide"},
    {"conclusion": "done", "confidence": "LOW confidence"},
    {"values": [1, 2, 3], "metric": "irq_latency", "task": "T"},
    {"values": [1, 2], "metric": "wcet"},
    {"times": [1, 2], "expected": "100", "source": "TICK", "durations": [3]},
    {"times": [1], "source": "moon"},
    {"times": 5},
]

NAMES = sorted(set(list(T.AI_VIEWER_TOOL_NAMES) + [
    T.AI_TOOL_INVESTIGATION_REPLAY, T.AI_TOOL_SCORE_INVESTIGATION, "not_a_tool"]))

CANON_NAMES = [
    "set_cursors", "Set Cursors", "functions.zoom_to_range", "default_api:highlight_task",
    "nextstep:open_statistics", "nextstep:explain_more", "open_statistics", "open_stat",
    "investig", "tool: search", "btf:query-raw-metric", "  ", "compare", "detect",
    "NEXTSTEP:set_cursor", "api.verify_claim", "viewer:add annotation",
]

MESSAGES = [
    {"role": "assistant", "content": "", "tool_calls": [
        {"id": "c1", "type": "function", "function": {"name": "set_cursors", "arguments": "{\"timestamps\": [1, 2]}"}},
        {"id": "", "function": {"name": "nextstep:open_statistics", "arguments": {"section": "x"}}},
        {"function": {"name": "nextstep:do_more", "arguments": "{}"}},
        {"id": "c4", "name": "zoom_to_range", "args": {"start_time": 1, "end_time": 2},
         "extra_content": {"google": {"thought_signature": "SIG"}}},
        {"id": "c5", "function": {"name": "search_timeline", "arguments": "not json"}},
    ]},
    {"role": "assistant", "content": None, "function_call": {"name": "highlight_task", "arguments": "{\"task_name_or_id\":\"A\"}"}},
    {"role": "assistant", "content": [
        {"type": "text", "text": "hello"},
        {"type": "tool_use", "id": "tu1", "name": "detect_anomalies", "input": {"limit": 3}},
        {"functionCall": {"name": "investigate", "args": {"depth": 2}}, "thoughtSignature": "PS"},
    ]},
    {"role": "assistant", "content": "", "tool_calls": json.dumps([
        {"id": "s1", "function": {"name": "reset_view", "arguments": ""}}])},
    {"role": "assistant", "content": "", "thought_signature": "MSIG", "tool_calls": [
        {"id": "m1", "function": {"name": "reset_view", "arguments": "{}"}}]},
]

TEXTS = [
    "Before\n```btftool\n{\"name\": \"set_cursors\", \"arguments\": {\"timestamps\": [10, 20]}}\n```\n\n\n\nAfter",
    "```tool_call\n[{\"name\": \"zoom_to_range\", \"start_time\": 1, \"end_time\": 9}, {\"tool\": \"bogus\"}]\n```",
    "```btftool\n{\"name\": \"highlight_task\", \"parameters\": {\"task_name_or_id\": \"X\"}}\n{\"name\": \"highlight_task\", \"parameters\": {\"task_name_or_id\": \"X\"}}\n{\"name\": \"reset_view\"}\n```",
    "text <tool_call>{\"name\": \"search_timeline\", \"arguments\": {\"query\": \"q\"}}</tool_call> more",
    "<tool_call>\ninvestigate\n{\"depth\": 3}\n</tool_call>",
    "<TOOL_CALL>{\"function\": {\"name\": \"detect_anomalies\", \"arguments\": \"{\\\"limit\\\": 4}\"}}</TOOL_CALL>",
    "no tools here",
    "```btftool\n{\"name\": \"set_cursors\", \"arguments\": {\"timestamps\": []}}\n```",
]


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("-o", "--output", required=True)
    args = ap.parse_args()
    validate = []
    for name in NAMES:
        for i, a in enumerate(ARG_VARIANTS):
            ok, err = T.validate_tool_call(name, a)
            validate.append({
                "name": name, "args_index": i, "ok": ok, "error": err,
                "summary_raw": T.summarise_tool_call(name, a),
                "summary_ok": T.summarise_tool_call(name, ok) if ok is not None else "",
                "label": T.format_tool_action_label(name, ok or a),
            })
    canon = [{"name": n, "canonical": T.canonical_tool_name(n),
              "nextstep": T.looks_like_nextstep_pseudo_tool(n)} for n in CANON_NAMES]
    extract = []
    for m in MESSAGES:
        calls = T.extract_tool_calls(m)
        extract.append({
            "calls": calls,
            "canonical": T.canonical_assistant_tool_message(m.get("content"), calls),
            "text": T.assistant_message_text(m, {}),
        })
    texts = []
    for t in TEXTS:
        parsed = T.parse_tool_calls_from_text(t)
        texts.append({"parsed": parsed, "stripped": T.strip_parsed_tool_markup(t),
                      "merged": T.merge_tool_calls(T.extract_tool_calls(MESSAGES[0]), parsed)})
    convo = []
    for m in MESSAGES:
        convo.append(m)
        convo.append({"role": "tool", "tool_call_id": "c1", "content": "{\"ok\":true}"})
        convo.append({"role": "tool", "content": "{\"ok\":false}"})
    normalized = T.normalize_tool_chat_messages(convo)
    gemini = T.ensure_gemini_thought_signatures(normalized)
    out = {"arg_variants": ARG_VARIANTS, "names": NAMES, "validate": validate,
           "canon_names": CANON_NAMES, "canon": canon, "messages": MESSAGES,
           "extract": extract, "texts": TEXTS, "text_results": texts,
           "convo": convo, "normalized": normalized, "gemini": gemini}
    with open(args.output, "w", encoding="utf-8") as fh:
        json.dump(out, fh, ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main()
