//! Settings → AI page parity driver (see tools/ai_settings_parity.py).
//! Input: {"parse": [text…], "scenarios": [{cfg, enabled, ops: [{op, …}]}]}.
use btf_core::ai::pyjson::{self, Opts};
use btf_core::ai::settings::AiSettingsMap;
use btf_core::ai::settings_page::{parse_settings_json, AiSettingsPage, StatusKind};
use serde_json::{json, Value};

fn snap(p: &AiSettingsPage) -> Value {
    let a = p.auth_ui();
    json!({
        "active": p.active, "url": p.url, "model": p.model, "api_key": p.api_key, "auth_mode": p.auth_mode,
        "insecure": p.insecure_tls, "language": p.response_language, "languages": p.languages,
        "context_mode": p.context_mode, "enabled": p.enabled, "redact": p.redact, "sensitive": p.sensitive,
        "mcp_log": p.mcp_log,
        "catalog": p.catalog.iter().map(|r| json!([r.0, r.1])).collect::<Vec<_>>(),
        "models": p.model_items,
        "placeholders": [p.placeholders().0, p.placeholders().1],
        "auth": {"show_cred": a.show_cred, "cred_label": a.cred_label, "signin_visible": a.signin_visible,
                 "signin_label": a.signin_label, "logout_visible": a.logout_visible, "env_btn_visible": a.env_btn_visible,
                 "status": a.status, "key_placeholder": a.key_placeholder, "hint": a.hint},
        "status": p.status,
        "status_kind": match p.status_kind { StatusKind::Info => "info", StatusKind::Ok => "ok", StatusKind::Error => "error" },
    })
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--test-conn") {
        // --test-conn BASE_URL MODEL PRESET: Settings → AI → Test connection.
        let log = std::cell::RefCell::new(vec![]);
        let r = btf_core::ai::client::test_connection(&args[2], &args[3], "", &args[4], "", true, false, &|m| log.borrow_mut().push(m));
        let out = match r {
            Ok(s) => json!({"ok": s, "progress": log.into_inner()}),
            Err(e) => json!({"error": e, "progress": log.into_inner()}),
        };
        println!("{}", pyjson::dumps(&out, Opts::COMPACT_UTF8));
        return;
    }
    let input: Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let mut parse_out = vec![];
    for t in input["parse"].as_array().cloned().unwrap_or_default() {
        parse_out.push(match parse_settings_json(t.as_str().unwrap_or("")) {
            Ok(p) => json!({"ok": p}),
            Err(e) => json!({"error": e}),
        });
    }
    let mut scen_out = vec![];
    for sc in input["scenarios"].as_array().cloned().unwrap_or_default() {
        let mut cfg = AiSettingsMap::new();
        for (k, v) in sc["cfg"].as_object().cloned().unwrap_or_default() {
            cfg.insert(k, v.as_str().unwrap_or("").to_string());
        }
        let mut p = AiSettingsPage::from_cfg(&cfg, sc["enabled"].as_bool().unwrap_or(true));
        let mut steps = vec![json!({"op": "init", "snap": snap(&p)})];
        for op in sc["ops"].as_array().cloned().unwrap_or_default() {
            let mut extra = Value::Null;
            match s(&op, "op").as_str() {
                "select" => p.select_preset(&s(&op, "id")),
                "url" => p.url = s(&op, "v"),
                "model" => p.model = s(&op, "v"),
                "key" => p.api_key = s(&op, "v"),
                "auth" => p.auth_mode = s(&op, "v"),
                "insecure" => p.insecure_tls = op["v"].as_bool().unwrap_or(false),
                "language" => p.response_language = s(&op, "v"),
                "context" => p.context_mode = s(&op, "v"),
                "flags" => {
                    p.enabled = op["enabled"].as_bool().unwrap_or(p.enabled);
                    p.redact = op["redact"].as_bool().unwrap_or(p.redact);
                    p.sensitive = op["sensitive"].as_bool().unwrap_or(p.sensitive);
                    p.mcp_log = op["mcp_log"].as_bool().unwrap_or(p.mcp_log);
                }
                "import" => match parse_settings_json(&s(&op, "text")) {
                    Ok(patch) => {
                        let msg = p.apply_patch(&patch);
                        p.set_status(msg, StatusKind::Ok);
                    }
                    Err(e) => p.set_status(format!("Cannot import x.json: {e}"), StatusKind::Error),
                },
                "export" => extra = json!(pyjson::dumps(&p.export_json(), Opts::INDENT2_UTF8)),
                "result" => extra = json!(p.to_patch()),
                "signin" => extra = json!(p.signin()),
                "logout" => p.logout(),
                "clear_override" => p.clear_override(),
                "target" => {
                    let t = p.test_target();
                    extra = json!([t.0, t.1, t.2, t.3, t.4]);
                }
                "models" => p.models_listed(
                    op["v"].as_array().cloned().unwrap_or_default().iter().map(|x| x.as_str().unwrap_or("").to_string()).collect(),
                ),
                "reset" => p.reset(),
                other => panic!("unknown op {other}"),
            }
            steps.push(json!({"op": op, "snap": snap(&p), "extra": extra}));
        }
        scen_out.push(json!({"name": sc["name"], "steps": steps}));
    }
    let out = json!({"parse": parse_out, "scenarios": scen_out});
    std::fs::write(&args[2], pyjson::dumps(&out, Opts::INDENT2_UTF8)).unwrap();
}
