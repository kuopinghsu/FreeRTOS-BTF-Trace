//! The saved AI investigation (`ai_case.py` `dump_investigation_session` /
//! `parse_investigation_session`), carried by `.btfw` workspaces.
use super::evidence;
use super::session::Session;
use super::truthy;
use super::ui_model::{Entry, ToolCard};
use serde_json::{json, Map, Value};

const MAX_MESSAGES: usize = 40;
const MAX_CHARS: usize = 80_000;
const MAX_MESSAGE_CHARS: usize = 8_000;

fn clip(s: &str) -> String {
    s.chars().take(MAX_MESSAGE_CHARS).collect()
}

fn is_role(r: &str) -> bool {
    matches!(r, "user" | "assistant" | "evidence")
}

/// `_dump_session_tools`: name, status and brief result only.
fn tools_json(tools: &[ToolCard]) -> Vec<Value> {
    tools
        .iter()
        .filter(|t| !t.name.is_empty())
        .map(|t| json!({"name": t.name, "status": t.status, "result": t.result}))
        .collect()
}

/// A parsed session: payload, plan and the chat entries.
#[derive(Default, Debug, PartialEq)]
pub struct Parsed {
    pub payload: Option<Value>,
    pub plan: Option<Value>,
    pub entries: Vec<Entry>,
}

impl Parsed {
    /// `investigation_session_has_chat`
    pub fn has_chat(&self) -> bool {
        self.entries.iter().any(|e| e.role != "evidence" && !crate::compare::pyfmt::strip(&e.text).is_empty())
    }
}

/// `dump_investigation_session` (as a value; key order as in Python).
pub fn dump(payload: Option<&Value>, plan: Option<&Value>, entries: &[Entry]) -> Value {
    let mut msgs = Vec::new();
    let mut total = 0;
    for e in &entries[entries.len().saturating_sub(MAX_MESSAGES)..] {
        if !is_role(&e.role) {
            continue;
        }
        let n = e.text.chars().count();
        if total + n > MAX_CHARS {
            break;
        }
        total += n;
        let mut m = Map::new();
        m.insert("role".into(), json!(e.role));
        m.insert("content".into(), json!(clip(&e.text)));
        let tools = tools_json(&e.tools);
        if !tools.is_empty() {
            m.insert("tools".into(), Value::Array(tools));
        }
        if e.turn_complete {
            m.insert("turn_complete".into(), json!(true));
            m.insert("analysis_elapsed_s".into(), json!(e.analysis_elapsed_s));
        }
        msgs.push(Value::Object(m));
    }
    let dict = |v: Option<&Value>| v.filter(|v| v.is_object()).cloned().unwrap_or(Value::Null);
    json!({"v": 1, "payload": dict(payload), "plan": dict(plan), "messages": msgs})
}

/// `parse_investigation_session`: malformed parts are dropped.
pub fn parse(data: &Value) -> Parsed {
    let owned;
    let data = match data {
        Value::String(s) => {
            owned = serde_json::from_str(s).unwrap_or(Value::Null);
            &owned
        }
        v => v,
    };
    let dict = |k: &str| data.get(k).filter(|v| v.is_object()).cloned();
    let s = |v: &Value, k: &str| super::get_str(v, k);
    let entries = data
        .get("messages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_MESSAGES)
        .filter(|m| is_role(&s(m, "role")))
        .map(|m| Entry {
            role: s(m, "role"),
            text: clip(&s(m, "content")),
            tools: m
                .get("tools")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|t| t.get("name").is_some_and(truthy))
                .map(|t| ToolCard {
                    name: s(t, "name"),
                    status: s(t, "status"),
                    result: t.get("result").and_then(Value::as_str).unwrap_or("").to_string(),
                    ..Default::default()
                })
                .collect(),
            turn_complete: m.get("turn_complete").is_some_and(truthy),
            analysis_elapsed_s: m.get("analysis_elapsed_s").and_then(Value::as_f64).unwrap_or(0.0),
            ..Default::default()
        })
        .collect();
    Parsed { payload: dict("payload"), plan: dict("plan"), entries }
}

