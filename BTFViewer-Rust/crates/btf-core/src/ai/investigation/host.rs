//! The AI query tools as `MainWindow._ai_dispatch_one` runs them: the window
//! state a tool reads ([`ToolHost`]), the argument plumbing of each
//! `if name == AI_TOOL_…` branch, and the in-memory / `[ai]` settings stores.
//!
//! [`execute`] is `_ai_execute_tools` for one call (validation, dispatch,
//! result wrapping). The viewer builds a host from its tabs and applies the
//! returned [`Effect`]s; `btf-ai-query-tools-dump` builds one from a step file
//! (`tools/ai_query_tools_parity.sh` compares each answer with Python's).
//!
//! The tools live in the group modules next to this one (`tools_causal`,
//! `tools_planner`, `tools_advice`, `tools_timeline`, `tools_compare`); each
//! has a `dispatch(name, args, host)` that returns `None` for a tool that is
//! not its own.
use super::py;
use crate::ai::context::finding_value;
use crate::ai::pyjson::{self, py_str};
use crate::ai::tools::{tool_result_payload, validate_tool_call};
use crate::ai::truthy;
use crate::stats::findings::analysis_findings;
use crate::stats::StatsCtx;
use crate::BtfTrace;
use serde_json::Value;

/// One loaded trace tab (`self._tabs[i]`).
pub struct TabRef<'a> {
    /// `_trace_display_name(tab.path)`, or `Tab N` without a path.
    pub name: String,
    pub trace: &'a BtfTrace,
    /// `_cursor_range_for_tab`: (lo, hi) with two or more cursors placed.
    pub cursor_range: Option<(i64, i64)>,
}

/// What Python keeps at module level or on the window between tool calls;
/// all empty in a new process.
#[derive(Clone, Debug, Default)]
pub struct Stores {
    /// `ai_planner._EXPERIMENT_OUTCOMES`.
    pub experiment_outcomes: Vec<Value>,
    /// `ai_causal._INVESTIGATION_MEMORY`.
    pub investigation_memory: Vec<Value>,
    /// `MainWindow._last_ai_compare`.
    pub last_compare: Option<Value>,
    /// `_ai_current_hypotheses()`: those of the running investigation, with
    /// the statuses set so far. The viewer sets them from the Evidence panel
    /// before each round of calls.
    pub hypotheses: Vec<Value>,
}

impl Stores {
    /// The panel gets the results of a round only when all its calls are
    /// done; a later call of the round goes on from the hypotheses of `result`.
    pub fn note_result(&mut self, result: &Value) {
        if !result.get("ok").is_some_and(truthy) {
            return;
        }
        if let Some(Value::Array(h)) = result.pointer("/data/hypotheses") {
            if !h.is_empty() {
                self.hypotheses = h.clone();
            }
        }
    }
}

/// The `[ai]` section of the settings file (`self._settings.get("ai", key,
/// "")` / `.set("ai", key, value, flush=False)`).
pub trait AiSettings {
    fn get(&self, key: &str) -> String;
    fn set(&mut self, key: &str, value: &str);
}

/// What a tool did to the window besides answering.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// `_jump_to_ns(ns)`.
    Jump(i64),
    /// `_add_annotation_with_note(ns, note, show_marks_panel=False, push_undo=False)`.
    Annotate(i64, String),
    /// `_ai_show_trace_compare(idx_a, idx_b)`.
    OpenCompare(usize, usize),
}

/// The window as `_ai_dispatch_one` sees it.
pub struct ToolHost<'a> {
    /// `self._trace` (the current tab's).
    pub trace: &'a BtfTrace,
    /// `panel.build_analysis_findings()[0]` for the Statistics scope.
    pub findings: &'a [Value],
    /// `_ai_build_context()["findings_text"]`.
    pub findings_text: &'a str,
    /// `panel._stats_range()`: (lo, hi) while Statistics is limited to cursors.
    pub stats_range: Option<(i64, i64)>,
    /// `(min, max)` of `view._scene.cursor_times()` with two or more placed.
    pub cursor_range: Option<(i64, i64)>,
    /// `self._annotations` as `(ns, note)`.
    pub annotations: Vec<(i64, String)>,
    /// Every tab, in tab order.
    pub tabs: Vec<TabRef<'a>>,
    /// `panel._task_deadlines_ns` (Trace Compare uses them).
    pub task_deadlines_ns: &'a indexmap::IndexMap<String, i64>,
    /// `panel._cpu_budget_pct` (0: off).
    pub cpu_budget_pct: f64,
    pub settings: &'a mut dyn AiSettings,
    pub stores: &'a mut Stores,
    pub effects: Vec<Effect>,
}

