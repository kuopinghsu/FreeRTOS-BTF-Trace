//! "Save to knowledge": findings the user saved as local historical knowledge
//! (`[ai] user_historical_knowledge`), and how a later finding is matched with
//! them (`ai_case.py`, `AiAssistantPanel._save_user_knowledge`).
use super::case::{historical_knowledge_current, metrics_from_mapping};
use super::pyv::*;
use crate::ai::investigation::py::str_or;
use crate::ai::pyjson::{dumps, Opts};
use crate::ai::truthy;
use crate::compare::pyfmt::{g, lower, strip};
use serde_json::{json, Value};

/// `str(d.get(k1) or d.get(k2) or "").strip()`.
fn text(d: &Value, keys: &[&str]) -> String {
    strip(&keys.iter().map(|k| str_or(d, k, "")).find(|t| !t.is_empty()).unwrap_or_default()).to_string()
}

/// `parse_user_historical_knowledge(raw)` of the saved JSON text.
pub fn parse(raw: &str) -> Vec<Value> {
    let rows: Vec<Value> = serde_json::from_str(strip(raw)).unwrap_or_default();
    rows.iter().filter(|r| r.is_object()).filter_map(normalized).collect()
}

fn normalized(it: &Value) -> Option<Value> {
    let (task, issue) = (text(it, &["task"]), text(it, &["issue", "previous_issue", "title"]));
    if task.is_empty() && issue.is_empty() {
        return None;
    }
    Some(json!({
        "task": task,
        "issue": issue,
        "fix": text(it, &["fix", "known_fix"]),
        "build": text(it, &["build", "last_occurrence"]),
        "keywords": py_list(it.get("keywords")),
        "metrics": metrics_from_mapping(get_obj(it, "metrics").unwrap_or(it)),
    }))
}

/// The entry "Save current finding…" offers for the evidence shown
/// (`_save_user_knowledge` + `new_user_historical_entry`).
pub fn entry_of(payload: Option<&Value>) -> Value {
    let none = json!({});
    let payload = payload.unwrap_or(&none);
    let suspected = || get_obj(payload, "investigation_case").and_then(|c| get_arr(c, "suspected_findings")).and_then(|a| a.first());
    let finding = get_obj(payload, "finding").filter(|f| truthy(f)).or_else(|| suspected().filter(|f| f.is_object())).unwrap_or(&none);
    let known = get_obj(payload, "historical_knowledge").unwrap_or(&none);
    let or = |a: String, b: String| if a.is_empty() { b } else { a };
    let issue = or(str_or(payload, "conclusion", ""), str_or(finding, "title", ""));
    let issue = or(strip(&issue).to_string(), "Saved finding".into());
    let task = or(str_or(finding, "task", ""), str_or(known, "task", ""));
    let mut metrics = first_of(&[(known, "current"), (known, "typical")]).map(metrics_from_mapping).unwrap_or_else(|| json!({}));
    if !truthy(&metrics) {
        metrics = metrics_from_mapping(finding);
    }
    let low = lower(&issue);
    let words = low.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| w.chars().count() > 3);
    json!({
        "task": strip(&task),
        "issue": issue,
        "fix": text(known, &["known_fix"]),
        "build": text(known, &["last_occurrence"]),
        "keywords": words.take(6).collect::<Vec<_>>(),
        "metrics": metrics,
    })
}

/// The label the user gave the entry; an empty one keeps what it had.
pub fn label_entry(entry: &mut Value, name: &str) {
    if !strip(name).is_empty() {
        entry["issue"] = json!(strip(name));
    }
}

/// The saved text with `entry` added, in place of one with its task and issue.
pub fn with_entry(raw: &str, entry: &Value) -> String {
    let mut rows = parse(raw);
    rows.retain(|r| r["task"] != entry["task"] || r["issue"] != entry["issue"]);
    rows.extend(normalized(entry));
    dumps(&Value::Array(rows), Opts::DEFAULT_UTF8)
}

