//! `anonymize_export.py`: stable `Task-N` aliases, whole-token replacement.
//!
//! A task may have the name of a word that these formats use themselves
//! (`mutex`, `resume`, `display`): only the places that can hold a task name
//! are changed.
use crate::compare::pyfmt::strip;
use crate::names::{is_idle_task_name, is_tag_sti_channel, parse_task_name};
use crate::stats::sched::unscheduled_task_reprs;
use crate::BtfTrace;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap};

/// Words of the BTF format, which a task of the same name does not change.
const FIXED_META: [&str; 10] = [
    "version", "creator", "creationdate", "timescale", "sliced", "tickrate", "tick_rate",
    "tickratehz", "tick_rate_hz", "configtick_rate_hz",
];
const FIXED_CHANNELS: [&str; 8] =
    ["mutex", "sem", "queue", "task", "tick", "interval_start", "interval_stop", "interrupt_latency"];
/// Fields that hold a code or a time unit, not a name (most are Perfetto's).
pub(super) const FIXED_JSON_KEYS: [&str; 6] = ["ph", "cat", "s", "displayTimeUnit", "timeScale", "time_scale"];
/// The word a note starts with, when no more of a name follows (group 1).
static NOTE_VERB: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)^(\s*(?:create|task_create|take|give|delete|send|recv|suspend|resume|set_priority|priority_inherit|priority_disinherit|affinity_set))(?:[^\w.\-]|$)",
    )
    .unwrap()
});
static NOTE_NUMBER: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)(?:^|[^\w.\-])((?:pri|tid|irq|ticks|hz):(?:0x[0-9a-f]+|\d+))").unwrap());
/// What a report page shows is the text between its tags, and these attributes.
static HTML_MARKUP: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?is)<!--.*?-->|<script\b.*?</script\s*>|<style\b.*?</style\s*>|(<[^>]*>)").unwrap()
});
static HTML_SHOWN_ATTR: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?i)\s(?:title|aria-label|alt)=("[^"]*"|'[^']*')"#).unwrap());
static HTML_ENTITY: Lazy<Regex> = Lazy::new(|| Regex::new(r"^&(?:#\d+|#[xX][0-9a-fA-F]+|\w+);").unwrap());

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

/// `\w`
fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `[\w.\-]`
fn token_char(c: char) -> bool {
    word_char(c) || matches!(c, '.' | '-')
}

