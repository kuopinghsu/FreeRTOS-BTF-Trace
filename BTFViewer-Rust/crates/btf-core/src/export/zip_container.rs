//! `zip_container.py`: one hardened way to read any ZIP package.
//!
//! Plain relative POSIX member names only, capped entry count and expanded
//! size, implausible compression ratios refused, CRCs checked, nothing
//! executed and nothing written.
use crate::compare::pyfmt::str_repr;
use indexmap::IndexMap;
use std::io::{Cursor, Read, Seek};

pub const MAX_ENTRIES: usize = 4096;
pub const MAX_UNCOMPRESSED_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_COMPRESSION_RATIO: u64 = 250;
pub const BOMB_MIN_SIZE: u64 = 64 * 1024;

/// `{member: bytes}` in archive order, plus warnings for skipped names.
#[derive(Debug, Default)]
pub struct Container {
    pub members: IndexMap<String, Vec<u8>>,
    pub warnings: Vec<String>,
}

/// `is_safe_member`: a plain relative POSIX path with no traversal or root.
pub fn is_safe_member(n: &str) -> bool {
    if n.is_empty() || n != crate::compare::pyfmt::strip(n) || n.contains(['\\', '\0']) || n.starts_with(['/', '~']) {
        return false;
    }
    // Windows drive / UNC (`C:\…`).
    if n.chars().nth(1) == Some(':') {
        return false;
    }
    let parts: Vec<&str> = n.split('/').collect();
    let last = parts.len() - 1;
    parts.iter().enumerate().all(|(i, p)| !matches!(*p, "." | "..") && (!p.is_empty() || i == last))
}

/// `read_zip_container` with the default limits.
pub fn read(source: &[u8], container_desc: &str) -> Result<Container, String> {
    read_from(Cursor::new(source), container_desc)
}

pub fn read_file(path: &std::path::Path, container_desc: &str) -> Result<Container, String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    read_from(std::io::BufReader::new(f), container_desc)
}

fn read_from<R: Read + Seek>(src: R, container_desc: &str) -> Result<Container, String> {
    let mut zf = zip::ZipArchive::new(src).map_err(|_| format!("not a {container_desc} container"))?;
    if zf.len() > MAX_ENTRIES {
        return Err(format!("archive has too many entries ({} > {MAX_ENTRIES})", zf.len()));
    }
    let mut out = Container::default();
    let mut total = 0u64;
    let mut names = Vec::with_capacity(zf.len());
    for i in 0..zf.len() {
        let e = zf.by_index_raw(i).map_err(|e| e.to_string())?;
        let (name, size, packed) = (e.name().to_string(), e.size(), e.compressed_size());
        if name.ends_with('/') {
            continue;
        }
        total = total.saturating_add(size);
        if total > MAX_UNCOMPRESSED_BYTES {
            return Err("archive decompressed size exceeds the limit".into());
        }
        if size > BOMB_MIN_SIZE && packed > 0 && size as f64 / packed as f64 > MAX_COMPRESSION_RATIO as f64 {
            return Err(format!("archive entry {} looks like a compression bomb", str_repr(&name)));
        }
        let safe = is_safe_member(&name);
        if !safe {
            out.warnings.push(format!("skipped unsafe member name: {}", str_repr(&name)));
        }
        names.push((i, name, size, safe));
    }
    for (i, name, size, safe) in names {
        let corrupt = || format!("archive entry {} is corrupt", str_repr(&name));
        let e = zf.by_index(i).map_err(|_| corrupt())?;
        let mut buf = Vec::new();
        // The size in the header is not trusted: never expand past it.
        e.take(size + 1).read_to_end(&mut buf).map_err(|_| corrupt())?;
        if buf.len() as u64 != size {
            return Err(corrupt());
        }
        if safe {
            out.members.insert(name, buf);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_of(items: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (n, d) in items {
            w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(d).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn member_names() {
        for ok in ["a", "a/b.txt", "demo/", "a b/c"] {
            assert!(is_safe_member(ok), "{ok}");
        }
        for bad in ["", " a", "/a", "~a", "../a", "a/../b", "a//b", "a\\b", "C:/x", "./a", "a/."] {
            assert!(!is_safe_member(bad), "{bad}");
        }
    }

    #[test]
    fn unsafe_names_are_skipped_not_read() {
        let c = read(&zip_of(&[("ok.txt", b"1"), ("../evil", b"2"), ("/abs", b"3")]), "ZIP").unwrap();
        assert_eq!(c.members.keys().collect::<Vec<_>>(), ["ok.txt"]);
        assert_eq!(c.warnings, ["skipped unsafe member name: '../evil'", "skipped unsafe member name: '/abs'"]);
    }

    #[test]
    fn bombs_and_damage_are_refused() {
        let big = vec![0u8; 1 << 20];
        assert!(read(&zip_of(&[("z", &big)]), "ZIP").unwrap_err().contains("compression bomb"));
        assert_eq!(read(b"nope", ".btfw / ZIP").unwrap_err(), "not a .btfw / ZIP container");
        let mut z = zip_of(&[("a.txt", b"hello hello hello hello")]);
        let at = z.windows(5).position(|w| w == b"a.txt").unwrap() + 7;
        z[at] ^= 0xff;
        assert!(read(&z, "ZIP").unwrap_err().contains("corrupt"));
    }
}
