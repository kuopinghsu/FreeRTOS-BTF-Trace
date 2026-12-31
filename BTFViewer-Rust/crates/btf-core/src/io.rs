//! Opening plain / gzip / bz2 / zip traces (port of the file helpers in parser.py).

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

pub const MAX_TRACE_FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const MAX_TRACE_LINE_CHARS: usize = 4 * 1024 * 1024;
pub const ZIP_MEMBER_SEP: &str = "::";
pub const BTF_NAME_EXTS: &[&str] = &[
    ".btf", ".btf.gz", ".btf.bz2", ".btf.zip", ".gz", ".bz2", ".zip",
];

/// `is_btf_open_path`
pub fn is_btf_open_path(path: &str) -> bool {
    let mut lower = path.to_lowercase();
    if let Some(i) = lower.find(ZIP_MEMBER_SEP) {
        lower.truncate(i);
    }
    BTF_NAME_EXTS.iter().any(|e| lower.ends_with(e))
}

/// `_split_zip_member_path`
pub fn split_zip_member_path(filepath: &str) -> (&str, Option<&str>) {
    match filepath.find(ZIP_MEMBER_SEP) {
        Some(i) if i > 0 => (&filepath[..i], Some(&filepath[i + ZIP_MEMBER_SEP.len()..])),
        _ => (filepath, None),
    }
}

