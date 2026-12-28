//! `btf_viewer.rc` INI settings (port of `stats._RcSettings`): same sections,
//! keys and defaults as the Python app.  Stored at `$BTF_VIEWER_RC` or
//! `<config dir>/btf_viewer/btf_viewer.rc`.

use indexmap::IndexMap;
use std::path::{Path, PathBuf};

/// Several windows of the app share the file: a save writes only what this one
/// changed into the file as it is by then.
#[derive(Default)]
pub struct Rc {
    path: PathBuf,
    data: Sections,
    /// The settings as this app last read or wrote them.
    saved: Sections,
    /// Entries to make the newest of their section at the next save.
    newest: Vec<(String, String)>,
    /// Sections that keep only their newest entries, and how many.
    keep: IndexMap<String, usize>,
    dirty: bool,
    /// There is a file that could not be read: it is left as it is.
    unread: bool,
}

const DEFAULTS: &[(&str, &str, &str)] = &[
    ("window", "width", "1916"),
    ("window", "height", "1088"),
    ("window", "x", "254"),
    ("window", "y", "47"),
    ("window", "maximized", "false"),
    ("view", "theme", "dark"),
    ("view", "horizontal", "true"),
    ("view", "view_mode", "task"),
    ("view", "show_sti", "true"),
    ("view", "show_grid", "true"),
    ("view", "show_legend", "true"),
    ("view", "show_stats", "true"),
    ("view", "show_marks", "true"),
    ("view", "show_find", "true"),
    ("view", "show_ai", "true"),
    ("view", "show_cpu_load", "true"),
    ("view", "show_incident_overlay", "false"),
    ("view", "colorblind_safe", "false"),
    ("view", "font_size", "8"),
    ("view", "ui_font_size", "8"),
    ("view", "max_cursors", "4"),
    ("view", "label_width", "160"),
    ("view", "row_height", "22"),
    ("view", "row_gap", "4"),
    ("view", "cpu_load_row_h", "30"),
    ("view", "sti_row_h", "18"),
    ("view", "sti_waveform_h", "80"),
    ("view", "sti_line_style", "linear"),
    ("view", "timescale_per_px_default", "2.0"),
    ("view", "hover_highlight", "false"),
    ("view", "link_compare_viewports", "false"),
    ("view", "time_decimals", "3"),
    ("view", "focus_mode", "false"),
    ("panel", "collapsed", "false"),
    ("files", "last_dir", "~"),
    ("files", "open_tabs_json", "[]"),
    ("files", "active_tab_index", "0"),
    ("files", "recent_json", "[]"),
    ("analysis", "cpu_budget_pct", "0"),
    ("analysis", "task_deadlines", ""),
];

/// Settings → Display → Analysis thresholds (`set_analysis_settings`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thresholds {
    /// Tasks above this share of CPU time are flagged; 0 = off.
    pub cpu_budget_pct: f64,
    /// Task name → longest slice allowed, in nanoseconds.
    pub task_deadlines_ns: IndexMap<String, i64>,
}

impl Thresholds {
    pub fn load(rc: &Rc) -> Self {
        Thresholds {
            cpu_budget_pct: rc.get_float("analysis", "cpu_budget_pct", 0.0),
            task_deadlines_ns: btf_core::stats::sched::parse_task_deadlines_text(&rc.get("analysis", "task_deadlines")),
        }
    }
}

type Sections = IndexMap<String, IndexMap<String, String>>;

/// Reads the file as Python's `configparser` does: an indented line continues
/// the value above it, and lines starting with `#` or `;` are comments.
fn parse(text: &str) -> Sections {
    let mut data = Sections::new();
    let mut section: Option<String> = None;
    let mut key: Option<String> = None;
    let mut indent = 0;
    for line in text.lines() {
        let value = line.trim();
        if value.starts_with(['#', ';']) {
            continue;
        }
        let old = section.as_ref().and_then(|s| data.get_mut(s)?.get_mut(key.as_ref()?));
        if value.is_empty() {
            if let Some(v) = old {
                v.push('\n');
            }
            continue;
        }
        let at = line.chars().take_while(|c| c.is_whitespace()).count();
        if let Some(v) = old.filter(|_| at > indent) {
            v.push('\n');
            v.push_str(value);
            continue;
        }
        indent = at;
        if let Some(name) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
            data.entry(name.trim().to_string()).or_default();
            section = Some(name.trim().to_string());
            key = None;
        } else if let Some((k, v)) = value.split_once('=') {
            let (s, k) = (section.get_or_insert_default().clone(), k.trim().to_lowercase());
            data.entry(s).or_default().insert(k.clone(), v.trim().to_string());
            key = Some(k);
        }
    }
    for v in data.values_mut().flat_map(|m| m.values_mut()) {
        v.truncate(v.trim_end().len());
    }
    data
}

