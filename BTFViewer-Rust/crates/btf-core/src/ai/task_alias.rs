//! `anonymize_text` (`ai_case.py`): aliases for the task names in free text.
use crate::compare::pyfmt::{lower, strip};
use crate::names::task_display_name;
use crate::stats::sched::unscheduled_task_reprs;
use crate::BtfTrace;
use indexmap::IndexMap;
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::{HashMap, HashSet};

static SYSTEM_TASK_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\A(?:(?i:idle)\s*\d*|TICK)(?:\[\d+\])?\z").unwrap());
static ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\A\[\d+\]").unwrap());
static NAME_AND_ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?s)\A(.+)\[(\d+)\]\z").unwrap());
static TASK_ALIAS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\ATask-\d+\z").unwrap());
/// Words of tool results that are no task there, even if a task has that name.
const TOOL_DATA_WORDS: [&str; 14] = [
    "high", "medium", "med", "low", "critical", "warning", "info", "error", "normal", "none", "unknown", "task", "core",
    "idle",
];

/// IDLE and TICK are the same in every trace, so redaction leaves them readable.
pub fn is_system_task(name: &str) -> bool {
    SYSTEM_TASK_RE.is_match(name)
}

/// `trace_task_names`: display names of all tasks, also of those that never ran.
/// Kept in the trace: the AI page asks often, and this reads all events.
pub fn trace_task_names(t: &BtfTrace) -> Vec<String> {
    let found = t.task_names.get_or_init(|| {
        let mut seen = HashSet::new();
        t.task_repr
            .values()
            .cloned()
            .chain(unscheduled_task_reprs(t))
            .map(|raw| task_display_name(&raw))
            .filter(|n| !n.is_empty() && seen.insert(n.clone()))
            .collect()
    });
    found.clone()
}

/// `_NAME_LETTER`: a letter that would go on with a name. Chinese, Japanese and
/// Korean text has no spaces around a name, so their letters don't count.
fn name_letter(c: char) -> bool {
    (c.is_alphanumeric() || c == '_')
        && !matches!(c, '\u{1100}'..='\u{11ff}' | '\u{2e80}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}'
            | '\u{f900}'..='\u{faff}' | '\u{ff66}'..='\u{ff9f}')
}

/// `Name` of `Name[id]`.
fn without_id(name: &str) -> Option<&str> {
    let open = name.strip_suffix(']').and_then(|s| s.rfind('[').filter(|&i| !s[i..].contains(']')))?;
    Some(strip(&name[..open]))
}

/// `_TaskAliases`: gives out the aliases of `map` (task name → alias) and adds
/// new ones to it.
pub struct TaskAliases<'a> {
    map: &'a mut IndexMap<String, String>,
    prefix: &'static str,
    last: usize,
    used: HashSet<String>,
    real: &'a HashSet<String>,
}

impl<'a> TaskAliases<'a> {
    /// No alias is the name of a task that `names` knows.
    pub fn new(map: &'a mut IndexMap<String, String>, names: &'a TaskNameSwap) -> Self {
        let used = map.values().cloned().collect();
        Self { map, prefix: names.prefix, last: 0, used, real: &names.real }
    }

    fn alias(&mut self, name: &str) -> &str {
        if !self.map.contains_key(name) {
            self.last = self.last.max(self.map.len()) + 1;
            let mut alias = format!("{}{}", self.prefix, self.last);
            while self.used.contains(&alias) || self.real.contains(&lower(&alias)) {
                self.last += 1;
                alias = format!("{}{}", self.prefix, self.last);
            }
            self.used.insert(alias.clone());
            self.map.insert(name.to_string(), alias);
        }
        &self.map[name]
    }
}

