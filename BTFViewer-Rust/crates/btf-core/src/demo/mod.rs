//! `demo_inapp.py`: the guided demo tour. This module reads the demo script
//! (`<demo>` XML), its variables, targets, macros and voice languages, and
//! finds demo packs on disk; `runner` plays a script against a [`runner::Host`].
pub mod audio;
pub mod runner;

use crate::io::is_btf_open_path;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};

pub type Vars = indexmap::IndexMap<String, String>;

static VAR_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\$\{([A-Za-z0-9_./-]+)\}").unwrap());
static LANG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^[a-z]{2}(?:-[a-z0-9]+)?$").unwrap());
static NESTED_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^voice/([^/]+)/[^/]+\.(mp3|wav|m4a|ogg|flac|aac|aiff|aif)$").unwrap());
static DEEP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)/voice/([^/]+)/[^/]+\.(mp3|wav|m4a|ogg|flac|aac|aiff|aif)$").unwrap());
static FLAT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^voice/[^/]+\.(mp3|wav|m4a|ogg|flac|aac|aiff|aif)$").unwrap());

const VOICE_LABELS: [(&str, &str); 8] = [
    ("en", "English"),
    ("zh", "简体中文"),
    ("zh-tw", "中文"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("es", "Español"),
];

// ---------------------------------------------------------------- elements

/// One XML element, detached from the document text (`ET.Element`).
#[derive(Clone, Debug, Default)]
pub struct Elem {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    nodes: Vec<Node>,
}

#[derive(Clone, Debug)]
enum Node {
    Text(String),
    Elem(Elem),
}

impl Elem {
    fn from_xml(n: roxmltree::Node) -> Elem {
        let name = |ns: Option<&str>, local: &str| match ns {
            Some(u) => format!("{{{u}}}{local}"),
            None => local.to_string(),
        };
        Elem {
            tag: name(n.tag_name().namespace(), n.tag_name().name()),
            attrs: n.attributes().map(|a| (name(a.namespace(), a.name()), a.value().to_string())).collect(),
            nodes: n
                .children()
                .filter_map(|c| match c.is_element() {
                    true => Some(Node::Elem(Elem::from_xml(c))),
                    // Comments and processing instructions are dropped.
                    false => c.text().filter(|_| c.is_text()).map(|t| Node::Text(t.to_string())),
                })
                .collect(),
        }
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == name).map(|a| a.1.as_str())
    }

    pub fn children(&self) -> impl Iterator<Item = &Elem> {
        self.nodes.iter().filter_map(|n| match n {
            Node::Elem(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    pub fn find(&self, tag: &str) -> Option<&Elem> {
        self.children().find(|e| e.tag == tag)
    }

    /// `text_content`: all nested text, each element's own part stripped.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for n in &self.nodes {
            match n {
                Node::Text(t) => out.push_str(t),
                Node::Elem(e) => out.push_str(&e.text()),
            }
        }
        strip(&out).to_string()
    }

    /// `text_content(el) or el.attrib.get("value", "")`
    fn text_or_value(&self) -> String {
        let t = self.text();
        if t.is_empty() {
            self.get("value").unwrap_or_default().to_string()
        } else {
            t
        }
    }
}

fn strip(s: &str) -> &str {
    crate::compare::pyfmt::strip(s)
}

/// `load_demo_xml`
pub fn load_xml(path: &Path) -> Result<Elem, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{e}: '{}'", path.display()))?;
    parse_xml(&bytes)
}

pub fn parse_xml(bytes: &[u8]) -> Result<Elem, String> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let root = Elem::from_xml(doc.root_element());
    if root.tag != "demo" {
        return Err(format!("root element must be <demo>, got <{}>", root.tag));
    }
    Ok(root)
}

// ---------------------------------------------------------------- values

/// What the variables may add to one text. Variables made of variables grow by a
/// factor per level: a few hundred bytes of script could fill the memory.
const VARS_MAX_CHARS: usize = 64 * 1024;
pub(crate) const VARS_TOO_LONG: &str = "the variables of the demo script are too long";

