//! `staged_traces.py`: the traces of opened packages (`.btfw`), copied to
//! temporary folders.
//!
//! Each folder notes the settings file it belongs to, the package, and the
//! running programs that use it. So a folder goes when nobody needs it any
//! more, and never one of another program, of a test, or of an earlier version.
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{absolute, Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PREFIX: &str = "btfw_";
const OWNER: &str = ".btfviewer.json";
const USE_PREFIX: &str = ".use-";
/// A program that crashed never says that it is done with a folder.
const USE_LASTS: Duration = Duration::from_secs(7 * 24 * 3600);
/// This program's mark in the folders it uses.
static USE_NAME: LazyLock<String> = LazyLock::new(|| format!("{USE_PREFIX}{}-{:x}", std::process::id(), nanos()));
static IN_USE: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn nanos() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos())
}

/// Writes the trace of `package` into a new private temporary folder.
pub(crate) fn create(bytes: &[u8], name: &str, package: &Path, rc: &Path) -> std::io::Result<String> {
    let mut n = nanos() ^ u128::from(std::process::id());
    let dir = loop {
        let dir = std::env::temp_dir().join(format!("{PREFIX}{:012x}", n & 0xffff_ffff_ffff));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut b = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
        match b.create(&dir) {
            Ok(()) => break dir,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    };
    let owner = json!({"settings": absolute(rc)?.to_string_lossy(), "package": absolute(package)?.to_string_lossy()});
    std::fs::write(dir.join(OWNER), owner.to_string())?;
    let path = dir.join(name);
    let path = path.to_string_lossy().into_owned();
    keep_using(&path);
    if let Err(e) = std::fs::write(&path, bytes) {
        leave(&path, rc);
        return Err(e);
    }
    Ok(path)
}

/// The folder of a staged trace.
fn folder_of(path: &str) -> Option<PathBuf> {
    let dir = Path::new(btf_core::io::split_zip_member_path(path).0).parent()?;
    let temp: PathBuf = std::env::temp_dir().components().collect();
    let staged = dir.parent() == Some(&temp) && dir.file_name()?.to_string_lossy().starts_with(PREFIX);
    (staged && !dir.is_symlink()).then(|| dir.to_path_buf())
}

/// The trace came out of a package: its folder is temporary.
pub(crate) fn is_staged(path: &str) -> bool {
    folder_of(path).is_some()
}

fn owner(dir: &Path, key: &str) -> Option<String> {
    let v: Value = serde_json::from_slice(&std::fs::read(dir.join(OWNER)).ok()?).ok()?;
    v.get(key)?.as_str().map(String::from)
}

/// The package that a staged trace came from, if it is still there.
pub(crate) fn package_of(path: &str) -> Option<String> {
    owner(&folder_of(path)?, "package").filter(|p| Path::new(p).is_file())
}

/// This program shows the trace: its folder has to stay.
pub(crate) fn keep_using(path: &str) {
    let Some(dir) = folder_of(path).filter(|d| d.join(OWNER).is_file()) else { return };
    if std::fs::write(dir.join(&*USE_NAME), "").is_ok() {
        IN_USE.lock().unwrap().insert(dir);
    }
}

fn belongs_to(dir: &Path, rc: &Path) -> bool {
    owner(dir, "settings").map(PathBuf::from) == absolute(rc).ok()
}

/// Deletes the folder if it belongs to the settings file `rc` and nobody uses it.
fn drop_unused(dir: &Path, rc: &Path) -> bool {
    if !belongs_to(dir, rc) {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    let used = entries.flatten().any(|e| {
        let age = e.metadata().and_then(|m| m.modified()).map(|t| t.elapsed().unwrap_or_default());
        e.file_name().to_string_lossy().starts_with(USE_PREFIX) && age.map_or(true, |a| a < USE_LASTS)
    });
    !used && std::fs::remove_dir_all(dir).is_ok()
}

fn release(dir: &Path) -> bool {
    let used = IN_USE.lock().unwrap().remove(dir);
    if used {
        let _ = std::fs::remove_file(dir.join(&*USE_NAME));
    }
    used
}

/// This program is done with the trace.
pub(crate) fn leave(path: &str, rc: &Path) {
    if let Some(dir) = folder_of(path).filter(|d| release(d)) {
        drop_unused(&dir, rc);
    }
}

/// The program ends. The traces `keep` are opened again at the next start.
pub(crate) fn leave_all(rc: &Path, keep: &[String]) {
    let kept: Vec<PathBuf> = keep.iter().filter_map(|p| folder_of(p)).collect();
    let used: Vec<PathBuf> = IN_USE.lock().unwrap().iter().cloned().collect();
    // (Tests run several programs in one: leave those of the others alone.)
    for dir in used.into_iter().filter(|d| belongs_to(d, rc)) {
        release(&dir);
        if !kept.contains(&dir) {
            drop_unused(&dir, rc);
        }
    }
}

/// At the start: deletes the folders that an earlier run left behind, except
/// those of the traces `keep`.
pub(crate) fn clean(rc: &Path, keep: &[String]) {
    let kept: Vec<PathBuf> = keep.iter().filter_map(|p| folder_of(p)).collect();
    for e in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let dir: PathBuf = e.path().components().collect();
        let ours = e.file_name().to_string_lossy().starts_with(PREFIX) && e.file_type().is_ok_and(|t| t.is_dir());
        if ours && !kept.contains(&dir) {
            drop_unused(&dir, rc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A settings file name of this test alone: `clean` leaves the folders of
    /// the others alone.
    fn setup(name: &str) -> (PathBuf, impl Fn() -> String) {
        let rc = std::env::temp_dir().join(format!("btf-viewer-{name}-{:x}.rc", nanos()));
        let r = rc.clone();
        (rc, move || create(b"#version 2.2.0\n", "t.btf", Path::new("Cargo.toml"), &r).unwrap())
    }

    fn folder(path: &str) -> PathBuf {
        Path::new(path).parent().unwrap().into()
    }

    #[test]
    fn a_closed_tab_takes_its_folder_along() {
        let (rc, stage) = setup("close");
        let p = stage();
        assert!(package_of(&p).unwrap().ends_with("Cargo.toml"));
        leave(&p, &rc);
        assert!(!folder(&p).exists());
        assert_eq!(package_of("/data/btfw_x/t.btf"), None);
    }

    #[test]
    fn folders_of_others_stay() {
        let (rc, stage) = setup("others");
        let p = stage();
        // Another running copy of the program uses it.
        let other = folder(&p).join(".use-other");
        std::fs::write(&other, "").unwrap();
        leave(&p, &rc);
        clean(&rc, &[]);
        assert!(Path::new(&p).is_file());
        // It crashed, long ago.
        let old = SystemTime::now() - Duration::from_secs(8 * 24 * 3600);
        std::fs::File::options().write(true).open(&other).unwrap().set_modified(old).unwrap();
        clean(Path::new("another.rc"), &[]);
        assert!(Path::new(&p).is_file());
        clean(&rc, &[p.clone()]);
        assert!(Path::new(&p).is_file());
        clean(&rc, &[]);
        assert!(!folder(&p).exists());
    }
}
