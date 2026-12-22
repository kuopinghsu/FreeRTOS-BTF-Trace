#!/usr/bin/env python3
"""Settings → AI page parity: Python ``_SettingsDialog`` (offscreen) vs Rust
``btf_core::ai::settings_page``. Also checks ``parse_ai_settings_json`` on
every examples/ai file plus a synthetic corpus.

    python3 tools/ai_settings_parity.py [--rs target/release/btf-ai-settings-dump]

Real ``*_API_KEY`` env vars are removed; fake test values are set for the
env-source branches. No network.
"""
import argparse
import glob
import json
import os
import subprocess
import sys
import tempfile

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
for _k in [k for k in os.environ if k.endswith("_API_KEY")]:
    os.environ.pop(_k, None)
os.environ["GEMINI_API_KEY"] = "fake-gemini-test-value"

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import ai_dump  # noqa: E402,F401  (installs the BTFViewer package path)

from btf_viewer_pkg import ai_assistant as A  # noqa: E402
from btf_viewer_pkg import stats as S  # noqa: E402

EXAMPLES = os.path.join(HERE, "..", "..", "BTFViewer", "examples", "ai")

PARSE_SYNTH = [
    "{}", "[]", "not json", '{"preset": "!!"}', '{"preset": "gemini"}',
    '{"base_url": "http://localhost:11434", "model": "llama3"}',
    '{"base_url": "ftp://x"}', '{"presets": []}', '{"presets": {"x": 1}}',
    '{"provider": "chatgpt", "apiKey": "Bearer sk-abc", "tlsVerify": "no"}',
    '{"preset": "my-gateway", "label": "My GW", "url": "https://gw.example/api/", "insecure_tls": true}',
    '{"preset": "zeta"}',
    '{"presets": {"openai": {"model": "gpt-4o"}, "DeepSeek": {"base_url": "https://api.deepseek.com", "name": "DS"}}, '
    '"enabled": "off", "redact": 1, "sensitive": null, "aiMcpLog": "yes", "context_mode": "full evidence", '
    '"responseLanguage": "Japanese (日本語)", "extra_presets": [{"id": "qq", "label": "QQ"}, "rr", {"preset": "deepseek"}]}',
    '// header\n{"base_url": "https://generativelanguage.googleapis.com/v1beta/openai/", "auth_mode": "sign-in"}',
    '{"base_url": "https://api.openai.com/v1", "verify_tls": "insecure", "model_id": "o3"}',
    '{"presets": {"custom": {"base_url": "https://x.example/v1", "allowInsecureTls": "0"}}}',
    '{"preset": "custom", "base_url": "https://y.example", "extraPresets": {"aa": {"label": "AA"}, "bb": "BB"}}',
]

FILE = '{"preset": "deepseek", "label": "DeepSeek", "base_url": "https://api.deepseek.com", "model": "deepseek-chat", "auth_mode": "api_key", "mcp_log": true}'
MULTI = ('{"presets": {"ollama": {"model": "qwen3:8b"}, "grok": {"base_url": "https://api.x.ai/v1", "label": "Grok"}, '
         '"openai": {"tls_verify": false}}, "preset": "grok", "context_mode": "compact", "redact_task_names": true}')

