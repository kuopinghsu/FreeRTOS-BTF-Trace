//! "Redact task names" for a whole conversation (`ai_case.py`): every message
//! to a cloud service names the tasks `Task-1`, `Task-2`, …, and what comes back
//! gets the real names again before a tool runs or the screen shows it.
use super::pyjson;
use super::prompt_text;
use super::task_alias::{TaskAliases, TaskNameSwap};
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// Task name → alias, the same for the whole conversation.
pub type Aliases = IndexMap<String, String>;

static ALIAS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)Task-(\d+)(\[\d+\])?").unwrap());
static DIGIT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\A\d").unwrap());

/// `anonymize_chat_messages`: copies of chat *messages* with aliases for the
/// task names, also in tool calls and tool results. Aliases stay as they are,
/// so messages may go through it again.
pub fn anonymize_chat_messages(messages: &[Value], task_names: &[String], aliases: &mut Aliases) -> Vec<Value> {
    let text = TaskNameSwap::for_chat(task_names, false);
    let question = TaskNameSwap::for_chat(task_names, true);
    let data = TaskNameSwap::for_tool_data(task_names);
    let aliases = &mut TaskAliases::new(aliases, &text);
    let swap_json = |raw: &Value, aliases: &mut TaskAliases| -> Value {
        let Value::String(s) = raw else { return swap_data(raw, &text, &data, aliases) };
        match serde_json::from_str::<Value>(s) {
            Ok(v) if v.is_object() || v.is_array() => json!(pyjson::compact(&swap_data(&v, &text, &data, aliases))),
            _ => json!(data.swap_with(s, aliases)),
        }
    };
    let mut out = Vec::with_capacity(messages.len());
    for msg in messages {
        let mut msg = msg.clone();
        let role = super::get_str(&msg, "role");
        if let Some(m) = msg.as_object_mut().filter(|_| role != "system") {
            let content = m.get("content").cloned().unwrap_or(Value::Null);
            if role == "tool" {
                m.insert("content".into(), swap_json(&content, aliases));
            } else if let Value::String(s) = &content {
                let s = if role == "user" { swap_user(s, &text, &question, aliases) } else { data.swap_with(s, aliases) };
                m.insert("content".into(), json!(s));
            }
            for call in m.get_mut("tool_calls").and_then(Value::as_array_mut).into_iter().flatten() {
                if let Some(args) = call.get_mut("function").and_then(|f| f.get_mut("arguments")) {
                    *args = swap_json(args, aliases);
                }
            }
        }
        out.push(msg);
    }
    out
}

/// The question may be older than the redaction, so it can still name a task
/// without its id. The findings in front of it write the ids.
fn swap_user(s: &str, text: &TaskNameSwap, question: &TaskNameSwap, aliases: &mut TaskAliases) -> String {
    const MARK: &str = "### User Question\n";
    let reminder = prompt_text("language_reminder_marker");
    // Messages of the viewer itself.
    if [reminder, prompt_text("tool_round_limit"), prompt_text("empty_reply_nudge")].iter().any(|o| s.trim_start().starts_with(o)) {
        return text.swap_with(s, aliases);
    }
    let (head, asked) = s.split_at(s.find(MARK).map_or(0, |i| i + MARK.len()));
    let (asked, end) = asked.split_at(asked.rfind(&format!("\n\n{reminder}")).unwrap_or(asked.len()));
    let head = text.swap_with(head, aliases);
    head + &question.swap_with(asked, aliases) + end
}

