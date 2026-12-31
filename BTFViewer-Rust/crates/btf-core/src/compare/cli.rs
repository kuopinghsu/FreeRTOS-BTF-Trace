//! The `python -m btf_viewer_pkg compare` CLI plumbing (cli.py
//! `_cli_resolve_compare_traces`, `_cli_load_trace`,
//! `_cli_export_output_paths`, …) shared by the command line (`crate::cli`)
//! and the `btf-compare-dump` binary.

use crate::io::{list_zip_btf_members, sniff_compression, split_zip_member_path, Compression, ZIP_MEMBER_SEP};
use std::path::{Component, Path, PathBuf};

/// `_cli_validate_range_pair`. `suffix` ends the option names: `-a` for
/// `--lo-a` and `--hi-a`.
pub fn validate_range_pair(lo: Option<i64>, hi: Option<i64>, label: &str, suffix: &str) -> Option<String> {
    if lo.is_none() != hi.is_none() {
        return Some(format!("error: {label} requires both endpoints (--lo{suffix} and --hi{suffix})"));
    }
    if let (Some(l), Some(h)) = (lo, hi) {
        if h <= l {
            return Some(format!("error: {label} end must be greater than start"));
        }
    }
    None
}

/// `os.path.abspath(os.path.expanduser(p))`.
pub fn abspath(p: &str) -> String {
    let expanded = if p == "~" || p.starts_with("~/") {
        match std::env::var("HOME") {
            Ok(home) => format!("{home}{}", &p[1..]),
            Err(_) => p.to_string(),
        }
    } else {
        p.to_string()
    };
    if cfg!(windows) {
        return std::path::absolute(&expanded).map_or(expanded, |p| p.to_string_lossy().into_owned());
    }
    let path = Path::new(&expanded);
    let joined: PathBuf = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map(|d| d.join(path)).unwrap_or_else(|_| path.to_path_buf())
    };
    let mut out: Vec<String> = Vec::new();
    for c in joined.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
            Component::Normal(s) => out.push(s.to_string_lossy().to_string()),
        }
    }
    format!("/{}", out.join("/"))
}

/// `_normalize_open_path`.
pub fn normalize_open_path(path: &str) -> String {
    let (zip_path, member) = split_zip_member_path(path);
    let norm = abspath(zip_path);
    match member {
        Some(m) if !m.is_empty() => format!("{norm}{ZIP_MEMBER_SEP}{m}"),
        _ => norm,
    }
}

/// `_cli_compare_pair_members`.
pub fn pair_members(members: &[String]) -> Option<Vec<String>> {
    if members.len() == 2 {
        return Some(members.to_vec());
    }
    let top: Vec<String> = members.iter().filter(|n| !n.contains('/') && !n.contains('\\')).cloned().collect();
    if top.len() == 2 {
        Some(top)
    } else {
        None
    }
}

pub fn zip_no_btf_message(names: &[String]) -> String {
    let mut files: Vec<String> =
        names.iter().filter(|n| !n.is_empty() && !n.ends_with('/') && !n.ends_with('\\')).cloned().collect();
    if files.is_empty() {
        return "ZIP archive contains no files".into();
    }
    files.sort();
    let more = if files.len() > 8 { "…" } else { "" };
    format!("ZIP archive has no .btf member (found: {}{})", files[..files.len().min(8)].join(", "), more)
}

/// `_cli_resolve_compare_traces`.
pub fn resolve_compare_traces(traces: &[String]) -> Result<(String, String), String> {
    if traces.len() == 2 {
        return Ok((normalize_open_path(&traces[0]), normalize_open_path(&traces[1])));
    }
    if traces.len() != 1 {
        return Err("error: compare expects two .btf paths, or one .zip with two .btf members".into());
    }
    let path = normalize_open_path(&traces[0]);
    let (zip_path, member) = split_zip_member_path(&path);
    if member.is_some_and(|m| !m.is_empty()) {
        return Err("error: a single zip::member path is not enough; pass two members (a.zip::a.btf a.zip::b.btf) or the zip alone".into());
    }
    if !Path::new(zip_path).is_file() {
        return Err(format!("error: trace file not found: {zip_path}"));
    }
    if sniff_compression(zip_path) != Compression::Zip {
        return Err("error: compare needs two traces; pass a second .btf or a .zip with two .btf members".into());
    }
    let names: Vec<String> = std::fs::File::open(zip_path)
        .map_err(|e| e.to_string())
        .and_then(|f| zip::ZipArchive::new(f).map_err(|e| e.to_string()))
        .map(|z| z.file_names().map(|s| s.to_string()).collect())
        .map_err(|e| format!("error: failed to read zip: {e}"))?;
    let members = list_zip_btf_members(&names);
    if members.is_empty() {
        return Err(format!("error: {}", zip_no_btf_message(&names)));
    }
    let Some(picked) = pair_members(&members) else {
        let listing = members.iter().take(12).cloned().collect::<Vec<_>>().join(", ");
        let more = if members.len() > 12 { "…" } else { "" };
        return Err(format!(
            "error: zip has {} .btf members (need exactly two, or exactly two at the archive root); found: {listing}{more}. Pass two paths as archive.zip::member.btf …",
            members.len()
        ));
    };
    Ok((
        format!("{zip_path}{ZIP_MEMBER_SEP}{}", picked[0]),
        format!("{zip_path}{ZIP_MEMBER_SEP}{}", picked[1]),
    ))
}

/// `_cli_load_trace`.
pub fn load_trace(path: &str) -> Result<crate::model::BtfTrace, String> {
    let load_path = normalize_open_path(path);
    let (zip_path, _) = split_zip_member_path(&load_path);
    if !Path::new(zip_path).is_file() {
        return Err(format!("error: trace file not found: {zip_path}"));
    }
    crate::parse_btf(&load_path, None).map_err(|e| format!("error: failed to parse {load_path}: {e}"))
}

/// `os.path.splitext(p)`.
pub fn splitext(p: &str) -> (&str, &str) {
    let sep = p.len() - crate::export::basename(p).len();
    if let Some(dot) = p.rfind('.') {
        if dot > sep && p[sep..dot].chars().any(|c| c != '.') {
            return (&p[..dot], &p[dot..]);
        }
    }
    (p, "")
}

/// The files of `-o` / `--format`.
#[derive(Debug, Default, PartialEq)]
pub struct OutputPaths {
    pub html: Option<String>,
    pub csv: Option<String>,
    pub json: Option<String>,
}

/// `_cli_export_output_paths(output, fmt)`.
pub fn output_paths(output: &str, fmt: Option<&str>) -> OutputPaths {
    let low = output.to_lowercase();
    let fmt = fmt.unwrap_or(if low.ends_with(".csv") {
        "csv"
    } else if low.ends_with(".json") {
        "json"
    } else {
        "html"
    });
    let named = |ends: &[&str]| Some(if ends.iter().any(|e| low.ends_with(e)) { output.into() } else { format!("{output}{}", ends[0]) });
    match fmt {
        "html" => OutputPaths { html: named(&[".html", ".htm"]), ..Default::default() },
        "csv" => OutputPaths { csv: named(&[".csv"]), ..Default::default() },
        "json" => OutputPaths { json: named(&[".json"]), ..Default::default() },
        _ => {
            let (root, ext) = splitext(output);
            let stem = if matches!(ext.to_lowercase().as_str(), ".html" | ".htm" | ".csv" | ".json") { root } else { output };
            let file = |ext: &str| Some(format!("{stem}{ext}"));
            OutputPaths { html: file(".html"), csv: file(".csv"), json: file(".json").filter(|_| fmt == "all") }
        }
    }
}
