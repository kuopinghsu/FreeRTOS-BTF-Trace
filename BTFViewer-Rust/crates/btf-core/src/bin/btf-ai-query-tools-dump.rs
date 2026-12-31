//! `btf-ai-query-tools-dump --spec PY.json -o OUT.json [--only GROUP,…]`
//!
//! Rust side of tools/ai_query_tools_parity.sh: replays the steps
//! tools/ai_query_tools_dump.py wrote (trace paths included) through
//! `btf_core::ai::investigation::host::execute` and writes the same document
//! with its own results.
use btf_core::ai::context::{build_context, ViewerState};
use btf_core::ai::investigation::host::{self, AiSettings, Effect, Stores, TabRef, ToolHost};
use btf_core::ai::prompt::AiContext;
use btf_core::ai::pyjson;
use btf_core::BtfTrace;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

const STORE_KEYS: [&str; 3] = ["experiment_outcomes", "investigation_memory", "baseline_profile"];

#[derive(Default)]
struct Settings(HashMap<String, String>);

impl AiSettings for Settings {
    fn get(&self, key: &str) -> String {
        self.0.get(key).cloned().unwrap_or_default()
    }
    fn set(&mut self, key: &str, value: &str) {
        self.0.insert(key.to_string(), value.to_string());
    }
}

/// The stand-in window of one group (`Host` in ai_query_tools_dump.py).
#[derive(Default)]
struct Window {
    cursors: Vec<i64>,
    cursors_b: Vec<i64>,
    scope_to_cursors: bool,
    settings: Settings,
    annotations: Vec<(i64, String)>,
    stores: Stores,
    ctx: Option<AiContext>,
    /// Hand-made findings and the text Python made of them.
    made: Option<(Vec<Value>, String)>,
}

fn ints(v: &Value) -> Vec<i64> {
    // An integer stays exact (a cursor above 2**53 must not round through f64).
    v.as_array()
        .map(|a| a.iter().filter_map(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64))).collect())
        .unwrap_or_default()
}

fn range(c: &[i64]) -> Option<(i64, i64)> {
    (c.len() >= 2).then(|| (*c.iter().min().unwrap(), *c.iter().max().unwrap()))
}

impl Window {
    fn apply(&mut self, h: &Value) {
        if let Some(c) = h.get("cursors") {
            self.cursors = ints(c);
            self.ctx = None;
        }
        if let Some(c) = h.get("cursors_b") {
            self.cursors_b = ints(c);
        }
        if let Some(f) = h.get("findings") {
            self.made = f.as_array().map(|a| (a.clone(), pyjson::py_str(&h["findings_text"])));
        }
        if let Some(b) = h.get("scope_to_cursors") {
            self.scope_to_cursors = b.as_bool().unwrap_or(false);
            self.ctx = None;
        }
        if let Some(Value::Object(m)) = h.get("settings") {
            for (k, v) in m {
                let v = pyjson::py_str(v);
                if v.is_empty() {
                    self.settings.0.remove(k);
                } else {
                    self.settings.0.insert(k.clone(), v);
                }
            }
        }
        if let Some(Value::Array(a)) = h.get("annotations") {
            self.annotations = a.iter().map(|p| (p[0].as_i64().unwrap_or(0), pyjson::py_str(&p[1]))).collect();
        }
        if let Some(v) = h.get("last_compare") {
            self.stores.last_compare = (!v.is_null()).then(|| v.clone());
        }
        if h.get("restart").and_then(Value::as_bool).unwrap_or(false) {
            self.stores.experiment_outcomes.clear();
            self.stores.investigation_memory.clear();
        }
    }