/// `_task_name_swap`: finds the task names in a text.
pub struct TaskNameSwap {
    /// First character → names with an id, longest first.
    with_id: HashMap<char, Vec<String>>,
    /// The same for names without an id.
    no_id: HashMap<char, Vec<String>>,
    /// A name without an id → the task it means.
    words: HashMap<String, String>,
    /// The task names in lower case, with and without the id. A task may be
    /// called "Task-1": that is no alias for another one.
    real: HashSet<String>,
    prefix: &'static str,
    /// The text may hold aliases already, which stay.
    keep_aliases: bool,
}

impl TaskNameSwap {
    /// `task_names` are the display names of the trace. With `bare_names`,
    /// `Name` without its id is replaced too. It gets the alias of its
    /// `Name[id]`, or one of its own if several tasks have that name.
    pub fn new(task_names: &[String], bare_names: bool, prefix: &'static str) -> Self {
        Self::build(task_names, bare_names, prefix, false)
    }

    /// The same for messages of a chat, which may hold aliases already.
    pub fn for_chat(task_names: &[String], bare_names: bool) -> Self {
        Self { keep_aliases: true, ..Self::new(task_names, bare_names, "Task-") }
    }

    /// For the results of tools and the answers in a chat. These also write
    /// `Name93` and `Name'93'` (diagrams), and "High" is a rating there, not a
    /// task.
    pub fn for_tool_data(task_names: &[String]) -> Self {
        Self { keep_aliases: true, ..Self::build(task_names, true, "Task-", true) }
    }

    fn build(task_names: &[String], bare_names: bool, prefix: &'static str, tool_data: bool) -> Self {
        let names: HashSet<&str> =
            task_names.iter().map(|n| strip(n)).filter(|n| !n.is_empty() && !is_system_task(n)).collect();
        let mut words: HashMap<String, String> = HashMap::new();
        if bare_names {
            let metrics = super::evidence::case::known_metrics();
            for n in &names {
                let Some(bare) = without_id(n) else { continue };
                if tool_data && (TOOL_DATA_WORDS.contains(&lower(bare).as_str()) || TASK_ALIAS_RE.is_match(bare)) {
                    continue;
                }
                // One letter, or a word such as "blocking", is no name in a sentence.
                if bare.chars().count() > 1 && !metrics.iter().any(|m| m == bare) {
                    let task = if words.contains_key(bare) { bare } else { n };
                    words.insert(bare.to_string(), task.to_string());
                }
            }
        }
        words.extend(names.iter().filter(|n| !n.ends_with(']')).map(|n| (n.to_string(), n.to_string())));
        if tool_data {
            for n in task_names.iter().map(|n| strip(n)).filter(|n| names.contains(n)) {
                let Some(m) = NAME_AND_ID_RE.captures(n).filter(|m| !TASK_ALIAS_RE.is_match(&m[1])) else { continue };
                for written in [format!("{}{}", &m[1], &m[2]), format!("{}'{}'", &m[1], &m[2])] {
                    words.entry(written).or_insert_with(|| n.to_string());
                }
            }
        }
        let by_first = |list: Vec<String>| {
            let mut out: HashMap<char, Vec<String>> = HashMap::new();
            for n in list {
                out.entry(n.chars().next().unwrap()).or_default().push(n);
            }
            out.values_mut().for_each(|v| v.sort_by_key(|n| std::cmp::Reverse(n.chars().count())));
            out
        };
        Self {
            with_id: by_first(names.iter().filter(|n| !words.contains_key(**n)).map(|n| n.to_string()).collect()),
            no_id: by_first(words.keys().cloned().collect()),
            words,
            real: task_names.iter().map(|n| lower(strip(n))).flat_map(|n| [without_id(&n).map(String::from), Some(n)]).flatten().collect(),
            prefix,
            keep_aliases: false,
        }
    }