/// `rate_flags_from_metrics(current, typical)`.
fn rate_flags(current: &Value, typical: &Value) -> Vec<String> {
    let mut out = vec![];
    for (key, was) in typical.as_object().into_iter().flatten() {
        if let (Some(cur), Some(was)) = (current[key].as_f64(), was.as_f64().filter(|w| *w != 0.0)) {
            if cur / was >= 2.0 {
                out.push(format!("{key} {} vs typical {} (×{:.1})", g(cur), g(was), cur / was));
            }
        }
    }
    out
}

/// `_best_saved_knowledge`: the entry that fits a finding best. Its label, or
/// all of its words, must be in the finding, or it must be about the same task;
/// the first counts more. Of two equal entries the one saved last wins.
fn best<'a>(saved: &'a [Value], task: &str, blob: &str) -> Option<&'a Value> {
    let rank = |it: &Value| {
        let (its, issue) = (get_pystr(it, "task"), get_pystr(it, "issue"));
        let words: Vec<Value> = py_list(it.get("keywords")).into_iter().filter(truthy).collect();
        let named = (!issue.is_empty() && blob.contains(&lower(&issue)))
            || (!words.is_empty() && words.iter().all(|k| blob.contains(&lower(&pystr(k)))));
        (named, !its.is_empty() && lower(&its) == lower(task))
    };
    saved.iter().map(|it| (rank(it), it)).filter(|(r, _)| *r != (false, false)).max_by_key(|(r, _)| *r).map(|(_, it)| it)
}

/// `saved_knowledge_for_result`: the saved entry for the finding a tool result
/// investigates. Results that name no finding keep the one `prev` shows.
pub(crate) fn for_result(result: &Value, prev: &Value, saved: &[Value]) -> Option<Value> {
    let data = get_obj(result, "data");
    let named = data.and_then(|d| d.get("finding")).filter(|f| truthy(f)).or_else(|| result.get("finding"));
    let hit = match named.filter(|f| f.is_object() && truthy(f)) {
        Some(f) => for_finding(f, saved),
        None => prev.get("historical_knowledge")?.clone(),
    };
    is_saved(&hit).then_some(hit)
}

fn is_saved(hk: &Value) -> bool {
    hk.get("source").is_some_and(|s| s == "user")
}

/// `without_saved_knowledge` for an anonymized file: a saved label can name
/// tasks of another trace, which this trace's aliases do not cover. `None` when
/// there is nothing to leave out.
pub fn without_saved(payload: &Value) -> Option<Value> {
    get_obj(payload, "historical_knowledge").filter(|hk| is_saved(hk))?;
    let mut out = payload.clone();
    out.as_object_mut()?.shift_remove("historical_knowledge");
    Some(out)
}