/// `expand_vars`: `${name}` replaced, nested up to eight levels. An error when
/// the variables grow out of hand.
pub fn expand_vars(text: &str, vars: &Vars) -> Result<String, String> {
    let mut out = text.to_string();
    let mut left = Some(VARS_MAX_CHARS);
    for _ in 0..8 {
        let next = VAR_RE
            .replace_all(&out, |c: &regex::Captures| {
                let Some(v) = vars.get(&c[1]) else { return c[0].to_string() };
                left = left.and_then(|n| n.checked_sub(v.chars().count()));
                if left.is_some() { v.clone() } else { String::new() }
            })
            .into_owned();
        if left.is_none() {
            return Err(VARS_TOO_LONG.into());
        }
        if next == out {
            break;
        }
        out = next;
    }
    Ok(out)
}

/// `truthy(value, default)` for an attribute.
pub fn truthy(v: Option<&str>, default: bool) -> bool {
    match v {
        None | Some("") => default,
        Some(s) => !matches!(strip(s).to_lowercase().as_str(), "0" | "false" | "no" | "off"),
    }
}

/// Python `float(text)`.
pub fn float(s: &str) -> Option<f64> {
    crate::ai::investigation::py::py_float_str(s)
}

fn float_err(s: &str) -> String {
    format!("could not convert string to float: {}", crate::compare::pyfmt::str_repr(s))
}

// ---------------------------------------------------------------- languages

/// `normalize_voice_lang`
pub fn normalize_voice_lang(raw: &str) -> String {
    let s = strip(raw).replace('_', "-").to_lowercase();
    let mut parts = s.split('-');
    let (a, b) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    match (a, b) {
        ("zh", "tw" | "hant" | "hk" | "mo") => "zh-tw".into(),
        _ => a.to_string(),
    }
}

/// `pick_voice_lang(preferred, available, fallback)`
pub fn pick_voice_lang<S: AsRef<str>>(preferred: &str, available: &[S], fallback: &str) -> String {
    let ids: Vec<String> = available.iter().map(|x| normalize_voice_lang(x.as_ref())).filter(|x| !x.is_empty()).collect();
    let want = normalize_voice_lang(preferred);
    if !want.is_empty() {
        if ids.contains(&want) {
            return want;
        }
        let prefix = want.split('-').next().unwrap_or("").to_string();
        if let Some(hit) = ids.iter().find(|i| **i == prefix || i.starts_with(&format!("{prefix}-"))) {
            return hit.clone();
        }
    }
    let fb = Some(normalize_voice_lang(fallback)).filter(|f| !f.is_empty()).unwrap_or_else(|| "en".into());
    if ids.contains(&fb) {
        return fb;
    }
    if ids.iter().any(|i| i == "en") {
        return "en".into();
    }
    ids.into_iter().next().unwrap_or(fb)
}

/// Language → the names of its folders (`voice_lang_folders`).
pub type VoiceFolders = HashMap<String, Vec<String>>;

/// `voice_lang_folders`: folder names under `<root>/voice/` by normalized
/// language: `{"zh": ["zh-CN"]}`.
pub fn voice_lang_folders(root: &Path) -> VoiceFolders {
    let dir = std::fs::read_dir(root.join("voice")).into_iter().flatten().flatten();
    let mut names: Vec<String> = dir.filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    let mut out = VoiceFolders::new();
    for name in names {
        out.entry(normalize_voice_lang(&name)).or_default().push(name);
    }
    out
}

