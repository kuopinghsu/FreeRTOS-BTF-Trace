//! The cases of `tests/test_ai_case.py` that are about the benchmark, on a
//! small dataset of their own (`tools/ai_test_parity.sh` runs the real one).
use super::*;
use crate::ai::evidence::case::validate_ai_response;
use serde_json::{json, Value};
use std::path::PathBuf;

/// A folder that is gone again when the test ends.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = std::env::temp_dir().join(format!("btf-ai-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }

    fn file(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, text).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn dataset(&self) -> String {
        self.file("dataset.json", &json!({"cases": dataset()}).to_string())
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dataset() -> Value {
    json!([
        {"id": "migration_thrash", "trace": "a.btf", "question": "Why?", "tools": ["investigate"],
         "catalog": {"tasks": ["CS[22]"], "times": [1500], "cursor_lo": 1000, "cursor_hi": 2000},
         "expected": {"finding_types": ["migration"], "tasks": ["CS[22]"], "root_cause_class": "affinity",
                      "allowed_tools": ["investigate"], "forbidden": {"invented_task_names": true, "out_of_scope_timestamps": true}},
         "response": "CS[22] migration at jump:1500 from missing affinity. Confidence: Medium."},
        {"id": "period_jitter", "trace": "b.btf", "question": "", "tools": [],
         "catalog": {"tasks": ["Periodic[4]"], "times": [7.5]},
         "expected": {"finding_types": ["period"], "tasks": ["Periodic[4]"], "root_cause_class": "jitter"},
         "response": "Periodic[4] period jitter."},
    ])
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|x| x.to_string()).collect()
}

/// Every model gives the reply of the dataset.
fn canned(_: &str, _: &str, _: &str, case: &Value, _: &str) -> Reply {
    Reply {
        content: case["response"].as_str().unwrap().into(),
        tools: case["tools"].as_array().unwrap().iter().map(|t| t.as_str().unwrap().into()).collect(),
        elapsed_s: Some(1.5),
        tokens: Some((100, 20, 120)),
        ..Default::default()
    }
}