/// `_trace_display_name`
pub fn trace_display_name(path: &str) -> String {
    let (_zip, member) = split_zip_member_path(path);
    let p = member
        .map(|m| m.replace('\\', "/"))
        .unwrap_or_else(|| path.to_string());
    let base = p.rsplit(['/', '\\']).next().unwrap_or(&p).to_string();
    if base.is_empty() {
        member.unwrap_or(path).to_string()
    } else {
        base
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Compression {
    None,
    Gzip,
    Bz2,
    Zip,
}

/// `_sniff_compression`
pub fn sniff_compression(filepath: &str) -> Compression {
    let (zip_path, _) = split_zip_member_path(filepath);
    let mut magic = [0u8; 4];
    let n = File::open(zip_path)
        .and_then(|mut f| f.read(&mut magic))
        .unwrap_or(0);
    let m = &magic[..n];
    if m.starts_with(&[0x1f, 0x8b]) {
        return Compression::Gzip;
    }
    if m.starts_with(b"BZh") {
        return Compression::Bz2;
    }
    if m.starts_with(b"PK") {
        return Compression::Zip;
    }
    let lower = zip_path.to_lowercase();
    if lower.ends_with(".gz") {
        Compression::Gzip
    } else if lower.ends_with(".bz2") {
        Compression::Bz2
    } else if lower.ends_with(".zip") {
        Compression::Zip
    } else {
        Compression::None
    }
}

/// `_is_zip_companion`: the metadata files macOS adds to a zip (`__MACOSX/._run.btf`).
fn is_zip_companion(name: &str) -> bool {
    let mut parts = name.split(['/', '\\']);
    name.rsplit(['/', '\\']).next().is_some_and(|base| base.starts_with("._")) || parts.any(|p| p == "__MACOSX")
}

fn zip_file_entries(names: &[String]) -> Vec<String> {
    names
        .iter()
        .filter(|n| !n.is_empty() && !n.ends_with('/') && !n.ends_with('\\') && !is_zip_companion(n))
        .cloned()
        .collect()
}

/// `_list_zip_btf_members`
pub fn list_zip_btf_members(names: &[String]) -> Vec<String> {
    let mut v: Vec<String> = zip_file_entries(names)
        .into_iter()
        .filter(|n| {
            let l = n.to_lowercase();
            l.ends_with(".btf") && !l.ends_with(".btf.gz") && !l.ends_with(".btf.bz2")
        })
        .collect();
    v.sort_by_key(|n| {
        (
            n.matches('/').count() + n.matches('\\').count(),
            n.to_lowercase(),
        )
    });
    v
}

fn zip_no_btf_message(names: &[String]) -> String {
    let mut files = zip_file_entries(names);
    if files.is_empty() {
        return "ZIP archive contains no files".into();
    }
    files.sort();
    let more = if files.len() > 8 { "…" } else { "" };
    format!(
        "ZIP archive has no .btf member (found: {}{})",
        files[..files.len().min(8)].join(", "),
        more
    )
}

/// `_pick_zip_btf_member`
pub fn pick_zip_btf_member(names: &[String]) -> Result<String, String> {
    let members = list_zip_btf_members(names);
    if members.len() == 1 {
        return Ok(members[0].clone());
    }
    if members.len() > 1 {
        let mut top: Vec<String> = members
            .iter()
            .filter(|n| !n.contains('/') && !n.contains('\\'))
            .cloned()
            .collect();
        if top.is_empty() {
            top = members.clone();
        }
        top.sort();
        return Ok(top[0].clone());
    }
    Err(zip_no_btf_message(names))
}

/// Python's text for a `.gz` that ends too early.
fn cut_off(e: std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::UnexpectedEof => "Compressed file ended before the end-of-stream marker was reached".into(),
        _ if e.to_string() == "incomplete deflate stream" => "Compressed file ended before the end-of-stream marker was reached".into(),
        _ => e.to_string(),
    }
}

/// All members of a gzip file, at most `limit` + 1 bytes. Zeros after a member
/// are padding, as for Python.
fn read_gzip(mut f: impl BufRead, limit: u64, buf: &mut Vec<u8>) -> std::io::Result<()> {
    loop {
        let room = limit + 1 - buf.len() as u64;
        flate2::bufread::GzDecoder::new(&mut f).take(room).read_to_end(buf)?;
        if buf.len() as u64 > limit {
            return Ok(());
        }
        loop {
            let rest = f.fill_buf()?;
            if rest.is_empty() {
                return Ok(());
            }
            let zeros = rest.iter().take_while(|b| **b == 0).count();
            let more = zeros < rest.len();
            f.consume(zeros);
            if more {
                break;
            }
        }
    }
}

/// All streams of a bzip2 file, at most `limit` + 1 bytes. What follows a whole
/// stream and is not the start of another one is ignored, as Python does.
fn read_bz2(mut f: impl BufRead, limit: u64, buf: &mut Vec<u8>) -> std::io::Result<()> {
    let mut first = true;
    loop {
        let room = limit + 1 - buf.len() as u64;
        if let Err(e) = bzip2::bufread::BzDecoder::new(&mut f).take(room).read_to_end(buf) {
            let no_header = e.get_ref().and_then(|e| e.downcast_ref()) == Some(&bzip2::Error::DataMagic);
            return if no_header && !first { Ok(()) } else { Err(e) };
        }
        if buf.len() as u64 > limit || f.fill_buf()?.is_empty() {
            return Ok(());
        }
        first = false;
    }
}

/// `zipfile.ZipFile(path)`
fn open_zip(f: File) -> Result<zip::ZipArchive<File>, String> {
    zip::ZipArchive::new(f).map_err(|e| match e {
        zip::result::ZipError::InvalidArchive(_) => "File is not a zip file".into(),
        e => format!("Bad zip file: {e}"),
    })
}

fn zip_names(path: &str) -> Result<Vec<String>, String> {
    let f = File::open(path).map_err(|e| e.to_string())?;
    let zf = open_zip(f)?;
    Ok(zf.file_names().map(|s| s.to_string()).collect())
}

/// `_expand_open_paths`: a zip with several `.btf` members → one path per member.
pub fn expand_open_paths(filepath: &str) -> Result<Vec<String>, String> {
    let (path, member) = split_zip_member_path(filepath);
    // Links stay as they are: the marks are kept under the name opened.
    let abs = crate::compare::cli::abspath(path);
    if member.is_some() {
        return Ok(vec![format!(
            "{}{}{}",
            abs,
            ZIP_MEMBER_SEP,
            member.unwrap()
        )]);
    }
    if sniff_compression(&abs) != Compression::Zip {
        return Ok(vec![abs]);
    }
    let names = zip_names(&abs)?;
    let members = list_zip_btf_members(&names);
    if members.is_empty() {
        return Err(zip_no_btf_message(&names));
    }
    // A trace next to a macOS companion keeps its member path: older versions
    // took the companion for a second trace and saved the marks under that path.
    if members.len() == 1 && !names.iter().any(|n| is_zip_companion(n) && n.to_lowercase().ends_with(".btf")) {
        return Ok(vec![abs]);
    }
    Ok(members
        .into_iter()
        .map(|m| format!("{}{}{}", abs, ZIP_MEMBER_SEP, m))
        .collect())
}

/// Read the whole expanded text of a (possibly compressed) trace.
/// Mirrors `_open_btf_text`: UTF-8 with replacement, BOM dropped, bounded size.
pub fn read_trace_text(filepath: &str) -> Result<String, String> {
    let (zip_path, member) = split_zip_member_path(filepath);
    if let Ok(md) = std::fs::metadata(zip_path) {
        if md.len() > MAX_TRACE_FILE_BYTES {
            return Err(format!(
                "Trace file is too large ({:.0} MB, max {} MB)",
                md.len() as f64 / (1024.0 * 1024.0),
                MAX_TRACE_FILE_BYTES / (1024 * 1024)
            ));
        }
    }
    if !Path::new(zip_path).exists() {
        return Err(format!("No such file: {zip_path}"));
    }
    let kind = if member.is_some() {
        Compression::Zip
    } else {
        sniff_compression(zip_path)
    };
    let limit = MAX_TRACE_FILE_BYTES;
    let mut buf: Vec<u8> = Vec::new();
    let f = File::open(zip_path).map_err(|e| e.to_string())?;
    match kind {
        Compression::Zip => {
            let mut zf = open_zip(f)?;
            let names: Vec<String> = zf.file_names().map(|s| s.to_string()).collect();
            let m = match member {
                Some(m) => m.to_string(),
                None => pick_zip_btf_member(&names)?,
            };
            let entry = zf.by_name(&m).map_err(|e| e.to_string())?;
            entry
                .take(limit + 1)
                .read_to_end(&mut buf)
                .map_err(|e| e.to_string())?;
        }
        Compression::Gzip => {
            let mut f = BufReader::new(f);
            let head = f.fill_buf().map_err(|e| e.to_string())?;
            if !head.starts_with(&[0x1f, 0x8b]) {
                let head: String = head.iter().take(2).map(|b| b.escape_ascii().to_string()).collect();
                return Err(format!("Not a gzipped file (b'{head}')"));
            }
            read_gzip(f, limit, &mut buf).map_err(cut_off)?;
        }
        Compression::Bz2 => {
            read_bz2(BufReader::new(f), limit, &mut buf).map_err(|e| e.to_string())?;
        }
        Compression::None => {
            BufReader::new(f)
                .take(limit + 1)
                .read_to_end(&mut buf)
                .map_err(|e| e.to_string())?;
        }
    }
    if buf.len() as u64 > limit {
        return Err(format!(
            "Expanded trace exceeds the {}-byte limit",
            fmt_thousands(limit as i64)
        ));
    }
    let mut s = match String::from_utf8(buf) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    };
    if s.starts_with('\u{feff}') {
        s.drain(..'\u{feff}'.len_utf8());
    }
    Ok(s)
}