SCENARIOS = [
    {"name": "default", "cfg": {}, "enabled": True, "ops": [
        {"op": "select", "id": "openai"}, {"op": "key", "v": "sk-test"}, {"op": "select", "id": "gemini"},
        {"op": "key", "v": "saved-gem"}, {"op": "select", "id": "openai"}, {"op": "auth", "v": "browser"},
        {"op": "signin"}, {"op": "logout"}, {"op": "select", "id": "gemini"}, {"op": "clear_override"},
        {"op": "select", "id": "custom"}, {"op": "url", "v": "https://llm.example.org:8443/v1"}, {"op": "signin"},
        {"op": "auth", "v": "browser"}, {"op": "target"}, {"op": "insecure", "v": True},
        {"op": "models", "v": ["b-model", "A-model", "", "c"]}, {"op": "model", "v": "zz"},
        {"op": "select", "id": "ollama"}, {"op": "result"}, {"op": "export"}]},
    {"name": "stored", "enabled": False, "cfg": {
        "preset": "deepseek", "extra_presets": '[{"id": "deepseek", "label": "DeepSeek"}]',
        "deepseek_base_url": "https://api.deepseek.com/v1", "deepseek_model": "deepseek-chat",
        "deepseek_api_key": "k1", "deepseek_auth_mode": "api_key", "deepseek_tls_verify": "false",
        "openai_model": "gpt-4.1", "response_language": "Klingon", "context_mode": "full", "mcp_log": "true",
        "redact_task_names": "yes", "trace_sensitive": "on", "zz_top_model": "m"}, "ops": [
        {"op": "target"}, {"op": "select", "id": "zz_top"}, {"op": "select", "id": "deepseek"},
        {"op": "flags", "enabled": True, "redact": False}, {"op": "language", "v": "German"},
        {"op": "context", "v": "compact"}, {"op": "result"}, {"op": "export"}]},
    {"name": "import", "cfg": {"preset": "gemini"}, "enabled": True, "ops": [
        {"op": "import", "text": FILE}, {"op": "import", "text": MULTI}, {"op": "import", "text": "{nope"},
        {"op": "import", "text": '{"preset": "zeta"}'}, {"op": "select", "id": "gemini"},
        {"op": "import", "text": '{"base_url": "http://127.0.0.1:8080", "enabled": false}'},
        {"op": "result"}, {"op": "export"}, {"op": "reset"}, {"op": "result"}]},
    {"name": "unknown_active", "cfg": {"preset": "missing_one"}, "enabled": True, "ops": [
        {"op": "result"}, {"op": "select", "id": "openai"}, {"op": "result"}]},
]
for _f in sorted(glob.glob(os.path.join(EXAMPLES, "*.json"))):
    SCENARIOS.append({"name": "file:" + os.path.basename(_f), "cfg": {}, "enabled": True, "ops": [
        {"op": "import", "text": open(_f, encoding="utf-8").read()}, {"op": "result"}, {"op": "export"}]})


def py_snap(d):
    d._update_ai_auth_ui()
    ss = d._ollama_test_status.styleSheet()
    kind = "ok" if "#1e8449" in ss else ("error" if "#c0392b" in ss else "info")
    combo = d._ai_model_combo
    return {
        "active": d._ai_active_preset, "url": d._ai_url_edit.text(), "model": d._ai_model_text(),
        "api_key": d._ai_api_key_edit.text(), "auth_mode": d._ai_auth_combo.currentData(),
        "insecure": d._ai_insecure_tls_cb.isChecked(), "language": d._response_lang_combo.currentText(),
        "languages": [d._response_lang_combo.itemText(i) for i in range(d._response_lang_combo.count())],
        "context_mode": d.ai_context_mode, "enabled": d.ai_enabled, "redact": d.ai_redact_task_names,
        "sensitive": d.ai_trace_sensitive, "mcp_log": d.ai_mcp_log,
        "catalog": [[d._ai_preset_combo.itemData(i), d._ai_preset_combo.itemText(i)]
                    for i in range(d._ai_preset_combo.count())],
        "models": [combo.itemText(i) for i in range(combo.count())],
        "placeholders": [d._ai_url_edit.placeholderText(), combo.lineEdit().placeholderText()],
        "auth": {
            "show_cred": not d._ai_cred_wrap.isHidden(), "cred_label": d._ai_cred_label.text(),
            "signin_visible": not d._ai_signin_btn.isHidden(), "signin_label": d._ai_signin_btn.text(),
            "logout_visible": not d._ai_logout_btn.isHidden(), "env_btn_visible": not d._ai_env_btn.isHidden(),
            "status": d._ai_auth_status.text(), "key_placeholder": d._ai_api_key_edit.placeholderText(),
            "hint": d._ai_hint.text(),
        },
        "status": d._ollama_test_status.text(), "status_kind": kind,
    }


