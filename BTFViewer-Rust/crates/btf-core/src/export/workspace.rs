//! `workspace.py`: the portable `.btfw` package (manifest + trace + view
//! state + analysis + notebook + AI case + report in one ZIP).
use super::zip_container::{self, is_safe_member};
use crate::ai::pyjson::{dumps, loads, Opts};
use crate::ai::truthy;
use crate::notebook::load_investigation;
use crate::notebook::py::sort_keys_deep;
use crate::notebook::sha256::Sha256;
use serde_json::{json, Map, Value};
use std::io::{Cursor, Read, Write};
use std::path::Path;

pub const SCHEMA_PREFIX: &str = "btf-viewer-workspace/";
pub const VERSION: i64 = 1;
pub const EXT: &str = ".btfw";
const MANIFEST: &str = "manifest.json";
const TRACE_DIR: &str = "trace/";
const TRACE_MEMBER: &str = "trace/source.btf";
const STATE_VIEW: &str = "state/view.json";
const HEALTH: &str = "analysis/health.json";
const FINDINGS: &str = "analysis/findings.json";
const BOOKMARKS: &str = "investigation/bookmarks.json";
const AI_CASE: &str = "investigation/ai_case.json";
const REPORT: &str = "reports/report.html";
const DEMO_PREFIX: &str = "demo/";
const MANIFEST_MAX_BYTES: usize = 1024 * 1024;
const CONTAINER_DESC: &str = ".btfw / ZIP";

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.hexdigest()
}

/// `now_iso()`: UTC, seconds, `Z` suffix.
pub fn now_iso() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// `json.dumps(obj, sort_keys=True, indent=2) + "\n"`
pub fn member_json(v: &Value) -> Vec<u8> {
    let mut s = dumps(&sort_keys_deep(v), Opts { compact: false, indent: Some(2), ensure_ascii: true });
    s.push('\n');
    s.into_bytes()
}

/// The arguments `_run_workspace_export` passes to `save_workspace`.
#[derive(Default)]
pub struct WorkspaceInput<'a> {
    /// `Some` embeds the trace; `None` stores `trace_ref`.
    pub trace_bytes: Option<&'a [u8]>,
    pub trace_ref: String,
    pub trace_name: String,
    pub trace_size: u64,
    pub view_state: Option<Value>,
    pub health: Option<Value>,
    pub findings: Option<Vec<Value>>,
    pub investigation: Option<Value>,
    pub ai_case: Option<Value>,
    pub report_html: Option<String>,
    pub anonymized: bool,
    pub btfviewer_version: String,
    /// `now_iso()`; a parameter so tests can fix it.
    pub stamp: String,
}

/// The archive members in the order `save_workspace` writes them.
pub fn build_members(w: &WorkspaceInput) -> Vec<(String, Vec<u8>)> {
    let embedded = w.trace_bytes.is_some();
    let mut body: Vec<(String, Vec<u8>)> = Vec::new();
    if let Some(b) = w.trace_bytes {
        body.push((TRACE_MEMBER.into(), b.to_vec()));
    }
    if let Some(v) = &w.view_state {
        body.push((STATE_VIEW.into(), member_json(v)));
    }
    if let Some(v) = &w.health {
        body.push((HEALTH.into(), member_json(v)));
    }
    if let Some(v) = &w.findings {
        body.push((FINDINGS.into(), member_json(&Value::Array(v.clone()))));
    }
    if let Some(v) = &w.investigation {
        body.push((BOOKMARKS.into(), member_json(&load_investigation(v))));
    }
    if let Some(v) = &w.ai_case {
        body.push((AI_CASE.into(), member_json(v)));
    }
    let mut report = Value::Null;
    if let Some(h) = &w.report_html {
        report = json!({"path": REPORT, "size": h.len(), "sha256": sha256_hex(h.as_bytes())});
        body.push((REPORT.into(), h.clone().into_bytes()));
    }
    let name = if w.trace_name.is_empty() { super::basename(&w.trace_ref).to_string() } else { w.trace_name.clone() };
    let mut contents: Vec<&str> = body.iter().map(|m| m.0.as_str()).collect();
    contents.sort_unstable();
    let manifest = json!({
        "schema": format!("{SCHEMA_PREFIX}{VERSION}"),
        "kind": "workspace",
        "btfviewer_version": w.btfviewer_version,
        "created": w.stamp,
        "modified": w.stamp,
        "trace": {
            "name": name,
            "size": w.trace_bytes.map_or(w.trace_size, |b| b.len() as u64),
            "sha256": w.trace_bytes.map(sha256_hex).unwrap_or_default(),
            "embedded": embedded,
            "ref": if embedded { "" } else { w.trace_ref.as_str() },
        },
        "analysis": {
            "settings": if w.anonymized { json!({"anonymized": true}) } else { json!({}) },
            "rule_set_version": "",
        },
        "locale": "",
        "report": report,
        "demo": null,
        "attachments": [],
        "contents": contents,
    });
    let mut out = vec![(MANIFEST.to_string(), member_json(&manifest))];
    out.extend(body);
    out
}

