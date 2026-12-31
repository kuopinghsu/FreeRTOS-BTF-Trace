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
fn exported_files_are_read_and_others_refused() {
    let inv = add_bookmark_titled("Mine", "E one");
    let text = dump_investigation(&inv);
    let old = text.replace("btf-viewer-investigation/2", "btf-viewer-investigation/1");
    let by_hand = r#"{"title": "Mine", "bookmarks": [{"type": "supporting", "title": "E one"}]}"#;
    for data in [&text, &format!("\u{feff}{text}"), &old, by_hand] {
        let got = parse_investigation_file(data).unwrap();
        assert_eq!((&got["title"], &got["bookmarks"][0]["title"]), (&json!("Mine"), &json!("E one")), "{data}");
        assert_eq!(got["bookmarks"].as_array().unwrap().len(), 1);
    }
    for data in [
        "not json at all",
        "",
        &text[..text.len() / 2],
        "[1, 2]",
        r#"{"cursors": [1, 2]}"#,
        r#"{"schema": "other", "bookmarks": []}"#,
        r#"{"bookmarks": [{"ns": 5, "label": "x"}]}"#,
        r#"{"schema": "btf-viewer-investigation/2", "analysis_range": {"start": 1}}"#,
        r#"{"schema": "btf-viewer-investigation/2", "bookmarks": 5}"#,
    ] {
        assert!(parse_investigation_file(data).is_err(), "{data}");
    }
}

fn add_bookmark_titled(title: &str, evidence: &str) -> Value {
    load_investigation(&json!({"title": title, "bookmarks": [{"type": "supporting", "title": evidence}]}))
}

#[test]
fn ai_provenance_is_kept_and_cleaned() {
    let card = json!({"source": EV_SOURCE_AI, "ai_provenance":
        {"model": "m1", "provider": null, "source_evidence_ids": ["e1", 2], "api_key": "k"}});
    let kept = normalize_evidence_card(&card, None).unwrap();
    assert_eq!(kept["ai_provenance"], json!({"model": "m1", "provider": "", "source_evidence_ids": ["e1", "2"]}));
    assert_eq!(normalize_evidence_card(&kept, None).unwrap(), kept);
    for raw in [
        json!({"source": EV_SOURCE_AI}),
        json!({"source": EV_SOURCE_AI, "ai_provenance": "x"}),
        json!({"source": EV_SOURCE_USER, "ai_provenance": {"model": "m1"}}),
    ] {
        assert!(normalize_evidence_card(&raw, None).unwrap().get("ai_provenance").is_none(), "{raw}");
    }
}

