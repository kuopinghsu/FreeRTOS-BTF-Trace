//! `btf-analysis-dump --input PY.json -o OUT.json`
//!
//! Rust side of tools/analysis_parity.sh: replays every case that
//! tools/analysis_dump.py recorded through `btf_core::analysis`. The findings
//! are Python's; a trace case takes the episodes from this port's own parser.
use btf_core::ai::pyjson::{dumps, Opts};
use btf_core::analysis::{self as an, Context, Filter, Queue, Row, Sort, Triage};
use btf_core::stats::triage::mutex_waits;
use btf_core::stats::ux::{harvest, harvest_cpu_slices, UxEvent};
use serde_json::{json, Map, Value};
use std::io::Read;

fn sorted(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            Value::Object(keys.into_iter().map(|k| (k.clone(), sorted(&m[k]))).collect())
        }
        Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

fn j(v: Value) -> Value {
    json!(dumps(&sorted(&v), Opts::DEFAULT_UTF8))
}

fn id(f: &Value) -> String {
    f["id"].as_str().unwrap_or("").to_string()
}

fn events(v: &Value) -> Vec<UxEvent> {
    let kinds = ["exec", "block", "inter", "migration", "idle"];
    let s = |e: &Value, k: &str| e[k].as_str().unwrap().to_string();
    let n = |e: &Value, k: &str| e[k].as_i64().unwrap();
    let one = |e: &Value| UxEvent {
        kind: kinds.iter().find(|k| e["kind"] == **k).unwrap(),
        task: s(e, "task"),
        mk: s(e, "mk"),
        start: n(e, "start"),
        stop: n(e, "stop"),
        duration: n(e, "duration"),
        jump_ns: n(e, "jump_ns"),
        core: String::new(),
        prev_core: String::new(),
        section: "",
        reason: String::new(),
    };
    v.as_array().unwrap().iter().map(one).collect()
}

/// The same actions `triage_of` runs.
fn triage(findings: &[Value]) -> Triage {
    let ids: Vec<String> = findings.iter().filter(|f| f.is_object()).map(id).collect();
    let mut t = Triage::default();
    for i in 0..5usize {
        let Some(id) = ids.get(i.min(2)) else { continue };
        match i {
            0 | 2 => t.done(id),
            1 => t.dismiss(id, "known issue"),
            3 => t.dismiss(id, ""),
            _ => t.restore(id),
        }
    }
    t
}

fn titles(v: &[Value]) -> Value {
    j(v.iter().map(|f| f.get("title").cloned().unwrap_or(Value::Null)).collect())
}

fn outputs(c: &Value, trace: Option<&btf_core::BtfTrace>) -> Value {
    let i = &c["in"];
    let findings = i["findings"].as_array().unwrap();
    let quality: Vec<String> = i["quality"].as_array().unwrap().iter().map(|q| q.as_str().unwrap().into()).collect();
    let (tmin, tmax) = (i["tmin"].as_i64().unwrap(), i["tmax"].as_i64().unwrap());
    let evs = match trace {
        Some(t) => harvest(t, i["range"][0].as_i64(), i["range"][1].as_i64()),
        None => events(&i["events"]),
    };
    let t = triage(findings);
    let cards = an::sorted_cards(findings, Sort::Severity);
    let inc = an::cluster_findings(findings);
    let mut out = Map::new();
    let mut put = |k: String, v: Value| out.insert(k, v);
    put("cards".into(), j(json!(cards)));
    let clusters: Vec<Value> = inc
        .iter()
        .map(|c| {
            json!({"id": c.id, "root_suspect": c.root_suspect, "patterns": c.patterns, "findings": c.findings,
                   "finding_ids": c.finding_ids, "count": c.findings.len()})
        })
        .collect();
    put("clusters".into(), j(json!(clusters)));
    put("categories".into(), j(json!(an::categories(findings))));
    put("story".into(), json!(an::format_analysis_story(findings, &quality, i["title"].as_str().unwrap())));
    put("text".into(), json!(an::findings_text(i["base"].as_str().unwrap(), findings, &t)));
    put("state".into(), j(json!({"reviewed": t.reviewed, "dismissed": t.dismissed, "case": t.case})));
    put("sections".into(), j(cards.iter().map(|f| json!(an::finding_section(&id(f)))).collect()));
    for (by, name) in Sort::ALL.into_iter().zip(["severity", "evidence", "title", "category"]) {
        let items = an::filtered_cards(findings, by, &Filter::default());
        put(format!("sort {name}"), titles(&items));
        let n = |q| an::queue_count(&items, &t, q);
        put(
            format!("counts {name}"),
            j(json!({"open": n(Queue::Open), "done": n(Queue::Done), "case": n(Queue::Case), "dismissed": n(Queue::Dismissed)})),
        );
        for (q, qn) in [(Queue::Open, "open"), (Queue::Done, "done"), (Queue::Dismissed, "dismissed")] {
            let in_q: Vec<Value> = items.iter().filter(|f| t.queue(&id(f)) == q).cloned().collect();
            let rows = an::rows(in_q, &inc, true)
                .into_iter()
                .map(|r| match r {
                    Row::Header { label, count, .. } => json!([label, count]),
                    Row::Finding { card, incident } => json!([card.get("title"), incident]),
                })
                .collect();
            put(format!("rows {name} {qn}"), j(rows));
        }
    }
    let flt = |s: &str, e: &str, c: &str| {
        titles(&an::filtered_cards(findings, Sort::Severity, &Filter { severity: s.into(), evidence: e.into(), category: c.into() }))
    };
    for v in ["error", "warning", "info"] {
        put(format!("filter {v}"), flt(v, "", ""));
    }
    for v in ["direct", "derived", "estimated"] {
        put(format!("filter {v}"), flt("", v, ""));
    }
    for v in ["migration", "blocking", "deadline", "load", "jitter", "execution", "dispatch", "general"] {
        put(format!("filter {v}"), flt("", "", v));
    }
    let waits = trace.map(|t| mutex_waits(t, i["range"][0].as_i64(), i["range"][1].as_i64())).unwrap_or_default();
    let deadlines = i["deadlines"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_i64().unwrap())).collect();
    let scale = i["time_scale"].as_str().unwrap();
    let range = i["range"][0].as_i64().zip(i["range"][1].as_i64());
    let cpu = trace.map(|t| harvest_cpu_slices(t, range.map(|r| r.0), range.map(|r| r.1), &evs));
    let cpu = cpu.as_deref().unwrap_or(&evs);
    put("marks".into(), j(json!(an::overlay_times(findings, &evs, &waits, &Default::default(), scale, cpu, range))));
    put("marks deadlines".into(), j(json!(an::overlay_times(findings, &evs, &waits, &deadlines, scale, cpu, range))));
    let scope = |f: &Value| {
        an::best_finding_scope(f, &evs, tmin, tmax).map(
            |s| json!({"lo": s.lo, "hi": s.hi, "reason": s.reason, "task": s.task, "section": s.section, "mk": s.mk}),
        )
    };
    put("scopes".into(), j(json!(cards.iter().map(scope).collect::<Vec<_>>())));
    let evidence = |f: &Value| {
        an::finding_evidence(f, &evs, tmin, tmax)
            .map(|e| json!({"ns": e.ns, "task": e.task, "mk": e.mk, "note": e.note, "multi": e.multi}))
    };
    put("evidence".into(), j(json!(cards.iter().map(evidence).collect::<Vec<_>>())));
    Value::Object(out)
}