/// `save_workspace`: written next to the target, then renamed over it.
pub fn save(path: &Path, w: &WorkspaceInput) -> Result<(), String> {
    save_up_to(path, w, zip_container::MAX_UNCOMPRESSED_BYTES)
}

/// `open` (of every app) refuses packages that hold more than `max` bytes.
fn save_up_to(path: &Path, w: &WorkspaceInput, max: u64) -> Result<(), String> {
    let members = build_members(w);
    let total: u64 = members.iter().map(|(_, data)| data.len() as u64).sum();
    if total > max {
        return Err(format!(
            "The workspace would hold {} MB, and no more than {} MB can be opened again. Save it without the trace.",
            total.div_ceil(1 << 20),
            max >> 20
        ));
    }
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    // The default modification time is 1980-01-01, so saves are reproducible.
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644);
    for (name, data) in members {
        z.start_file(name, opts).map_err(|e| e.to_string())?;
        z.write_all(&data).map_err(|e| e.to_string())?;
    }
    let bytes = z.finish().map_err(|e| e.to_string())?.into_inner();
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let res = std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, path));
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res.map_err(|e| e.to_string())
}

/// What `open_workspace` returns (the parts the viewer uses).
#[derive(Debug, Default)]
pub struct Workspace {
    pub manifest: Value,
    pub kind: String,
    /// Written by a newer schema version.
    pub read_only: bool,
    /// Written by an older schema version.
    pub migrated: bool,
    pub trace_bytes: Option<Vec<u8>>,
    pub trace_embedded: bool,
    pub trace_ref: String,
    pub view_state: Option<Value>,
    pub health: Option<Value>,
    pub findings: Option<Value>,
    pub investigation: Option<Value>,
    pub ai_case: Option<Value>,
    pub report_html: Option<String>,
    pub has_demo: bool,
    /// Files below `demo/`, named relative to it.
    pub demo: Vec<(String, Vec<u8>)>,
    pub warnings: Vec<String>,
}

fn text(m: &Map<String, Value>, k: &str) -> String {
    m.get(k).filter(|v| truthy(v)).map(crate::ai::pyjson::py_str).unwrap_or_default()
}

/// `_schema_version`
fn schema_version(m: &Map<String, Value>) -> Option<i64> {
    crate::compare::pyfmt::strip(text(m, "schema").strip_prefix(SCHEMA_PREFIX)?).parse().ok()
}

/// `migrate_manifest`: whether anything changed.
fn migrate(manifest: &mut Map<String, Value>) -> bool {
    let old = schema_version(manifest).is_some_and(|v| v < VERSION);
    if old {
        manifest.insert("schema".into(), json!(format!("{SCHEMA_PREFIX}{VERSION}")));
    }
    old
}

fn parse_json(raw: &[u8]) -> Result<Value, String> {
    let text = std::str::from_utf8(raw).map_err(|e| e.to_string())?;
    loads(text).map_err(|e| e.to_string())
}