fn read(path: &Path) -> std::io::Result<Sections> {
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    // Some editors put a mark at the start.
    Ok(parse(text.strip_prefix('\u{feff}').unwrap_or(&text)))
}

/// The file's text (`ConfigParser.write`).
fn render(data: &Sections) -> String {
    let mut out = String::new();
    for (s, m) in data {
        out.push_str(&format!("[{s}]\n"));
        for (k, v) in m {
            out.push_str(&format!("{k} = {}\n", v.replace('\n', "\n\t")));
        }
        out.push('\n');
    }
    out
}

/// Tests never read or write the user's settings, nor each other's.
#[cfg(test)]
fn rc_path() -> PathBuf {
    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
            crate::staged_traces::leave_all(&self.0, &[]);
        }
    }
    thread_local!(static TEMP: Temp = Temp(std::env::temp_dir().join(format!("btf-viewer-test-{}-{:?}.rc", std::process::id(), std::thread::current().id()))));
    TEMP.with(|t| t.0.clone())
}

#[cfg(not(test))]
fn rc_path() -> PathBuf {
    if let Ok(p) = std::env::var("BTF_VIEWER_RC") {
        return PathBuf::from(p);
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("btf_viewer").join("btf_viewer.rc")
}

impl Rc {
    pub fn load() -> Self {
        let path = rc_path();
        let file = read(&path);
        let unread = file.as_ref().is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound);
        let mut dirty = file.is_err();
        let mut data = file.unwrap_or_default();
        let saved = data.clone();
        for (s, k, v) in DEFAULTS {
            let e = data.entry(s.to_string()).or_default();
            if !e.contains_key(*k) {
                e.insert(k.to_string(), v.to_string());
                dirty = true;
            }
        }
        let mut rc = Rc { path, data, saved, dirty, unread, ..Default::default() };
        rc.dirty |= holds_key(&rc.data) && open_to_others(&rc.path);
        if rc.dirty {
            rc.flush();
        }
        rc
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn get(&self, s: &str, k: &str) -> String {
        self.data
            .get(s)
            .and_then(|m| m.get(k))
            .cloned()
            .unwrap_or_default()
    }
    /// All keys of one section (`section_keys` + `get`).
    pub fn section(&self, s: &str) -> IndexMap<String, String> {
        self.data.get(s).cloned().unwrap_or_default()
    }
    pub fn get_bool(&self, s: &str, k: &str) -> bool {
        matches!(
            self.get(s, k).to_lowercase().as_str(),
            "true" | "1" | "yes" | "on"
        )
    }
    pub fn get_int(&self, s: &str, k: &str, d: i64) -> i64 {
        self.get(s, k).trim().parse().unwrap_or(d)
    }
    pub fn get_float(&self, s: &str, k: &str, d: f64) -> f64 {
        self.get(s, k).trim().parse().unwrap_or(d)
    }
    pub fn set(&mut self, s: &str, k: &str, v: impl ToString) {
        let v = v.to_string();
        let e = self.data.entry(s.to_string()).or_default();
        if e.get(k) != Some(&v) {
            e.insert(k.to_string(), v);
            self.dirty = true;
        }
    }
    /// `align_section_keys`: drop keys of section *s* that are not in *keep*.
    pub fn align_section_keys(&mut self, s: &str, keep: &[String]) {
        if let Some(m) = self.data.get_mut(s) {
            let before = m.len();
            m.retain(|k, _| keep.iter().any(|x| x == k));
            if m.len() != before {
                self.dirty = true;
            }
        }
    }
    /// `set`, and makes a changed entry the newest of its section.
    pub fn set_newest(&mut self, s: &str, k: &str, v: impl ToString) {
        let v = v.to_string();
        if self.data.get(s).and_then(|m| m.get(k)) != Some(&v) {
            self.remove(s, k);
            self.set(s, k, v);
            self.mark_newest(s, k);
        }
    }
    /// Makes an entry, if there is one, the newest of its section.
    pub fn touch(&mut self, s: &str, k: &str) {
        if let Some(m) = self.data.get_mut(s).filter(|m| m.keys().last().is_some_and(|l| l != k)) {
            if let Some(v) = m.shift_remove(k) {
                m.insert(k.to_string(), v);
                self.dirty = true;
            }
        }
        self.mark_newest(s, k);
    }
    fn mark_newest(&mut self, s: &str, k: &str) {
        self.newest.retain(|(a, b)| (a.as_str(), b.as_str()) != (s, k));
        self.newest.push((s.to_string(), k.to_string()));
    }
    /// Takes over what another window has saved under `k` since.
    pub fn refresh(&mut self, s: &str, k: &str) {
        fn at<'a>(x: &'a Sections, s: &str, k: &str) -> Option<&'a String> {
            x.get(s).and_then(|m| m.get(k))
        }
        if at(&self.data, s, k) != at(&self.saved, s, k) {
            return; // changed here and not saved yet
        }
        let Ok(disk) = read(&self.path) else { return };
        let now = at(&disk, s, k);
        if now == at(&self.data, s, k) {
            return;
        }
        for x in [&mut self.data, &mut self.saved] {
            let m = x.entry(s.to_string()).or_default();
            match now {
                Some(v) => drop(m.insert(k.to_string(), v.clone())),
                None => drop(m.shift_remove(k)),
            }
        }
    }
    pub fn remove(&mut self, s: &str, k: &str) {
        self.dirty |= self.data.get_mut(s).is_some_and(|m| m.shift_remove(k).is_some());
    }
    /// `prune_section`: the newest *keep* entries stay.
    pub fn prune_section(&mut self, s: &str, keep: usize) {
        self.keep.insert(s.to_string(), keep);
        if let Some(m) = self.data.get_mut(s).filter(|m| m.len() > keep) {
            for (k, _) in m.drain(..m.len() - keep) {
                // Not a change of this window: which ones are the oldest in
                // the file is seen when it is written.
                if let Some(old) = self.saved.get_mut(s) {
                    old.shift_remove(&k);
                }
            }
            self.dirty = true;
        }
    }
    /// `clear_section`: drop every key of section *s*.
    pub fn clear_section(&mut self, s: &str) {
        self.dirty |= self.data.shift_remove(s).is_some();
    }
    pub fn set_bool(&mut self, s: &str, k: &str, v: bool) {
        self.set(s, k, if v { "true" } else { "false" });
    }

    pub fn flush(&mut self) {
        if !self.dirty || self.unread {
            return;
        }
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _lock = Lock::take(&self.path);
        let all = match read(&self.path) {
            Ok(disk) => self.merged(disk),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => self.data.clone(),
            Err(_) => return,
        };
        if replace_file(&self.path, render(&all).as_bytes(), holds_key(&all)).is_ok() {
            self.saved = self.data.clone();
            self.newest.clear();
            self.dirty = false;
        }
    }

    /// The file as it is now, with what this window changed.
    fn merged(&self, mut disk: Sections) -> Sections {
        for (s, old) in &self.saved {
            let mine = self.data.get(s);
            let Some(m) = disk.get_mut(s) else { continue };
            m.retain(|k, _| !old.contains_key(k) || mine.is_some_and(|x| x.contains_key(k)));
            if mine.is_none() && m.is_empty() {
                disk.shift_remove(s);
            }
        }
        for (s, mine) in &self.data {
            let (old, m) = (self.saved.get(s), disk.entry(s.clone()).or_default());
            for (k, v) in mine {
                if old.and_then(|x| x.get(k)) != Some(v) {
                    m.insert(k.clone(), v.clone());
                }
            }
        }
        for (s, k) in &self.newest {
            if let Some(m) = disk.get_mut(s) {
                if let Some(v) = m.shift_remove(k) {
                    m.insert(k.clone(), v);
                }
            }
        }
        for (s, keep) in &self.keep {
            if let Some(m) = disk.get_mut(s).filter(|m| m.len() > *keep) {
                m.drain(..m.len() - keep);
            }
        }
        disk
    }
}

