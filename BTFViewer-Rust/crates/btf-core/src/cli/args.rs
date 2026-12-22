//! What the command line uses of Python's `argparse`. The options, usage
//! lines and help pages are in `spec.json` (`tools/gen_cli_spec.py`).
use once_cell::sync::Lazy;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Deserialize)]
pub struct Spec {
    pub prog: String,
    pub help: String,
    pub commands: HashMap<String, Command>,
}

#[derive(Deserialize)]
pub struct Command {
    pub usage: String,
    pub help: String,
    pub args: Vec<Arg>,
}

#[derive(Deserialize)]
pub struct Arg {
    pub dest: String,
    pub flags: Vec<String>,
    pub required: bool,
    pub kind: Kind,
    /// `+`: one or more.
    pub nargs: Option<String>,
    pub choices: Option<Vec<String>>,
    pub default: Option<Value>,
    /// How messages call it: `-o/--output`, `trace.btf`.
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Help,
    /// `verify --list-metrics`
    Metrics,
    True,
    False,
    Int,
    Str,
}

pub static SPEC: Lazy<Spec> = Lazy::new(|| serde_json::from_str(include_str!("spec.json")).expect("spec.json"));

/// The values of one command, by `dest`.
#[derive(Debug, Default, PartialEq)]
pub struct Args(HashMap<String, Vec<String>>);

impl Args {
    pub fn get(&self, dest: &str) -> Option<&str> {
        self.0.get(dest)?.first().map(String::as_str)
    }

    pub fn str(&self, dest: &str) -> &str {
        self.get(dest).unwrap_or_default()
    }

    pub fn list(&self, dest: &str) -> &[String] {
        self.0.get(dest).map_or(&[], Vec::as_slice)
    }

    pub fn int(&self, dest: &str) -> Option<i64> {
        let max = crate::names::MAX_TIME;
        self.get(dest).and_then(py_int).map(|v| v.clamp(-max, max))
    }

    pub fn flag(&self, dest: &str) -> bool {
        self.get(dest) == Some("true")
    }
}

/// Why there is nothing to run.
#[derive(Debug, PartialEq)]
pub enum Stop {
    /// `-h`
    Help,
    /// `--list-metrics`
    Metrics,
    /// What stands behind `error: `.
    Usage(String),
}

/// `int(text)`
fn py_int(s: &str) -> Option<i64> {
    let s = crate::compare::pyfmt::strip(s);
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || digits.starts_with('_') || digits.ends_with('_') || digits.contains("__") {
        return None;
    }
    s.replace('_', "").parse().ok()
}

/// `^-\d+$|^-\d*\.\d+$`: a value, not an option.
fn negative_number(s: &str) -> bool {
    let Some(s) = s.strip_prefix('-') else { return false };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    match s.split_once('.') {
        None => !s.is_empty() && digits(s),
        Some((a, b)) => digits(a) && !b.is_empty() && digits(b),
    }
}

/// `_parse_optional`: an option with the value written into it, or a value.
enum Word<'a> {
    Value,
    Option(&'a Arg, Option<&'a str>),
    Unknown,
}

fn classify<'a>(cmd: &'a Command, s: &'a str) -> Result<Word<'a>, Stop> {
    if !s.starts_with('-') || s == "-" {
        return Ok(Word::Value);
    }
    let find = |f: &str| cmd.args.iter().find(|a| a.flags.iter().any(|x| x == f));
    if let Some(a) = find(s) {
        return Ok(Word::Option(a, None));
    }
    let (name, inline) = s.split_once('=').map_or((s, None), |(n, v)| (n, Some(v)));
    if let Some(a) = find(name) {
        return Ok(Word::Option(a, inline));
    }
    // The start of a long option is enough if there is only one.
    let mut hits: Vec<(&Arg, &str, Option<&str>)> = vec![];
    for a in &cmd.args {
        for f in &a.flags {
            if s.starts_with("--") {
                if f.starts_with(name) {
                    hits.push((a, f, inline));
                }
            } else if f.len() == 2 && s.starts_with(f.as_str()) {
                hits.push((a, f, Some(&s[2..])));
            } else if f.starts_with(name) {
                hits.push((a, f, inline));
            }
        }
    }
    match hits[..] {
        [(a, _, v)] => Ok(Word::Option(a, v)),
        [] if negative_number(s) || s.contains(' ') => Ok(Word::Value),
        [] => Ok(Word::Unknown),
        _ => {
            let all: Vec<&str> = hits.iter().map(|h| h.1).collect();
            Err(Stop::Usage(format!("ambiguous option: {name} could match {}", all.join(", "))))
        }
    }
}