impl ToolHost<'_> {
    /// `panel._analysis_findings(trace, rng)[0]`: the findings of a tab that
    /// need not be the one in front.
    pub(crate) fn findings_of(&self, trace: &BtfTrace, range: Option<(i64, i64)>) -> Vec<Value> {
        let mut cx = StatsCtx::new(trace, range, 2);
        // Two cursors at one time are no range there, but they are one for
        // the comparison that these findings go with.
        (cx.lo, cx.hi) = (range.map(|r| r.0), range.map(|r| r.1));
        cx.cpu_budget_pct = self.cpu_budget_pct;
        cx.task_deadlines_ns = self.task_deadlines_ns.clone();
        analysis_findings(&cx).iter().map(finding_value).collect()
    }

    /// `json.loads(self._settings.get("ai", key, ""))` when it is a list.
    pub fn settings_list(&self, key: &str) -> Option<Vec<Value>> {
        match serde_json::from_str::<Value>(&self.settings.get(key)) {
            Ok(Value::Array(a)) => Some(a),
            _ => None,
        }
    }

    /// `self._settings.set("ai", key, json.dumps(value, ensure_ascii=True), flush=False)`.
    pub fn settings_put(&mut self, key: &str, value: &Value) {
        self.settings.set(key, &pyjson::dumps(value, pyjson::Opts::DEFAULT));
    }
}

// ---------------------------------------------------------------- arguments

/// `str(args.get(k) or "")`.
pub(crate) fn arg_str(a: &Value, k: &str) -> String {
    py::str_or(a, k, "")
}

/// `str(args.get(k) or default)`.
pub(crate) fn arg_str_or(a: &Value, k: &str, default: &str) -> String {
    py::str_or(a, k, default)
}

/// `int(args.get(k) or default)` for the numbers the validator lets through
/// (floats truncate toward zero).
pub(crate) fn arg_int_or(a: &Value, k: &str, default: i64) -> i64 {
    match a.get(k) {
        Some(v) if truthy(v) => match v {
            Value::Number(n) => n.as_i64().unwrap_or_else(|| n.as_f64().unwrap_or(0.0).trunc() as i64),
            Value::Bool(b) => *b as i64,
            Value::String(s) => s.trim().parse::<i64>().unwrap_or(default),
            _ => default,
        },
        _ => default,
    }
}

/// `float(args.get(k) or default)`.
pub(crate) fn arg_f64_or(a: &Value, k: &str, default: f64) -> f64 {
    match a.get(k) {
        Some(v) if truthy(v) => py::py_float(v).unwrap_or(default),
        _ => default,
    }
}

/// `args.get(k) or []` when it is a list.
pub(crate) fn arg_list(a: &Value, k: &str) -> Vec<Value> {
    match a.get(k) {
        Some(Value::Array(v)) => v.clone(),
        _ => Vec::new(),
    }
}

/// `[str(x) for x in (args.get(k) or [])]`.
pub(crate) fn arg_str_list(a: &Value, k: &str) -> Vec<String> {
    arg_list(a, k).iter().map(py_str).collect()
}

// ---------------------------------------------------------------- dispatch

/// `_ai_dispatch_one` for the query tools. `None`: not one of them (a viewer
/// action such as `set_cursors`, or an unknown name).
pub fn dispatch(name: &str, a: &Value, h: &mut ToolHost) -> Option<Result<Value, String>> {
    type Group = fn(&str, &Value, &mut ToolHost) -> Option<Result<Value, String>>;
    const GROUPS: &[Group] = &[
        super::tools_findings::dispatch,
        super::tools_causal::dispatch,
        super::tools_planner::dispatch,
        super::tools_advice::dispatch,
        super::tools_timeline::dispatch,
        super::tools_compare::dispatch,
    ];
    GROUPS.iter().find_map(|g| g(name, a, h))
}

/// `_ai_execute_tools` for one call: validate, dispatch, wrap. `None` when
/// the tool is not a query tool (the caller runs it or reports it).
pub fn execute(name: &str, arguments: &Value, h: &mut ToolHost) -> Option<Value> {
    let norm = match validate_tool_call(name, arguments) {
        Ok(v) => v,
        Err(e) => return Some(tool_result_payload(false, &e)),
    };
    Some(wrap_result(dispatch(name, &norm, h)?))
}