impl Session {
    /// `_investigation_session_blob`: `anonymize` leaves out what came from
    /// saved knowledge and writes the evidence again, in `lang`.
    pub fn blob(&self, anonymize: bool, lang: &str) -> Value {
        let plan = self.investigation_plan.as_ref();
        let less = self.evidence.payload.as_ref().filter(|_| anonymize).and_then(evidence::knowledge::without_saved);
        let Some(payload) = less else { return dump(self.evidence.payload.as_ref(), plan, &self.entries) };
        let text = evidence::format_evidence_panel_markdown(&payload, &evidence::sync_language(lang));
        let mut entries = self.entries.clone();
        entries.iter_mut().filter(|e| e.role == "evidence").for_each(|e| e.text = text.clone());
        dump(Some(&payload), plan, &entries)
    }

    /// `workspace_ai_case`: `None` until there is a chat.
    pub fn workspace_ai_case(&self, anonymize: bool, lang: &str) -> Option<Value> {
        let v = self.blob(anonymize, lang);
        parse(&v).has_chat().then_some(v)
    }

    /// `restore_workspace_ai_case`: replaces the chat shown in the panel.
    pub fn restore_workspace_ai_case(&mut self, data: &Value) -> bool {
        let p = parse(data);
        if !p.has_chat() {
            return false;
        }
        if p.payload.as_ref().is_some_and(truthy) {
            self.evidence.payload = p.payload;
        }
        if p.plan.as_ref().is_some_and(truthy) {
            self.investigation_plan = p.plan;
        }
        self.entries = p.entries.into_iter().filter(|e| !e.text.is_empty() || !e.tools.is_empty()).collect();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_the_tool_fold() {
        let mut s = Session::default();
        assert_eq!(s.workspace_ai_case(false, ""), None);
        s.entries = vec![
            Entry { turn_complete: true, analysis_elapsed_s: 2.5, ..Entry::new("user", "why?") },
            Entry {
                tools: vec![ToolCard { name: "query_raw_metric".into(), status: "ok".into(), result: "3".into(), id: "x".into(), ..Default::default() }],
                ..Entry::new("assistant", "because")
            },
            Entry::new("system", "dropped"),
        ];
        let v = s.workspace_ai_case(false, "").unwrap();
        assert_eq!(v["messages"].as_array().unwrap().len(), 2);
        assert_eq!(v["messages"][0]["analysis_elapsed_s"], 2.5);
        assert_eq!(v["messages"][1]["tools"], json!([{"name": "query_raw_metric", "status": "ok", "result": "3"}]));
        let mut t = Session::default();
        assert!(t.restore_workspace_ai_case(&v));
        assert_eq!(t.workspace_ai_case(false, ""), Some(v));
        assert!(!t.restore_workspace_ai_case(&json!({"messages": [{"role": "evidence", "content": "x"}]})));
        assert_eq!(t.entries.len(), 2);
    }

    #[test]
    fn an_anonymized_workspace_leaves_saved_knowledge_out() {
        let saved = evidence::knowledge::parse(r#"[{"task": "Med[151]", "issue": "Audio stall on Old[9]"}]"#);
        let finding = json!({"title": "Highest CPU consumers", "task": "Med[151]", "evidence": [{"label": "peak", "time": 3200000}]});
        let mut s = Session::default();
        s.evidence.update_from_tool_result("investigate", &json!({"ok": true, "data": {"finding": finding}}), &[], &saved, 1, "English");
        // The next step names no finding; the match must stay.
        s.evidence.update_from_tool_result("challenge_conclusion", &json!({"ok": true, "data": {"verdict": "holds"}}), &[], &saved, 1, "English");
        let md = s.evidence.evidence_md.clone().unwrap();
        assert!(md.contains("This resembles the Audio stall on Old[9] issue"), "{md}");
        s.entries = vec![Entry::new("user", "why?"), Entry::new("evidence", &md)];
        assert!(s.workspace_ai_case(false, "").unwrap().to_string().contains("Old[9]"));
        let shared = s.workspace_ai_case(true, "English").unwrap().to_string();
        assert!(!shared.contains("Old[9]") && shared.contains("jump:3200000"), "{shared}");
        assert_eq!(s.entries[1].text, md, "the chat on screen is unchanged");
    }

    #[test]
    fn limits() {
        let long = Entry::new("user", &"é".repeat(9000));
        let v = dump(None, None, &vec![long; 60]);
        // 80 000 characters hold eight 9 000-character turns; each is cut to 8 000.
        assert_eq!(v["messages"].as_array().unwrap().len(), 8);
        assert_eq!(v["messages"][0]["content"].as_str().unwrap().chars().count(), 8000);
    }
}