    /// The length of the name that `rest` starts with. Names with an id come
    /// first, and anything else written as `Name[id]` counts too.
    fn name_len(&self, rest: &str) -> Option<usize> {
        let first = rest.chars().next()?;
        let of = |m: &HashMap<char, Vec<String>>, ok: &dyn Fn(&str) -> bool| {
            m.get(&first)?.iter().find(|n| rest.strip_prefix(n.as_str()).is_some_and(ok)).map(String::len)
        };
        let id_len = |at: usize| ID_RE.find(&rest[at..]).map(|m| m.len());
        if let Some(n) = of(&self.with_id, &|_| true) {
            return Some(n);
        }
        if let Some(n) = of(&self.no_id, &|after| !after.chars().next().is_some_and(name_letter)) {
            return Some(n + id_len(n).unwrap_or(0));
        }
        if !(first.is_ascii_alphabetic() || first == '_') {
            return None;
        }
        let n = rest.find(|c: char| !(c.is_ascii_alphanumeric() || "_.-".contains(c))).unwrap_or(rest.len());
        Some(n + id_len(n)?)
    }

    /// `text` with aliases, numbered as the names appear. Names in `aliases`
    /// keep theirs; new ones are added to it. One pass, so an alias is never
    /// taken for a name.
    pub fn swap(&self, text: &str, aliases: &mut IndexMap<String, String>) -> String {
        self.swap_with(text, &mut TaskAliases::new(aliases, self))
    }

    /// The same for several texts.
    pub fn swap_with(&self, text: &str, aliases: &mut TaskAliases) -> String {
        let mut out = String::with_capacity(text.len());
        let mut before: Option<char> = None;
        let mut i = 0;
        while let Some(c) = text[i..].chars().next() {
            let hit = if before.is_some_and(name_letter) { None } else { self.name_len(&text[i..]) };
            let Some(n) = hit else {
                out.push(c);
                before = Some(c);
                i += c.len_utf8();
                continue;
            };
            let found = &text[i..i + n];
            let name = self.words.get(found).map_or(found, String::as_str);
            if is_system_task(name) || (self.keep_aliases && aliases.used.contains(found)) {
                out += found;
            } else {
                out += aliases.alias(name);
            }
            before = found.chars().next_back();
            i += n;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swap(names: &[&str], bare: bool, text: &str) -> String {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        TaskNameSwap::new(&names, bare, "Task-").swap(text, &mut IndexMap::new())
    }

    /// The results are those of Python's `anonymize_text`.
    #[test]
    fn names_in_texts() {
        let names = ["Net[2]", "Net Task[3]", "Logger", "Run[1]", "Run[4]", "blocking[5]", "IDLE", "X[6]", "Übung[7]"];
        for (bare, text, want) in [
            (false, "Run[1], Net and Logger", "Task-1, Net and Task-2"),
            (true, "Net after Net[2]", "Task-1 after Task-1"),
            (true, "Net Task[3] and Net Task", "Task-1 and Task-1"),
            (true, "Run or Run[1] or Run[4]", "Task-1 or Task-2 or Task-3"),
            (true, "blocking X idle IDLE[9] TICK", "blocking X idle IDLE[9] TICK"),
            (true, "Runner Logger2 _Net Net_x Net-x Net.", "Runner Logger2 _Net Net_x Task-1-x Task-1."),
            (true, "由Run[1]引起 由Net引起", "由Task-1引起 由Task-2引起"),
            (false, "Other[12] a.b-c[3] 9x[1]", "Task-1 Task-2 9x[1]"),
            (true, "Net[99] Übung", "Task-1 Task-2"),
            (true, "", ""),
        ] {
            assert_eq!(swap(&names, bare, text), want, "{text}");
        }
        // An alias is never the name of a task, nor one that is in use.
        assert_eq!(swap(&["Task-1[8]", "A[1]"], true, "A[1] Task-1"), "Task-2 Task-3");
        let mut used = IndexMap::from([("X".to_string(), "Task-3".to_string())]);
        let names = ["task-2".to_string(), "A[1]".to_string()];
        assert_eq!(TaskNameSwap::new(&names, true, "Task-").swap("A[1] B[2]", &mut used), "Task-4 Task-5");
    }
}