/// What `_ai_execute_tools` appends for a dispatch result.
pub fn wrap_result(r: Result<Value, String>) -> Value {
    match r {
        Ok(Value::Object(o)) if o.contains_key("ok") => Value::Object(o),
        Ok(Value::String(s)) => tool_result_payload(true, &s),
        Ok(v) => tool_result_payload(true, &py_str(&v)),
        Err(e) => tool_result_payload(false, &e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::tools::{is_query_tool, viewer_tool_names};

    struct NoSettings;
    impl AiSettings for NoSettings {
        fn get(&self, _: &str) -> String {
            String::new()
        }
        fn set(&mut self, _: &str, _: &str) {}
    }

    /// Every tool the model may ask a question with has an engine here,
    /// except the two that read the timeline in the viewer.
    #[test]
    fn every_query_tool_has_an_engine() {
        let text = "#timeScale us\n0,Core_0,0,T,A[1],0,resume,\n9,Core_0,0,T,A[1],0,preempt,\n";
        let trace = crate::parse_btf_text(text, &mut |_, _| {}).unwrap();
        let (deadlines, mut stores) = (Default::default(), Stores::default());
        let mut names: Vec<&str> = viewer_tool_names().into_iter().filter(|n| is_query_tool(n)).collect();
        names.retain(|n| !matches!(*n, "query_raw_metric" | "search_timeline"));
        assert_eq!(names.len(), 45);
        for name in names.into_iter().chain(["bookmark_finding", "investigation_replay"]) {
            let mut settings = NoSettings;
            let mut h = ToolHost {
                trace: &trace,
                findings: &[],
                findings_text: "",
                stats_range: None,
                cursor_range: None,
                annotations: vec![],
                tabs: vec![TabRef { name: "a".into(), trace: &trace, cursor_range: None }],
                task_deadlines_ns: &deadlines,
                cpu_budget_pct: 0.0,
                settings: &mut settings,
                stores: &mut stores,
                effects: vec![],
            };
            assert!(dispatch(name, &serde_json::json!({}), &mut h).is_some(), "{name}");
        }
    }

    /// Windows are given in ns, evidence times are in the unit of the trace.
    #[test]
    fn time_windows_are_converted_to_the_unit_of_the_trace() {
        use serde_json::json;
        let run = |unit: &str, name: &str, args: Value, times: [i64; 3]| {
            let mut trace = crate::BtfTrace { time_scale: unit.into(), ..Default::default() };
            trace.priority_episodes.push(crate::model::PriorityEpisode {
                mk: "Runner[1]".into(),
                task_label: "Runner[1]".into(),
                base_pri: 1,
                peak_pri: 3,
                start_ns: 1000,
                stop_ns: 3000,
                inherited: true,
                inversion_suspect: true,
                medium_tasks: vec![],
                pattern: String::new(),
                truncated: false,
            });
            let findings: Vec<Value> = ["alpha", "bravo", "charlie"]
                .iter()
                .zip(times)
                .map(|(w, t)| json!({"title": w, "text": format!("jump:{t}"), "severity": "warning", "evidence": [{"time": t}]}))
                .collect();
            let (deadlines, mut stores, mut settings) = (Default::default(), Stores::default(), NoSettings);
            let mut h = ToolHost {
                trace: &trace,
                findings: &findings,
                findings_text: "",
                stats_range: None,
                cursor_range: None,
                annotations: vec![],
                tabs: vec![],
                task_deadlines_ns: &deadlines,
                cpu_budget_pct: 0.0,
                settings: &mut settings,
                stores: &mut stores,
                effects: vec![],
            };
            execute(name, &args, &mut h).unwrap()["data"].clone()
        };
        let far = [1_500_000, 2_200_000, 2_200_900];
        let r = run("us", "cluster_incidents", json!({}), far);
        let sizes: Vec<i64> = r["incidents"].as_array().unwrap().iter().map(|i| i["size"].as_i64().unwrap()).collect();
        assert_eq!((sizes, &r["window_ns"]), (vec![2, 1], &json!(1e6)));
        assert_eq!(run("ns", "cluster_incidents", json!({}), far)["incidents"].as_array().unwrap().len(), 1);

        for (window, near) in [(1e6, vec!["bravo"]), (1e3, vec![])] {
            let r = run("us", "find_related_findings", json!({"finding_id": "alpha", "window": window}), [1_000, 1_900, 900_000]);
            let related = r["related"].as_array().unwrap();
            let in_window: Vec<&str> = related
                .iter()
                .filter(|f| f["reasons"].to_string().contains("within time window"))
                .map(|f| f["title"].as_str().unwrap())
                .collect();
            assert_eq!(in_window, near, "{window}");
        }
        for (window, count) in [(1e6, 1), (3e6, 0)] {
            let r = run("us", "detect_priority_inversion", json!({"window": window}), far);
            assert_eq!(r["count"], json!(count), "{window}");
        }
    }
}