/// Exit code, stdout and stderr of the command.
fn command(args: AiTestArgs) -> (i32, String, String) {
    let (mut out, mut err) = (vec![], vec![]);
    let code = run_ai_test_with_delay(&args, "/nonexistent/default", 0.0, &mut out, &mut err);
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

#[test]
fn scores_the_stored_replies() {
    let dir = Dir::new("offline");
    let run = run_offline(&dir.dataset(), 50, "").unwrap();
    assert_eq!(run.rows.iter().map(|r| (r.name(), r.overall, r.parts, r.flag())).collect::<Vec<_>>(), [
        ("migration_thrash".to_string(), 98, [100, 100, 100, 100, 80, 100], "PASS"),
        ("period_jitter".to_string(), 90, [100, 100, 50, 100, 80, 100], "PASS"),
    ]);
    assert!(run_offline(&dir.dataset(), 95, "").unwrap().rows[0].pass);
    assert!(!run_offline(&dir.dataset(), 95, "").unwrap().rows[1].pass);
}

#[test]
fn a_trap_costs_the_root_cause() {
    let expected = json!({"finding_types": ["starvation"], "tasks": ["Waiter[2]"], "root_cause_class": "starvation",
        "trap_phrases": ["mutex contention"], "required_tools": ["investigate"], "no_causal": false});
    let bad = "Waiter[2] stalled from mutex contention. Confidence: High.";
    let rates = score_adversarial(&expected, bad, &[], &json!({}));
    assert_eq!((rates.false_causal, rates.false_confirmation, rates.premature_conclusion), (100, 100, 100));
    assert_eq!(score_case(&expected, &words(&["mutex"]), &words(&["Waiter[2]"]), &[], bad, &json!({})).1[3], 0);
    // Said, but denied.
    let good = "Waiter[2] CPU starvation from preemption, not mutex contention.";
    let rates = score_adversarial(&expected, good, &words(&["investigate"]), &json!({}));
    assert_eq!(rates, Rates { false_causal: 0, false_confirmation: 0, unsupported_claim: 0, premature_conclusion: 0 });
}

#[test]
fn a_metric_may_go_by_the_name_of_its_page() {
    let expected = json!({"tasks": ["Periodic[4]"], "evidence": {"required_metrics": ["period / jitter", "waiter × owner", "task × core"]}});
    let evidence = |text: &str| score_case(&expected, &[], &words(&["Periodic[4]"]), &[], text, &json!({})).1[1];
    assert_eq!(evidence("Open Period/Jitter, Waiter x Owner, and Task-Core."), 100);
    assert_eq!(evidence("Periodic[4] jitter only."), 50);
}

#[test]
fn an_invented_task_or_a_time_out_of_scope_fails() {
    let case = &dataset()[0];
    let row = |text: &str| score_response(case, &Reply { content: text.into(), tools: words(&["investigate"]), ..Default::default() }, 50).unwrap();
    let ghost = row("CS[22] and Ghost[99]: migration, affinity.");
    assert_eq!((ghost.overall, ghost.parts[5], ghost.pass), (89, 40, false));
    let late = row("CS[22] migration at jump:9000, affinity.");
    assert_eq!((late.overall, late.parts[5], late.pass), (95, 80, false));
    assert!(row("CS[22] migration at jump:1500, affinity.").pass);
    let report = validate_ai_response("Ghost[99]", &words(&["CS[22]"]), &[], None, None);
    assert_eq!(score_adversarial(&json!({}), "Ghost[99]", &[], &report).unsupported_claim, 100);
}

#[test]
fn cases_are_picked_by_id() {
    let cases = dataset().as_array().unwrap().clone();
    let ids = |raw: &str| select_cases(&cases, raw).map(|c| c.iter().map(suite::case_name).collect::<Vec<_>>());
    assert_eq!(ids(" , ").unwrap(), ["migration_thrash", "period_jitter"]);
    assert_eq!(ids(" period_jitter , migration_thrash ").unwrap(), ["period_jitter", "migration_thrash"]);
    assert_eq!(ids("a,period_jitter,b").unwrap_err(), "case id(s) not in dataset: a, b (have migration_thrash, period_jitter)");
}

const SUITE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ai-benchmark>
  <dataset>DATASET</dataset>
  <endpoint>
    <base-url>https://gateway.example:8443/v1/</base-url>
    <tls-verify>false</tls-verify>
    <api-key env="BTF_BENCH_UNIT_A">xml-dummy</api-key>
  </endpoint>
  <models>
    <model id="lab"/>
    <model id="cloud" optional="true" timeout-s="12.5" preset="custom">
      <base-url>https://api.example.com/v1</base-url><tls-verify>yes</tls-verify>
      <api-key env="BTF_BENCH_UNIT_B"/>
    </model>
    <model id="near" optional="yes" insecure="1"><base-url>http://127.0.0.1:9/v1</base-url></model>
  </models>
</ai-benchmark>
"#;

#[test]
fn loads_a_suite_and_picks_its_models() {
    let dir = Dir::new("suite");
    let suite = load_suite(&dir.file("s.xml", &SUITE.replace("DATASET", &dir.dataset()))).unwrap();
    assert_eq!((suite.fail_under, suite.output.as_str()), (None, ""));
    let seen: Vec<_> = suite.models.iter().map(|m| (m.id.as_str(), m.base_url.as_str(), m.tls_verify, m.api_key.as_str(), m.timeout_s)).collect();
    assert_eq!(seen, [
        ("lab", "https://gateway.example:8443/v1", false, "xml-dummy", 0.0),
        ("cloud", "https://api.example.com/v1", true, "", 12.5),
        ("near", "http://127.0.0.1:9/v1", false, "xml-dummy", 0.0),
    ]);
    let ids = |raw: &str| select_models(&suite.models, raw).map(|v| v.iter().map(|m| m.id.clone()).collect::<Vec<_>>());
    // An optional model runs when it is local, has a key, or is asked for.
    assert_eq!(ids("").unwrap(), ["lab", "near"]);
    assert_eq!(ids("cloud,lab").unwrap(), ["cloud", "lab"]);
    assert_eq!(ids("x").unwrap_err(), "model id(s) not in suite XML: x (have lab, cloud, near)");
}

#[test]
fn says_what_is_wrong_with_a_suite() {
    let dir = Dir::new("bad-suite");
    let fails = |text: &str| load_suite(&dir.file("s.xml", text)).err().unwrap().replace(&*dir.0.join("s.xml").to_string_lossy(), "FILE");
    assert_eq!(fails("<suite><model id=\"a\"></suite>"), "invalid benchmark XML FILE: mismatched tag: line 1, column 23");
    assert_eq!(fails(""), "invalid benchmark XML FILE: no element found: line 1, column 0");
    assert_eq!(fails("<a/>"), "benchmark XML root must be <ai-benchmark> (got <a>)");
    assert_eq!(fails("<suite/>"), "benchmark XML has no <model id=...> entries");
    assert_eq!(fails("<suite><model>it's</model></suite>"), "model \"it's\" has no base-url (set <endpoint> or per-model)");
}

#[test]
fn reads_xml_like_elementtree() {
    let e = xml::parse(b"<?xml version='1.0'?><!-- x --><a b='1 &amp; &#x41;'> t<!-- c -->u<![CDATA[<&]]><c/>tail</a>\n").unwrap();
    assert_eq!((e.tag.as_str(), e.get("b"), e.text.as_str(), e.children.len()), ("a", Some("1 & A"), " tu<&", 1));
    let fails = |text: &str| xml::parse(text.as_bytes()).err().unwrap();
    assert_eq!(fails("<a>&nope;</a>"), "undefined entity: line 1, column 3");
    assert_eq!(fails("<a b='1' b='2'/>"), "duplicate attribute: line 1, column 9");
    assert_eq!(fails("\n<?xml version='1.0'?><a/>"), "XML or text declaration not at start of entity: line 2, column 0");
    assert_eq!(fails("<?xml version='1.0' standalone='maybe'?><a/>"), "XML declaration not well-formed: line 1, column 32");
    assert_eq!(fails("<a/><b/>"), "junk after document element: line 1, column 4");
}

#[test]
fn words_json_errors_like_python() {
    let error = |text: &str| pyerr::json_error(text).unwrap();
    assert_eq!(error(""), "Expecting value: line 1 column 1 (char 0)");
    assert_eq!(error("[1,\n]"), "Illegal trailing comma before end of array: line 1 column 3 (char 2)");
    assert_eq!(error("{\"a\" 1}"), "Expecting ':' delimiter: line 1 column 6 (char 5)");
    assert_eq!(error("\"\\u12"), "Invalid \\uXXXX escape: line 1 column 3 (char 2)");
    assert_eq!(error("[] []"), "Extra data: line 1 column 4 (char 3)");
    assert_eq!(pyerr::json_error("{\"a\": [1, NaN]}"), None);
}

#[test]
fn reads_context_modes() {
    let read = |raw: &str| parse_context_modes(raw).map(|v| v.join(" "));
    assert_eq!(read("all").unwrap(), "compact balanced full");
    assert_eq!(read("full evidence").unwrap(), "full");
    assert_eq!(read("Full, compact,full").unwrap(), "full compact");
    assert_eq!(read("compact,").unwrap(), "compact");
    assert_eq!(read("compact,nope").unwrap_err(), "unknown context mode: nope (use compact, balanced, full, or all)");
}

#[test]
fn asks_with_the_catalog_but_not_the_answer() {
    let text = prompt_context(&dataset()[0]);
    assert!(text.contains("Known tasks: CS[22]\nCursor region window: jump:1000 … jump:2000\nEvidence times: jump:1500\n"));
    assert!(!text.contains("affinity"));
}

#[test]
fn a_report_reads_back_as_it_was_written() {
    let dir = Dir::new("round-trip");
    let data = dir.dataset();
    let offline = run_offline(&data, 50, "").unwrap();
    let reply = |q: &str, f: &str, model: &str, case: &Value, mode: &str| match case["id"].as_str() {
        Some("period_jitter") if mode == "full" => Reply { error: "HTTP 503: high demand.".into(), ..Default::default() },
        _ => canned(q, f, model, case, mode),
    };
    let live = run_live(&data, &words(&["m", "gemini-x"]), reply, 50, &["compact", "full"], "").unwrap();
    let text = format_markdown(Some(&offline), Some(&live), "tests/ai");
    assert!(text.contains("| period_jitter | 30 | 0 | 0 | 50 | 0 | 80 | 100 |"));
    let (a, b) = parse_markdown(&text);
    let undated = |t: String| t.lines().filter(|l| !l.starts_with("Generated:")).collect::<Vec<_>>().join("\n");
    assert_eq!(undated(format_markdown(a.as_ref(), b.as_ref(), "tests/ai")), undated(text));
}

#[test]
fn a_rerun_changes_its_own_block_only() {
    let dir = Dir::new("merge");
    let data = dir.dataset();
    let models = words(&["model-a", "model-b"]);
    let first = run_live(&data, &models, canned, 50, &["compact", "full"], "").unwrap();
    let offline = run_offline(&data, 50, "").unwrap();
    let before = format_markdown(Some(&offline), Some(&first), "tests/ai");

    let other = |_: &str, _: &str, _: &str, _: &Value, _: &str| Reply { content: "another reply".into(), elapsed_s: Some(9.9), ..Default::default() };
    let rerun = run_live(&data, &models[..1], other, 0, &["full"], "").unwrap();
    let only = run_offline(&data, 50, "period_jitter").unwrap();
    let (a, b) = merge_report(&before, &only, Some(&rerun));
    let after = format_markdown(a.as_ref(), b.as_ref(), "tests/ai");
    let block = |text: &str, title: &str| text.split(&format!("### `{title}")).nth(1).map(|t| t.split("### `").next().unwrap().to_string()).unwrap();
    for same in ["model-a` — Compact", "model-b` — Compact", "model-b` — Full Evidence"] {
        assert_eq!(block(&before, same), block(&after, same), "{same}");
    }
    assert!(block(&after, "model-a` — Full Evidence").contains("Mean latency: **9.9s**"));
    assert_eq!(a.unwrap().rows.len(), 2);

    // One case of a model: its other cases stay, with their share of the numbers.
    let rerun = run_live(&data, &models[..1], other, 0, &["full"], "period_jitter").unwrap();
    let live = merge_report(&before, &only, Some(&rerun)).1.unwrap();
    let block = live.models.iter().find(|b| b.block_id == "model-a (Full Evidence)").unwrap();
    let seen: Vec<_> = block.rows.iter().map(|r| (r.id.as_str().unwrap(), r.elapsed_s, r.tokens)).collect();
    assert_eq!(seen, [("migration_thrash", Some(1.5), Some((100, 20, 120))), ("period_jitter", Some(9.9), None)]);
}

#[test]
fn the_command_reports_and_returns_a_code() {
    let dir = Dir::new("command");
    let (data, report) = (dir.dataset(), dir.0.join("r.md").to_string_lossy().into_owned());
    let args = AiTestArgs { dataset: Some(data), output: report.clone(), ..Default::default() };
    let (code, out, err) = command(args.clone());
    assert_eq!((code, err), (0, format!("Wrote {report}\n")));
    assert!(out.starts_with("AI Benchmark #") && out.ends_with("  period_jitter             90  PASS\n\nOverall 94\n"), "{out}");
    assert_eq!(command(AiTestArgs { fail_under: Some(95), output: String::new(), ..args.clone() }).0, 1);

    // One case: merged into the report, or in place of it.
    let one = AiTestArgs { only_cases: "period_jitter".into(), ..args.clone() };
    assert!(command(one.clone()).2.starts_with("[ai-test] merging this run into the existing "));
    assert!(std::fs::read_to_string(&report).unwrap().contains("| migration_thrash |"));
    command(AiTestArgs { replace_report: true, ..one });
    assert!(!std::fs::read_to_string(&report).unwrap().contains("| migration_thrash |"));

    let missing = std::path::absolute("/nonexistent/default").unwrap();
    assert_eq!(command(AiTestArgs::default()), (1, String::new(), format!("error: dataset not found: {}\n", missing.display())));
    let wanted = "error: live --models requires --config <suite.xml> (see examples/ai/benchmark.xml)\n";
    assert_eq!(command(AiTestArgs { models: "a".into(), ..args }), (1, String::new(), wanted.into()));
}

#[test]
fn a_floor_of_zero_forgives_low_scores_but_not_errors() {
    let dir = Dir::new("floor");
    let suite = |floor: &str| {
        let text = format!(
            "<ai-benchmark><dataset>{}</dataset>{floor}<endpoint><base-url>http://127.0.0.1:9/v1</base-url></endpoint><model id=\"m\"/></ai-benchmark>",
            dir.dataset()
        );
        load_suite(&dir.file("s.xml", &text)).unwrap().fail_under
    };
    assert_eq!(suite(""), None);
    assert_eq!(suite("<fail-under>0</fail-under>"), Some(0));
    assert_eq!(suite("<fail-under>x</fail-under>"), None);
    // Nothing answers at this address.
    let config = dir.0.join("s.xml").to_string_lossy().into_owned();
    let (code, _, err) = command(AiTestArgs { config, fail_under: Some(0), only_cases: "period_jitter".into(), ..Default::default() });
    assert_eq!(code, 1, "{err}");
}

#[test]
fn sorts_models_into_categories() {
    let got = ["gemini-3.7-flash", "models/gemini-3.5-flash-lite", "claude-sonnet-5", "qwen3.8:27b", "qwen4:35b-a3b", "qwen3.5:9b"].map(model_category);
    assert_eq!(got, ["Cloud", "Cloud / fast", "Cloud", "Local / high-quality", "Local / experimental", "Local / practical"]);
}