/// `read_manifest`: only the manifest.
pub fn read_manifest(path: &Path) -> Result<Value, String> {
    let not_zip = |_| format!("not a {CONTAINER_DESC} container");
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(f)).map_err(not_zip)?;
    let m = z.by_name(MANIFEST).map_err(|_| "workspace has no manifest.json")?;
    if m.size() > MANIFEST_MAX_BYTES as u64 {
        return Err("manifest.json is implausibly large".into());
    }
    let mut raw = Vec::new();
    m.take(MANIFEST_MAX_BYTES as u64).read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let mut v = parse_json(&raw)?;
    migrate(v.as_object_mut().ok_or("manifest.json is not an object")?);
    Ok(v)
}

/// `extract_workspace`: every safe member below `dest`; the written files.
pub fn extract(path: &Path, dest: &Path) -> Result<Vec<String>, String> {
    let c = zip_container::read_file(path, CONTAINER_DESC)?;
    std::fs::create_dir_all(dest).map_err(|e| super::os_error(&e, dest))?;
    let root = dest.canonicalize().map_err(|e| super::os_error(&e, dest))?;
    let shown = crate::demo::realpath(dest).unwrap_or(root.clone());
    let mut written = vec![];
    for (name, data) in &c.members {
        let target = root.join(name);
        let dir = target.parent().unwrap_or(&root);
        std::fs::create_dir_all(dir).map_err(|e| super::os_error(&e, dir))?;
        // A link already below `dest` must not lead a member out of it.
        let real = dir.canonicalize().map_err(|e| super::os_error(&e, dir))?;
        if !real.starts_with(&root) || target.is_symlink() {
            return Err(format!("refusing to extract outside destination: {}", crate::compare::pyfmt::str_repr(name)));
        }
        std::fs::write(&target, data).map_err(|e| super::os_error(&e, &target))?;
        written.push(crate::demo::abspath(&shown.join(name)).to_string_lossy().into_owned());
    }
    Ok(written)
}

pub fn open_bytes(data: &[u8]) -> Result<Workspace, String> {
    interpret(zip_container::read(data, CONTAINER_DESC)?)
}

pub fn open(path: &Path) -> Result<Workspace, String> {
    interpret(zip_container::read_file(path, CONTAINER_DESC)?)
}

/// `_interpret_workspace_members`
fn interpret(c: zip_container::Container) -> Result<Workspace, String> {
    let zip_container::Container { mut members, mut warnings } = c;
    let raw = members.get(MANIFEST).ok_or("workspace has no manifest.json")?;
    if raw.len() > MANIFEST_MAX_BYTES {
        return Err("manifest.json is implausibly large".into());
    }
    let Value::Object(mut manifest) = parse_json(raw)? else {
        return Err("manifest.json is not an object".into());
    };
    // `migrate_manifest`: there are no older schemas with a migration step, so
    // an older one is stamped as current; newer and unknown ones are kept.
    let ver = schema_version(&manifest);
    let migrated = migrate(&mut manifest);
    let empty = Map::new();
    let trace = manifest.get("trace").and_then(Value::as_object).unwrap_or(&empty);
    let trace_embedded = trace.get("embedded").is_some_and(truthy);
    let trace_ref = text(trace, "ref");
    let hash = text(trace, "sha256");
    let mut trace_bytes = None;
    if trace_embedded {
        let mut names: Vec<&String> = members.keys().filter(|n| n.starts_with(TRACE_DIR) && !n.ends_with('/')).collect();
        names.sort();
        let name = if members.contains_key(TRACE_MEMBER) { Some(TRACE_MEMBER.to_string()) } else { names.first().map(|s| s.to_string()) };
        trace_bytes = name.and_then(|n| members.swap_remove(&n));
        if trace_bytes.as_ref().is_some_and(|b| !hash.is_empty() && sha256_hex(b) != hash) {
            warnings.push("embedded trace hash does not match the manifest".into());
        }
    }
    let mut member = |n: &str| {
        let read = parse_json(members.get(n)?);
        if let Err(e) = &read {
            warnings.push(format!("{n} cannot be read: {e}"));
        }
        read.ok().filter(|v| !v.is_null())
    };
    let view_state = member(STATE_VIEW);
    let health = member(HEALTH);
    let findings = member(FINDINGS);
    let investigation = member(BOOKMARKS).map(|v| load_investigation(&v));
    let ai_case = member(AI_CASE);
    let kind = text(&manifest, "kind");
    let has_demo = kind == "demo" || members.keys().any(|n| n.starts_with(DEMO_PREFIX) && !n.ends_with('/'));
    if has_demo && !members.contains_key("demo/script.xml") {
        warnings.push("demo package has no demo/script.xml".into());
    }
    Ok(Workspace {
        kind: if kind.is_empty() { "workspace".into() } else { kind },
        read_only: ver.is_some_and(|v| v > VERSION),
        migrated,
        trace_bytes,
        trace_embedded,
        trace_ref,
        view_state,
        health,
        findings,
        investigation,
        ai_case,
        report_html: members.get(REPORT).map(|b| String::from_utf8_lossy(b).into_owned()),
        has_demo,
        demo: members
            .into_iter()
            .filter_map(|(n, b)| Some((n.strip_prefix(DEMO_PREFIX).filter(|r| !r.is_empty() && !r.ends_with('/'))?.to_string(), b)))
            .collect(),
        warnings,
        manifest: Value::Object(manifest),
    })
}