pub fn fmt_thousands(v: i64) -> String {
    let neg = v < 0;
    let s = v.unsigned_abs().to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3 + 1);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if neg {
        format!("-{out}")
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// The Finder adds `__MACOSX/._name` for files with extended attributes.
    /// The case of BTFViewer/tests/test_btf_compress.py.
    #[test]
    fn zip_from_the_mac_finder() {
        assert_eq!(pick_zip_btf_member(&names(&["__MACOSX/._run.btf", "zz/", "zz/run.btf"])).unwrap(), "zz/run.btf");
        assert_eq!(
            list_zip_btf_members(&names(&["a.btf", "__MACOSX/._a.btf", "d/._b.btf", "d/b.btf"])),
            ["a.btf", "d/b.btf"]
        );
        assert!(pick_zip_btf_member(&names(&["notes.txt", "__MACOSX/._a.btf"])).is_err());
        let path = std::env::temp_dir().join(format!("btf-finder-{}.zip", std::process::id()));
        let mut z = zip::ZipWriter::new(File::create(&path).unwrap());
        for (name, body) in [("run1.btf", &b"#version 2.2.0\n"[..]), ("__MACOSX/._run1.btf", &b"\x00\x05\x16\x07"[..])] {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(body).unwrap();
        }
        z.finish().unwrap();
        // The member path, under which older versions saved the marks.
        let p = path.to_string_lossy();
        let (opened, text) = (expand_open_paths(&p), read_trace_text(&p));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(opened.unwrap(), [format!("{p}::run1.btf")]);
        assert_eq!(text.unwrap(), "#version 2.2.0\n");
    }

    fn gz(text: &str) -> Vec<u8> {
        let mut w = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
        w.write_all(text.as_bytes()).unwrap();
        w.finish().unwrap()
    }

    fn bz(text: &str) -> Vec<u8> {
        let mut w = bzip2::write::BzEncoder::new(vec![], bzip2::Compression::default());
        w.write_all(text.as_bytes()).unwrap();
        w.finish().unwrap()
    }

    /// Several members, zeros behind them, and the errors Python reports too.
    #[test]
    fn padding_after_the_compressed_data() {
        // A buffer of three bytes splits headers and padding anywhere.
        let read_gz = |data: &[u8], limit: u64| {
            let mut buf = vec![];
            read_gzip(BufReader::with_capacity(3, data), limit, &mut buf).map(|_| String::from_utf8(buf).unwrap())
        };
        let read_bz = |data: &[u8], limit: u64| {
            let mut buf = vec![];
            read_bz2(BufReader::with_capacity(3, data), limit, &mut buf).map(|_| String::from_utf8(buf).unwrap())
        };
        let zeros = vec![0u8; 20_000];
        for pad in [0, 1, 512, 20_000] {
            let pad = &zeros[..pad];
            assert_eq!(read_gz(&[&gz("one "), pad, &gz("two"), pad].concat(), 100).unwrap(), "one two");
            assert_eq!(read_bz(&[&bz("one "), &bz("two")[..], pad].concat(), 100).unwrap(), "one two");
        }
        // Behind a stream: ignored for bzip2, an error for gzip.
        assert_eq!(read_bz(&[&bz("one"), &b"BZxx"[..]].concat(), 100).unwrap(), "one");
        assert!(read_gz(&[&gz("one"), &b"xx"[..]].concat(), 100).is_err());
        // Cut off, not compressed, and longer than allowed.
        assert!(read_gz(&gz("one")[..12], 100).is_err());
        assert!(read_bz(&bz("one")[..20], 100).is_err());
        assert!(read_bz(&[&bz("one"), &bz("two")[..20]].concat(), 100).is_err());
        assert!(read_bz(b"plain text", 100).is_err());
        assert_eq!(read_gz(&[gz("one "), gz("two")].concat(), 4).unwrap().len(), 5);
        assert_eq!(read_bz(&[bz("one "), bz("two")].concat(), 4).unwrap().len(), 5);
    }
}

#[cfg(all(test, unix))]
mod open_tests {
    use super::*;

    /// A trace opened through a link keeps the link's name, as in Python.
    #[test]
    fn links_are_not_resolved() {
        let dir = std::env::temp_dir().join(format!("btf-links-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let (run, latest) = (dir.join("run-17.btf"), dir.join("latest.btf"));
        std::fs::write(&run, "#version 2.2.0\n").unwrap();
        std::os::unix::fs::symlink(&run, &latest).unwrap();
        let asked = dir.join("sub/../latest.btf");
        assert_eq!(expand_open_paths(&asked.to_string_lossy()).unwrap(), [latest.to_string_lossy()]);
        for f in [&latest, &run] {
            std::fs::remove_file(f).unwrap();
        }
        std::fs::remove_dir(dir.join("sub")).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}