/// `voice_path_candidates` for a script path such as `…/voice/01_title.mp3`,
/// preferred language first. `folders`: the real folder names of each language,
/// for packs that name them `zh-CN` or `pt-BR`.
pub fn voice_path_candidates(rel: &str, lang: &str, default_lang: &str, folders: &VoiceFolders) -> Vec<String> {
    // The two slashes before the server's name (`//server/share`) stay.
    let single = |s: &str| match s.strip_prefix("//") {
        Some(share) if cfg!(windows) => format!("//{}", share.replace("//", "/")),
        _ => s.replace("//", "/"),
    };
    let n = rel.replace('\\', "/");
    let n = single(n.strip_prefix("./").unwrap_or(&n));
    if n.is_empty() {
        return vec![];
    }
    let parts: Vec<&str> = n.split('/').collect();
    // The last such folder: one above the demo may be called "voice" too.
    let Some(vi) = parts[..parts.len() - 1].iter().rposition(|p| p.to_lowercase() == "voice") else { return vec![n] };
    let prefix = parts[..=vi].join("/");
    let rest = &parts[vi + 1..];
    let base = match rest.first() {
        Some(f) if LANG_RE.is_match(f) => rest[1..].join("/"),
        _ => rest.join("/"),
    };
    let mut out: Vec<String> = Vec::new();
    let mut add = |p: String| {
        let s = single(&p);
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };
    let lang = normalize_voice_lang(lang);
    let def = Some(normalize_voice_lang(default_lang)).filter(|d| !d.is_empty()).unwrap_or_else(|| "en".into());
    let dirs = |id: &String| [id.clone()].into_iter().chain(folders.get(id).into_iter().flatten().cloned()).collect::<Vec<_>>();
    if !lang.is_empty() {
        for dir in dirs(&lang) {
            add(format!("{prefix}/{dir}/{base}"));
        }
    }
    add(format!("{prefix}/{base}"));
    if def != lang {
        for dir in dirs(&def) {
            add(format!("{prefix}/{dir}/{base}"));
        }
    }
    add(n.clone());
    out
}

/// `discover_voice_langs`: languages with audio under `<root>/voice/`.
pub fn discover_voice_langs(root: &Path, default_lang: &str) -> Vec<String> {
    fn walk(dir: &Path, rel: &str, depth: usize, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = format!("{rel}/{}", e.file_name().to_string_lossy());
            match e.file_type() {
                Ok(t) if t.is_dir() && depth < 16 => walk(&e.path(), &name, depth + 1, out),
                Ok(t) if !t.is_dir() => out.push(name),
                _ => {}
            }
        }
    }
    let mut files = Vec::new();
    walk(&root.join("voice"), "voice", 0, &mut files);
    let mut found = BTreeSet::new();
    let mut flat = false;
    for f in &files {
        if let Some(c) = NESTED_RE.captures(f).or_else(|| DEEP_RE.captures(f)) {
            found.insert(normalize_voice_lang(&c[1]));
        } else if FLAT_RE.is_match(f) {
            flat = true;
        }
    }
    if flat {
        found.insert(Some(normalize_voice_lang(default_lang)).filter(|d| !d.is_empty()).unwrap_or_else(|| "en".into()));
    }
    found.into_iter().filter(|x| !x.is_empty()).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lang {
    pub id: String,
    pub label: String,
}

/// The Voice choices of a demo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Languages {
    pub default_id: String,
    pub list: Vec<Lang>,
}

impl Languages {
    pub fn ids(&self) -> Vec<&str> {
        self.list.iter().map(|l| l.id.as_str()).collect()
    }
}

/// `parse_languages`
pub fn parse_languages(root: &Elem) -> Languages {
    let wrap = root.find("languages").or_else(|| root.find("meta").and_then(|m| m.find("languages")));
    let first = |e: &Elem, a: &str, b: &str| e.get(a).filter(|s| !s.is_empty()).or_else(|| e.get(b).filter(|s| !s.is_empty())).map(String::from);
    let mut list: Vec<Lang> = Vec::new();
    let mut default_id = "en".to_string();
    if let Some(w) = wrap {
        let d = normalize_voice_lang(&first(w, "default", "lang").unwrap_or_else(|| "en".into()));
        if !d.is_empty() {
            default_id = d;
        }
        for el in w.children().filter(|e| e.tag == "language") {
            let id = normalize_voice_lang(&first(el, "id", "lang").unwrap_or_default());
            if id.is_empty() || list.iter().any(|l| l.id == id) {
                continue;
            }
            let label = first(el, "label", "name").unwrap_or_else(|| id.clone());
            let label = Some(strip(&label).to_string()).filter(|l| !l.is_empty()).unwrap_or_else(|| id.clone());
            list.push(Lang { id, label });
        }
    }
    if list.is_empty() {
        list.push(Lang { id: "en".into(), label: "English".into() });
    }
    if !list.iter().any(|l| l.id == default_id) {
        default_id = list[0].id.clone();
    }
    Languages { default_id, list }
}

