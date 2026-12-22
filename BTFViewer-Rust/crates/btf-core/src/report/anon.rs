//! `_StatsPanel._make_export_anonymizer`: task names → stable `Task-N`.

use crate::export::anonymize::AliasMap;
use crate::names::{is_idle_task_name, task_display_name};
use crate::stats::sched::unscheduled_task_reprs;
use crate::BtfTrace;
use std::collections::{BTreeSet, HashSet};

pub(crate) struct Anonymizer {
    /// `(display name, alias)`, longest name first.
    names: Vec<(String, String)>,
    /// Every name holds a `[` (`Name[id]`), so text without one is untouched.
    bracketed: bool,
    /// `_make_notebook_anonymizer`: people and the AI also write a task by
    /// its bare name, which gets the alias of its (first) `Name[id]`.
    pub(super) notebook: AliasMap,
}

impl Anonymizer {
    pub(crate) fn new(t: &BtfTrace) -> Self {
        fn display<'a>(reprs: impl Iterator<Item = &'a String>) -> BTreeSet<String> {
            reprs
                .map(|raw| task_display_name(raw))
                .filter(|n| !n.is_empty() && !is_idle_task_name(n) && n != "TICK")
                .collect()
        }
        // `sorted(names)` numbers the aliases; code-point order = UTF-8 order.
        // Tasks that never ran are numbered last.
        let ran = display(t.task_repr.values());
        let unscheduled = display(unscheduled_task_reprs(t).iter());
        let names: Vec<String> = ran.iter().chain(unscheduled.difference(&ran)).cloned().collect();
        let bracketed = names.iter().all(|n| n.contains('['));
        let mut names: Vec<(String, String)> =
            names.into_iter().enumerate().map(|(i, n)| (n, format!("Task-{}", i + 1))).collect();
        let mut notebook = names.clone();
        let mut seen: HashSet<String> = names.iter().map(|(n, _)| n.clone()).collect();
        for (n, alias) in &names {
            let bare = n.rsplit_once('[').map_or(n.as_str(), |(b, _)| b);
            if !bare.is_empty() && seen.insert(bare.to_string()) {
                notebook.push((bare.to_string(), alias.clone()));
            }
        }
        names.sort_by_key(|(n, _)| std::cmp::Reverse(n.chars().count()));
        Anonymizer { names, bracketed, notebook: AliasMap::from_pairs(notebook) }
    }

    /// Replace every task name, longest first.
    pub(crate) fn apply(&self, text: &str) -> String {
        let mut out = text.to_string();
        if self.bracketed && !out.contains('[') {
            return out;
        }
        for (name, alias) in &self.names {
            if out.contains(name.as_str()) {
                out = out.replace(name.as_str(), alias);
            }
        }
        out
    }
}
