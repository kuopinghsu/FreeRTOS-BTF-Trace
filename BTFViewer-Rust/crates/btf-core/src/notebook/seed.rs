//! Seeding an investigation from Analysis Findings: the Findings-triage case
//! bridge, the Question step's "Start from a finding" picker and the
//! "Start from current Findings" scaffold (`investigation_notebook.py`).
use super::model::{empty_investigation, try_add_bookmark, try_new_investigation, unchanged};
use super::py::*;
use super::*;
use serde_json::{json, Value};
use std::collections::HashSet;

/// `_SEV_RANK.get(str(f.get("severity")), 3)`.
fn sev_rank(f: &Value) -> u8 {
    match pystr(g(f, "severity")).as_str() {
        "error" => 0,
        "warning" => 1,
        "info" => 2,
        _ => 3,
    }
}

/// `investigation_from_case(*, case_finding_ids, findings, ...)` — see
/// [`investigation_from_case`].
pub fn try_investigation_from_case(
    case_finding_ids: &[String],
    findings: &[Value],
    trace_identity: Option<&Value>,
    analysis_range: Option<&Value>,
    title: &str,
) -> PyResult<Value> {
    let want: Vec<String> = case_finding_ids.iter().map(|x| strip(x).to_string()).filter(|x| !x.is_empty()).collect();
    let mut by_id: std::collections::HashMap<String, &Value> = std::collections::HashMap::new();
    for f in findings.iter().filter(|f| f.is_object()) {
        by_id.insert(s_or(g(f, "id")), f);
    }
    let ti = trace_identity.filter(|t| truthy(t)).cloned().unwrap_or_else(|| json!({}));
    let mut inv = try_new_investigation(if title.is_empty() { "Investigation" } else { title }, Some(&ti), analysis_range)?;
    for fid in &want {
        let Some(f) = by_id.get(fid).copied().filter(|f| truthy(f)) else {
            continue;
        };
        let mut refs = vec![obj(vec![
            ("kind", json!(REF_FINDING)),
            ("rule_id", json!(s_chain(f, &["rule_id"], fid))),
            ("label", json!(s_chain(f, &["title", "observation"], fid))),
        ])];
        for ent in iter_or_empty(g(f, "entities"))? {
            let e = pystr(&ent);
            refs.push(json!({"kind": REF_ENTITY, "entity": e, "label": e}));
        }
        let rng = g(f, "affected_range");
        if rng.is_object() && not_none(g(rng, "start")) {
            refs.push(json!({"kind": REF_RANGE, "range": rng, "label": "evidence window"}));
        }
        let metric = strip(&s_or(g(f, "inspect"))).to_string();
        if !metric.is_empty() {
            refs.push(json!({"kind": REF_METRIC, "metric": metric, "label": metric}));
        }
        let title_default = match f.get("title") {
            Some(t) => pystr(t),
            None => String::new(),
        };
        let btype = if pystr(g(f, "severity")) == "info" && lower(&title_default).contains("no findings") {
            BM_CONTRADICTING
        } else {
            BM_SUPPORTING
        };
        inv = try_add_bookmark(
            &inv,
            btype,
            &s_chain(f, &["observation", "title"], fid),
            &s_or(g(f, "text")),
            Some(&Value::Array(refs)),
            "",
            None,
        )?;
    }
    Ok(inv)
}

/// `investigation_from_case(*, case_finding_ids, findings,
/// trace_identity=None, analysis_range=None, title="")`: each cased finding
/// becomes a supporting-evidence bookmark referencing its `rule_id`,
/// entities, range and metric (the "no findings" info sentinel becomes
/// contradicting). Fallback when Python would raise: an empty investigation
/// titled like the case.
pub fn investigation_from_case(
    case_finding_ids: &[String],
    findings: &[Value],
    trace_identity: Option<&Value>,
    analysis_range: Option<&Value>,
    title: &str,
) -> Value {
    try_investigation_from_case(case_finding_ids, findings, trace_identity, analysis_range, title).unwrap_or_else(|_| {
        new_investigation(if title.is_empty() { "Investigation" } else { title }, trace_identity, analysis_range)
    })
}

/// `top_findings_for_start(findings, limit=3)`: the top `limit` findings
/// (dedup by rule_id / ruleId / id, severity-ranked, the "no findings" info
/// sentinel excluded), as the original finding objects.
pub fn top_findings_for_start(findings: Option<&[Value]>, limit: i64) -> Vec<Value> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut rows: Vec<&Value> = Vec::new();
    for f in findings.unwrap_or(&[]) {
        if !f.is_object() {
            continue;
        }
        if pystr(g(f, "severity")) == "info" && lower(&s_or(g(f, "title"))).contains("no findings") {
            continue;
        }
        let rule_id = strip(&s_chain(f, &["rule_id", "ruleId", "id"], "")).to_string();
        if rule_id.is_empty() || seen.contains(&rule_id) {
            continue;
        }
        seen.insert(rule_id);
        rows.push(f);
    }
    rows.sort_by_key(|f| sev_rank(f));
    rows.into_iter().take(limit.max(0) as usize).cloned().collect()
}