fn exports(c: &Value) -> Value {
    let mut out = Map::new();
    for (i, saved) in c["in"]["recipes"].as_array().unwrap().iter().enumerate() {
        for name in ["Analysis recipe", "  ", "Über Test!"] {
            let all: Vec<String> = an::builtin_recipes().iter().chain(&an::saved_recipes(saved.as_str().unwrap())).map(an::recipe_prompt).collect();
            out.insert(format!("prompts {i}"), json!(all));
            out.insert(format!("recipe {i} {name}"), json!(an::add_recipe(saved.as_str().unwrap(), name, &["investigate", "correlate", "generate_report"])));
        }
    }
    for name in ["a.btf", "My Trace.BTF.gz", "x y+z", ".btf"] {
        let (data, file) = an::evidence_pack(name, " C1 ", "t", &json!({"traceName": "é", "cursors": [1, null]})).unwrap();
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).unwrap();
        let mut files = Map::new();
        for i in 0..z.len() {
            let mut m = z.by_index(i).unwrap();
            let mut s = String::new();
            m.read_to_string(&mut s).unwrap();
            files.insert(m.name().into(), json!(s));
        }
        out.insert(format!("pack {name}"), j(json!([&file[..file.len() - 24], files])));
    }
    let base = Context { trace_name: "t".into(), ..Default::default() };
    for (i, cx) in [
        Context { trace_name: "t.btf".into(), samples: 1_234_567, ..base.clone() },
        Context { trace_name: " ".into(), cursors: 3, filter: Some("Core: 1 of 4".into()), ..base.clone() },
        Context { scope: Some((2, "1.5 ms".into())), samples: 9, cursors: 2, ..base },
    ]
    .iter()
    .enumerate()
    {
        out.insert(format!("context {i}"), j(json!(cx.lines())));
    }
    Value::Object(out)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).unwrap_or_else(|| panic!("missing {k}")).clone();
    let input: Value = serde_json::from_str(&std::fs::read_to_string(opt("--input")).expect("read")).expect("json");
    let mut trace: Option<(String, btf_core::BtfTrace)> = None;
    let mut out = Vec::new();
    for c in input["cases"].as_array().unwrap() {
        let path = c["trace"].as_str().unwrap();
        if !path.is_empty() && trace.as_ref().map(|t| t.0.as_str()) != Some(path) {
            trace = Some((path.into(), btf_core::parse_btf(path, None).expect("parse trace")));
        }
        let o = if c["label"] == "exports" { exports(c) } else { outputs(c, trace.as_ref().filter(|_| !path.is_empty()).map(|t| &t.1)) };
        out.push(json!({"label": c["label"], "out": o}));
    }
    std::fs::write(opt("-o"), json!({"cases": out}).to_string()).expect("write");
}
