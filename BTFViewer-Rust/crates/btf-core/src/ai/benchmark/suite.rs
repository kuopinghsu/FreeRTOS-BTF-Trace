//! What a benchmark runs on: the dataset (`load_benchmark_dataset`), the live
//! suite file (`load_benchmark_suite_xml`), and which of their cases and
//! models are picked.
use super::pyerr;
use super::xml::{self, Elem};
use crate::ai::evidence::pyv::{py_int_str, pystr, s};
use crate::ai::{get_str, truthy};
use crate::ai::investigation::py::py_float_str;
use crate::ai::report::os_error_text;
use crate::ai::settings::{is_local_host, normalize_api_key, normalize_base_url, parse_tls_verify, read_env_key, resolve_api_key};
use crate::compare::pyfmt::{lower, str_repr, strip};
use serde_json::Value;
use std::path::{Component, Path, PathBuf};

/// One `<model>` of the suite. No `Debug`: it holds an API key.
#[derive(Clone)]
pub struct ModelSpec {
    pub id: String,
    pub base_url: String,
    pub tls_verify: bool,
    pub api_key: String,
    pub api_key_env: String,
    pub preset: String,
    /// 0: not set.
    pub timeout_s: f64,
    pub optional: bool,
}

/// A live suite.
pub struct Suite {
    pub dataset: String,
    pub fail_under: Option<i64>,
    pub output: String,
    pub models: Vec<ModelSpec>,
}

/// `str(pathlib.Path(p))`
fn path_str(p: &str) -> String {
    let path: PathBuf = Path::new(p).components().filter(|c| *c != Component::CurDir).collect();
    if path.as_os_str().is_empty() { ".".into() } else { path.to_string_lossy().into_owned() }
}

/// `Path.resolve()`: links are followed as far as the path exists.
fn resolve(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => {
                out.push(c);
                out = std::fs::canonicalize(&out).unwrap_or(out);
            }
        }
    }
    out
}

/// `_cases_from_json_obj`
fn cases_of(raw: Value) -> Result<Vec<Value>, String> {
    let list = match raw {
        Value::Array(a) => a,
        mut one => match one.get_mut("cases").map(Value::take) {
            Some(Value::Array(a)) => a,
            _ if one.get("id").is_some_and(truthy) => vec![one],
            _ => return Err("benchmark dataset must be a JSON list, {cases: [...]}, or a case object".into()),
        },
    };
    Ok(list.into_iter().filter(Value::is_object).collect())
}

/// `load_benchmark_dataset`: a JSON file, or a folder with `dataset.json` or
/// one file per case. The trace files a case names are not opened.
pub fn load_dataset(path: &str) -> Result<Vec<Value>, String> {
    let src = path_str(path);
    let dir = Path::new(&src);
    let files = if dir.is_dir() {
        let index = dir.join("dataset.json");
        if index.is_file() {
            vec![index]
        } else {
            let listed = std::fs::read_dir(dir).map_err(|e| os_error_text(&e, Some(&src)))?;
            let mut names: Vec<String> = listed.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.retain(|n| n.ends_with(".json") && n != "package.json");
            names.sort();
            names.iter().map(|n| dir.join(n)).collect()
        }
    } else if dir.is_file() {
        vec![dir.to_path_buf()]
    } else {
        return Err(format!("benchmark dataset not found: {src}"));
    };
    if files.is_empty() {
        return Err(format!("no dataset.json or *.json cases in {src}"));
    }
    let mut out: Vec<Value> = vec![];
    for f in files {
        for case in cases_of(pyerr::json_loads(&pyerr::read_text(&f)?)?)? {
            let id = get_str(&case, "id");
            if id.is_empty() || !out.iter().any(|c| get_str(c, "id") == id) {
                out.push(case);
            }
        }
    }
    Ok(out)
}

