//! Unit tests for the notebook model (expected values were produced by the
//! Python reference; the full parity corpus lives in tools/notebook_parity.sh).
use super::ai::*;
use super::refs::entity_bare;
use super::*;
use crate::ai::pyjson::{self, Opts};
use serde_json::{json, Value};

fn ids(inv: &Value) -> Vec<String> {
    inv["bookmarks"].as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap().to_string()).collect()
}

fn sample() -> Value {
    let inv = new_investigation("Mutex wait", Some(&json!({"hash": "h1", "file": "a.btf"})), None);
    let inv = add_bookmark(&inv, "observation", "Duplicate", "", None, "", None);
    let inv = add_bookmark(&inv, "observation", "Duplicate", "", None, "", None);
    let inv = add_bookmark(&inv, "hypothesis", "互斥鎖 🔥", "", None, "", None);
    let refs = json!([{"kind": "metric", "metric": "Blocking latency"}]);
    add_evidence(
        &inv,
        &AddEvidenceArgs {
            title: "Wait 5 ms",
            source: EV_SOURCE_STATISTICS,
            kind: EV_KIND_MEASURED,
            value: &json!("5"),
            unit: "ms",
            refs: Some(&refs),
            ..Default::default()
        },
    )
}

#[test]
fn bookmarks_slug_and_evidence_card() {
    let inv = sample();
    assert_eq!(ids(&inv), ["observation-duplicate", "observation-duplicate-2", "hypothesis", "supporting-wait-5-ms"]);
    assert_eq!(
        pyjson::dumps(&inv["bookmarks"][3], Opts::DEFAULT_UTF8),
        r#"{"id": "supporting-wait-5-ms", "type": "supporting", "title": "Wait 5 ms", "note": "", "refs": [{"kind": "metric", "label": "", "metric": "Blocking latency"}], "seq": 4, "evidence": {"source": "Statistics", "kind": "measured", "author": "user", "trace_id": "", "task": "", "core": "", "unit": "ms", "hypothesis_id": "", "created_at": "", "updated_at": "", "value": 5.0, "scope": null}}"#
    );
    assert_eq!(derive_status(&inv), NB_STATUS_OPEN);
    let moved = move_bookmark(&inv, "supporting-wait-5-ms", -1, Some(EVIDENCE_BOOKMARK_TYPES));
    assert_eq!(ids(&moved), ["observation-duplicate", "supporting-wait-5-ms", "hypothesis", "observation-duplicate-2"]);
    // Inputs are never mutated.
    assert_eq!(ids(&inv)[1], "observation-duplicate-2");
}

#[test]
fn dump_load_round_trip() {
    let text = dump_investigation(&new_investigation("x", None, None));
    assert_eq!(
        text,
        "{\n  \"analysis_range\": null,\n  \"bookmarks\": [],\n  \"conclusion\": \"\",\n  \"links\": [],\n  \"next_seq\": 1,\n  \"schema\": \"btf-viewer-investigation/2\",\n  \"status\": \"open\",\n  \"title\": \"x\",\n  \"trace_identity\": {},\n  \"unresolved_questions\": [],\n  \"updated_at\": \"\"\n}"
    );
    let inv = sample();
    assert_eq!(load_investigation_str(&dump_investigation(&inv)), load_investigation(&inv));
    // Python raises KeyError for a start-only analysis_range; the infallible
    // form falls back to loading without it.
    let raw = json!({"analysis_range": {"start": 5}});
    assert_eq!(try_load_investigation(&raw).unwrap_err(), PyErr::KeyError);
    assert_eq!(load_investigation(&raw)["analysis_range"], Value::Null);
}