#[test]
fn a_suggested_question_has_no_markdown() {
    for reply in [
        "**Suggested question:** Why is T late?",
        "**Suggested question: Why is T late?**",
        "**Suggested question**: *Why is T late?*",
        "**Suggested question:**\n\nWhy is T late?",
        "__Suggested question:__ \"Why is **T** late?\"",
        "Suggested question: **Why is `T` late?**",
        "Suggested question: _Why is T late?_",
    ] {
        assert_eq!(parse_question_suggestion(reply), "Why is T late?", "{reply}");
    }
    assert_eq!(parse_question_suggestion("**Suggested question:** Why is _init_task late?"), "Why is _init_task late?");
    assert_eq!(parse_question_suggestion("**Suggested question:**"), "");
    assert_eq!(parse_question_suggestion("A general review."), "");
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

/// Two evidence cards and a hypothesis.
fn numbered() -> Value {
    load_investigation(&json!({"title": "Why late?", "bookmarks": [
        {"type": "supporting", "title": "Migrations 42"},
        {"type": "supporting", "title": "Wait 5 ms"},
        {"type": "hypothesis", "title": "Lock is held"}]}))
}

fn field(v: &Value, k: &str) -> Vec<String> {
    v["operations"].as_array().unwrap().iter().map(|o| o[k].as_str().unwrap_or("").to_string()).collect()
}

#[test]
fn the_digest_numbers_the_cards() {
    let inv = numbered();
    let d = collaborate_digest(&collaborate_context(&inv, "draft_hypotheses", None, None, None));
    for line in ["- E1 _[User note]_ Migrations 42", "- E2 _[User note]_ Wait 5 ms", "- H1 Lock is held"] {
        assert!(d.contains(line), "{d}");
    }
    // A selection keeps the numbers of the whole list.
    let only = [ids(&inv)[1].clone()];
    let d = collaborate_digest(&collaborate_context(&inv, "review_investigation", None, Some(&only), None));
    assert!(d.contains("**Evidence (1)**") && d.contains("- E2 _[") && !d.contains("E1"), "{d}");
}

#[test]
fn cited_numbers_find_their_cards() {
    let inv = numbered();
    let v = validate_proposal(
        &inv,
        &json!({"operations": [
            {"op": "add", "role": "hypothesis", "title": "Bounce", "evidence_ids": ["E1", "[e2]"]},
            {"op": "update", "bookmark_id": "E2", "changes": {"note": "waits for the lock"}},
            {"op": "link", "from": "E1", "to": "H1", "relation": "supports"},
            {"op": "add", "role": "supporting", "title": "x", "evidence_ids": "E1"},
            {"op": "update", "bookmark_id": "E3", "changes": {"note": "x"}},
            {"op": "add", "role": "hypothesis", "title": "y", "evidence_ids": ["E9"]}]}),
        None,
        false,
    );
    assert_eq!(field(&v, "status"), [OP_OK, OP_OK, OP_OK, OP_OK, OP_REJECTED, OP_OK]);
    assert_eq!(field(&v, "reason"), ["", "", "", "", "unknown bookmark_id", "unknown evidence id: E9"]);
    let (out, applied, _) = apply_proposal(&inv, &v, None, true, None, "NOW");
    assert_eq!(applied, [0, 1, 2, 3, 5]);
    let id = ids(&inv);
    let mark = |title: &str| out["bookmarks"].as_array().unwrap().iter().find(|b| b["title"] == title).unwrap().clone();
    let new = mark("Bounce")["id"].as_str().unwrap().to_string();
    let links: Vec<_> = out["links"].as_array().unwrap().iter().map(|l| (l["from"].as_str().unwrap(), l["to"].as_str().unwrap())).collect();
    assert_eq!(links, [(id[0].as_str(), new.as_str()), (&id[1], &new), (&id[0], &id[2])]);
    assert_eq!(mark("Wait 5 ms")["note"], "waits for the lock");
    assert_eq!(mark("x")["evidence"]["ai_provenance"]["source_evidence_ids"], json!([id[0]]));
}

#[test]
fn numbers_keep_the_cards_they_were_sent_with() {
    let inv = numbered();
    let id = ids(&inv);
    let reply = json!({"operations": [
        {"op": "link", "from": "E2", "to": "H1", "relation": "supports"},
        {"op": "link", "from": "E1", "to": "H1", "relation": "supports"}]});
    let got = proposal_with_bookmark_ids(&reply, &investigation_sections(&inv, None));
    // The first card is deleted before the answer arrives.
    let v = validate_proposal(&remove_bookmark(&inv, &id[0]), &got, None, false);
    assert_eq!(field(&v, "status"), [OP_OK, OP_REJECTED]);
    assert_eq!((field(&v, "from"), field(&v, "to")), (vec![id[1].clone(), id[0].clone()], vec![id[2].clone(); 2]));
    assert_eq!(proposal_with_bookmark_ids(&Value::Null, &Value::Null), json!({}));
}

#[test]
fn a_conclusion_needs_no_bookmark() {
    let prop = json!({"operations": [{"op": "update", "changes": {"conclusion": "Low misses because of X"}}]});
    let v = validate_proposal(&numbered(), &prop, None, false);
    assert_eq!(field(&v, "status"), [OP_OK]);
    let (out, applied, _) = apply_proposal(&numbered(), &v, None, true, None, "NOW");
    assert_eq!((applied, &out["conclusion"]), (vec![0], &json!("Low misses because of X")));
    // One that is there already is replaced only when the user confirms it.
    let v = validate_proposal(&out, &prop, None, false);
    assert_eq!((field(&v, "status"), field(&v, "reason")), (vec![OP_CONFIRM.to_string()], vec!["replaces a conclusion".to_string()]));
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