/// `<endpoint>`, or what a `<model>` says over it.
#[derive(Clone)]
struct Endpoint {
    base_url: String,
    tls_verify: bool,
    api_key: String,
    api_key_env: String,
    preset: String,
    timeout_s: f64,
}

fn text(el: Option<&Elem>) -> &str {
    el.map_or("", |e| strip(&e.text))
}

/// The text of child `names`, else the attribute `attrs`.
fn text_or_attr<'a>(el: &'a Elem, names: &[&str], attrs: &[&str]) -> &'a str {
    let t = text(el.child(names));
    if t.is_empty() { strip(el.attr_or(attrs)) } else { t }
}

/// `resolve_benchmark_api_key`: the named variable, else the key in the file;
/// the shared variables only when none is named.
fn resolve_key(key: &str, env: &str) -> String {
    let named = if env.is_empty() { String::new() } else { read_env_key(&[env]) };
    if !named.is_empty() {
        return named;
    }
    let key = normalize_api_key(key);
    if key.is_empty() && env.is_empty() { resolve_api_key("", "", "") } else { key }
}

/// `_parse_benchmark_endpoint_xml`
fn endpoint(el: &Elem, defaults: &Endpoint) -> Endpoint {
    let mut out = defaults.clone();
    let url = text_or_attr(el, &["base-url", "base_url", "url"], &["base-url", "base_url"]);
    if !url.is_empty() {
        out.base_url = normalize_base_url(url);
    }
    let tls_el = el.child(&["tls-verify", "tls_verify"]);
    let tls_text = Some(text(tls_el)).filter(|t| !t.is_empty()).or_else(|| tls_el?.get("value"));
    if let Some(tls) = el.get("tls-verify").or_else(|| el.get("tls_verify")).or(tls_text) {
        out.tls_verify = parse_tls_verify(tls);
    }
    if matches!(lower(strip(el.attr_or(&["insecure"]))).as_str(), "1" | "true" | "yes" | "on") {
        out.tls_verify = false;
    }
    let key_el = el.child(&["api-key", "api_key"]);
    let mut env = key_el.map_or("", |k| strip(k.attr_or(&["env"])));
    if env.is_empty() {
        env = strip(el.attr_or(&["api-key-env", "api_key_env"]));
    }
    if !env.is_empty() || !text(key_el).is_empty() {
        out.api_key_env = env.into();
        out.api_key = resolve_key(text(key_el), env);
    }
    let preset = text_or_attr(el, &["preset"], &["preset"]);
    if !preset.is_empty() {
        out.preset = preset.into();
    }
    if let Some(t) = py_float_str(text_or_attr(el, &["timeout-s", "timeout_s", "timeout"], &["timeout-s", "timeout_s"])) {
        out.timeout_s = t;
    }
    out
}