/// `_workspace_has_portable_view_state`: the shared Session schema rather than
/// the reduced one older Desktop versions wrote.
pub fn has_portable_view_state(v: &Value) -> bool {
    ["timelineViewport", "timelineOptions", "tabFilters", "findQuery", "statsSectionCollapsed"]
        .iter()
        .any(|k| v.get(k).is_some())
}

/// The trace a referenced (not embedded) workspace points at, resolved next to
/// the package like `_open_workspace_file`. `Err` is the dialog text.
pub fn resolve_trace_ref(package: &Path, trace_ref: &str) -> Result<String, String> {
    let (archive, inner) = crate::io::split_zip_member_path(trace_ref);
    let unavailable =
        || format!("Package references an unavailable trace:\n{}", if trace_ref.is_empty() { "unknown" } else { trace_ref });
    if archive.is_empty() {
        return Err(unavailable());
    }
    let full = std::path::absolute(package).unwrap_or_else(|_| package.to_path_buf());
    let file = full.parent().unwrap_or(Path::new("/")).join(archive);
    let low = archive.to_lowercase();
    if !file.is_file() || low.ends_with(EXT) || low.ends_with(".xml") {
        return Err(unavailable());
    }
    let mut p = file.to_string_lossy().into_owned();
    if let Some(m) = inner {
        p = format!("{p}{}{m}", crate::io::ZIP_MEMBER_SEP);
    }
    let open = |e: String| format!("Cannot open package trace:\n{e}");
    let mut found = crate::io::expand_open_paths(&p).map_err(open)?;
    if found.len() != 1 {
        return Err(open("The workspace must reference one trace in the ZIP archive.".into()));
    }
    Ok(found.remove(0))
}