/// Whether a name goes on with `rest`. A dot or hyphen belongs to it only if a
/// word char follows (`net.rx`, but not `net.` at the end of a sentence).
fn goes_on(rest: &str) -> bool {
    let mut next = rest.chars();
    match next.next() {
        Some('.' | '-') => next.next().is_some_and(word_char),
        c => c.is_some_and(word_char),
    }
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

    /// `anonymize_with_map`
    pub fn text(&self, s: &str) -> String {
        self.swap(s, false)
    }

    /// `anonymize_btf_text`: the source and target columns of task events,
    /// notes, and free header lines.
    pub fn btf(&self, s: &str) -> String {
        if self.pairs.is_empty() {
            return s.to_string();
        }
        let mut cells: HashMap<&str, String> = HashMap::new();
        let mut notes: HashMap<&str, String> = HashMap::new();
        let mut out = String::with_capacity(s.len());
        // Lines end at "\n", "\r" or both, as for the parser.
        let mut end = "";
        for piece in s.split_inclusive(['\n', '\r']) {
            out += end;
            let line = piece.trim_end_matches(['\n', '\r']);
            end = &piece[line.len()..];
            if let Some(head) = strip(line).strip_prefix('#') {
                let key = head.split_whitespace().next().unwrap_or("").to_lowercase();
                out += &if FIXED_META.contains(&key.as_str()) { line.to_string() } else { self.text(line) };
                continue;
            }
            let parts: Vec<&str> = line.splitn(8, ',').collect();
            let kind = if parts.len() > 4 { strip(parts[3]) } else { "" };
            if kind == "C" {
                out += line;
                continue;
            }
            if parts.len() < 7 {
                // No event, so no field of it can be damaged.
                out += &self.text(line);
                continue;
            }
            let target = strip(parts[4]).to_lowercase();
            let fixed = kind == "STI" && (FIXED_CHANNELS.contains(&target.as_str()) || is_tag_sti_channel(&target));
            for (c, part) in parts.iter().enumerate() {
                if c > 0 {
                    out.push(',');
                }
                match c {
                    1 if kind != "STI" => out += cells.entry(part).or_insert_with(|| self.text(part)),
                    4 if !fixed => out += cells.entry(part).or_insert_with(|| self.text(part)),
                    7 => out += notes.entry(part).or_insert_with(|| self.note(part)),
                    _ => out += part,
                }
            }
        }
        out + end
    }

    /// The names in the note of an event, without its verb and its numbers.
    fn note(&self, note: &str) -> String {
        let mut at = NOTE_VERB.captures(note).map_or(0, |m| m.get(1).unwrap().end());
        let mut out = note[..at].to_string();
        for m in NOTE_NUMBER.captures_iter(note) {
            let m = m.get(1).unwrap();
            if m.start() >= at {
                out += &self.text(&note[at..m.start()]);
                out += m.as_str();
                at = m.end();
            }
        }
        out + &self.text(&note[at..])
    }

    /// `anonymize_report_html`: the visible text of an HTML report; its tags,
    /// styles and scripts stay as they are.
    pub fn html(&self, page: &str) -> String {
        if self.pairs.is_empty() {
            return page.to_string();
        }
        let names = Self::from_pairs(self.pairs.iter().map(|(n, a)| (py_html_escape(n), a.clone())).collect());
        let mut out = String::with_capacity(page.len());
        let mut at = 0;
        for m in HTML_MARKUP.captures_iter(page) {
            let whole = m.get(0).unwrap();
            out += &names.swap(&page[at..whole.start()], true);
            at = whole.end();
            let Some(tag) = m.get(1) else {
                out += whole.as_str();
                continue;
            };
            let (tag, mut from) = (tag.as_str(), 0);
            for a in HTML_SHOWN_ATTR.captures_iter(tag) {
                let value = a.get(1).unwrap();
                out += &tag[from..value.start()];
                out += &names.swap(value.as_str(), true);
                from = value.end();
            }
            out += &tag[from..];
        }
        out + &names.swap(&page[at..], true)
    }

    /// Every whole-token name; with `html`, `&…;` is left as it is.
    fn swap(&self, s: &str, html: bool) -> String {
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
                        rest.starts_with(name) && !goes_on(&rest[name.len()..])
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
            if html && c == '&' {
                if let Some(entity) = HTML_ENTITY.find(&s[i..]) {
                    prev = Some(';');
                    i += entity.end();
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
            Value::Object(m) => Value::Object(
                m.iter()
                    .map(|(k, x)| (k.clone(), if FIXED_JSON_KEYS.contains(&k.as_str()) { x.clone() } else { self.json(x) }))
                    .collect::<Map<_, _>>(),
            ),
            other => other.clone(),
        }
    }
}

/// `html.escape(s)`
fn py_html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#x27;")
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
        assert_eq!(m.text("x-Run Run-x Run. .Run a.b (Run)"), "x-Run Run-x Task-2. .Run Task-4 (Task-2)");
        assert_eq!(m.text("é Run Runé"), "é Task-2 Runé");
    }

    #[test]
    fn name_before_punctuation() {
        let m = AliasMap::build(["Alpha", "Beta"], []);
        for (text, want) in [
            ("Tasks: Beta, Alpha. Inspect", "Tasks: Task-2, Task-1. Inspect"),
            ("Ends with Alpha.", "Ends with Task-1."),
            ("Alpha... Beta?", "Task-1... Task-2?"),
            ("Alpha->Beta", "Task-1->Task-2"),
            ("Alpha.x Alpha-2 x.Alpha x-Alpha", "Alpha.x Alpha-2 x.Alpha x-Alpha"),
        ] {
            assert_eq!(m.text(text), want);
        }
        assert_eq!(m.html("<p>See Alpha.</p>"), "<p>See Task-1.</p>");
    }

    #[test]
    fn a_trace_keeps_its_line_ends() {
        let m = AliasMap::build(["Runner"], []);
        for end in ["\r", "\n", "\r\n"] {
            let text = |name: &str| format!("#version 1{end}{end}5,Core_0,0,T,[0/1]{name},0,resume,{end}#note {name}{end}");
            assert_eq!(m.btf(&text("Runner")), text("Task-1"), "{end:?}");
        }
        assert_eq!(m.btf("#version 1\r5,Core_0,0,T,Runner,0,resume,"), "#version 1\r5,Core_0,0,T,Task-1,0,resume,");
    }

    /// Tasks named like words of the formats. Same data in Python and web.
    #[test]
    fn words_of_the_formats_stay() {
        let m = AliasMap::build(["Worker", "display", "mutex", "resume", "us"], []);
        let src = [
            "#timeScale us",
            "#note Worker is late",
            "0,Core_0,0,C,Core_0,0,set_frequency,20",
            "0,Core_0,0,T,[0/1]mutex,0,preempt,create pri:4",
            "10,Core_0,0,T,[0/1]mutex,0,resume,",
            "20,[0/1]mutex,0,T,[0/2]resume,0,resume,",
            "25,Core_0,0,STI,mutex,0,trigger,take 0x10",
            "30,Core_0,0,STI,task,0,trigger,resume [0/2]resume",
            "40,Core_0,0,STI,task,0,trigger,set_priority Worker pri:5",
            "50,Core_0,0,STI,interval_start,0,trigger,display tid:1",
            "60,Core_0,0,STI,Worker,0,trigger,us, display",
            "bad line Worker",
        ];
        let want = [
            "#timeScale us",
            "#note Task-1 is late",
            "0,Core_0,0,C,Core_0,0,set_frequency,20",
            "0,Core_0,0,T,[0/1]Task-3,0,preempt,create pri:4",
            "10,Core_0,0,T,[0/1]Task-3,0,resume,",
            "20,[0/1]Task-3,0,T,[0/2]Task-4,0,resume,",
            "25,Core_0,0,STI,mutex,0,trigger,take 0x10",
            "30,Core_0,0,STI,task,0,trigger,resume [0/2]Task-4",
            "40,Core_0,0,STI,task,0,trigger,set_priority Task-1 pri:5",
            "50,Core_0,0,STI,interval_start,0,trigger,Task-2 tid:1",
            "60,Core_0,0,STI,Task-1,0,trigger,Task-5, Task-2",
            "bad line Task-1",
        ];
        assert_eq!(m.btf(&src.join("\n")).split('\n').collect::<Vec<_>>(), want);

        let page = r##"<style>.a{display:none}</style><p class="display" title="display &amp; x">display &lt;mutex&gt; us&amp;</p><script>var display=1</script><!-- display --><img alt='mutex' src="mutex.png">"##;
        let want = r##"<style>.a{display:none}</style><p class="display" title="Task-2 &amp; x">Task-2 &lt;Task-3&gt; Task-5&amp;</p><script>var display=1</script><!-- display --><img alt='Task-3' src="mutex.png">"##;
        assert_eq!(m.html(page), want);
        let one = |n: &str| AliasMap::from_pairs(vec![(n.into(), "Task-1".into())]);
        assert_eq!(one("amp").html("a &amp; amp"), "a &amp; Task-1");
        assert_eq!(one("R&D").html("<b>R&amp;D</b>"), "<b>Task-1</b>");
        assert_eq!(one("X").json(&serde_json::json!({"ph": "X", "name": "X"})), serde_json::json!({"ph": "X", "name": "Task-1"}));
    }

    #[test]
    fn perfetto_codes_stay() {
        let m = AliasMap::build(["t", "ns", "us"], []);
        let json = |name: &str| serde_json::json!({"s": "t", "displayTimeUnit": "ns", "timeScale": "us", "time_scale": "us", "name": name});
        assert_eq!(m.json(&json("t")), json("Task-2"));
        let text = "#timeScale us\n0,Core_0,0,T,t[1],0,resume,\n5,Core_0,0,STI,Mark,0,trigger,t\n9,Core_0,0,T,t[1],0,preempt,\n";
        let t = crate::parser::parse_btf_text(text, &mut |_, _| {}).unwrap();
        let out: Value = serde_json::from_str(&crate::export::perfetto::perfetto_json(&t, None, Some(&m)).unwrap()).unwrap();
        assert_eq!((&out["displayTimeUnit"], &out["otherData"]["timeScale"]), (&"ns".into(), &"us".into()));
        let scopes: Vec<&Value> = out["traceEvents"].as_array().unwrap().iter().filter_map(|e| e.get("s")).collect();
        assert!(!scopes.is_empty() && scopes.iter().all(|s| *s == "t"), "{scopes:?}");
    }

    #[test]
    fn unscheduled_names_are_numbered_last() {
        let m = AliasMap::build(["Zed", "Run"], ["Alpha", "Run", ""]);
        assert_eq!(m.text("Run Zed Alpha"), "Task-1 Task-2 Task-3");
    }
}