fn swap_data(v: &Value, text: &TaskNameSwap, data: &TaskNameSwap, aliases: &mut TaskAliases) -> Value {
    match v {
        Value::String(s) => json!(data.swap_with(s, aliases)),
        Value::Array(a) => a.iter().map(|x| swap_data(x, text, data, aliases)).collect(),
        Value::Object(m) => {
            let mut out = Map::new();
            for (k, x) in m {
                let k = text.swap_with(k, aliases);
                let x = swap_data(x, text, data, aliases);
                out.insert(k, x);
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// `restore_task_names` of a text: the real names in place of the aliases. A
/// task that is really called `Task-1[5]` stays.
pub fn restore_text(text: &str, aliases: &Aliases, task_names: &[String]) -> String {
    if aliases.is_empty() {
        return text.to_string();
    }
    let real: HashMap<&str, &str> = aliases.iter().map(|(name, alias)| (alias.as_str(), name.as_str())).collect();
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for m in ALIAS_RE.captures_iter(text) {
        let (all, number) = (m.get(0).unwrap(), m.get(1).unwrap());
        if text[..all.start()].ends_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')) {
            continue;
        }
        // `Task-1[2]3` is the alias with something after it.
        let end = if DIGIT_RE.is_match(&text[all.end()..]) { number.end() } else { all.end() };
        if end > number.end() && task_names.iter().any(|n| n == all.as_str()) {
            continue;
        }
        let Some(name) = real.get(format!("Task-{}", number.as_str()).as_str()) else { continue };
        out.push_str(&text[done..all.start()]);
        out.push_str(name);
        done = end;
    }
    out.push_str(&text[done..]);
    out
}

/// `restore_task_names`: the same for the arguments of a tool call.
pub fn restore_task_names(value: &Value, aliases: &Aliases, task_names: &[String]) -> Value {
    match value {
        Value::String(s) => json!(restore_text(s, aliases, task_names)),
        Value::Array(a) => a.iter().map(|v| restore_task_names(v, aliases, task_names)).collect(),
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, v)| (restore_text(k, aliases, task_names), restore_task_names(v, aliases, task_names)))
                .collect(),
        ),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|n| n.to_string()).collect()
    }

    /// The results are those of Python's functions.
    #[test]
    fn older_messages_lose_names_without_an_id() {
        let tasks = names(&["Motor[7]", "High[3]", "感測[9]", "Task-2[5]"]);
        let messages = [
            json!({"role": "user", "content": "High load of High[3]\n### User Question\nWhy is High slower than Task-1 and Motor?\n\nREPLY LANGUAGE (mandatory): Motor"}),
            json!({"role": "assistant", "content": "Motor waits for 感測. Priority High. Task-1 ok"}),
            json!({"role": "user", "content": "REPLY LANGUAGE (mandatory): Motor"}),
            json!({"role": "user", "content": "Why Motor?"}),
        ];
        let mut a = Aliases::from([("Pump[8]".to_string(), "Task-1".to_string())]);
        let sent = anonymize_chat_messages(&messages, &tasks, &mut a);
        let texts: Vec<&str> = sent.iter().map(|m| m["content"].as_str().unwrap()).collect();
        assert_eq!(texts, [
            "High load of Task-3\n### User Question\nWhy is Task-3 slower than Task-1 and Task-4?\n\nREPLY LANGUAGE (mandatory): Motor",
            "Task-4 waits for Task-5. Priority High. Task-1 ok",
            "REPLY LANGUAGE (mandatory): Motor",
            "Why Task-4?",
        ]);
        assert_eq!(anonymize_chat_messages(&sent, &tasks, &mut a), sent);
    }

    /// The results are those of Python's functions.
    #[test]
    fn redaction_covers_tool_calls_and_results() {
        let tasks = names(&["Motor[7]", "High[3]", "_pump[4]", "感測[5]", "Net/Rx[6]", "idle0"]);
        let result = json!({
            "ok": true,
            "message": "3 slices for Motor[7]\nMotor woke _pump[4]",
            "data": {
                "task_key": "\u{0}7\u{0}Motor", "confidence": "High", "idle": "idle0",
                "tasks": {"感測[5]": 1, "Net/Rx[6]": 2, "High[3]": 3},
                "mermaid": "A[\"Focus Motor7\"]\nB[\"Motor'7'\"]",
            },
        });
        let messages = vec![
            json!({"role": "system", "content": "Name tasks like Motor[7]."}),
            json!({"role": "user", "content": "Why Task-1?"}),
            json!({"role": "assistant", "content": "", "tool_calls": [{
                "id": "c1", "type": "function", "extra": 1,
                "function": {"name": "investigate", "arguments": "{\"task\":\"Task-1\"}"}}]}),
            json!({"role": "tool", "tool_call_id": "c1", "name": "investigate", "content": pyjson::compact(&result)}),
            json!({"role": "assistant", "content": "Motor[7] is late."}),
        ];
        let mut a = Aliases::from([("Motor[7]".to_string(), "Task-1".to_string())]);
        let sent = anonymize_chat_messages(&messages, &tasks, &mut a);
        assert_eq!(sent[..3], messages[..3]);
        assert_eq!(sent[4]["content"], "Task-1 is late.");
        let text = sent[3]["content"].as_str().unwrap();
        for name in ["Motor", "pump", "感測", "Net", "Rx", "High["] {
            assert!(!text.contains(name), "{name}: {text}");
        }
        let data = serde_json::from_str::<Value>(text).unwrap();
        assert_eq!(data["data"]["confidence"], "High");
        assert_eq!(data["data"]["idle"], "idle0");
        assert_eq!(data["data"]["mermaid"], "A[\"Focus Task-1\"]\nB[\"Task-1\"]");
        // A second pass changes nothing.
        let mut again = a.clone();
        assert_eq!(anonymize_chat_messages(&sent, &tasks, &mut again), sent);
        assert_eq!(again, a);
        // The model asks with the aliases it was given.
        let args = json!({"task": a["_pump[4]"], "change": "pin Task-1 to core 0", "tasks": [{"task": "task-1"}], "limit": 3,
            "note": "Task-99, Task-1[8], My-Task-1, Task-1[2]5"});
        assert_eq!(
            restore_task_names(&args, &a, &names(&["Task-1[8]"])),
            json!({"task": "_pump[4]", "change": "pin Motor[7] to core 0", "tasks": [{"task": "Motor[7]"}], "limit": 3,
                "note": "Task-99, Task-1[8], My-Task-1, Motor[7][2]5"})
        );
        assert_eq!(restore_task_names(&args, &Aliases::new(), &[]), args);
    }
}