/// `load_benchmark_suite_xml`
pub fn load_suite(path: &str) -> Result<Suite, String> {
    let src = path_str(path);
    let file = Path::new(&src);
    if !file.is_file() {
        return Err(format!("benchmark suite not found: {src}"));
    }
    let bytes = std::fs::read(file).map_err(|e| os_error_text(&e, Some(&src)))?;
    let root = xml::parse(&bytes).map_err(|e| format!("invalid benchmark XML {src}: {e}"))?;
    let tag = lower(root.tag.rsplit('}').next().unwrap_or(""));
    if !matches!(tag.as_str(), "ai-benchmark" | "benchmark" | "suite") {
        return Err(format!("benchmark XML root must be <ai-benchmark> (got <{}>)", root.tag));
    }
    let mut defaults =
        Endpoint { base_url: String::new(), tls_verify: true, api_key: String::new(), api_key_env: String::new(), preset: String::new(), timeout_s: 0.0 };
    if let Some(el) = root.child(&["endpoint", "defaults"]) {
        defaults = endpoint(el, &defaults);
    }
    let mut models = vec![];
    for node in root.child(&["models"]).unwrap_or(&root).children.iter().filter(|c| c.tag == "model") {
        let id = strip(Some(node.attr_or(&["id", "name"])).filter(|v| !v.is_empty()).unwrap_or(text(Some(node))));
        if id.is_empty() {
            continue;
        }
        let ep = endpoint(node, &defaults);
        if ep.base_url.is_empty() {
            return Err(format!("model {} has no base-url (set <endpoint> or per-model)", str_repr(id)));
        }
        let optional = lower(strip(node.attr_or(&["optional", "opt"])));
        models.push(ModelSpec {
            id: id.into(),
            base_url: ep.base_url,
            tls_verify: ep.tls_verify,
            api_key: ep.api_key,
            api_key_env: ep.api_key_env,
            preset: ep.preset,
            timeout_s: ep.timeout_s,
            optional: matches!(optional.as_str(), "1" | "true" | "yes" | "on" | "enable" | "enabled" | "secure"),
        });
    }
    if models.is_empty() {
        return Err("benchmark XML has no <model id=...> entries".into());
    }
    let dataset = Some(text(root.child(&["dataset"]))).filter(|t| !t.is_empty()).unwrap_or("tests/ai");
    let cwd = std::env::current_dir().unwrap_or_default();
    let near_suite = resolve(&cwd.join(file.parent().unwrap_or(Path::new(""))).join(dataset));
    let dataset = match resolve(&cwd.join(dataset)) {
        _ if Path::new(dataset).is_absolute() => path_str(dataset),
        near_cwd if !near_cwd.exists() && near_suite.exists() => near_suite.to_string_lossy().into_owned(),
        near_cwd => near_cwd.to_string_lossy().into_owned(),
    };
    Ok(Suite {
        dataset,
        fail_under: py_int_str(text(root.child(&["fail-under", "fail_under"]))),
        output: text(root.child(&["output"])).into(),
        models,
    })
}

/// `parse_live_benchmark_models`: a comma-separated list of ids.
fn split_ids(raw: &str) -> Vec<&str> {
    raw.split(',').map(strip).filter(|x| !x.is_empty()).collect()
}

/// The items `raw` names, in its order (the last item with an id counts).
fn pick<T: Clone>(items: &[T], raw: &str, id: impl Fn(&T) -> String, unknown: &str) -> Result<Vec<T>, String> {
    let (mut out, mut missing) = (vec![], vec![]);
    for want in split_ids(raw) {
        match items.iter().rfind(|x| id(x) == want) {
            Some(x) => out.push(x.clone()),
            None => missing.push(want),
        }
    }
    if missing.is_empty() {
        return Ok(out);
    }
    let mut known: Vec<String> = vec![];
    for x in items.iter().map(id) {
        if !known.contains(&x) {
            known.push(x);
        }
    }
    let known = Some(known.join(", ")).filter(|k| !k.is_empty()).unwrap_or("(none)".into());
    Err(format!("{unknown}: {} (have {known})", missing.join(", ")))
}

/// `select_benchmark_cases`: `--only-cases`, else every case.
pub fn select_cases(cases: &[Value], raw: &str) -> Result<Vec<Value>, String> {
    if split_ids(raw).is_empty() {
        return Ok(cases.to_vec());
    }
    pick(cases, raw, |c| s(c, "id"), "case id(s) not in dataset")
}

/// `select_benchmark_suite_models`: `--models`, else every model but the
/// optional remote ones without a key.
pub fn select_models(models: &[ModelSpec], raw: &str) -> Result<Vec<ModelSpec>, String> {
    if split_ids(raw).is_empty() {
        return Ok(models.iter().filter(|m| !m.optional || !m.api_key.is_empty() || is_local_host(&m.base_url)).cloned().collect());
    }
    pick(models, raw, |m| m.id.clone(), "model id(s) not in suite XML")
}

/// `str(case.get("id") or "?")`
pub(super) fn case_name(case: &Value) -> String {
    case.get("id").filter(|v| truthy(v)).map_or("?".into(), pystr)
}
