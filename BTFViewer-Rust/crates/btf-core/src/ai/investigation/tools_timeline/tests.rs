//! Engine checks on hand-made rows: the branches `_ai_dispatch_one` never
//! reaches with a real trace (events without a time, `gap` / `metric` /
//! `note` fallbacks, dict medium tasks, episodes without a duration,
//! non-number metric fields). Every expected text is what the Python
//! function returns for the same input, through `json.dumps(...,
//! ensure_ascii=False)`.
use super::*;
use crate::ai::pyjson::{dumps, Opts};

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn rows(text: &str) -> Vec<Value> {
    parse(text).as_array().unwrap().clone()
}

fn text(m: Map<String, Value>) -> String {
    dumps(&Value::Object(m), Opts::DEFAULT_UTF8)
}

#[test]
fn events_from_odd_metric_payloads() {
    let cases: [(&str, &str, &str); 8] = [
        ("blocking", r##"{"ok": true, "data": {"gaps": [{"start": 0, "time": 5, "gap": 3}, {"start": 7, "duration": null, "gap": 3}, {"time": null}, {"start": 2, "gap": "x"}]}}"##, r##"[{"time": 0, "kind": "blocking", "detail": "3", "task": "T", "start": 0, "stop": 3.0, "duration": 3}, {"time": 7, "kind": "blocking", "detail": "block", "task": "T", "start": 7, "stop": null, "duration": null}, {"time": 2, "kind": "blocking", "detail": "x", "task": "T", "start": 2, "stop": null, "duration": "x"}]"##),
        ("priority_inheritance", r##"{"ok": true, "data": {"episodes": [{"start": null}, {"start": 1, "duration": 4, "inversion_suspect": 0}, {"start": 2, "stop": 9, "duration": 1, "base_pri": 1, "peak_pri": 2.5, "inversion_suspect": "y"}, {"start": "a", "duration": 2}]}}"##, r##"[{"time": 1, "kind": "priority", "detail": "PI base=None peak=None", "task": "T", "start": 1, "stop": 5.0, "duration": 4}, {"time": 2, "kind": "priority", "detail": "PI base=1 peak=2.5 inversion_suspect", "task": "T", "start": 2, "stop": 9, "duration": 1}, {"time": "a", "kind": "priority", "detail": "PI base=None peak=None", "task": "T", "start": "a", "stop": null, "duration": 2}]"##),
        ("execution", r##"{"ok": true, "data": {"slices": [{"start": 1, "duration": 4, "core": null}, {"start": 2, "stop": 0, "core": 0}, {"stop": 3}]}}"##, r##"[{"time": 1, "kind": "execution", "detail": "dur=4 core=None", "task": "T", "core": "", "start": 1, "stop": 5.0, "duration": 4}, {"time": 2, "kind": "execution", "detail": "dur=None core=0", "task": "T", "core": "", "start": 2, "stop": 0, "duration": null}]"##),
        ("migrations", r##"{"ok": true, "data": {"events": [], "migrations": [{"time": 1, "from": "A", "to": null}, {"time": null}, {"time": 0, "to": "B"}]}}"##, r##"[{"time": 1, "kind": "migration", "detail": "A→None", "task": "T", "core": ""}, {"time": 0, "kind": "migration", "detail": "None→B", "task": "T", "core": "B"}]"##),
        ("migrations", r##"{"ok": true, "data": {"events": [{"time": 4, "from": "Core_0", "to": "Core_1"}], "migrations": [{"time": 1}]}}"##, r##"[{"time": 4, "kind": "migration", "detail": "Core_0→Core_1", "task": "T", "core": "Core_1"}]"##),
        ("sync", r##"{"ok": true, "data": {"events": [{"time": 1, "event": " e", "target": "t", "note": ""}, {"time": 2, "core": 0}, {}]}}"##, r##"[{"time": 1, "kind": "sync", "detail": "e t", "task": "T", "core": ""}, {"time": 2, "kind": "sync", "detail": "None None None", "task": "T", "core": ""}]"##),
        ("sync", r##"{"ok": true, "data": []}"##, r##"[]"##),
        ("bogus", r##"{"data": {"events": [{"time": 1}]}}"##, r##"[]"##),
    ];
    for (metric, payload, want) in cases {
        let got = events_from_metric_payload(&parse(payload), metric, "T");
        assert_eq!(dumps(&Value::Array(got), Opts::DEFAULT_UTF8), want, "{metric} {payload}");
    }
    assert!(events_from_metric_payload(&json!("s"), "sync", "T").is_empty());
}

const ODD_EVENTS: &str = r##"["not a dict", {"time": "12.5", "metric": "m1", "note": "n1", "gap": 4}, {"time": null, "kind": "x"}, {"time": "abc"}, {"time": 3, "event": "e1", "duration": null, "gap": 9, "core": 0}, {"time": 7, "kind": "k", "detail": "d", "task": "T2", "start": null, "stop": 9, "duration": "x"}, {"time": 5, "duration": "abc"}, {"time": true, "core": "C1", "kind": "migration"}]"##;

#[test]
fn correlation_timeline_reads_odd_events() {
    let events = rows(ODD_EVENTS);
    assert_eq!(text(build_correlation_timeline(&events, "", &json!(6), 10.0)), r##"{"ok": true, "message": "5 correlated event(s) for scope", "task": "", "around_time": 6, "window": 10.0, "events": [{"time": 1.0, "kind": "migration", "detail": "", "task": "", "core": "C1", "start": 1.0, "stop": null, "duration": null}, {"time": 3.0, "kind": "event", "detail": "e1", "task": "", "core": "", "start": 3.0, "stop": null, "duration": null}, {"time": 5.0, "kind": "event", "detail": "", "task": "", "core": "", "start": 5.0, "stop": null, "duration": "abc"}, {"time": 7.0, "kind": "k", "detail": "d", "task": "T2", "core": "", "start": null, "stop": 9, "duration": "x"}, {"time": 12.5, "kind": "m1", "detail": "n1", "task": "", "core": "", "start": 12.5, "stop": 16.5, "duration": 4}], "correlation": 0.76, "kinds": ["event", "k", "m1", "migration"], "truncated": false, "suggested_tools": [{"name": "set_cursors", "arguments": {"timestamps": [1.0, 12.5]}, "reason": "Bracket correlated window"}, {"name": "zoom_to_range", "arguments": {"start_time": 0.0, "end_time": 13.5}, "reason": "Focus correlated range"}]}"##);
    assert_eq!(text(build_correlation_timeline(&events, "T", &json!(null), 10.0)), r##"{"ok": true, "message": "5 correlated event(s) for T", "task": "T", "around_time": null, "window": 10.0, "events": [{"time": 1.0, "kind": "migration", "detail": "", "task": "T", "core": "C1", "start": 1.0, "stop": null, "duration": null}, {"time": 3.0, "kind": "event", "detail": "e1", "task": "T", "core": "", "start": 3.0, "stop": null, "duration": null}, {"time": 5.0, "kind": "event", "detail": "", "task": "T", "core": "", "start": 5.0, "stop": null, "duration": "abc"}, {"time": 7.0, "kind": "k", "detail": "d", "task": "T2", "core": "", "start": null, "stop": 9, "duration": "x"}, {"time": 12.5, "kind": "m1", "detail": "n1", "task": "T", "core": "", "start": 12.5, "stop": 16.5, "duration": 4}], "correlation": 0.76, "kinds": ["event", "k", "m1", "migration"], "truncated": false, "suggested_tools": [{"name": "set_cursors", "arguments": {"timestamps": [1.0, 12.5]}, "reason": "Bracket correlated window"}, {"name": "zoom_to_range", "arguments": {"start_time": 0.0, "end_time": 13.5}, "reason": "Focus correlated range"}, {"name": "highlight_task", "arguments": {"task_name_or_id": "T"}, "reason": "Highlight focus task"}]}"##);
    assert_eq!(text(build_correlation_timeline(&events, "T", &json!(6.5), 1.5)), r##"{"ok": true, "message": "2 correlated event(s) for T", "task": "T", "around_time": 6.5, "window": 1.5, "events": [{"time": 5.0, "kind": "event", "detail": "", "task": "T", "core": "", "start": 5.0, "stop": null, "duration": "abc"}, {"time": 7.0, "kind": "k", "detail": "d", "task": "T2", "core": "", "start": null, "stop": 9, "duration": "x"}], "correlation": 0.49, "kinds": ["event", "k"], "truncated": false, "suggested_tools": [{"name": "set_cursors", "arguments": {"timestamps": [5.0, 7.0]}, "reason": "Bracket correlated window"}, {"name": "zoom_to_range", "arguments": {"start_time": 4.0, "end_time": 8.0}, "reason": "Focus correlated range"}, {"name": "highlight_task", "arguments": {"task_name_or_id": "T"}, "reason": "Highlight focus task"}]}"##);
    assert_eq!(text(build_correlation_timeline(&events, "T", &json!(6), 0.0)), r##"{"ok": true, "message": "5 correlated event(s) for T", "task": "T", "around_time": 6, "window": 0.0, "events": [{"time": 1.0, "kind": "migration", "detail": "", "task": "T", "core": "C1", "start": 1.0, "stop": null, "duration": null}, {"time": 3.0, "kind": "event", "detail": "e1", "task": "T", "core": "", "start": 3.0, "stop": null, "duration": null}, {"time": 5.0, "kind": "event", "detail": "", "task": "T", "core": "", "start": 5.0, "stop": null, "duration": "abc"}, {"time": 7.0, "kind": "k", "detail": "d", "task": "T2", "core": "", "start": null, "stop": 9, "duration": "x"}, {"time": 12.5, "kind": "m1", "detail": "n1", "task": "T", "core": "", "start": 12.5, "stop": 16.5, "duration": 4}], "correlation": 0.76, "kinds": ["event", "k", "m1", "migration"], "truncated": false, "suggested_tools": [{"name": "set_cursors", "arguments": {"timestamps": [1.0, 12.5]}, "reason": "Bracket correlated window"}, {"name": "zoom_to_range", "arguments": {"start_time": 0.0, "end_time": 13.5}, "reason": "Focus correlated range"}, {"name": "highlight_task", "arguments": {"task_name_or_id": "T"}, "reason": "Highlight focus task"}]}"##);
    assert_eq!(text(build_correlation_timeline(&events, "T", &json!(-3), 2.0)), r##"{"ok": true, "message": "0 correlated event(s) for T", "task": "T", "around_time": -3, "window": 2.0, "events": [], "correlation": 0.0, "kinds": [], "truncated": false, "suggested_tools": []}"##);
    let same_time = rows(r##"[{"time": 4, "kind": "a"}, {"time": 4.0, "kind": "b"}]"##);
    assert_eq!(text(build_correlation_timeline(&same_time, "T", &json!(4), 0.0)), r##"{"ok": true, "message": "2 correlated event(s) for T", "task": "T", "around_time": 4, "window": 0.0, "events": [{"time": 4.0, "kind": "a", "detail": "", "task": "T", "core": "", "start": 4.0, "stop": null, "duration": null}, {"time": 4.0, "kind": "b", "detail": "", "task": "T", "core": "", "start": 4.0, "stop": null, "duration": null}], "correlation": 0.49, "kinds": ["a", "b"], "truncated": false, "suggested_tools": [{"name": "set_cursors", "arguments": {"timestamps": [4.0]}, "reason": "Bracket correlated window"}, {"name": "highlight_task", "arguments": {"task_name_or_id": "T"}, "reason": "Highlight focus task"}]}"##);
    // 45 events: the 40 earliest stay, and the score stops at 0.99.
    let many: Vec<Value> = (0..45).map(|i| json!({"time": 100 - i, "kind": format!("k{}", i % 9), "detail": i})).collect();
    assert_eq!(text(build_correlation_timeline(&many, "T", &Value::Null, 0.0)), r##"{"ok": true, "message": "40 correlated event(s) for T (truncated)", "task": "T", "around_time": null, "window": 0.0, "events": [{"time": 56.0, "kind": "k8", "detail": "44", "task": "T", "core": "", "start": 56.0, "stop": null, "duration": null}, {"time": 57.0, "kind": "k7", "detail": "43", "task": "T", "core": "", "start": 57.0, "stop": null, "duration": null}, {"time": 58.0, "kind": "k6", "detail": "42", "task": "T", "core": "", "start": 58.0, "stop": null, "duration": null}, {"time": 59.0, "kind": "k5", "detail": "41", "task": "T", "core": "", "start": 59.0, "stop": null, "duration": null}, {"time": 60.0, "kind": "k4", "detail": "40", "task": "T", "core": "", "start": 60.0, "stop": null, "duration": null}, {"time": 61.0, "kind": "k3", "detail": "39", "task": "T", "core": "", "start": 61.0, "stop": null, "duration": null}, {"time": 62.0, "kind": "k2", "detail": "38", "task": "T", "core": "", "start": 62.0, "stop": null, "duration": null}, {"time": 63.0, "kind": "k1", "detail": "37", "task": "T", "core": "", "start": 63.0, "stop": null, "duration": null}, {"time": 64.0, "kind": "k0", "detail": "36", "task": "T", "core": "", "start": 64.0, "stop": null, "duration": null}, {"time": 65.0, "kind": "k8", "detail": "35", "task": "T", "core": "", "start": 65.0, "stop": null, "duration": null}, {"time": 66.0, "kind": "k7", "detail": "34", "task": "T", "core": "", "start": 66.0, "stop": null, "duration": null}, {"time": 67.0, "kind": "k6", "detail": "33", "task": "T", "core": "", "start": 67.0, "stop": null, "duration": null}, {"time": 68.0, "kind": "k5", "detail": "32", "task": "T", "core": "", "start": 68.0, "stop": null, "duration": null}, {"time": 69.0, "kind": "k4", "detail": "31", "task": "T", "core": "", "start": 69.0, "stop": null, "duration": null}, {"time": 70.0, "kind": "k3", "detail": "30", "task": "T", "core": "", "start": 70.0, "stop": null, "duration": null}, {"time": 71.0, "kind": "k2", "detail": "29", "task": "T", "core": "", "start": 71.0, "stop": null, "duration": null}, {"time": 72.0, "kind": "k1", "detail": "28", "task": "T", "core": "", "start": 72.0, "stop": null, "duration": null}, {"time": 73.0, "kind": "k0", "detail": "27", "task": "T", "core": "", "start": 73.0, "stop": null, "duration": null}, {"time": 74.0, "kind": "k8", "detail": "26", "task": "T", "core": "", "start": 74.0, "stop": null, "duration": null}, {"time": 75.0, "kind": "k7", "detail": "25", "task": "T", "core": "", "start": 75.0, "stop": null, "duration": null}, {"time": 76.0, "kind": "k6", "detail": "24", "task": "T", "core": "", "start": 76.0, "stop": null, "duration": null}, {"time": 77.0, "kind": "k5", "detail": "23", "task": "T", "core": "", "start": 77.0, "stop": null, "duration": null}, {"time": 78.0, "kind": "k4", "detail": "22", "task": "T", "core": "", "start": 78.0, "stop": null, "duration": null}, {"time": 79.0, "kind": "k3", "detail": "21", "task": "T", "core": "", "start": 79.0, "stop": null, "duration": null}, {"time": 80.0, "kind": "k2", "detail": "20", "task": "T", "core": "", "start": 80.0, "stop": null, "duration": null}, {"time": 81.0, "kind": "k1", "detail": "19", "task": "T", "core": "", "start": 81.0, "stop": null, "duration": null}, {"time": 82.0, "kind": "k0", "detail": "18", "task": "T", "core": "", "start": 82.0, "stop": null, "duration": null}, {"time": 83.0, "kind": "k8", "detail": "17", "task": "T", "core": "", "start": 83.0, "stop": null, "duration": null}, {"time": 84.0, "kind": "k7", "detail": "16", "task": "T", "core": "", "start": 84.0, "stop": null, "duration": null}, {"time": 85.0, "kind": "k6", "detail": "15", "task": "T", "core": "", "start": 85.0, "stop": null, "duration": null}, {"time": 86.0, "kind": "k5", "detail": "14", "task": "T", "core": "", "start": 86.0, "stop": null, "duration": null}, {"time": 87.0, "kind": "k4", "detail": "13", "task": "T", "core": "", "start": 87.0, "stop": null, "duration": null}, {"time": 88.0, "kind": "k3", "detail": "12", "task": "T", "core": "", "start": 88.0, "stop": null, "duration": null}, {"time": 89.0, "kind": "k2", "detail": "11", "task": "T", "core": "", "start": 89.0, "stop": null, "duration": null}, {"time": 90.0, "kind": "k1", "detail": "10", "task": "T", "core": "", "start": 90.0, "stop": null, "duration": null}, {"time": 91.0, "kind": "k0", "detail": "9", "task": "T", "core": "", "start": 91.0, "stop": null, "duration": null}, {"time": 92.0, "kind": "k8", "detail": "8", "task": "T", "core": "", "start": 92.0, "stop": null, "duration": null}, {"time": 93.0, "kind": "k7", "detail": "7", "task": "T", "core": "", "start": 93.0, "stop": null, "duration": null}, {"time": 94.0, "kind": "k6", "detail": "6", "task": "T", "core": "", "start": 94.0, "stop": null, "duration": null}, {"time": 95.0, "kind": "k5", "detail": "5", "task": "T", "core": "", "start": 95.0, "stop": null, "duration": null}], "correlation": 0.99, "kinds": ["k0", "k1", "k2", "k3", "k4", "k5", "k6", "k7", "k8"], "truncated": true, "suggested_tools": [{"name": "set_cursors", "arguments": {"timestamps": [56.0, 95.0]}, "reason": "Bracket correlated window"}, {"name": "zoom_to_range", "arguments": {"start_time": 54.05, "end_time": 96.95}, "reason": "Focus correlated range"}, {"name": "highlight_task", "arguments": {"task_name_or_id": "T"}, "reason": "Highlight focus task"}]}"##);
}

#[test]
fn critical_path_reads_odd_events() {
    let corr = rows(r##"[{"time": 1.0, "kind": "migration", "detail": "", "task": "T", "core": "C1", "start": 1.0, "stop": null, "duration": null}, {"time": 3.0, "kind": "event", "detail": "e1", "task": "T", "core": "", "start": 3.0, "stop": null, "duration": null}, {"time": 5.0, "kind": "event", "detail": "", "task": "T", "core": "", "start": 5.0, "stop": null, "duration": "abc"}, {"time": 7.0, "kind": "k", "detail": "d", "task": "T2", "core": "", "start": null, "stop": 9, "duration": "x"}, {"time": 12.5, "kind": "m1", "detail": "n1", "task": "T", "core": "", "start": 12.5, "stop": 16.5, "duration": 4}]"##);
    assert_eq!(text(build_critical_path(&corr, "T", &Value::Null)), r##"{"ok": true, "message": "5 step critical path for T", "task": "T", "timestamp": null, "path": [{"step": 1, "time": 1.0, "start": 1.0, "stop": 3.0, "detail": "Core migration", "kind": "migration", "task": "T", "core": "C1"}, {"step": 2, "time": 3.0, "start": 3.0, "stop": 5.0, "detail": "event: e1", "kind": "event", "task": "T", "core": ""}, {"step": 3, "time": 5.0, "start": 5.0, "stop": 7.0, "detail": "event", "kind": "event", "task": "T", "core": ""}, {"step": 4, "time": 7.0, "start": 7.0, "stop": 12.5, "detail": "k: d", "kind": "k", "task": "T2", "core": ""}, {"step": 5, "time": 12.5, "start": 12.5, "stop": 16.5, "detail": "m1: n1", "kind": "m1", "task": "T", "core": ""}], "confidence": "High", "mermaid": "graph LR\n  S1[\"Core migration\"]\n  S2[\"event: e1\"]\n  S3[\"event\"]\n  S4[\"k: d\"]\n  S5[\"m1: n1\"]\n  S1 --> S2\n  S2 --> S3\n  S3 --> S4\n  S4 --> S5", "graph_nodes": [{"id": "S1", "label": "Core migration", "kind": "migration", "time": 1.0}, {"id": "S2", "label": "event: e1", "kind": "event", "time": 3.0}, {"id": "S3", "label": "event", "kind": "event", "time": 5.0}, {"id": "S4", "label": "k: d", "kind": "k", "time": 7.0}, {"id": "S5", "label": "m1: n1", "kind": "m1", "time": 12.5}], "blocking_steps": [], "preemption_steps": [{"step": 1, "time": 1.0, "start": 1.0, "stop": 3.0, "detail": "Core migration", "kind": "migration", "task": "T", "core": "C1"}]}"##);
    let more = rows(r##"[{"time": 1.0, "kind": "migration", "detail": "", "task": "T", "core": "C1", "start": 1.0, "stop": null, "duration": null}, {"time": 3.0, "kind": "event", "detail": "e1", "task": "T", "core": "", "start": 3.0, "stop": null, "duration": null}, {"time": 5.0, "kind": "event", "detail": "", "task": "T", "core": "", "start": 5.0, "stop": null, "duration": "abc"}, {"time": 7.0, "kind": "k", "detail": "d", "task": "T2", "core": "", "start": null, "stop": 9, "duration": "x"}, {"time": 12.5, "kind": "m1", "detail": "n1", "task": "T", "core": "", "start": 12.5, "stop": 16.5, "duration": 4}, {"time": 6, "kind": "blocking", "gap": 2, "core": 3}, "x", {"time": "bad"}]"##);
    assert_eq!(text(build_critical_path(&more, "", &json!(6.5))), r##"{"ok": true, "message": "6 step critical path for task", "task": "", "timestamp": 6.5, "path": [{"step": 1, "time": 1.0, "start": 1.0, "stop": 3.0, "detail": "Core migration", "kind": "migration", "task": "T", "core": "C1"}, {"step": 2, "time": 3.0, "start": 3.0, "stop": 5.0, "detail": "event: e1", "kind": "event", "task": "T", "core": ""}, {"step": 3, "time": 5.0, "start": 5.0, "stop": 6.0, "detail": "event", "kind": "event", "task": "T", "core": ""}, {"step": 4, "time": 6.0, "start": 6.0, "stop": 8.0, "detail": "Blocked / off-CPU", "kind": "blocking", "task": "", "core": "3"}, {"step": 5, "time": 7.0, "start": 7.0, "stop": 12.5, "detail": "k: d", "kind": "k", "task": "T2", "core": ""}, {"step": 6, "time": 12.5, "start": 12.5, "stop": 16.5, "detail": "m1: n1", "kind": "m1", "task": "T", "core": ""}], "confidence": "High", "mermaid": "graph LR\n  S1[\"Core migration\"]\n  S2[\"event: e1\"]\n  S3[\"event\"]\n  S4[\"Blocked / off-CPU\"]\n  S5[\"k: d\"]\n  S6[\"m1: n1\"]\n  S1 --> S2\n  S2 --> S3\n  S3 --> S4\n  S4 --> S5\n  S5 --> S6", "graph_nodes": [{"id": "S1", "label": "Core migration", "kind": "migration", "time": 1.0}, {"id": "S2", "label": "event: e1", "kind": "event", "time": 3.0}, {"id": "S3", "label": "event", "kind": "event", "time": 5.0}, {"id": "S4", "label": "Blocked / off-CPU", "kind": "blocking", "time": 6.0}, {"id": "S5", "label": "k: d", "kind": "k", "time": 7.0}, {"id": "S6", "label": "m1: n1", "kind": "m1", "time": 12.5}], "blocking_steps": [{"step": 4, "time": 6.0, "start": 6.0, "stop": 8.0, "detail": "Blocked / off-CPU", "kind": "blocking", "task": "", "core": "3"}], "preemption_steps": [{"step": 1, "time": 1.0, "start": 1.0, "stop": 3.0, "detail": "Core migration", "kind": "migration", "task": "T", "core": "C1"}]}"##);
    assert_eq!(text(build_critical_path(&[], "", &json!(1))), r##"{"ok": false, "message": "No events in scope for critical path", "task": "", "path": [], "confidence": "Low", "mermaid": "", "graph_nodes": [], "blocking_steps": [], "preemption_steps": []}"##);
    let labels = rows(r##"[{"time": 2, "kind": "sync", "note": "a\"b[c]{d}(e)zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"}, {"time": 2, "kind": "blocking", "start": "1", "stop": "x"}]"##);
    assert_eq!(text(build_critical_path(&labels, "Tk", &Value::Null)), r##"{"ok": true, "message": "2 step critical path for Tk", "task": "Tk", "timestamp": null, "path": [{"step": 1, "time": 2.0, "start": 2.0, "stop": 2.0, "detail": "Blocked / off-CPU", "kind": "blocking", "task": "Tk", "core": ""}, {"step": 2, "time": 2.0, "start": 2.0, "stop": 2.0, "detail": "Sync / mutex: a\"b[c]{d}(e)zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz", "kind": "sync", "task": "Tk", "core": ""}], "confidence": "Medium", "mermaid": "graph LR\n  S1[\"Blocked / off-CPU\"]\n  S2[\"Sync / mutex: a'b'c''d''e'zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz\"]\n  S1 --> S2", "graph_nodes": [{"id": "S1", "label": "Blocked / off-CPU", "kind": "blocking", "time": 2.0}, {"id": "S2", "label": "Sync / mutex: a\"b[c]{d}(e)zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz", "kind": "sync", "time": 2.0}], "blocking_steps": [{"step": 1, "time": 2.0, "start": 2.0, "stop": 2.0, "detail": "Blocked / off-CPU", "kind": "blocking", "task": "Tk", "core": ""}], "preemption_steps": []}"##);
    let one = rows(r##"[{"time": 9, "kind": "priority", "start": 9, "stop": 9, "duration": 0, "detail": "PI"}]"##);
    assert_eq!(text(build_critical_path(&one, "Tk", &json!(9))), r##"{"ok": true, "message": "1 step critical path for Tk", "task": "Tk", "timestamp": 9, "path": [{"step": 1, "time": 9.0, "start": 9.0, "stop": 9.0, "detail": "Priority inheritance: PI", "kind": "priority", "task": "Tk", "core": ""}], "confidence": "Low", "mermaid": "", "graph_nodes": [{"id": "S1", "label": "Priority inheritance: PI", "kind": "priority", "time": 9.0}], "blocking_steps": [], "preemption_steps": [{"step": 1, "time": 9.0, "start": 9.0, "stop": 9.0, "detail": "Priority inheritance: PI", "kind": "priority", "task": "Tk", "core": ""}]}"##);
    // 25 events around a timestamp: the 20 nearest stay, ties by kind order.
    let kinds = ["blocking", "sync", "priority", "execution", "migration", "search", "other"];
    let many: Vec<Value> = (0..25).map(|i| json!({"time": 50 - i, "kind": kinds[i as usize % 7]})).collect();
    let near = Value::Object(build_critical_path(&many, "Tk", &json!(40)));
    let steps: Vec<_> = near["path"].as_array().unwrap().iter().map(|p| (p["time"].as_f64(), p["stop"].as_f64())).collect();
    let want: Vec<_> = (31..=50).map(|t| (Some(t as f64), Some((t + 1).min(50) as f64))).collect();
    assert_eq!(steps, want);
    let times = |key: &str| near[key].as_array().unwrap().iter().map(|p| p["time"].as_f64().unwrap()).collect::<Vec<_>>();
    assert_eq!(times("blocking_steps"), [36.0, 43.0, 50.0]);
    assert_eq!(times("preemption_steps"), [32.0, 34.0, 39.0, 41.0, 46.0, 48.0]);
}

const RUNNER: &str = "\u{0}1\u{0}Runner";

/// `Runner[1]` with these slices, on Core_0 and Core_1 in turn.
fn runner(slices: &[(i64, i64)]) -> BtfTrace {
    let segs = slices.iter().enumerate().map(|(i, &(start, end))| crate::model::TaskSegment {
        task: "[0/1]Runner".into(),
        start,
        end,
        core: format!("Core_{}", i % 2).into(),
    });
    BtfTrace {
        time_scale: "us".into(),
        time_max: slices.last().map_or(0, |s| s.1),
        tasks: vec![RUNNER.into()],
        task_repr: [(RUNNER.to_string(), "[0/1]Runner".to_string())].into_iter().collect(),
        seg_map_by_merge_key: [(RUNNER.to_string(), segs.collect())].into_iter().collect(),
        ..Default::default()
    }
}

fn data_rows(out: &Value, key: &str) -> Vec<Value> {
    assert_eq!(out["ok"], true, "{out}");
    out["data"][key].as_array().unwrap().clone()
}

#[test]
fn a_gap_is_where_the_task_was_off_cpu() {
    for (first, want) in [((0, 100), (100, 400)), ((-5, 0), (0, 400))] {
        let t = runner(&[first, (400, 500)]);
        let gaps = query_raw_metric_rows(&t, "Runner[1]", "blocking", None, None, "", 40);
        assert_eq!(gaps["data"]["gaps"][0], json!({"time": want.1, "start": want.0, "gap": want.1 - want.0}));
        let events = data_rows(&correlate_task_events(&t, "Runner[1]", &Value::Null, 0.0, None, &[]), "events");
        let blocked = events.iter().find(|e| e["kind"] == "blocking").unwrap();
        assert_eq!((blocked["start"].as_f64(), blocked["stop"].as_f64()), (Some(want.0 as f64), Some(want.1 as f64)));
    }
    // A gap that ends near the asked time is kept.
    let events = [json!({"time": 1000, "stop": 9000, "kind": "blocking"}), json!({"time": 1000, "stop": 2000, "kind": "execution"})];
    assert_eq!(build_correlation_timeline(&events, "", &json!(9100), 200.0)["kinds"], json!(["blocking"]));
}

#[test]
fn path_inside_a_long_wait_or_slice() {
    let t = runner(&[(0, 100), (20_000, 40_000)]);
    for (at, kind) in [(10_000, "blocking"), (30_000, "execution")] {
        let path = data_rows(&find_critical_path_task(&t, "Runner[1]", &json!(at), 0.0, None, &[]), "path");
        assert_eq!(path.iter().map(|p| p["kind"].as_str().unwrap()).collect::<Vec<_>>(), [kind], "{at}");
    }
}

/// More rows than the 40 that a tool result shows.
#[test]
fn events_around_a_late_time() {
    let mut t = runner(&(0..200).map(|i| (i * 1000, i * 1000 + 100)).collect::<Vec<_>>());
    let moves = (1..200).map(|i| crate::model::MigrationEvent {
        ns: i * 1000,
        from_core: format!("Core_{}", (i + 1) % 2),
        to_core: format!("Core_{}", i % 2),
        merge_key: RUNNER.into(),
        gap_ns: 0,
    });
    t.migrations_by_mk = [(RUNNER.to_string(), moves.collect())].into_iter().collect();
    let times = |rows: Vec<Value>| rows.iter().map(|r| r["time"].as_f64().unwrap()).collect::<Vec<_>>();
    for at in [100_000, 190_000] {
        let path = times(data_rows(&find_critical_path_task(&t, "Runner[1]", &json!(at), 0.0, None, &[]), "path"));
        assert!(path.contains(&(at as f64)) && path.iter().all(|x| (x - at as f64).abs() <= 3000.0), "{path:?}");
    }
    // Too many events in the window, or no window: the nearest ones.
    for window in [0.0, 150_000.0] {
        let out = correlate_task_events(&t, "Runner[1]", &json!(150_000), window, None, &[]);
        let near = times(data_rows(&out, "events"));
        assert_eq!(out["data"]["truncated"], true);
        assert!(near.is_sorted() && near.iter().all(|x| (x - 150_000.0).abs() < 15_000.0), "{near:?}");
    }
    // The path around a time runs forward too.
    let path = times(data_rows(&find_critical_path_task(&t, "Runner[1]", &json!(100_050), 5000.0, None, &[]), "path"));
    assert!(path.len() > 3 && path.is_sorted(), "{path:?}");
}

/// The case of tests/test_trace_tabs.py: Statistics limited to the cursors.
#[test]
fn correlation_tools_keep_to_the_cursors() {
    let t = runner(&(0..200).map(|i| (i * 1000, i * 1000 + 100)).collect::<Vec<_>>());
    let marks = [(500, "Runner[1] early".to_string()), (150_700, "Runner[1] late".to_string())];
    // The gap that ends at 150000 begins before the first cursor.
    let range = Some((149_500, 155_000));
    for at in [Value::Null, json!(150_000)] {
        for (tool, key) in [("correlate_events", "events"), ("find_critical_path", "path")] {
            let run = |range| match tool {
                "correlate_events" => correlate_task_events(&t, "Runner[1]", &at, 0.0, range, &marks),
                _ => find_critical_path_task(&t, "Runner[1]", &at, 0.0, range, &marks),
            };
            let out = run(range);
            assert_eq!(out["data"]["scope"], json!({"lo": 149_500, "hi": 155_000}), "{tool}");
            let times: Vec<f64> = data_rows(&out, key).iter().map(|r| r["time"].as_f64().unwrap()).collect();
            assert!(times.contains(&149_500.0) && times.contains(&150_700.0), "{tool} {times:?}");
            assert!(times.iter().all(|x| (149_500.0..=155_000.0).contains(x)), "{tool} {times:?}");
            assert!(run(None)["data"].get("scope").is_none());
        }
    }
}

#[test]
fn priority_inversion_of_the_low_and_the_medium_task() {
    let (low, med) = ("\u{0}3\u{0}Low", "\u{0}14\u{0}CS");
    let mut t = runner(&[(0, 100)]);
    t.priority_episodes = vec![crate::model::PriorityEpisode {
        mk: low.into(),
        base_pri: 1,
        peak_pri: 3,
        start_ns: 1000,
        stop_ns: 3000,
        inherited: true,
        inversion_suspect: true,
        medium_tasks: vec!["CS[14]".into()],
        pattern: "L/M/H (CS[14])".into(),
        task_label: "Low[3]".into(),
        truncated: false,
    }];
    t.tasks.push(low.into());
    t.task_repr.insert(low.into(), "[0/3]Low".into());
    t.task_repr.insert(med.into(), "[1/14]CS".into());
    for (task, count) in [("", 1), ("CS[14]", 1), ("CS", 1), ("Low[3]", 1), ("Runner[1]", 0), ("nobody", 0)] {
        let out = detect_priority_inversion_host(&t, &[], task, &Value::Null, None, None);
        assert_eq!(out["data"]["count"], count, "{task}");
        if count > 0 {
            assert_eq!(out["data"]["inversions"][0]["low"], "Low[3]");
        }
    }
}

#[test]
fn priority_inversion_reads_odd_episodes() {
    let eps = rows(r##"["x", {"task": " Low[1] ", "inversion_suspect": 1, "medium_tasks": [{"label": " Med[2] "}, {"mk": "k"}, "", " M3 "], "start": 10, "stop": 25, "pattern": null}, {"task": "", "inversion_suspect": true, "medium_tasks": null, "start": null, "stop": 5, "duration": null, "base_pri": 1}, {"task": "Other[9]", "inversion_suspect": false}, {"task": "Low[1]", "inversion_suspect": true, "duration": 2, "start": 3.5, "stop": 9, "peak_pri": 7, "pattern": "P"}, {"task": "Low[1]", "inversion_suspect": true, "start": 3.9, "stop": 9.9}]"##);
    let finds = rows(r##"[{"title": "t", "text": "low[1] waits; MUTEX @ 0X1f; Hi[3] blocked by Med[2]"}, {"title": "?", "text": "mutex 0x2 Zz[1]"}]"##);
    assert_eq!(text(detect_priority_inversion(&eps, &finds, "", &json!(null))), r##"{"ok": true, "message": "4 priority inversion(s) detected", "task": "", "inversions": [{"high": "Hi[3]", "medium": "", "medium_tasks": [], "low": "Low[1]", "mutex": "0X1f", "time": 3.5, "duration": 2, "base_pri": null, "peak_pri": 7, "pattern": "P"}, {"high": "Hi[3]", "medium": "", "medium_tasks": [], "low": "Low[1]", "mutex": "0X1f", "time": 3.9, "duration": 6, "base_pri": null, "peak_pri": null, "pattern": ""}, {"high": "Hi[3]", "medium": "Med[2]", "medium_tasks": ["Med[2]", "None", "M3"], "low": "Low[1]", "mutex": "0X1f", "time": 10, "duration": 15, "base_pri": null, "peak_pri": null, "pattern": ""}, {"high": "Zz[1]", "medium": "", "medium_tasks": [], "low": "?", "mutex": "0x2", "time": null, "duration": null, "base_pri": 1, "peak_pri": null, "pattern": ""}], "count": 4, "confidence": "High", "suggested_tools": [{"name": "query_raw_metric", "arguments": {"task": "Low[1]", "metric": "priority_inheritance"}, "reason": "Inspect raw PI boost episodes"}, {"name": "correlate_events", "arguments": {"task": "Low[1]"}, "reason": "Cross-task timeline around the inversion"}]}"##);
    assert_eq!(text(detect_priority_inversion(&eps, &finds, "", &json!(5))), r##"{"ok": true, "message": "3 priority inversion(s) detected", "task": "", "inversions": [{"high": "Hi[3]", "medium": "", "medium_tasks": [], "low": "Low[1]", "mutex": "0X1f", "time": 3.9, "duration": 6, "base_pri": null, "peak_pri": null, "pattern": ""}, {"high": "Hi[3]", "medium": "Med[2]", "medium_tasks": ["Med[2]", "None", "M3"], "low": "Low[1]", "mutex": "0X1f", "time": 10, "duration": 15, "base_pri": null, "peak_pri": null, "pattern": ""}, {"high": "Zz[1]", "medium": "", "medium_tasks": [], "low": "?", "mutex": "0x2", "time": null, "duration": null, "base_pri": 1, "peak_pri": null, "pattern": ""}], "count": 3, "confidence": "High", "suggested_tools": [{"name": "query_raw_metric", "arguments": {"task": "Low[1]", "metric": "priority_inheritance"}, "reason": "Inspect raw PI boost episodes"}, {"name": "correlate_events", "arguments": {"task": "Low[1]"}, "reason": "Cross-task timeline around the inversion"}]}"##);
    assert_eq!(text(detect_priority_inversion(&eps, &[], " med[2] ", &json!("6"))), r##"{"ok": true, "message": "1 priority inversion(s) detected", "task": "med[2]", "inversions": [{"high": "", "medium": "Med[2]", "medium_tasks": ["Med[2]", "None", "M3"], "low": "Low[1]", "mutex": "", "time": 10, "duration": 15, "base_pri": null, "peak_pri": null, "pattern": ""}], "count": 1, "confidence": "Medium", "suggested_tools": [{"name": "query_raw_metric", "arguments": {"task": "med[2]", "metric": "priority_inheritance"}, "reason": "Inspect raw PI boost episodes"}, {"name": "correlate_events", "arguments": {"task": "med[2]"}, "reason": "Cross-task timeline around the inversion"}]}"##);
    assert_eq!(text(detect_priority_inversion(&eps, &finds, "None", &json!("x"))), r##"{"ok": true, "message": "No priority inversion suspects in scope", "task": "None", "inversions": [], "count": 0, "confidence": "Low", "suggested_tools": [{"name": "query_raw_metric", "arguments": {"task": "None", "metric": "priority_inheritance"}, "reason": "Inspect raw PI boost episodes"}, {"name": "correlate_events", "arguments": {"task": "None"}, "reason": "Cross-task timeline around the inversion"}]}"##);
    assert_eq!(text(detect_priority_inversion(&eps, &finds, "low[1]", &json!(2.0))), r##"{"ok": true, "message": "3 priority inversion(s) detected", "task": "low[1]", "inversions": [{"high": "Hi[3]", "medium": "", "medium_tasks": [], "low": "Low[1]", "mutex": "0X1f", "time": 3.5, "duration": 2, "base_pri": null, "peak_pri": 7, "pattern": "P"}, {"high": "Hi[3]", "medium": "", "medium_tasks": [], "low": "Low[1]", "mutex": "0X1f", "time": 3.9, "duration": 6, "base_pri": null, "peak_pri": null, "pattern": ""}, {"high": "Hi[3]", "medium": "Med[2]", "medium_tasks": ["Med[2]", "None", "M3"], "low": "Low[1]", "mutex": "0X1f", "time": 10, "duration": 15, "base_pri": null, "peak_pri": null, "pattern": ""}], "count": 3, "confidence": "High", "suggested_tools": [{"name": "query_raw_metric", "arguments": {"task": "low[1]", "metric": "priority_inheritance"}, "reason": "Inspect raw PI boost episodes"}, {"name": "correlate_events", "arguments": {"task": "low[1]"}, "reason": "Cross-task timeline around the inversion"}]}"##);
    assert_eq!(text(detect_priority_inversion(&eps, &finds, "", &json!(15.000001))), r##"{"ok": true, "message": "1 priority inversion(s) detected", "task": "", "inversions": [{"high": "Zz[1]", "medium": "", "medium_tasks": [], "low": "?", "mutex": "0x2", "time": null, "duration": null, "base_pri": 1, "peak_pri": null, "pattern": ""}], "count": 1, "confidence": "High", "suggested_tools": [{"name": "query_raw_metric", "arguments": {"task": "?", "metric": "priority_inheritance"}, "reason": "Inspect raw PI boost episodes"}, {"name": "correlate_events", "arguments": {"task": "?"}, "reason": "Cross-task timeline around the inversion"}]}"##);
    assert_eq!(text(detect_priority_inversion(&eps, &[], "other[9]", &json!(0))), r##"{"ok": true, "message": "No priority inversion suspects in scope", "task": "other[9]", "inversions": [], "count": 0, "confidence": "Low", "suggested_tools": [{"name": "query_raw_metric", "arguments": {"task": "other[9]", "metric": "priority_inheritance"}, "reason": "Inspect raw PI boost episodes"}, {"name": "correlate_events", "arguments": {"task": "other[9]"}, "reason": "Cross-task timeline around the inversion"}]}"##);
    assert_eq!(text(detect_priority_inversion(&[], &finds, "", &Value::Null)), r##"{"ok": true, "message": "No priority inversion suspects in scope", "task": "", "inversions": [], "count": 0, "confidence": "Low", "suggested_tools": []}"##);
}

#[test]
fn pi_context_scans_finding_text() {
    assert_eq!(pi_context_from_findings(&rows(r##"[{"title": "Low[1] x", "text": "mutex 5 0x1f"}]"##), "Low[1]", &[]), ("".to_string(), "".to_string()));
    assert_eq!(pi_context_from_findings(&rows(r##"[{"title": "", "text": "LOW[1] holds mutex............0x1f and Hi[2]"}]"##), "Low[1]", &[]), ("0x1f".to_string(), "Hi[2]".to_string()));
    assert_eq!(pi_context_from_findings(&rows(r##"[{"title": "", "text": "LOW[1] holds mutex.............0x1f"}, {"title": "low[1]", "text": "Mutex0XaB Med[2] _x[3]"}]"##), "Low[1]", &["Med[2]".to_string()]), ("0XaB".to_string(), "_x[3]".to_string()));
    assert_eq!(pi_context_from_findings(&rows(r##"[{"title": 5, "text": null}, {"text": "5 A[1]"}]"##), "5", &[]), ("".to_string(), "A[1]".to_string()));
    assert_eq!(pi_context_from_findings(&rows(r##"[{"title": "x", "text": "Low[1] Low[1] MED[2]"}]"##), "Low[1]", &["Med[2]".to_string()]), ("".to_string(), "".to_string()));
    assert_eq!(pi_context_from_findings(&rows(r##"[{"title": "x", "text": "aLow[1]"}]"##), "Low[1]", &[]), ("".to_string(), "aLow[1]".to_string()));
}

#[test]
fn compare_metrics_reads_odd_fields() {
    let run = |a: &str, b: &str, wanted: &[&str]| {
        let (a, b) = (parse(a), parse(b));
        let wanted: Vec<String> = wanted.iter().map(|m| m.to_string()).collect();
        text(compare_tasks_metrics("A", "B", a.as_object().unwrap(), b.as_object().unwrap(), &wanted))
    };
    assert_eq!(run(r##"{"execution": {"count": 3, "total": 10, "max": true, "mean": 3.3333}, "blocking": "nope", "migrations": {"count": 0}}"##, r##"{"execution": {"count": 0, "total": 10.0, "max": 2, "mean": "x"}, "blocking": {}, "migrations": {"count": 0}, "priority_inheritance": {"count": 4}}"##, &["execution", "blocking", "migrations", "priority_inheritance", "execution"]), r##"{"ok": true, "message": "Compared A vs B across 5 metric group(s)", "task_a": "A", "task_b": "B", "rows": [{"metric": "execution", "field": "count", "a": 3, "b": 0, "delta": 3, "delta_pct": 100.0}, {"metric": "execution", "field": "total", "a": 10, "b": 10.0, "delta": 0.0, "delta_pct": 0.0}, {"metric": "execution", "field": "max", "a": true, "b": 2, "delta": -1, "delta_pct": -50.0}, {"metric": "execution", "field": "mean", "a": 3.3333, "b": "x", "delta": null, "delta_pct": null}, {"metric": "migrations", "field": "count", "a": 0, "b": 0, "delta": 0, "delta_pct": 0.0}, {"metric": "priority_inheritance", "field": "count", "a": null, "b": 4, "delta": null, "delta_pct": null}, {"metric": "execution", "field": "count", "a": 3, "b": 0, "delta": 3, "delta_pct": 100.0}, {"metric": "execution", "field": "total", "a": 10, "b": 10.0, "delta": 0.0, "delta_pct": 0.0}, {"metric": "execution", "field": "max", "a": true, "b": 2, "delta": -1, "delta_pct": -50.0}, {"metric": "execution", "field": "mean", "a": 3.3333, "b": "x", "delta": null, "delta_pct": null}], "primary_difference": {"metric": "execution", "field": "count", "a": 3, "b": 0, "delta": 3, "delta_pct": 100.0}, "confidence": "High", "suggested_tools": [{"name": "correlate_events", "arguments": {"task": "A"}, "reason": "Timeline for A"}, {"name": "correlate_events", "arguments": {"task": "B"}, "reason": "Timeline for B"}]}"##);
    assert_eq!(run(r##"{"blocking": {"count": 9999, "total": 5, "max": -7}}"##, r##"{"blocking": {"count": 10000, "total": 4, "max": 0}}"##, &["blocking"]), r##"{"ok": true, "message": "Compared A vs B across 1 metric group(s)", "task_a": "A", "task_b": "B", "rows": [{"metric": "blocking", "field": "count", "a": 9999, "b": 10000, "delta": -1, "delta_pct": -0.0}, {"metric": "blocking", "field": "total", "a": 5, "b": 4, "delta": 1, "delta_pct": 25.0}, {"metric": "blocking", "field": "max", "a": -7, "b": 0, "delta": -7, "delta_pct": 100.0}], "primary_difference": {"metric": "blocking", "field": "max", "a": -7, "b": 0, "delta": -7, "delta_pct": 100.0}, "confidence": "High", "suggested_tools": [{"name": "correlate_events", "arguments": {"task": "A"}, "reason": "Timeline for A"}, {"name": "correlate_events", "arguments": {"task": "B"}, "reason": "Timeline for B"}]}"##);
    assert_eq!(run(r##"{}"##, r##"{}"##, &["migrations"]), r##"{"ok": true, "message": "Compared A vs B across 1 metric group(s)", "task_a": "A", "task_b": "B", "rows": [], "primary_difference": null, "confidence": "Low", "suggested_tools": [{"name": "correlate_events", "arguments": {"task": "A"}, "reason": "Timeline for A"}, {"name": "correlate_events", "arguments": {"task": "B"}, "reason": "Timeline for B"}]}"##);
    assert_eq!(run(r##"{"migrations": {"count": 5}, "blocking": {"count": 249, "total": 1005, "max": 1}}"##, r##"{"migrations": {"count": 5}, "blocking": {"count": 200, "total": 1000, "max": 1}}"##, &["migrations", "blocking"]), r##"{"ok": true, "message": "Compared A vs B across 2 metric group(s)", "task_a": "A", "task_b": "B", "rows": [{"metric": "migrations", "field": "count", "a": 5, "b": 5, "delta": 0, "delta_pct": 0.0}, {"metric": "blocking", "field": "count", "a": 249, "b": 200, "delta": 49, "delta_pct": 24.5}, {"metric": "blocking", "field": "total", "a": 1005, "b": 1000, "delta": 5, "delta_pct": 0.5}, {"metric": "blocking", "field": "max", "a": 1, "b": 1, "delta": 0, "delta_pct": 0.0}], "primary_difference": {"metric": "blocking", "field": "count", "a": 249, "b": 200, "delta": 49, "delta_pct": 24.5}, "confidence": "Medium", "suggested_tools": [{"name": "correlate_events", "arguments": {"task": "A"}, "reason": "Timeline for A"}, {"name": "correlate_events", "arguments": {"task": "B"}, "reason": "Timeline for B"}]}"##);
}

#[test]
fn field_delta_matches_python() {
    // (a, b, delta, delta_pct) as `compare_tasks_metrics` computes them.
    let cases: [(&str, &str, &str, &str); 14] = [
        ("9999", "10000", "-1", "-0.0"),
        ("1", "3", "-2", "-66.7"),
        ("2", "3", "-1", "-33.3"),
        ("0.5", "0", "0.5", "100.0"),
        ("0", "0.0", "0.0", "0.0"),
        ("-1", "0", "-1", "100.0"),
        ("100000000000000001", "100000000000000000", "1", "0.0"),
        ("1.0", "8", "-7.0", "-87.5"),
        ("25", "20", "5", "25.0"),
        ("5", "4.0", "1.0", "25.0"),
        ("249", "200", "49", "24.5"),
        ("1005", "1000", "5", "0.5"),
        ("0", "0", "0", "0.0"),
        ("-3", "-4.5", "1.5", "-33.3"),
    ];
    for (a, b, delta, pct) in cases {
        let (d, p) = field_delta(Num::of(&parse(a)).unwrap(), Num::of(&parse(b)).unwrap());
        assert_eq!(dumps(&d.value(), Opts::DEFAULT_UTF8), delta, "{a} - {b}");
        assert_eq!(dumps(&json!(p), Opts::DEFAULT_UTF8), pct, "{a} vs {b}");
    }
    assert_eq!(Num::of(&json!("1")), None);
    assert_eq!(Num::of(&Value::Null), None);
    assert_eq!(Num::of(&json!(true)), Some(Num::Int(1)));
}

/// The argument spellings the parity steps found the validator reading
/// differently from Python (`normalize_raw_metric`, `validate_tool_call`).
#[test]
fn validator_reads_odd_arguments_as_python() {
    use crate::ai::tools::validate_tool_call;
    let metrics = [
        ("priority\u{1f}inheritance", "priority_inheritance"),
        ("\u{1c} wcet\u{1f}", "execution"),
        ("ready\u{a0}gap", "ready_gap"),
        ("priority\u{2028}inheritance", "priority_inheritance"),
        ("priority\u{200b}inheritance", ""),
        ("migrations\n", "migrations"),
        ("Priority-Inheritance", "priority_inheritance"),
    ];
    for (given, want) in metrics {
        assert_eq!(normalize_raw_metric(given), want, "{given:?}");
    }
    let numbers = [
        ("1_000", Some("1000.0")),
        ("1_0.0_1", Some("10.01")),
        (" 7 ", Some("7.0")),
        ("\u{1e}7\u{1f}", Some("7.0")),
        ("1__0", None),
        ("_1", None),
        ("1_", None),
        ("1e_3", None),
        ("1._5", None),
        ("0x10", None),
    ];
    for (tool, key) in [("correlate_events", "around_time"), ("find_critical_path", "timestamp")] {
        for (given, want) in numbers {
            let got = validate_tool_call(tool, &json!({"task": "x", key: given}));
            match want {
                Some(w) => assert_eq!(dumps(&got.unwrap()[key], Opts::DEFAULT_UTF8), w, "{tool} {key} {given:?}"),
                None => assert_eq!(got, Err(format!("{key} must be a number")), "{tool} {key} {given:?}"),
            }
            let got = validate_tool_call(tool, &json!({"task": "x", "window": given}));
            match want {
                Some(w) => assert_eq!(dumps(&got.unwrap()["window"], Opts::DEFAULT_UTF8), w, "{tool} window {given:?}"),
                None => assert_eq!(got, Err("window must be a number".to_string()), "{tool} window {given:?}"),
            }
        }
    }
}