def open_dialog(cfg, enabled):
    """The same arguments mainwindow._open_settings passes for the AI page."""
    acfg = dict(cfg)
    acfg.setdefault("preset", A.DEFAULT_AI_PRESET)
    acfg["preset"] = A.normalize_ai_preset(acfg["preset"])
    acfg.setdefault("response_language", A.DEFAULT_AI_RESPONSE_LANGUAGE)
    if not acfg["response_language"]:
        acfg["response_language"] = A.DEFAULT_AI_RESPONSE_LANGUAGE
    return S._SettingsDialog(
        None, font_size=12, ui_font_size=13, max_cursors=4, show_sti=True, show_grid=True,
        show_legend=True, show_stats=True, show_marks=True, show_hover_highlight=True, zoom_unit="us",
        label_width=160, row_height=24, row_gap=4, sti_row_h=24, sti_waveform_h=40, sti_line_style="step",
        timescale_per_px_default=1.0, is_dark=True,
        ai_enabled=enabled, ai_preset=acfg["preset"],
        ai_preset_settings={
            pid: {f: acfg.get(f"{pid}_{f}", "") for f in A.AI_PRESET_FIELDS}
            for pid in [p[0] for p in A.AI_PRESETS] + A.extra_ai_preset_ids_from_settings(acfg)
        },
        ai_extra_presets=A.parse_extra_ai_presets(acfg.get("extra_presets")),
        response_language=acfg["response_language"],
        ai_mcp_log=str(acfg.get("mcp_log", "false")).lower() in ("1", "true", "yes", "on"),
        ai_redact_task_names=str(acfg.get("redact_task_names", "false")).lower() in ("1", "true", "yes", "on"),
        ai_trace_sensitive=str(acfg.get("trace_sensitive", "false")).lower() in ("1", "true", "yes", "on"),
        ai_context_mode=acfg.get("context_mode") or "", initial_page="AI")


def result_patch(d):
    upd = {
        "enabled": str(d.ai_enabled).lower(), "preset": d.ai_preset or A.DEFAULT_AI_PRESET,
        "response_language": d.response_language or A.DEFAULT_AI_RESPONSE_LANGUAGE,
        "mcp_log": str(d.ai_mcp_log).lower(), "redact_task_names": str(d.ai_redact_task_names).lower(),
        "trace_sensitive": str(d.ai_trace_sensitive).lower(), "context_mode": d.ai_context_mode,
        "extra_presets": A.dump_extra_ai_presets(d.ai_extra_presets),
    }
    for pid, vals in d.ai_preset_settings.items():
        for f in A.AI_PRESET_FIELDS:
            upd[f"{pid}_{f}"] = vals.get(f, "")
    return upd


def export_doc(d):
    d._stash_ai_preset_fields()
    extras = [{"id": pid, "label": d._ai_preset_combo.itemText(d._ai_preset_combo.findData(pid))}
              for pid in d._ai_combo_preset_ids() if pid not in A.BUILTIN_AI_PRESET_IDS]
    doc = A.build_ai_settings_json(
        d._ai_active_preset, d._ai_preset_values, extras,
        response_language=d._response_lang_combo.currentText(), enabled=d._ai_enabled_cb.isChecked(),
        redact_task_names=d._ai_redact_cb.isChecked(), trace_sensitive=d._ai_sensitive_cb.isChecked(),
        context_mode=str(d._ai_context_combo.currentData() or ""), mcp_log=d._ai_mcp_log_cb.isChecked())
    return json.dumps(doc, indent=2, ensure_ascii=False)


