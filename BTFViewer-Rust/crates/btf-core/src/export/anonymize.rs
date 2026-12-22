//! `anonymize_export.py`: stable `Task-N` aliases, whole-token replacement.
use crate::compare::pyfmt::strip;
use crate::names::{is_idle_task_name, parse_task_name};
use crate::stats::sched::unscheduled_task_reprs;
use crate::BtfTrace;
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap};

/// Real task name → `Task-N`, with the names indexed for whole-token matching.
#[derive(Clone, Debug, Default)]
pub struct AliasMap {
    /// In alias order (`Task-1` first): sorted by real name, then the tasks
    /// that never ran.
    pairs: Vec<(String, String)>,
    /// First char → pairs indices, longest escaped name first (`_alias_regex`).
    by_first: HashMap<char, Vec<usize>>,
}

/// `len(re.escape(s))`: the alternation is ordered by the escaped length.
fn escaped_len(s: &str) -> usize {
    s.chars()
        .map(|c| if "()[]{}?*+-|^$\\.&~# \t\n\r\u{b}\u{c}".contains(c) { 2 } else { 1 })
        .sum()
}

/// `[\w.\-]`
fn token_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '-')
}

impl AliasMap {
    /// `build_task_alias_map`; `unscheduled` names (tasks that never ran) are
    /// numbered after `names`.
    pub fn build<S: AsRef<str>>(names: impl IntoIterator<Item = S>, unscheduled: impl IntoIterator<Item = S>) -> Self {
        fn clean<S: AsRef<str>>(names: impl IntoIterator<Item = S>) -> BTreeSet<String> {
            names.into_iter().map(|n| strip(n.as_ref()).to_string()).filter(|n| !n.is_empty()).collect()
        }
        let uniq = clean(names);
        let extra = clean(unscheduled);
        Self::from_pairs(uniq.iter().chain(extra.difference(&uniq)).enumerate().map(|(i, n)| (n.clone(), format!("Task-{}", i + 1))).collect())
    }

    /// `(real name, alias)` pairs; names must be unique and not empty.
    pub fn from_pairs(pairs: Vec<(String, String)>) -> Self {
        let mut order: Vec<usize> = (0..pairs.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(escaped_len(&pairs[i].0)));
        let mut by_first: HashMap<char, Vec<usize>> = HashMap::new();
        for i in order {
            by_first.entry(pairs[i].0.chars().next().unwrap()).or_default().push(i);
        }
        Self { pairs, by_first }
    }

    /// `MainWindow._export_task_alias_map`: bare task names, no IDLE / TICK.
    pub fn for_trace(t: &BtfTrace) -> Self {
        let bare = |raw: &String| Some(parse_task_name(raw).2).filter(|n| !is_idle_task_name(strip(n)) && strip(n) != "TICK");
        let unscheduled = unscheduled_task_reprs(t);
        Self::build(t.task_repr.values().filter_map(bare), unscheduled.iter().filter_map(bare))
    }

    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    pub fn pairs(&self) -> &[(String, String)] {
        &self.pairs
    }

    /// `anonymize_with_map` (= `anonymize_btf_text`).
    pub fn text(&self, s: &str) -> String {
        if self.pairs.is_empty() || s.is_empty() {
            return s.to_string();
        }
        let mut out = String::with_capacity(s.len());
        let mut prev: Option<char> = None;
        let mut i = 0;
        let mut copied = 0;
        while let Some(c) = s[i..].chars().next() {
            if !prev.is_some_and(token_char) {
                let hit = self.by_first.get(&c).and_then(|cands| {
                    cands.iter().copied().find(|&k| {
                        let rest = &s[i..];
                        let name = self.pairs[k].0.as_str();
                        rest.starts_with(name) && !rest[name.len()..].chars().next().is_some_and(token_char)
                    })
                });
                if let Some(k) = hit {
                    let (name, alias) = &self.pairs[k];
                    out.push_str(&s[copied..i]);
                    out.push_str(alias);
                    prev = name.chars().next_back();
                    i += name.len();
                    copied = i;
                    continue;
                }
            }
            prev = Some(c);
            i += c.len_utf8();
        }
        out.push_str(&s[copied..]);
        out
    }

    /// `anonymize_json_strings`: every string value (keys are kept).
    pub fn json(&self, v: &Value) -> Value {
        match v {
            Value::String(s) => Value::String(self.text(s)),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.json(x)).collect()),
            Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), self.json(x))).collect::<Map<_, _>>()),
            other => other.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_tokens_only() {
        let m = AliasMap::build(["ControlTask", "Runner", "Run", " Runner ", "", "a.b"], []);
        assert_eq!(m.pairs().len(), 4);
        assert_eq!(m.text("ControlTaskHelper ControlTask"), "ControlTaskHelper Task-1");
        assert_eq!(m.text("[0/0001]Runner,Runner[1]|Run"), "[0/0001]Task-3,Task-3[1]|Task-2");
        assert_eq!(m.text("x-Run Run-x Run. .Run a.b (Run)"), "x-Run Run-x Run. .Run Task-4 (Task-2)");
        assert_eq!(m.text("é Run Runé"), "é Task-2 Runé");
    }

    #[test]
    fn unscheduled_names_are_numbered_last() {
        let m = AliasMap::build(["Zed", "Run"], ["Alpha", "Run", ""]);
        assert_eq!(m.text("Run Zed Alpha"), "Task-1 Task-2 Task-3");
    }
}