/// An API key is among the settings, as plain text.
fn holds_key(data: &Sections) -> bool {
    data.get("ai").is_some_and(|m| m.iter().any(|(k, v)| k.ends_with("api_key") && !v.is_empty()))
}

/// Keeps other windows of the app, Python's too, from saving the file
/// meanwhile. It goes on without the lock when it cannot be had.
struct Lock(Option<PathBuf>);

impl Lock {
    fn take(path: &Path) -> Self {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let lock = path.with_file_name(format!("{}.lock", path.file_name().unwrap_or_default().to_string_lossy()));
        let from = std::time::Instant::now();
        while from.elapsed().as_secs() < 2 {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&lock) {
                Ok(_) => return Lock(Some(lock)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => break,
            }
            let age = std::fs::metadata(&lock).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
            if age.is_some_and(|a| a.as_secs() > 10) {
                let _ = std::fs::remove_file(&lock); // left behind by a crash
            } else {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        Lock(None)
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Writes beside the file and puts the new one in its place, so that there is
/// always a whole one. A link stays a link. A new file is for its owner only;
/// an old one keeps its mode, but for a `secret` others lose their access.
fn replace_file(path: &Path, text: &[u8], secret: bool) -> std::io::Result<()> {
    use std::io::Write;
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&temp);
    let mut new = std::fs::OpenOptions::new();
    new.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut new, 0o600);
    let mut file = new.open(&temp)?;
    let done = file.write_all(text).and_then(|_| file.sync_all()).and_then(|_| {
        #[cfg(unix)]
        if let Ok(old) = std::fs::metadata(&path) {
            use std::os::unix::fs::PermissionsExt;
            let mode = old.permissions().mode() & if secret { 0o700 } else { 0o777 };
            file.set_permissions(std::fs::Permissions::from_mode(mode))?;
        }
        #[cfg(not(unix))]
        let _ = secret;
        drop(file);
        std::fs::rename(&temp, &path)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    done
}

/// Other users of the computer can read the file.
fn open_to_others(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o077 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// `_trace_state_key`: the key of what is kept for the trace at `path`.
pub fn trace_key(path: &str) -> String {
    use std::path::Component as C;
    // `os.path.abspath`: "." and ".." go, links stay.
    let mut full = std::env::current_dir().unwrap_or_default();
    for c in std::path::Path::new(path).components() {
        match c {
            C::CurDir => {}
            C::ParentDir => {
                full.pop();
            }
            c => full.push(c),
        }
    }
    let hash = btf_core::export::workspace::sha256_hex(full.to_string_lossy().as_bytes());
    format!("trace_{}", &hash[..16])
}

/// Recent-file entry (`[files] recent_json`).
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Recent {
    pub path: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub mtime: f64,
}

pub fn recent_label(r: &Recent) -> String {
    let parts: Vec<&str> = r
        .path
        .split(['/', '\\'])
        .filter(|s| !s.is_empty())
        .collect();
    let mut label = if parts.len() >= 2 {
        format!("{}/{}", parts[parts.len() - 2], parts[parts.len() - 1])
    } else {
        parts
            .last()
            .map(|s| s.to_string())
            .unwrap_or_else(|| r.path.clone())
    };
    let mut meta = Vec::new();
    if r.size >= 1_048_576 {
        meta.push(format!("{:.1} MB", r.size as f64 / 1_048_576.0));
    } else if r.size >= 1024 {
        meta.push(format!("{} KB", r.size / 1024));
    } else if r.size > 0 {
        meta.push(format!("{} B", r.size));
    }
    if r.mtime > 0.0 {
        meta.push(ymd(r.mtime as i64));
    }
    if !meta.is_empty() {
        label.push_str(&format!("  [{}]", meta.join(", ")));
    }
    label
}

/// Unix seconds → YYYY-MM-DD (UTC; civil-from-days).
fn ymd(secs: i64) -> String {
    let z = secs.div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rc(path: &Path) -> Rc {
        Rc { path: path.to_path_buf(), dirty: true, ..Default::default() }
    }

    /// Two windows, each with its own copy of the settings.
    #[test]
    fn windows_keep_each_others_changes() {
        let (mut a, mut b) = (Rc::load(), Rc::load());
        a.set_newest("trace_state", "one", "note");
        a.prune_section("trace_state", 2);
        a.flush();
        b.set("view", "theme", "light");
        b.set("ai", "extra", "1");
        b.flush();
        let now = Rc::load();
        assert_eq!((now.get("trace_state", "one"), now.get("view", "theme")), ("note".into(), "light".into()));
        // The first one still has the old theme, and does not put it back.
        a.set("view", "theme", "dark");
        a.set("view", "row_gap", "7");
        a.flush();
        assert_eq!((Rc::load().get("view", "theme"), Rc::load().get("view", "row_gap")), ("light".into(), "7".into()));
        // What the other one saved is there when it is needed.
        assert_eq!(b.get("trace_state", "one"), "");
        b.refresh("trace_state", "one");
        assert_eq!(b.get("trace_state", "one"), "note");
        // Each adds one more: the two newest of all stay.
        b.set_newest("trace_state", "two", "2");
        b.flush();
        a.set_newest("trace_state", "three", "3");
        a.prune_section("trace_state", 2);
        b.clear_section("ai");
        a.flush();
        b.flush();
        assert_eq!(Rc::load().section("trace_state").keys().collect::<Vec<_>>(), ["two", "three"]);
        assert!(Rc::load().section("ai").is_empty());
        assert!(!Path::new(&format!("{}.lock", rc_path().display())).exists());
    }

    /// As Windows' Notepad saves it.
    #[test]
    fn a_mark_at_the_start_is_skipped() {
        std::fs::write(rc_path(), "\u{feff}[view]\r\ntheme = light\r\n").unwrap();
        assert_eq!(Rc::load().get("view", "theme"), "light");
    }

    /// A file that cannot be read keeps what is in it.
    #[test]
    fn an_unreadable_file_is_left_alone() {
        let path = rc_path();
        std::fs::write(&path, b"[view]\ntheme = light\nfont = caf\xe9\n").unwrap();
        let rc = Rc::load();
        assert_eq!((rc.get("view", "theme"), rc.get("view", "font")), ("light".into(), "caf\u{fffd}".into()));
        std::fs::remove_file(&path).unwrap();
        // Reading a folder fails.
        std::fs::create_dir(&path).unwrap();
        let mut rc = Rc::load();
        rc.set("view", "theme", "light");
        rc.flush();
        assert!(rc.unread && rc.dirty && path.is_dir());
        std::fs::remove_dir(&path).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn the_file_is_replaced_whole_and_hides_keys() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("btf-rc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, link) = (dir.join("a.rc"), dir.join("link.rc"));
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        rc(&file).flush();
        assert_eq!(mode(&file), 0o600, "a new file");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        let mut r = rc(&link);
        r.set("ai", "openai_api_key_env", "NAME");
        r.set("ai", "openai_api_key", "");
        r.flush();
        assert_eq!(mode(&file), 0o644, "no secret in it");
        r.set("ai", "openai_api_key", "test");
        r.flush();
        assert_eq!(mode(&file), 0o600);
        assert!(!r.dirty && std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert!(std::fs::read_to_string(&file).unwrap().contains("openai_api_key = test"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "no temporary file stays");
        std::fs::remove_file(&link).unwrap();
        std::fs::remove_file(&file).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    /// The keys Python gives these paths, so that both apps find the same entry.
    #[test]
    #[cfg(unix)]
    fn trace_keys_are_pythons() {
        assert_eq!(trace_key("/data/a b/../ü.btf"), "trace_a424a567903784ba");
        assert_eq!(trace_key("/x/y/t.zip"), "trace_395462280593ae0d");
    }

    /// Several deadlines are one value over several lines. The texts are what
    /// Python's `configparser` writes for the value on the left and reads back.
    #[test]
    fn values_over_several_lines() {
        for (value, file, back) in [
            ("A=1\nB=2", "A=1\n\tB=2", "A=1\nB=2"),
            ("A=1\n\n# note\nB=2\n", "A=1\n\t\n\t# note\n\tB=2\n\t", "A=1\n\nB=2"),
            ("A=1\n[x]\nB=3", "A=1\n\t[x]\n\tB=3", "A=1\n[x]\nB=3"),
            ("A[1]=20\nT;x=3 ; c\n;semi=4", "A[1]=20\n\tT;x=3 ; c\n\t;semi=4", "A[1]=20\nT;x=3 ; c"),
            ("\n\nA=1", "\n\t\n\tA=1", "\n\nA=1"),
            ("", "", ""),
        ] {
            let mut data = Sections::new();
            let analysis = data.entry("analysis".into()).or_default();
            analysis.insert("cpu_budget_pct".into(), "0".into());
            analysis.insert("task_deadlines".into(), value.into());
            data.entry("ai".into()).or_default().insert("enabled".into(), "true".into());
            let text = render(&data);
            assert_eq!(text, format!("[analysis]\ncpu_budget_pct = 0\ntask_deadlines = {file}\n\n[ai]\nenabled = true\n\n"));
            data["analysis"]["task_deadlines"] = back.into();
            assert_eq!(parse(&text), data, "{value:?}");
        }
    }

    #[test]
    fn a_file_edited_by_hand() {
        let data = parse("# top\n[ View ]\nTheme=light\n  show_grid = false\n\n; note\nshow_sti = a = b\n\n[ai]\n");
        assert_eq!(data.keys().collect::<Vec<_>>(), ["View", "ai"]);
        // An indented line belongs to the value above it, like in Python.
        assert_eq!(data["View"]["theme"], "light\nshow_grid = false");
        assert_eq!(data["View"]["show_sti"], "a = b");
        assert!(data["ai"].is_empty());
    }
}