def run_python():
    from PySide6.QtWidgets import QApplication
    from PySide6 import QtGui
    app = QApplication.instance() or QApplication(sys.argv)
    opened = []
    S.QDesktopServices.openUrl = staticmethod(lambda url: opened.append(url.toString()) or True)
    parse_out = []
    for t in PARSE_SYNTH + [open(f, encoding="utf-8").read() for f in sorted(glob.glob(os.path.join(EXAMPLES, "*.json")))]:
        try:
            parse_out.append({"ok": A.parse_ai_settings_json(t)})
        except ValueError as exc:
            parse_out.append({"error": str(exc)})
    scen_out = []
    for sc in SCENARIOS:
        d = open_dialog(sc["cfg"], sc["enabled"])
        steps = [{"op": "init", "snap": py_snap(d)}]
        for op in sc["ops"]:
            kind, extra = op["op"], None
            if kind == "select":
                d._ai_preset_combo.setCurrentIndex(d._ai_preset_combo.findData(op["id"]))
            elif kind == "url":
                d._ai_url_edit.setText(op["v"])
            elif kind == "model":
                d._ai_model_combo.setEditText(op["v"])
            elif kind == "key":
                d._ai_api_key_edit.setText(op["v"])
            elif kind == "auth":
                d._ai_auth_combo.setCurrentIndex(d._ai_auth_combo.findData(op["v"]))
            elif kind == "insecure":
                d._ai_insecure_tls_cb.setChecked(op["v"])
            elif kind == "language":
                d._response_lang_combo.setCurrentIndex(d._response_lang_combo.findText(op["v"]))
            elif kind == "context":
                d._ai_context_combo.setCurrentIndex(d._ai_context_combo.findData(op["v"]))
            elif kind == "flags":
                for key, cb in (("enabled", d._ai_enabled_cb), ("redact", d._ai_redact_cb),
                                ("sensitive", d._ai_sensitive_cb), ("mcp_log", d._ai_mcp_log_cb)):
                    if key in op:
                        cb.setChecked(op[key])
            elif kind == "import":
                try:
                    patch = A.parse_ai_settings_json(op["text"])
                    d._set_ai_status(d.apply_ai_settings_patch(patch), "ok")
                except (OSError, ValueError) as exc:
                    d._set_ai_status(f"Cannot import x.json: {exc}", "error")
            elif kind == "export":
                extra = export_doc(d)
            elif kind == "result":
                extra = result_patch(d)
            elif kind == "signin":
                n = len(opened)
                d._ai_open_signin()
                extra = opened[n] if len(opened) > n else None
            elif kind == "logout":
                d._ai_logout()
            elif kind == "clear_override":
                d._ai_clear_override()
            elif kind == "target":
                extra = list(d._ai_test_target())
            elif kind == "models":
                d._on_ai_models_ok(op["v"])
                app.processEvents()
                d._ai_model_combo.hidePopup()
            elif kind == "reset":
                d._reset_to_defaults()
            steps.append({"op": op, "snap": py_snap(d), "extra": extra})
        scen_out.append({"name": sc["name"], "steps": steps})
        d.deleteLater()
    return {"parse": parse_out, "scenarios": scen_out}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--rs", default=os.path.join(HERE, "..", "target", "release", "btf-ai-settings-dump"))
    args = ap.parse_args()
    py = run_python()
    with tempfile.TemporaryDirectory() as td:
        rin, rout = os.path.join(td, "in.json"), os.path.join(td, "out.json")
        texts = PARSE_SYNTH + [open(f, encoding="utf-8").read() for f in sorted(glob.glob(os.path.join(EXAMPLES, "*.json")))]
        json.dump({"parse": texts, "scenarios": SCENARIOS}, open(rin, "w", encoding="utf-8"), ensure_ascii=False)
        subprocess.run([args.rs, rin, rout], check=True, env=dict(os.environ))
        rs = json.load(open(rout, encoding="utf-8"))
    bad = 0
    for i, (a, b) in enumerate(zip(py["parse"], rs["parse"])):
        # serde_json and Python's json word syntax errors differently.
        if "error" in a and "error" in b and a["error"].startswith("Not valid JSON") and b["error"].startswith("Not valid JSON"):
            continue
        if a != b:
            bad += 1
            print(f"FAIL parse {i}: py={json.dumps(a, ensure_ascii=False)[:300]}\n           rs={json.dumps(b, ensure_ascii=False)[:300]}")
    print(f"parse: {len(py['parse']) - bad}/{len(py['parse'])} OK")
    sbad = 0
    nsteps = 0
    for a, b in zip(py["scenarios"], rs["scenarios"]):
        for j, (x, y) in enumerate(zip(a["steps"], b["steps"])):
            nsteps += 1
            probs = []
            for k in x["snap"]:
                if x["snap"][k] != y["snap"].get(k):
                    probs.append(f"{k}: py={json.dumps(x['snap'][k], ensure_ascii=False)[:300]} rs={json.dumps(y['snap'].get(k), ensure_ascii=False)[:300]}")
            if x.get("extra") != y.get("extra"):
                probs.append(f"extra: py={json.dumps(x.get('extra'), ensure_ascii=False)[:600]}\n        rs={json.dumps(y.get('extra'), ensure_ascii=False)[:600]}")
            if x["op"] != "init" and x["op"].get("op") == "import" and "Not valid JSON" in x["snap"]["status"]:
                probs = [p for p in probs if not p.startswith("status:")]
            if probs:
                sbad += 1
                print(f"FAIL {a['name']} step {j} {json.dumps(x['op'], ensure_ascii=False)[:80]}")
                for p in probs:
                    print("   ", p)
    print(f"page steps: {nsteps - sbad}/{nsteps} OK")
    sys.exit(1 if (bad or sbad) else 0)


if __name__ == "__main__":
    main()