    fn run(&mut self, name: &str, args: &Value, traces: &[(String, BtfTrace)]) -> Map<String, Value> {
        let t = &traces[0].1;
        let stats_range = if self.scope_to_cursors { range(&self.cursors).filter(|r| r.1 > r.0) } else { None };
        let ctx = self.ctx.get_or_insert_with(|| {
            let vs = ViewerState {
                cursors: self.cursors.clone(),
                stats_range: stats_range.map(|(lo, hi)| (lo, hi, self.cursors.len())),
                ..Default::default()
            };
            build_context(Some(t), &vs)
        });
        let tabs: Vec<TabRef> = traces
            .iter()
            .enumerate()
            .map(|(i, (name, tr))| TabRef {
                name: name.clone(),
                trace: tr,
                cursor_range: range(if i == 0 { &self.cursors } else { &self.cursors_b }),
            })
            .collect();
        let (findings, findings_text) = match &self.made {
            Some((f, text)) => (f.as_slice(), text.as_str()),
            None => (ctx.findings.as_slice(), ctx.findings_text.as_str()),
        };
        let deadlines = indexmap::IndexMap::new();
        let mut h = ToolHost {
            trace: t,
            findings,
            findings_text,
            stats_range,
            cursor_range: range(&self.cursors),
            annotations: std::mem::take(&mut self.annotations),
            tabs,
            task_deadlines_ns: &deadlines,
            cpu_budget_pct: 0.0,
            settings: &mut self.settings,
            stores: &mut self.stores,
            effects: vec![],
        };
        let result = host::execute(name, args, &mut h).unwrap_or_else(|| {
            btf_core::ai::tools::tool_result_payload(false, &format!("{name} is not available in the Rust port yet."))
        });
        let effects: Vec<Value> = h
            .effects
            .iter()
            .map(|e| match e {
                Effect::Jump(ns) => json!(["jump", ns]),
                Effect::Annotate(ns, note) => json!(["annotate", ns, note]),
                Effect::OpenCompare(a, b) => json!(["open_compare", a, b]),
            })
            .collect();
        for e in &h.effects {
            if let Effect::Annotate(ns, note) = e {
                h.annotations.push((*ns, note.clone()));
            }
        }
        self.annotations = h.annotations;
        let mut out = Map::new();
        out.insert("result".into(), result);
        // Python lists `_add_annotation_with_note` under the window's state only.
        let shown: Vec<Value> = effects.into_iter().filter(|e| e[0] != "annotate").collect();
        if !shown.is_empty() {
            out.insert("effects".into(), Value::Array(shown));
        }
        out
    }

    fn state(&self) -> Value {
        let mut s = Map::new();
        for k in STORE_KEYS {
            s.insert(k.into(), json!(self.settings.get(k)));
        }
        json!({
            "settings": s,
            "annotations": self.annotations.iter().map(|(ns, note)| json!([ns, note])).collect::<Vec<_>>(),
        })
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut spec, mut out, mut only) = (None, None, String::new());
    let mut i = 0;
    while i < args.len() {
        let next = args.get(i + 1).cloned();
        match args[i].as_str() {
            "--spec" => { spec = next; i += 1; }
            "-o" => { out = next; i += 1; }
            "--only" => { only = next.unwrap_or_default(); i += 1; }
            _ => {}
        }
        i += 1;
    }
    let (Some(spec), Some(out)) = (spec, out) else {
        eprintln!("usage: btf-ai-query-tools-dump --spec PY.json -o OUT.json [--only GROUP,…]");
        std::process::exit(2);
    };
    let py: Value = serde_json::from_str(&std::fs::read_to_string(&spec).expect("spec")).expect("spec json");
    let load = |path: &str| -> (String, BtfTrace) {
        let t = btf_core::parse_btf(path, None).unwrap_or_else(|e| {
            eprintln!("error: failed to parse {path}: {e}");
            std::process::exit(1)
        });
        (btf_core::io::trace_display_name(path), t)
    };
    let mut traces = vec![load(py["trace"].as_str().expect("trace"))];
    if let Some(b) = py["trace_b"].as_str() {
        traces.push(load(b));
    }
    let only: Vec<&str> = only.split(',').filter(|s| !s.is_empty()).collect();
    let mut groups = vec![];
    for g in py["groups"].as_array().cloned().unwrap_or_default() {
        let gname = g["name"].as_str().unwrap_or("");
        if !only.is_empty() && !only.contains(&gname) {
            continue;
        }
        let mut w = Window::default();
        let mut steps = vec![];
        for st in g["steps"].as_array().cloned().unwrap_or_default() {
            if let Some(h) = st.get("host") {
                w.apply(h);
                steps.push(json!({"host": h}));
            } else if st.get("state").is_some() {
                steps.push(json!({"state": w.state()}));
            } else {
                let name = st["tool"].as_str().unwrap_or("");
                let mut o = Map::new();
                o.insert("tool".into(), st["tool"].clone());
                o.insert("args".into(), st["args"].clone());
                o.extend(w.run(name, &st["args"], &traces));
                steps.push(Value::Object(o));
            }
        }
        groups.push(json!({"name": gname, "steps": steps, "state": w.state()}));
    }
    let doc = json!({"trace": py["trace"], "trace_b": py["trace_b"], "groups": groups});
    std::fs::write(&out, pyjson::dumps(&doc, pyjson::Opts::INDENT2_UTF8)).expect("write");
}