/// `historical_knowledge_for_finding(finding, current=finding, user_catalog=saved)`:
/// the user's own entries win over the built-in catalog.
pub(crate) fn for_finding(finding: &Value, saved: &[Value]) -> Value {
    let task = str_or(finding, "task", "");
    let blob = lower(&format!("{} {} {task}", str_or(finding, "title", ""), str_or(finding, "text", "")));
    let Some(it) = best(saved, &task, &blob) else { return historical_knowledge_current(finding) };
    let part = |k: &str| get_pystr(it, k);
    // "typical" is the built-in catalog's, saved along with its fix.
    let build = Some(part("build")).filter(|b| b != "typical").unwrap_or_default();
    let current = metrics_from_mapping(finding);
    let mut message = format!("This resembles the {} issue", part("issue"));
    if !build.is_empty() {
        message += &format!(" seen in {build}");
    }
    if !part("fix").is_empty() {
        message += &format!(" — known fix: {}", part("fix"));
    }
    json!({
        "ok": true,
        "task": if task.is_empty() { part("task") } else { task },
        "previous_issue": part("issue"),
        "known_fix": part("fix"),
        "last_occurrence": build,
        "flags": rate_flags(&current, &it["metrics"]),
        "typical": it["metrics"],
        "current": current,
        "resembles_previous": true,
        "source": "user",
        "message": message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_finding_comes_back_for_the_same_task() {
        let payload = json!({
            "conclusion": "Mutex contention on CS[22]",
            "finding": {"title": "Blocking latency", "task": "CS[22]", "migrations": 12},
        });
        let mut e = entry_of(Some(&payload));
        assert_eq!((&e["issue"], &e["keywords"], &e["metrics"]), (&json!("Mutex contention on CS[22]"), &json!(["mutex", "contention"]), &json!({"migrations": 12.0})));
        label_entry(&mut e, "  ");
        assert_eq!(e["issue"], "Mutex contention on CS[22]", "an empty label keeps the old one");
        label_entry(&mut e, " Bus lock ");
        let saved = with_entry("not json", &e);
        assert_eq!(parse(&with_entry(&saved, &e)).len(), 1, "the same task and issue is saved once");

        let hk = for_finding(&json!({"title": "Late", "task": "cs[22]", "migrations": 47}), &parse(&saved));
        assert_eq!((&hk["source"], &hk["message"]), (&json!("user"), &json!("This resembles the Bus lock issue")));
        assert_eq!(hk["flags"], json!(["migrations 47 vs typical 12 (×3.9)"]));
        assert_eq!(for_finding(&json!({"title": "Late", "task": "X[1]"}), &parse(&saved))["message"], "No historical match");
        assert_eq!(entry_of(None)["issue"], "Saved finding");
    }

    #[test]
    fn the_entry_that_fits_best_is_named() {
        let f = |title: &str, text: &str, task: &str| json!({"title": title, "text": text, "task": task});
        let found = [
            f("Highest CPU consumers", "", "Med[151]"),
            f("Off-CPU / scheduling-delay candidates", "", "Med[151]"),
            f("Excessive core migration", "", "CS[10]"),
            f("Core Utilization balance", "One core is busier; see Excessive use.", ""),
        ];
        let mut saved: Vec<Value> = found.iter().map(|f| entry_of(Some(&json!({"finding": f})))).collect();
        for _ in 0..2 {
            for f in &found {
                assert_eq!(for_finding(f, &saved)["previous_issue"], f["title"]);
            }
            saved.reverse();
        }
        assert_eq!(for_finding(&found[0], &saved[1..2])["source"], "user", "another finding of the same task");
        assert_ne!(for_finding(&found[3], &saved[2..3])["source"], "user", "one shared word is not enough");
        let with = |k: &str, v: &str| {
            let mut e = saved[0].clone();
            e[k] = json!(v);
            e
        };
        assert_eq!(for_finding(&found[0], &[with("fix", "old"), with("fix", "new")])["known_fix"], "new", "the last one saved wins");
        assert_eq!(for_finding(&found[0], &[with("build", "typical")])["message"], "This resembles the Highest CPU consumers issue");
        assert_eq!(for_finding(&found[0], &[with("build", "v1.2")])["message"], "This resembles the Highest CPU consumers issue seen in v1.2");
    }

    #[test]
    fn a_match_stays_until_another_finding_is_named() {
        let finding = json!({"title": "Highest CPU consumers", "task": "Med[151]"});
        let saved = [entry_of(Some(&json!({"finding": finding})))];
        let hit = for_result(&json!({"data": {"finding": finding}}), &json!({}), &saved).unwrap();
        let shown = json!({"conclusion": "x", "historical_knowledge": hit});
        assert_eq!(for_result(&json!({"data": {}}), &shown, &saved), Some(hit));
        assert_eq!(for_result(&json!({"data": {"finding": {"title": "Late ISR"}}}), &shown, &saved), None);
        assert_eq!(for_result(&json!({}), &json!({"historical_knowledge": {"source": "catalog"}}), &saved), None);
        assert_eq!(without_saved(&shown), Some(json!({"conclusion": "x"})));
        assert_eq!(without_saved(&json!({"historical_knowledge": {"source": "catalog"}})), None);
    }
}