/// `scaffold_investigation_from_findings(inv, *, ...)` — see
/// [`scaffold_investigation_from_findings`].
pub fn try_scaffold_investigation_from_findings(
    inv: &Value,
    findings: Option<&[Value]>,
    cursor_range: Option<&Value>,
    limit: i64,
    include_info: bool,
) -> PyResult<Value> {
    let mut out = if inv.is_object() { inv.clone() } else { empty_investigation() };
    let was_empty = !truthy(g(&out, "bookmarks"));
    let mut already: HashSet<String> = HashSet::new();
    for b in iter_or_empty(g(&out, "bookmarks"))? {
        for r in iter_or_empty(get(&b, "refs")?)? {
            if eq_str(get(&r, "kind")?, REF_FINDING) && truthy(g(&r, "rule_id")) {
                already.insert(pystr(g(&r, "rule_id")));
            }
        }
    }
    let mut rows: Vec<&Value> = findings.unwrap_or(&[]).iter().filter(|f| f.is_object()).collect();
    if !include_info {
        rows.retain(|f| {
            let s = g(f, "severity");
            (if truthy(s) { pystr(s) } else { "info".to_string() }) != "info"
        });
    }
    rows.sort_by_key(|f| sev_rank(f));
    let cursor = cursor_range.filter(|c| c.is_object() && not_none(g(c, "start")));
    let mut added = 0i64;
    for f in rows {
        if added >= limit {
            break;
        }
        let rule_id = strip(&s_chain(f, &["rule_id", "id"], "")).to_string();
        if rule_id.is_empty() || already.contains(&rule_id) {
            continue;
        }
        already.insert(rule_id.clone());
        let mut refs = vec![obj(vec![
            ("kind", json!(REF_FINDING)),
            ("rule_id", json!(rule_id)),
            ("label", json!(s_chain(f, &["title"], &rule_id))),
        ])];
        for ent in iter_or_empty(g(f, "entities"))? {
            let e = pystr(&ent);
            refs.push(json!({"kind": REF_ENTITY, "entity": e, "label": e}));
        }
        let mut rng = g(f, "affected_range");
        if !(rng.is_object() && not_none(g(rng, "start"))) {
            rng = cursor.unwrap_or(&NULL);
        }
        if truthy(rng) {
            refs.push(json!({
                "kind": REF_RANGE,
                "range": {"start": idx(rng, "start")?, "end": idx(rng, "end")?},
                "label": "evidence window",
            }));
        }
        let metric = strip(&s_chain(f, &["inspect", "inspect_href"], "")).to_string();
        if !metric.is_empty() {
            refs.push(json!({"kind": REF_METRIC, "metric": metric, "label": metric}));
        }
        out = try_add_bookmark(
            &out,
            BM_OBSERVATION,
            &s_chain(f, &["title", "observation"], &rule_id),
            &s_chain(f, &["text", "impact"], ""),
            Some(&Value::Array(refs)),
            "",
            None,
        )?;
        added += 1;
    }
    if was_empty {
        out = try_add_bookmark(
            &out,
            BM_HYPOTHESIS,
            "Likely cause — edit this",
            "What single explanation best fits the observations above? Link the observations that support it.",
            None,
            "",
            None,
        )?;
        out = try_add_bookmark(
            &out,
            BM_VERIFICATION,
            "How to confirm — edit this",
            "Which measurement, cursor window, or experiment would confirm or rule out the hypothesis?",
            None,
            "",
            None,
        )?;
    }
    Ok(out)
}

/// `scaffold_investigation_from_findings(inv, *, findings=None,
/// cursor_range=None, limit=8, include_info=False)`: every actionable
/// finding not yet referenced becomes an Observation (finding / entity /
/// range / metric refs; `cursor_range` stands in for a missing
/// `affected_range`); an empty notebook also gets a Hypothesis and a
/// Verification-step stub. Safe to re-run. Fallback when Python would raise:
/// `inv` unchanged.
pub fn scaffold_investigation_from_findings(
    inv: &Value,
    findings: Option<&[Value]>,
    cursor_range: Option<&Value>,
    limit: i64,
    include_info: bool,
) -> Value {
    try_scaffold_investigation_from_findings(inv, findings, cursor_range, limit, include_info)
        .unwrap_or_else(|_| unchanged(inv))
}