fn check(a: &Arg, v: &str) -> Result<String, Stop> {
    let bad = |what: String| Err(Stop::Usage(format!("argument {}: {what}", a.name)));
    if a.kind == Kind::Int && py_int(v).is_none() {
        return bad(format!("invalid int value: {}", crate::compare::pyfmt::str_repr(v)));
    }
    match &a.choices {
        Some(c) if !c.iter().any(|x| x == v) => {
            let repr = crate::compare::pyfmt::str_repr;
            let meant = close_match(v, c).map(|x| format!(", maybe you meant {}?", repr(x))).unwrap_or_default();
            let all: Vec<String> = c.iter().map(|x| repr(x)).collect();
            bad(format!("invalid choice: {}{meant} (choose from {})", repr(v), all.join(", ")))
        }
        _ => Ok(v.to_string()),
    }
}

/// `difflib.get_close_matches(word, choices, 1)`
fn close_match<'a>(word: &str, choices: &'a [String]) -> Option<&'a String> {
    let b: Vec<char> = word.chars().collect();
    let ratio = |x: &String| {
        let a: Vec<char> = x.chars().collect();
        2.0 * matching(&a, &b) as f64 / (a.len() + b.len()).max(1) as f64
    };
    choices.iter().map(|x| (ratio(x), x)).filter(|x| x.0 >= 0.6).max_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(y.1))).map(|x| x.1)
}

/// The characters `difflib.SequenceMatcher` finds in both: the longest common
/// part, then the same left and right of it.
fn matching(a: &[char], b: &[char]) -> usize {
    let mut best = (0, 0, 0);
    for i in 0..a.len() {
        for j in 0..b.len() {
            let n = a[i..].iter().zip(&b[j..]).take_while(|(x, y)| x == y).count();
            if n > best.2 {
                best = (i, j, n);
            }
        }
    }
    let (i, j, n) = best;
    if n == 0 { 0 } else { matching(&a[..i], &b[..j]) + n + matching(&a[i + n..], &b[j + n..]) }
}

/// `parser.parse_args(argv)`
pub fn parse(cmd: &Command, argv: &[String]) -> Result<Args, Stop> {
    let mut out = Args::default();
    let mut positional: Vec<&Arg> = cmd.args.iter().filter(|a| a.flags.is_empty()).rev().collect();
    let mut extra: Vec<&str> = vec![];
    let words: Vec<Word> = {
        let mut only_values = false;
        let mut w = vec![];
        for s in argv {
            only_values |= s == "--";
            w.push(if only_values { Word::Value } else { classify(cmd, s)? });
        }
        w
    };
    let end = argv.iter().position(|s| s == "--");
    let mut i = 0;
    while i < argv.len() {
        match words[i] {
            Word::Value => {
                let mut run: Vec<&str> = vec![];
                while i < argv.len() && matches!(words[i], Word::Value) {
                    if Some(i) != end {
                        run.push(&argv[i]);
                    }
                    i += 1;
                }
                let mut run = run.into_iter().peekable();
                while let (Some(_), Some(a)) = (run.peek(), positional.last()) {
                    let n = if a.nargs.is_some() { usize::MAX } else { 1 };
                    let v = run.by_ref().take(n).map(|v| check(a, v)).collect::<Result<_, _>>()?;
                    out.0.insert(a.dest.clone(), v);
                    positional.pop();
                }
                extra.extend(run);
            }
            Word::Unknown => {
                extra.push(&argv[i]);
                i += 1;
            }
            Word::Option(a, inline) => {
                i += 1;
                match (a.kind, inline) {
                    (Kind::Help | Kind::Metrics | Kind::True | Kind::False, Some(v)) => {
                        let name = a.flags.join("/");
                        return Err(Stop::Usage(format!("argument {name}: ignored explicit argument {}", crate::compare::pyfmt::str_repr(v))));
                    }
                    (Kind::Help, None) => return Err(Stop::Help),
                    (Kind::Metrics, None) => return Err(Stop::Metrics),
                    (Kind::True, None) => drop(out.0.insert(a.dest.clone(), vec!["true".into()])),
                    (Kind::False, None) => drop(out.0.insert(a.dest.clone(), vec!["false".into()])),
                    (_, Some(v)) => drop(out.0.insert(a.dest.clone(), vec![check(a, v)?])),
                    (_, None) => {
                        if i >= argv.len() || Some(i) == end || !matches!(words[i], Word::Value) {
                            return Err(Stop::Usage(format!("argument {}: expected one argument", a.name)));
                        }
                        out.0.insert(a.dest.clone(), vec![check(a, &argv[i])?]);
                        i += 1;
                    }
                }
            }
        }
    }
    let missing: Vec<&str> = cmd.args.iter().filter(|a| a.required && !out.0.contains_key(&a.dest)).map(|a| a.name.as_str()).collect();
    if !missing.is_empty() {
        return Err(Stop::Usage(format!("the following arguments are required: {}", missing.join(", "))));
    }
    if !extra.is_empty() {
        return Err(Stop::Usage(format!("unrecognized arguments: {}", extra.join(" "))));
    }
    for a in &cmd.args {
        let default = match (a.kind, &a.default) {
            (Kind::False, _) => "true".to_string(),
            (_, Some(Value::String(s))) => s.clone(),
            _ => continue,
        };
        out.0.entry(a.dest.clone()).or_insert_with(|| vec![default]);
    }
    Ok(out)
}