/// File name the embedded trace is staged under (`_open_workspace_file`).
pub fn staged_trace_name(ws: &Workspace, package: &Path) -> String {
    let own = package.file_name().map(|n| n.to_string_lossy().replace(EXT, ".btf")).unwrap_or_default();
    let name = ws.manifest.get("trace").and_then(|t| t.get("name")).and_then(Value::as_str).filter(|s| !s.is_empty());
    let stem = super::export_base_name(super::basename(name.unwrap_or(&own)), "trace");
    let stem = super::basename(&stem);
    // The name comes from the package: keep it a plain file name.
    let stem = if is_safe_member(stem) { stem } else { "trace" };
    format!("{stem}{}", super::staged_trace_ext(ws.trace_bytes.as_deref().unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(trace: Option<&[u8]>) -> WorkspaceInput<'_> {
        WorkspaceInput {
            trace_bytes: trace,
            trace_ref: "/data/t.btf".into(),
            trace_name: "t.btf".into(),
            view_state: Some(json!({"version": 3, "findQuery": "é", "cursors": [1, null]})),
            findings: Some(vec![json!({"rule_id": "X"})]),
            report_html: Some("<p>σ</p>".into()),
            stamp: "2026-01-02T03:04:05Z".into(),
            ..Default::default()
        }
    }

    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("btfw-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.btfw");
        save(&p, &sample(Some(b"#version 1\n"))).unwrap();
        let w = open(&p).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "the temporary file is gone");
        std::fs::remove_file(&p).unwrap();
        std::fs::remove_dir(&dir).unwrap();
        assert_eq!(w.trace_bytes.as_deref(), Some(&b"#version 1\n"[..]));
        assert_eq!(w.view_state.as_ref().unwrap()["findQuery"], "é");
        assert!(has_portable_view_state(w.view_state.as_ref().unwrap()));
        assert_eq!(w.report_html.as_deref(), Some("<p>σ</p>"));
        assert!(w.warnings.is_empty() && !w.read_only && !w.has_demo);
        assert_eq!(w.manifest["contents"], json!(["analysis/findings.json", "reports/report.html", "state/view.json", "trace/source.btf"]));
        assert_eq!(staged_trace_name(&w, &p), "t.btf");
    }

    /// Python writes a file name that is not UTF-8 with lone surrogates.
    #[test]
    fn a_name_that_is_not_utf8_opens() {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in [
            (MANIFEST, r#"{"schema": "btf-viewer-workspace/1", "trace": {"name": "\udcfcberlauf.btf"}}"#),
            (STATE_VIEW, r#"{"version": 3, "traceName": "\udcfcberlauf.btf"}"#),
            (AI_CASE, "{cut off"),
        ] {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(data.as_bytes()).unwrap();
        }
        let bytes = z.finish().unwrap().into_inner();
        let w = open_bytes(&bytes).unwrap();
        assert_eq!(w.manifest["trace"]["name"], "\u{fffd}berlauf.btf");
        assert_eq!(w.view_state.as_ref().unwrap()["traceName"], "\u{fffd}berlauf.btf");
        assert!(w.ai_case.is_none());
        assert!(w.warnings.len() == 1 && w.warnings[0].starts_with("investigation/ai_case.json cannot be read: "), "{:?}", w.warnings);
        let p = std::env::temp_dir().join(format!("btfw-name-{}.btfw", std::process::id()));
        std::fs::write(&p, bytes).unwrap();
        let man = read_manifest(&p);
        std::fs::remove_file(&p).unwrap();
        assert_eq!(man.unwrap()["trace"]["name"], "\u{fffd}berlauf.btf");
    }

    #[test]
    fn a_package_too_large_to_open_is_not_saved() {
        let dir = std::env::temp_dir().join(format!("btfw-size-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.btfw");
        let trace = vec![b'x'; (4 << 20) + 1];
        let e = save_up_to(&p, &sample(Some(&trace)), 3 << 20).unwrap_err();
        assert_eq!(e, "The workspace would hold 5 MB, and no more than 3 MB can be opened again. Save it without the trace.");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        save_up_to(&p, &sample(Some(&trace)), 5 << 20).unwrap();
        std::fs::remove_file(&p).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn referenced_trace_is_not_embedded() {
        let m = build_members(&sample(None));
        let man: Value = serde_json::from_slice(&m[0].1).unwrap();
        assert_eq!(man["trace"], json!({"embedded": false, "name": "t.btf", "ref": "/data/t.btf", "sha256": "", "size": 0}));
        assert!(m.iter().all(|x| !x.0.starts_with("trace/")));
        assert!(resolve_trace_ref(Path::new("/x/a.btfw"), "/no/such.btf").unwrap_err().contains("unavailable"));
    }

    #[test]
    fn hostile_trace_name_stays_a_file_name() {
        let mut w = Workspace { trace_bytes: Some(b"BZh9".to_vec()), ..Default::default() };
        // `\` parts folders on Windows only; elsewhere the name is refused.
        let back = if cfg!(windows) { "b.btf.bz2" } else { "trace.btf.bz2" };
        for (name, want) in [("../../etc/passwd.btf", "passwd.btf.bz2"), ("..", "trace.btf.bz2"), ("a\\..\\b", back)] {
            w.manifest = json!({"trace": {"name": name}});
            assert_eq!(staged_trace_name(&w, Path::new("p.btfw")), want);
        }
    }
}
