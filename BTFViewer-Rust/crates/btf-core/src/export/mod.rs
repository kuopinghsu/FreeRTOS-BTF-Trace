//! File ▸ Export… targets: Perfetto JSON (`perfetto_export.py`), cursor-range
//! BTF (`btf_slice.py`), the `Task-N` anonymizer (`anonymize_export.py`) and
//! the portable workspace (`workspace.py`, `zip_container.py`).
pub mod anonymize;
pub mod perfetto;
pub mod slice;
pub mod workspace;
pub mod zip_container;

use once_cell::sync::Lazy;
use regex::Regex;

/// `_EXPORT_BASENAME_RE`
static BASENAME_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\.(btf\.gz|btf\.bz2|btf\.zip|btf|btfw|json|gz|bz2|zip)$").unwrap());

/// `_export_base_name`: `…/example-8cores.btf.gz` → `…/example-8cores`.
pub fn export_base_name(path: &str, fallback: &str) -> String {
    let s = crate::compare::pyfmt::strip(path);
    if s.is_empty() {
        return fallback.to_string();
    }
    let out = BASENAME_RE.replace(s, "");
    if out.is_empty() {
        fallback.to_string()
    } else {
        out.into_owned()
    }
}

/// `_staged_trace_ext`: the extension whose codec matches the magic bytes.
pub fn staged_trace_ext(data: &[u8]) -> &'static str {
    if data.starts_with(b"\x1f\x8b") {
        ".btf.gz"
    } else if data.starts_with(b"BZh") {
        ".btf.bz2"
    } else if data.starts_with(b"PK") {
        ".btf.zip"
    } else {
        ".btf"
    }
}

/// The bytes of the trace file itself, still compressed (a ZIP member's bytes
/// for a `zip::member` path).
pub fn trace_file_bytes(path: &str) -> Result<Vec<u8>, String> {
    let (file, member) = crate::io::split_zip_member_path(path);
    let Some(m) = member else { return std::fs::read(file).map_err(|e| e.to_string()) };
    let f = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let entry = z.by_name(m).map_err(|e| e.to_string())?;
    let limit = crate::io::MAX_TRACE_FILE_BYTES;
    std::io::Read::read_to_end(&mut std::io::Read::take(entry, limit + 1), &mut out).map_err(|e| e.to_string())?;
    if out.len() as u64 > limit {
        return Err("The trace is too large.".into());
    }
    Ok(out)
}

/// Size of what [`trace_file_bytes`] returns.
pub fn trace_file_size(path: &str) -> Result<u64, String> {
    let (file, member) = crate::io::split_zip_member_path(path);
    let Some(m) = member else { return std::fs::metadata(file).map(|m| m.len()).map_err(|e| e.to_string()) };
    let f = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    let n = z.by_name(m).map_err(|e| e.to_string())?.size();
    Ok(n)
}

/// `str(OSError)`: `[Errno 2] No such file or directory: '/x'`.
pub fn os_error(e: &std::io::Error, path: impl AsRef<std::path::Path>) -> String {
    let text = e.to_string();
    let file = crate::compare::pyfmt::str_repr(&path.as_ref().to_string_lossy());
    match e.raw_os_error() {
        Some(n) => format!("[Errno {n}] {}: {file}", text.trim_end_matches(&format!(" (os error {n})"))),
        None => format!("{text}: {file}"),
    }
}

/// `os.path.basename`
pub fn basename(path: &str) -> &str {
    #[cfg(windows)]
    let cut = path.rfind(['/', '\\', ':']);
    #[cfg(not(windows))]
    let cut = path.rfind('/');
    cut.map_or(path, |i| &path[i + 1..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_names() {
        assert_eq!(export_base_name("/a/example-8cores.btf.gz", "trace"), "/a/example-8cores");
        assert_eq!(export_base_name("/a/x.BTFW", "trace"), "/a/x");
        assert_eq!(export_base_name("/a/x.zip::sub/t.btf", "trace"), "/a/x.zip::sub/t");
        assert_eq!(export_base_name("  ", "workspace"), "workspace");
        assert_eq!(export_base_name(".btf", "trace"), "trace");
        assert_eq!(staged_trace_ext(b"\x1f\x8b\x08"), ".btf.gz");
        assert_eq!(staged_trace_ext(b"#ver"), ".btf");
    }
}