#[test]
fn history_undo_redo() {
    let h = push_notebook_state(None, &new_investigation("a", None, None), 100);
    let h = push_notebook_state(Some(&h), &new_investigation("b", None, None), 100);
    let st = notebook_history_state(Some(&notebook_undo(Some(&h))));
    assert_eq!(st["can_undo"], json!(false));
    assert_eq!(st["can_redo"], json!(true));
    assert_eq!(st["current"]["title"], json!("a"));
    assert_eq!((st["count"].clone(), st["index"].clone()), (json!(2), json!(0)));
    let st = notebook_history_state(Some(&notebook_redo(Some(&notebook_undo(Some(&h))))));
    assert_eq!(st["current"]["title"], json!("b"));
}

#[test]
fn proposal_extract_validate_apply() {
    let text = "Here:\n- ```json\n{\"schema\": \"btf-viewer-nb-proposal/1\", \"summary\": \"S\", \"operations\": [{\"op\": \"add\", \"role\": \"supporting\", \"title\": \"T\"}]}\n```";
    assert_eq!(
        extract_notebook_proposal(text),
        Some(json!({"schema": "btf-viewer-nb-proposal/1", "summary": "S", "operations": [{"op": "add", "role": "supporting", "title": "T"}]}))
    );
    assert!(looks_like_truncated_proposal("```json\n{\"schema\": \"btf-viewer-nb-proposal/1\", \"summ"));
    assert_eq!(parse_question_suggestion("Suggested question:  \"Why is CS[22] late?\"  "), "Why is CS[22] late?");

    let inv = sample();
    let prop = json!({"schema": PROPOSAL_SCHEMA, "operations": [
        {"op": "add", "role": "supporting", "title": "T", "kind": "measured"},
        {"op": "remove", "bookmark_id": "observation-duplicate"},
        {"op": "delete"}]});
    let v = validate_proposal(&inv, &prop, None, false);
    let st: Vec<&str> = v["operations"].as_array().unwrap().iter().map(|o| o["status"].as_str().unwrap()).collect();
    assert_eq!(st, [OP_OK, OP_CONFIRM, OP_REJECTED]);
    let (out, applied, skipped) = apply_proposal(&inv, &v, None, true, None, "NOW");
    assert_eq!((applied, skipped), (vec![0], vec![1, 2]));
    assert_eq!(ids(&out).last().unwrap(), "supporting-t");
    let (out, applied, _) = apply_proposal(&inv, &v, None, true, Some(&[1]), "NOW");
    assert_eq!(applied, vec![0, 1]);
    assert_eq!(ids(&out)[0], "observation-duplicate-2");
}

#[test]
fn references_and_chains() {
    assert_eq!(
        trace_identity(None, "x.btf"),
        json!({"file": "x.btf", "hash": "", "time_scale": "", "event_count": 0, "span": null})
    );
    for (raw, bare) in [
        ("[0/1]Worker[8]", "Worker"),
        ("\x001\x00Timer", "Timer"),
        ("Svc (sub) [9]", "Svc (sub)"),
        ("Worker[8]\n", "Worker"),
        ("[2]", ""),
        (" A ", "A"),
    ] {
        assert_eq!(entity_bare(raw), bare, "{raw:?}");
    }
    let inv = add_bookmark(&sample(), "conclusion", "C", "", None, "", None);
    let inv = link_bookmarks(&inv, "supporting-wait-5-ms", "conclusion-c", "supports");
    assert_eq!(
        conclusion_evidence_chains(&inv),
        json!([{"conclusion_id": "conclusion-c", "title": "C",
                "evidence": [{"id": "supporting-wait-5-ms", "type": "supporting", "title": "Wait 5 ms"}],
                "grounded": true}])
    );
}

/// The largest number a damaged file can hold does not stop it.
#[test]
fn the_running_number_does_not_overflow() {
    let inv = load_investigation(&json!({"bookmarks": [{"id": "a", "title": "A", "seq": i64::MAX}]}));
    assert_eq!(inv["next_seq"], json!(i64::MAX));
    let inv = try_add_bookmark(&inv, "observation", "B", "", None, "", None).unwrap();
    assert_eq!(inv["bookmarks"].as_array().unwrap().len(), 2);
}