/// `merge_voice_langs`: declared languages, then those found on disk.
pub fn merge_voice_langs(parsed: &Languages, discovered: &[String]) -> Languages {
    let mut out = parsed.clone();
    for d in discovered {
        let id = normalize_voice_lang(d);
        if !id.is_empty() && !out.list.iter().any(|l| l.id == id) {
            let label = VOICE_LABELS.iter().find(|l| l.0 == id).map_or(id.as_str(), |l| l.1).to_string();
            out.list.push(Lang { id, label });
        }
    }
    if !out.list.iter().any(|l| l.id == out.default_id) {
        out.default_id = out.list[0].id.clone();
    }
    out
}

// ---------------------------------------------------------------- script

/// `os.path.abspath`: no symlink resolution, `..` folded.
pub(crate) fn abspath(p: &Path) -> PathBuf {
    let full = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let mut out = PathBuf::new();
    for c in full.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

fn expand_user(p: &str) -> PathBuf {
    match (p.strip_prefix('~'), std::env::var("HOME")) {
        (Some(rest), Ok(home)) if rest.is_empty() || rest.starts_with('/') => PathBuf::from(format!("{home}{rest}")),
        _ => PathBuf::from(p),
    }
}

fn parent(p: &Path) -> &Path {
    p.parent().unwrap_or(p)
}

/// `os.path.realpath`: links followed, and on Windows a path as people write
/// it. What the system answers there (`\\?\C:\…`) knows no `/` and no `..`.
pub(crate) fn realpath(p: &Path) -> std::io::Result<PathBuf> {
    let real = std::fs::canonicalize(p)?;
    #[cfg(windows)]
    if let Some(rest) = real.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        let usual = PathBuf::from(rest.strip_prefix(r"UNC\").map_or(rest.to_string(), |share| format!(r"\\{share}")));
        // Not for a name that only the long form can say (`NUL`, `a.`).
        if std::fs::canonicalize(&usual).is_ok_and(|same| same == real) {
            return Ok(usual);
        }
    }
    Ok(real)
}

/// `build_variables`
pub fn build_variables(root: &Elem, xml: &Path) -> Result<Vars, String> {
    let xml = realpath(xml).unwrap_or_else(|_| abspath(xml));
    let dir = parent(&xml).to_string_lossy().into_owned();
    let mut vars: Vars = [
        ("XML", xml.to_string_lossy().into_owned()),
        ("XML_DIR", dir.clone()),
        ("HOME", std::env::var("HOME").unwrap_or_default()),
        ("CWD", std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default()),
        ("PYTHON", "python3".into()),
        ("REPO", dir.clone()),
        ("BTF", dir),
        ("MOD", "mod".into()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    for child in root.find("meta").into_iter().flat_map(Elem::children) {
        let name = match child.tag.as_str() {
            "title" | "description" | "author" | "languages" => continue,
            "var" => strip(child.get("name").unwrap_or_default()).to_string(),
            t => t.to_string(),
        };
        if !name.is_empty() {
            let v = expand_vars(&child.text_or_value(), &vars)?;
            vars.insert(name, v);
        }
    }
    for _ in 0..3 {
        vars = vars.iter().map(|(k, v)| Ok((k.clone(), expand_vars(v, &vars)?))).collect::<Result<_, String>>()?;
    }
    Ok(vars)
}

/// `parse_targets`: named points as fractions of the window.
pub fn parse_targets(root: &Elem) -> Result<Vec<(String, (f64, f64))>, String> {
    let mut out = Vec::new();
    for pt in root.find("targets").into_iter().flat_map(Elem::children).filter(|e| e.tag == "point") {
        let name = strip(pt.get("name").unwrap_or_default());
        if name.is_empty() {
            continue;
        }
        let num = |k: &str| {
            let s = pt.get(k).ok_or_else(|| format!("'{k}'"))?;
            float(s).ok_or_else(|| float_err(s))
        };
        out.push((name.to_string(), (num("x")?, num("y")?)));
    }
    Ok(out)
}

/// `parse_macros`; a later macro of the same name wins.
pub fn parse_macros(root: &Elem) -> Vec<(String, Elem)> {
    let mut out: Vec<(String, Elem)> = Vec::new();
    for m in root.find("macros").into_iter().flat_map(Elem::children).filter(|e| e.tag == "macro") {
        let name = strip(m.get("name").unwrap_or_default()).to_string();
        if !name.is_empty() {
            out.retain(|x| x.0 != name);
            out.push((name, m.clone()));
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Defaults {
    pub after_voice: f64,
    pub pause: f64,
    pub ai_wait: f64,
    pub move_duration: f64,
    pub audio_block: bool,
}

/// `parse_defaults`
pub fn parse_defaults(root: &Elem) -> Result<Defaults, String> {
    let empty = Elem::default();
    let el = root.find("defaults").unwrap_or(&empty);
    let f = |k: &str, d: f64| el.get(k).map_or(Ok(d), |s| float(s).ok_or_else(|| float_err(s)));
    Ok(Defaults {
        after_voice: f("after_voice", 1.5)?,
        pause: f("pause", 0.8)?,
        ai_wait: f("ai_wait", 35.0)?,
        move_duration: f("move_duration", 0.35)?,
        audio_block: truthy(el.get("audio_block"), false),
    })
}

#[derive(Clone, Debug)]
pub struct Step {
    pub id: String,
    pub title: String,
    pub optional: bool,
    pub tags: BTreeSet<String>,
    pub el: Elem,
}

/// `parse_steps`
pub fn parse_steps(root: &Elem) -> Vec<Step> {
    root.find("steps")
        .into_iter()
        .flat_map(Elem::children)
        .filter(|e| e.tag == "step")
        .map(|el| Step {
            id: el.get("id").unwrap_or("?").to_string(),
            title: el.get("title").unwrap_or_default().to_string(),
            optional: truthy(el.get("optional"), false),
            tags: el.get("tags").unwrap_or_default().split(',').map(|t| strip(t).to_string()).filter(|t| !t.is_empty()).collect(),
            el: el.clone(),
        })
        .collect()
}

// ---------------------------------------------------------------- packs

/// The `.ext` of a path's last part, as `Path.suffix` sees it.
fn suffix(p: &Path) -> bool {
    p.extension().is_some()
}

/// `resolve_media_path`: `${vars}`, `voice/<lang>/` and the usual audio
/// extensions, looked up beside the script and in its base folders.
pub fn resolve_media_path(raw: &str, vars: &Vars) -> PathBuf {
    let expanded = strip(&expand_vars(raw, vars).unwrap_or_else(|_| raw.to_string())).to_string();
    let p = expand_user(&expanded).to_string_lossy().into_owned();
    let var = |k: &str| vars.get(k).cloned().unwrap_or_else(|| ".".into());
    let bases: Vec<PathBuf> = [var("XML_DIR"), var("CWD"), var("BTF"), var("REPO"), ".".into()].iter().map(PathBuf::from).collect();
    let set = |k: &str| vars.get(k).filter(|v| !v.is_empty()).cloned();
    let lang = set("LANG").or_else(|| set("VOICE_LANG")).unwrap_or_default();
    let default = set("VOICE_DEFAULT").unwrap_or_else(|| "en".into());
    let mut roots = voice_path_candidates(&p, &lang, &default, &voice_lang_folders(&bases[0]));
    if roots.is_empty() {
        roots.push(p);
    }
    for root in roots {
        let root = PathBuf::from(root);
        let mut cands = vec![root.clone()];
        if !root.is_absolute() {
            cands.extend(bases.iter().map(|b| b.join(&root)));
        }
        for cand in cands {
            let bare = if suffix(&cand) { cand.with_extension("") } else { cand.clone() };
            if suffix(&cand) && cand.is_file() {
                return cand;
            }
            for ext in ["mp3", "aac", "wav", "m4a", "aiff", "aif", "ogg", "flac"] {
                // `bare` may itself hold a dot ("a.b" of "a.b.mp3").
                let f = if suffix(&bare) { bare.clone() } else { bare.with_extension(ext) };
                if f.is_file() {
                    return f;
                }
            }
            if bare.is_file() {
                return bare;
            }
        }
    }
    PathBuf::from(expanded)
}

fn sorted_files(dir: &Path, keep: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && keep(p)).collect();
    v.sort();
    v
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// `_find_demo_script`
fn find_demo_script(folder: &Path) -> Option<PathBuf> {
    let packaged = folder.join("demo").join("script.xml");
    if packaged.is_file() && load_xml(&packaged).is_ok() {
        return Some(packaged);
    }
    let all = sorted_files(folder, |p| file_name(p).ends_with(".xml"));
    let named: Vec<PathBuf> = all.iter().filter(|p| file_name(p).to_lowercase().contains("demo")).cloned().collect();
    let pick = if named.is_empty() { all } else { named };
    pick.into_iter().find(|p| load_xml(p).is_ok())
}

/// `discover_demo_pack`: `(script, trace)` of a demo XML or pack folder.
pub fn discover_demo_pack(path: &str) -> Option<(String, String)> {
    let raw = abspath(&expand_user(path));
    let (xml, folder) = if raw.is_file() && file_name(&raw).to_lowercase().ends_with(".xml") {
        let dir = parent(&raw).to_path_buf();
        let folder = if file_name(&dir) == "demo" { parent(&dir).to_path_buf() } else { dir };
        (raw, folder)
    } else if raw.is_dir() {
        (find_demo_script(&raw)?, raw)
    } else {
        return None;
    };
    load_xml(&xml).ok()?;
    let btf = [folder.clone(), folder.join("trace")]
        .iter()
        .find_map(|d| sorted_files(d, |p| is_btf_open_path(&p.to_string_lossy())).into_iter().next())?;
    Some((xml.to_string_lossy().into_owned(), btf.to_string_lossy().into_owned()))
}

/// `discover_demo_ai_case`: the AI investigation that ships with a loose demo.
pub fn discover_demo_ai_case(xml: &str) -> Option<Value> {
    let xml = abspath(&expand_user(xml));
    let dir = parent(&xml);
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(root) = load_xml(&xml) {
        if let Some(node) = root.find("meta").and_then(|m| m.find("ai_case")) {
            let r = strip(&node.text_or_value()).to_string();
            let path = build_variables(&root, &xml).and_then(|vars| expand_vars(&r, &vars));
            if let Some(path) = path.ok().filter(|_| !r.is_empty()) {
                // `join` keeps an absolute path as it is.
                cands.push(dir.join(path));
            }
        }
    }
    let tail = Path::new("investigation").join("ai_case.json");
    cands.push(dir.join(&tail));
    cands.push(parent(dir).join(&tail));
    cands.iter().filter(|c| c.is_file()).find_map(|c| serde_json::from_slice(&std::fs::read(c).ok()?).ok())
}

/// `_drop_candidate_paths`: what to open for a dropped file or folder.
pub fn drop_candidate_paths(raw: &str) -> Vec<String> {
    let p = Path::new(raw);
    let xml = file_name(p).to_lowercase().ends_with(".xml");
    let folder = if p.is_file() {
        if raw.to_lowercase().ends_with(crate::export::workspace::EXT) || is_btf_open_path(raw) {
            return vec![raw.to_string()];
        }
        if !xml {
            return vec![];
        }
        parent(p)
    } else if p.is_dir() {
        p
    } else {
        return vec![];
    };
    if discover_demo_pack(raw).is_some() {
        return vec![raw.to_string()];
    }
    sorted_files(folder, |f| is_btf_open_path(&f.to_string_lossy())).iter().map(|f| f.to_string_lossy().into_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages() {
        for (raw, want) in [("zh_TW", "zh-tw"), ("zh-Hant", "zh-tw"), ("zh-CN", "zh"), ("zh", "zh"), ("en-US", "en"), (" ", ""), ("fr_FR.UTF-8", "fr")] {
            assert_eq!(normalize_voice_lang(raw), want, "{raw}");
        }
        assert_eq!(pick_voice_lang("zh-CN", &["en", "zh-tw"], "en"), "zh-tw");
        assert_eq!(pick_voice_lang("de", &["en", "zh-tw"], "zh-tw"), "zh-tw");
        assert_eq!(pick_voice_lang("", &["ja"], "en"), "ja");
        let paths = |rel: &str, lang: &str| voice_path_candidates(rel, lang, "en", &VoiceFolders::new());
        assert_eq!(paths("/d/voice/en/01.mp3", "zh-tw"), ["/d/voice/zh-tw/01.mp3", "/d/voice/01.mp3", "/d/voice/en/01.mp3"]);
        assert_eq!(paths("clips/a.mp3", "en"), ["clips/a.mp3"]);
        // A folder above the demo is called "voice" too.
        assert_eq!(
            paths("/me/Voice/tour/voice/01_title.mp3", "zh-TW"),
            ["/me/Voice/tour/voice/zh-tw/01_title.mp3", "/me/Voice/tour/voice/01_title.mp3", "/me/Voice/tour/voice/en/01_title.mp3"]
        );
        assert_eq!(paths("voice/voice", "en"), ["voice/en/voice", "voice/voice"]);
    }

    /// The case of tests/test_demo_voice_lang.py.
    #[test]
    fn voice_folders_with_a_region_are_played() {
        let dir = std::env::temp_dir().join(format!("btf-voice-region-{}", std::process::id()));
        for name in ["en", "zh-CN", "pt-BR"] {
            std::fs::create_dir_all(dir.join("voice").join(name)).unwrap();
            std::fs::write(dir.join("voice").join(name).join("01.mp3"), b"x").unwrap();
        }
        assert_eq!(discover_voice_langs(&dir, "en"), ["en", "pt", "zh"]);
        for (lang, folder) in [("zh", "zh-CN"), ("pt", "pt-BR"), ("en", "en"), ("ja", "en")] {
            let xml_dir = dir.to_string_lossy().into_owned();
            let vars: Vars = [("XML_DIR", xml_dir.as_str()), ("LANG", lang), ("VOICE_DEFAULT", "en")].map(|(k, v)| (k.to_string(), v.to_string())).into();
            for rel in ["voice/01.mp3", "${XML_DIR}/voice/01.mp3"] {
                let got = resolve_media_path(rel, &vars);
                assert_eq!(got.parent().unwrap().file_name().unwrap(), folder, "{lang} {rel}: {got:?}");
                assert!(got.is_file());
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn variables_that_multiply_are_refused() {
        let meta: String = (1..6).map(|i| format!("<v{i}>{}</v{i}>", format!("${{v{}}}", i - 1).repeat(10))).collect();
        let text = format!("<demo><meta><v0>xxxxxxxxxx</v0>{meta}<ai_case>${{v5}}</ai_case></meta></demo>");
        let root = parse_xml(text.as_bytes()).unwrap();
        assert_eq!(build_variables(&root, Path::new("/no/such/demo.xml")), Err(VARS_TOO_LONG.to_string()));
        // A long text of its own is fine.
        let long = "y".repeat(200_000);
        let vars = Vars::from([("a".to_string(), "b".to_string())]);
        assert_eq!(expand_vars(&format!("{long}${{a}}"), &vars), Ok(format!("{long}b")));
    }

    #[test]
    fn script_values() {
        let root = parse_xml(b"\xef\xbb\xbf<demo><!-- c --><meta><title>T</title><a>x <!-- c -->y</a><var name='b'>${a}!</var><c value='${b}'/></meta><languages default='zh_TW'><language id='zh-TW'/></languages></demo>").unwrap();
        let v = build_variables(&root, Path::new("/no/such/demo.xml")).unwrap();
        assert_eq!((v["a"].as_str(), v["b"].as_str(), v["c"].as_str(), v["XML_DIR"].as_str()), ("x y", "x y!", "x y!", &*std::path::absolute("/no/such").unwrap().to_string_lossy()));
        assert!(!v.contains_key("title"));
        assert_eq!(expand_vars("${a}-${none}", &v).unwrap(), "x y-${none}");
        let l = merge_voice_langs(&parse_languages(&root), &["ja".into(), "xx".into(), "zh-tw".into()]);
        assert_eq!(l.default_id, "zh-tw");
        assert_eq!(l.list.iter().map(|x| x.label.as_str()).collect::<Vec<_>>(), ["zh-tw", "日本語", "xx"]);
        assert!(parse_xml(b"<html/>").unwrap_err().contains("must be <demo>"));
        // No entity definitions: a script cannot expand itself without end.
        assert!(parse_xml(b"<!DOCTYPE demo [<!ENTITY a 'b'>]><demo>&a;</demo>").is_err());
        assert!(parse_defaults(&parse_xml(b"<demo><defaults pause='x'/></demo>").unwrap()).unwrap_err().contains("could not convert"));
    }

    /// A script names its files with `/` and `..` below `${XML_DIR}`.
    #[test]
    fn script_folder_takes_slashes() {
        let dir = std::env::temp_dir().join(format!("btf-script-dir-{}", std::process::id()));
        for f in ["demo", "demo/voice", "trace"] {
            std::fs::create_dir_all(dir.join(f)).unwrap();
        }
        for f in ["demo/script.xml", "demo/voice/01.mp3", "trace/source.btf"] {
            std::fs::write(dir.join(f), b"").unwrap();
        }
        let v = build_variables(&parse_xml(b"<demo/>").unwrap(), &dir.join("demo/script.xml")).unwrap();
        assert!(Path::new(&expand_vars("${XML_DIR}/../trace/source.btf", &v).unwrap()).is_file(), "{}", v["XML_DIR"]);
        assert!(resolve_media_path("${XML_DIR}/voice/01.mp3", &v).is_file());
        assert!(resolve_media_path("${XML_DIR}/voice/01.aac", &v).is_file());
        std::fs::remove_dir_all(&dir).unwrap();
        let share = if cfg!(windows) { "//pc/d/voice/01.mp3" } else { "/pc/d/voice/01.mp3" };
        assert!(voice_path_candidates(r"\\pc\d\voice\01.mp3", "en", "en", &VoiceFolders::new()).contains(&share.to_string()));
    }

    #[test]
    fn packs_on_disk() {
        let dir = std::env::temp_dir().join(format!("btf-pack-{}", std::process::id()));
        let put = |f: &str, b: &[u8]| {
            let p = dir.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b).unwrap();
        };
        let at = |f: &str| f.split('/').fold(dir.clone(), |p, name| p.join(name)).to_string_lossy().into_owned();
        put("pkg/demo/script.xml", b"<demo/>");
        put("pkg/trace/source.btf", b"");
        put("pkg/investigation/ai_case.json", b"{\"a\": 1}");
        put("loose/tour.xml", b"<demo><meta><ai_case>case.json</ai_case></meta></demo>");
        put("loose/t.btf.gz", b"");
        put("loose/case.json", b"{\"b\": 2}");
        put("other/x.xml", b"<x/>");
        put("other/b.btf", b"");
        put("other/a.btf", b"");
        let pkg = Some((at("pkg/demo/script.xml"), at("pkg/trace/source.btf")));
        assert_eq!(discover_demo_pack(&at("pkg")), pkg);
        assert_eq!(discover_demo_pack(&at("pkg/demo/script.xml")), pkg);
        assert_eq!(discover_demo_pack(&at("loose")), Some((at("loose/tour.xml"), at("loose/t.btf.gz"))));
        assert_eq!(discover_demo_pack(&at("other")), None);
        assert_eq!(discover_demo_ai_case(&at("pkg/demo/script.xml")).unwrap()["a"], 1);
        assert_eq!(discover_demo_ai_case(&at("loose/tour.xml")).unwrap()["b"], 2);
        assert_eq!(drop_candidate_paths(&at("pkg")), [at("pkg")]);
        assert_eq!(drop_candidate_paths(&at("other/x.xml")), [at("other/a.btf"), at("other/b.btf")]);
        assert_eq!(drop_candidate_paths(&at("loose/case.json")), [""; 0]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
