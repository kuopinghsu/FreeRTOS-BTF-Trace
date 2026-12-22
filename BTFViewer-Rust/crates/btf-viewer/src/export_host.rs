//! MainWindow glue for the exports: `_on_save_svg`, `_ExportDialog` /
//! `_on_export` with its three targets, and opening `.btfw` workspaces
//! (`_open_workspace_file`, `_start_pending_workspace`,
//! `_build_portable_session_payload`, `_apply_portable_session_payload`).
use crate::app::{BtfApp, APP_VERSION};
use crate::doc::{Doc, Mark};
use crate::fonts;
use crate::svg_export::{self, Area};
use crate::theme::{hex, rgba, Tokens};
use btf_core::export::{self, anonymize::AliasMap, perfetto, slice, workspace};
use btf_core::marks_csv;
use btf_core::notebook as nb;
use egui::{Align, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// `(label, hint)` of the three targets.
const TARGETS: [(&str, &str); 3] = [
    (
        "Portable workspace (.btfw)",
        "Trace + view state + analysis findings + trace health + investigation notebook + a rendered HTML report, in one ZIP-compatible file.",
    ),
    ("Perfetto / Chrome Trace JSON", "Open in https://ui.perfetto.dev — full loaded trace or the current viewport."),
    ("Cursor-range BTF file", "A .btf containing only the events between the earliest and latest cursors."),
];
const WORKSPACE: usize = 0;
const PERFETTO: usize = 1;
const SLICE: usize = 2;
const SLICE_DISABLED: &str = "Place at least two cursors (C1–Cn) to mark the range.";
const ANONYMIZE: &str = "Anonymize task names (Task-1, Task-2, …)";
const ANONYMIZE_HINT: &str = "Every task name in the exported trace, Perfetto file, findings, health and notebook is replaced with a stable Task-N alias.";
const CSV: (&str, &[&str]) = ("CSV files", &["csv"]);
const JSON: (&str, &[&str]) = ("JSON files", &["json"]);
/// `_EXPORT_DIALOG_WIDTH`
const WIDTH: f32 = 460.0;
/// `_PORTABLE_FIND_MODES`
const FIND_MODES: [&str; 8] = ["contains", "exact", "regex", "migrations", "sti", "intervals", "lifecycle", "pointers"];
/// `_MAX_CURSORS`
const MAX_CURSORS: usize = 8;
/// `tempfile.mkdtemp(prefix=…)` of an opened package's trace.
const STAGE_PREFIX: &str = "btfw_";
/// The tour of a demo package, below its `demo/` folder.
const DEMO_SCRIPT: &str = "script.xml";

/// `_ExportDialog`
pub struct ExportDlg {
    target: usize,
    embed: bool,
    viewport: bool,
    anonymize: bool,
    /// `[1.257 s, 1.326 s)`; `None` without a cursor range.
    range: Option<String>,
    has_findings: bool,
    has_investigation: bool,
    placed: bool,
    /// Client width: the user's once resized.
    width: f32,
    title_fix: f32,
}

/// Values of the dialog when Export is pressed (`result_choice()`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    pub target: usize,
    pub embed: bool,
    pub viewport: bool,
    pub anonymize: bool,
}

#[derive(Default)]
pub struct ExportHost {
    pub dlg: Option<ExportDlg>,
    /// Write the next frame's timeline to this file.
    pub(crate) svg_req: Option<PathBuf>,
    /// `_pending_workspace_path` / `_pending_workspace`: restored once that
    /// trace is loaded.
    pending: Option<(String, workspace::Workspace)>,
}

fn dir_and_name(path: &str) -> (Option<PathBuf>, String) {
    let p = Path::new(path);
    let name = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    (p.parent().filter(|d| !d.as_os_str().is_empty()).map(Path::to_path_buf), name)
}

/// `QFileDialog.getSaveFileName`
pub(crate) fn ask_save(title: &str, default: &str, filter: (&str, &[&str])) -> Option<PathBuf> {
    ask_save_as(title, default, &[filter])
}

/// The same with a choice of file types.
pub(crate) fn ask_save_as(title: &str, default: &str, filters: &[(&str, &[&str])]) -> Option<PathBuf> {
    let (dir, name) = dir_and_name(default);
    let mut fd = rfd::FileDialog::new().set_title(title).set_file_name(&name);
    for (kind, exts) in filters {
        fd = fd.add_filter(*kind, exts);
    }
    fd = fd.add_filter("All files", &["*"]);
    if let Some(d) = dir.filter(|d| d.is_dir()) {
        fd = fd.set_directory(d);
    }
    crate::outside::save_file(fd)
}

/// [`ask_save_as`] for a name that `full` may add an ending to. When there is
/// a file of that name the dialog did not ask about it, so it is shown again
/// with the whole name.
pub(crate) fn ask_save_full(title: &str, default: &str, filters: &[(&str, &[&str])], full: impl Fn(PathBuf) -> PathBuf) -> Option<PathBuf> {
    whole_name(default, |name| ask_save_as(title, name, filters), full)
}

fn whole_name(default: &str, mut ask: impl FnMut(&str) -> Option<PathBuf>, full: impl Fn(PathBuf) -> PathBuf) -> Option<PathBuf> {
    let mut name = default.to_string();
    loop {
        let picked = ask(&name)?;
        let path = full(picked.clone());
        if path == picked || !path.exists() {
            return Some(path);
        }
        name = path.to_string_lossy().into_owned();
    }
}

/// `QFileDialog.getOpenFileName`
pub(crate) fn ask_open(title: &str, dir: Option<PathBuf>, filter: (&str, &[&str])) -> Option<PathBuf> {
    let mut fd = rfd::FileDialog::new().set_title(title).add_filter(filter.0, filter.1).add_filter("All files", &["*"]);
    if let Some(d) = dir.filter(|d| d.is_dir()) {
        fd = fd.set_directory(d);
    }
    crate::outside::pick_file(fd)
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

pub(crate) fn py_true(v: Option<&Value>) -> bool {
    v.is_some_and(btf_core::ai::truthy)
}

pub(crate) fn as_int(v: Option<&Value>) -> Option<i64> {
    let v = v?;
    let max = btf_core::names::MAX_TIME;
    let n = v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str()?.trim().parse().ok());
    n.map(|n| n.clamp(-max, max))
}

/// The trace came out of a package: its folder is temporary.
pub(crate) fn is_staged(path: &str) -> bool {
    let (dir, _) = dir_and_name(btf_core::io::split_zip_member_path(path).0);
    dir.is_some_and(|d| d.parent() == Some(&std::env::temp_dir().components().collect::<PathBuf>()) && file_name(&d).starts_with(STAGE_PREFIX))
}

/// Default path for a save dialog: next to the trace, but only a file name
/// when the trace sits in a temporary folder.
fn save_base(path: &str, fallback: &str) -> String {
    let base = export::export_base_name(path, fallback);
    if is_staged(path) { export::basename(&base).to_string() } else { base }
}

impl BtfApp {
    // ------------------------------------------------------------ marks

    /// `_export_marks_csv`; to `path`, or ask for one.
    pub(crate) fn export_marks(&mut self, path: Option<PathBuf>) {
        let dec = self.cfg.time_decimals;
        let Some(d) = self.doc() else { return };
        let marks = d.bookmarks.iter().chain(&d.annotations);
        let rows: Vec<marks_csv::Row> = marks.map(|m| marks_csv::Row { bookmark: m.bookmark, ns: m.ns, label: m.label.clone() }).collect();
        if rows.is_empty() {
            return self.show_info("No Marks", "No bookmarks or annotations to export.");
        }
        let (dir, name) = dir_and_name(&d.path);
        let stem = Path::new(&name).file_stem().map_or("trace".into(), |s| s.to_string_lossy().into_owned());
        let default = dir.filter(|_| !is_staged(&d.path)).unwrap_or_default().join(format!("{stem}_marks.csv"));
        let text = marks_csv::export(&rows, &d.trace.time_scale, dec);
        let Some(path) = path.or_else(|| ask_save("Export Marks", &default.to_string_lossy(), CSV)) else { return };
        match std::fs::write(&path, text) {
            Ok(()) => self.status(format!("Marks exported → {}", file_name(&path)), 4000),
            Err(e) => self.show_info("Export Error", format!("Check the destination path is writable, then try again.\n\n{e}")),
        }
    }

    /// `_import_marks_csv`; from `path`, or ask for one. A mark at a time that
    /// has one of its kind already is left out.
    pub(crate) fn import_marks(&mut self, path: Option<PathBuf>) {
        let Some(dir) = self.doc().map(|d| dir_and_name(&d.path).0) else { return };
        let Some(path) = path.or_else(|| ask_open("Import Marks", dir, CSV)) else { return };
        let text = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| String::from_utf8(b).map_err(|e| e.to_string()));
        let text = match text {
            Ok(t) => t,
            Err(e) => return self.show_info("Import Error", format!("Check the file is a Marks CSV exported from BTFViewer, then try again.\n\n{e}")),
        };
        // Nothing in it: Python says nothing either.
        if text.is_empty() {
            return;
        }
        let Some(d) = self.doc_mut() else { return };
        let mut n = 0;
        for r in marks_csv::import(&text, &d.trace.time_scale) {
            let list = if r.bookmark { &d.bookmarks } else { &d.annotations };
            if list.iter().any(|m| m.ns == r.ns) {
                continue;
            }
            if n == 0 {
                d.push_undo();
            }
            n += 1;
            let m = Mark { id: d.next_mark_id, ns: r.ns, label: r.label, bookmark: r.bookmark };
            d.next_mark_id += 1;
            let list = if r.bookmark { &mut d.bookmarks } else { &mut d.annotations };
            list.push(m);
        }
        d.bookmarks.sort_by_key(|m| m.ns);
        d.annotations.sort_by_key(|m| m.ns);
        self.status(format!("Imported {n} mark(s) from {}", file_name(&path)), 4000);
    }

    /// `_export_portable_session`; to `path`, or ask for one.
    pub(crate) fn export_session(&mut self, path: Option<PathBuf>) {
        let Some(d) = self.doc() else { return self.show_info("Export Session", "No trace loaded") };
        let (dir, name) = dir_and_name(&d.path);
        let stem = Path::new(&name).file_stem().map_or("trace".into(), |s| s.to_string_lossy().into_owned());
        let default = dir.filter(|_| !is_staged(&d.path)).unwrap_or_default().join(format!("{stem}-session.json"));
        let opts = btf_core::ai::pyjson::Opts { compact: false, indent: Some(2), ensure_ascii: true };
        let text = btf_core::ai::pyjson::dumps(&self.view_payload(), opts) + "\n";
        let Some(path) = path.or_else(|| ask_save("Export Session", &default.to_string_lossy(), JSON)) else { return };
        match std::fs::write(&path, text) {
            Ok(()) => self.status(format!("Session exported → {}", file_name(&path)), 4000),
            Err(e) => self.show_info("Export Error", format!("Check the destination path is writable, then try again.\n\n{e}")),
        }
    }

    /// `_import_portable_session`; from `path`, or ask for one.
    pub(crate) fn import_session(&mut self, path: Option<PathBuf>) {
        let Some((dir, current)) = self.doc().map(|d| (dir_and_name(&d.path).0, export::basename(&d.path).to_string())) else {
            return self.show_info("Import Session", "Open a trace first.");
        };
        let Some(path) = path.or_else(|| ask_open("Import Session", dir, JSON)) else { return };
        let read = || -> Result<Value, String> {
            let v: Value = serde_json::from_slice(&std::fs::read(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            if !v.is_object() {
                return Err("Invalid session file".into());
            }
            match v.get("version").and_then(Value::as_f64) {
                Some(1.0 | 2.0 | 3.0) => Ok(v),
                _ => Err(format!("Unsupported session version: {}", v.get("version").map_or("None".into(), Value::to_string))),
            }
        };
        let v = match read() {
            Ok(v) => v,
            Err(e) => return self.show_info("Import Session", format!("Check the file is a portable session JSON exported from BTFViewer, then try again.\n\n{e}")),
        };
        self.apply_view_payload(&v);
        let of = v.get("traceName").and_then(Value::as_str).unwrap_or_default();
        let other = !of.is_empty() && of != current;
        let note = if other { format!(" — it is for \"{of}\" (current: {current})") } else { String::new() };
        self.status(format!("Session imported from {}{note}", file_name(&path)), if other { 8000 } else { 4000 });
    }

    // ------------------------------------------------------------ SVG

    /// `_on_save_svg`
    pub(crate) fn save_svg(&mut self) {
        let Some(d) = self.doc() else { return };
        let default = format!("{}.svg", save_base(&d.path, "trace"));
        self.export.svg_req = ask_save("Save SVG", &default, ("SVG files", &["svg"]));
        if let Some(c) = &self.egui_ctx {
            c.request_repaint();
        }
    }

    /// The timeline has just been painted into `tl` (shapes from index
    /// `start` of the panel's layer): write a requested SVG.
    pub(crate) fn svg_capture(&mut self, ui: &mut Ui, tk: &Tokens, start: usize, tl: Rect, cpu: Option<Rect>, plot_right: f32) {
        let Some(path) = self.export.svg_req.take() else { return };
        let layer = ui.layer_id();
        let shapes = |from: usize| -> Vec<egui::epaint::ClippedShape> {
            ui.ctx().graphics(|g| g.get(layer).map(|l| l.all_entries().skip(from).cloned().collect()).unwrap_or_default())
        };
        let mut areas = vec![Area { rect: tl, shapes: shapes(start) }];
        if let Some(r) = cpu {
            // The whole graph, not only the rows that fit the pane: painted
            // once more at full height, then taken off the screen again.
            let cfg = self.cfg.clone();
            let dark = self.dark;
            let doc = &mut self.tabs[self.active].doc;
            let rows = crate::cpuload::rows(doc, dark, cfg.colorblind);
            let full = r.with_max_x(tl.right()).with_max_y(r.top() + crate::cpuload::content_height(doc, &rows, cfg.cpu_row_h));
            let count = |ui: &Ui| ui.ctx().graphics(|g| g.get(layer).map_or(0, |l| l.all_entries().len()));
            let from = count(ui);
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt("svg_cpu").max_rect(full));
            child.set_clip_rect(full);
            crate::cpuload::show(&mut child, doc, tk, &cfg, full, plot_right);
            let to = count(ui);
            let taken = ui.ctx().graphics_mut(|g| {
                let list = g.entry(layer);
                let v: Vec<_> = list.all_entries().skip(from).cloned().collect();
                let first = list.next_idx().0 - (to - from);
                for i in 0..to - from {
                    list.reset_shape(egui::layers::ShapeIdx(first + i));
                }
                v
            });
            areas.push(Area { rect: full, shapes: taken });
        }
        let svg = svg_export::document(&areas, "BTF Timeline", &|r| crate::icons::markup_of(ui.ctx(), r));
        match std::fs::write(&path, svg) {
            Ok(()) => self.status(format!("Saved: {}", path.display()), 4000),
            Err(e) => self.show_info(
                "Save Error",
                format!("Could not save SVG.\n\nCheck the destination path is writable, then try again.\n\n{e}"),
            ),
        }
    }

    // ------------------------------------------------------------ Export…

    fn export_fmt(&self) -> impl Fn(i64) -> String + use<> {
        let ts = self.doc().map(|d| d.trace.time_scale.clone()).unwrap_or_default();
        let dec = self.cfg.time_decimals;
        move |ns: i64| btf_core::timefmt::format_time(ns as f64, &ts, dec)
    }

    /// `_on_export`
    pub(crate) fn open_export(&mut self) {
        let Some(d) = self.doc() else { return };
        let fmt = self.export_fmt();
        let inv = d.investigation.as_ref();
        self.export.dlg = Some(ExportDlg {
            target: WORKSPACE,
            embed: true,
            viewport: false,
            anonymize: false,
            range: d.cursor_range().map(|(lo, hi)| format!("[{}, {})", fmt(lo), fmt(hi))),
            has_findings: !crate::ai_panel::ai_context(self).findings.is_empty(),
            has_investigation: inv.is_some_and(|v| {
                py_true(v.get("bookmarks")) || v.get("conclusion").and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty())
            }),
            placed: false,
            width: WIDTH,
            title_fix: 0.0,
        });
    }

    pub(crate) fn export_window(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.export.dlg.take() else { return };
        let tk = self.tokens();
        match dlg.show(ctx, &tk, self.ui_font_px()) {
            None => self.export.dlg = Some(dlg),
            Some(None) => {}
            Some(Some(c)) => self.run_export(c, None),
        }
    }

    /// Runs the chosen export; `path` skips the save dialog (tests).
    pub(crate) fn run_export(&mut self, c: Choice, path: Option<PathBuf>) {
        match c.target {
            PERFETTO => self.export_perfetto(c.viewport, c.anonymize, path),
            SLICE => self.export_slice(c.anonymize, path),
            _ => self.export_workspace(c.embed, c.anonymize, path),
        }
    }

    /// `_run_perfetto_export`
    fn export_perfetto(&mut self, viewport: bool, anonymize: bool, path: Option<PathBuf>) {
        let Some(d) = self.doc() else { return };
        let window = viewport.then(|| visible_ns_range(d));
        if window.is_some_and(|(lo, hi)| hi <= lo) {
            self.show_info("Export Perfetto", "Current viewport is empty; choose Full trace instead.");
            return;
        }
        let default = format!("{}.json", save_base(&d.path, "trace"));
        let Some(path) = path.or_else(|| ask_save("Export Perfetto", &default, ("Perfetto / Chrome Trace", &["json"]))) else { return };
        let Some(d) = self.doc() else { return };
        let amap = anonymize.then(|| AliasMap::for_trace(&d.trace));
        let res = perfetto::perfetto_json(&d.trace, window, amap.as_ref().filter(|m| !m.is_empty()))
            .and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string()));
        match res {
            Ok(()) => {
                let scope = window.map_or("full trace".to_string(), |(lo, hi)| format!("viewport [{lo}, {hi})"));
                let anon = if anonymize { ", anonymized" } else { "" };
                self.status(format!("Perfetto exported ({scope}{anon}) → {}", file_name(&path)), 4000);
            }
            Err(e) => self.show_info(
                "Export Error",
                format!("Could not export Perfetto file.\n\nTry again, or export a Statistics report instead.\n\n{e}"),
            ),
        }
    }

    /// `_on_export_btf_slice`
    fn export_slice(&mut self, anonymize: bool, path: Option<PathBuf>) {
        const TITLE: &str = "Save selection as BTF";
        let Some(d) = self.doc() else { return };
        let times = d.sorted_cursors();
        let (Some(&lo), Some(&hi), true) = (times.first(), times.last(), times.len() >= 2) else {
            self.show_info(TITLE, "Place at least two cursors (C1–Cn) to export that time range.");
            return;
        };
        if lo >= hi {
            self.show_info(TITLE, "Earliest and latest cursors must differ.");
            return;
        }
        let base = export::basename(btf_core::io::split_zip_member_path(&d.path).0);
        let stem = base.split(".btf").next().filter(|s| !s.is_empty()).unwrap_or("selection");
        let default = format!("{stem}_{lo}-{hi}.btf");
        let Some(path) = path.or_else(|| ask_save(TITLE, &default, ("BTF files", &["btf", "gz"]))) else { return };
        let Some(d) = self.doc() else { return };
        let (mut text, mut kept) = slice::filter_file(&d.path, lo, hi).unwrap_or_default();
        if text.trim().is_empty() {
            (text, kept) = slice::reconstruct(&d.trace, lo, hi);
        }
        if anonymize {
            text = AliasMap::for_trace(&d.trace).text(&text);
        }
        match slice::write_text(&text, &path) {
            Ok(()) => self.status(format!("Saved {kept} event(s) {lo}–{hi} → {}", file_name(&path)), 4000),
            Err(e) => self.show_info("Export Error", format!("Could not save BTF slice:\n{e}")),
        }
    }

    /// `_run_workspace_export`
    fn export_workspace(&mut self, embed: bool, anonymize: bool, path: Option<PathBuf>) {
        let Some(d) = self.doc() else { return };
        if !embed && is_staged(&d.path) {
            self.show_info(
                "Export",
                "This trace came out of a workspace package, so there is no separate trace file to refer to.\n\nTurn on “Embed the trace file” to save it.",
            );
            return;
        }
        let default = format!("{}{}", save_base(&d.path, "workspace"), workspace::EXT);
        let Some(path) = path.or_else(|| ask_save("Save workspace", &default, ("BTFViewer workspace", &["btfw"]))) else { return };
        match self.write_workspace(&path, embed, anonymize) {
            Ok(anon) => self.status(
                format!(
                    "Workspace saved ({} trace{}) → {}",
                    if embed { "embedded" } else { "referenced" },
                    if anon { ", anonymized" } else { "" },
                    file_name(&path)
                ),
                4000,
            ),
            Err(e) => self.show_info("Export Error", format!("Could not write the workspace file.\n\n{e}")),
        }
    }

    fn write_workspace(&self, path: &Path, embed: bool, anonymize: bool) -> Result<bool, String> {
        let d = self.doc().ok_or("No trace loaded")?;
        let amap = Some(AliasMap::for_trace(&d.trace)).filter(|m| anonymize && !m.is_empty());
        let anon = |v: Value| amap.as_ref().map_or_else(|| v.clone(), |m| m.json(&v));
        let (archive, member) = btf_core::io::split_zip_member_path(&d.path);
        let mut trace_name = export::basename(member.unwrap_or(if archive.is_empty() { "trace.btf" } else { archive })).to_string();
        let mut raw = Vec::new();
        let mut trace_size = 0;
        if embed {
            raw = match &amap {
                Some(m) => {
                    trace_name = "trace.btf".into();
                    m.text(&btf_core::io::read_trace_text(&d.path)?).into_bytes()
                }
                None => export::trace_file_bytes(&d.path)?,
            };
            if raw.is_empty() {
                return Err("The trace is empty and cannot be embedded.".into());
            }
        } else if member.is_some() || Path::new(archive).is_file() {
            trace_size = export::trace_file_size(&d.path)?;
        }
        let fmt = self.export_fmt();
        let health = btf_core::trace_health::build_trace_health_result(Some(&d.trace), None, None, Some(&fmt));
        let findings = btf_core::investigation_findings::build_investigation_findings(&crate::ai_panel::ai_context(self).findings, None, true)
            .iter()
            .map(|f| anon(btf_core::investigation_findings::investigation_finding_export(f)))
            .collect();
        let investigation = d.investigation.as_ref().map(|v| anon(nb::load_investigation(v)));
        let mut view = anon(self.view_payload());
        if amap.is_some() && embed {
            view["traceName"] = json!(trace_name);
        }
        let report = self.statistics_report(amap.is_some());
        let ai_lang = crate::ai_panel::read_ai_settings(&self.rc).swap_remove("response_language").unwrap_or_default();
        workspace::save(
            path,
            &workspace::WorkspaceInput {
                trace_bytes: embed.then_some(&raw),
                trace_ref: if embed { String::new() } else { d.path.clone() },
                trace_name,
                trace_size,
                view_state: Some(view),
                health: Some(anon(health)),
                findings: Some(findings),
                investigation,
                ai_case: self.ai.session.as_ref().and_then(|s| s.workspace_ai_case(amap.is_some(), &ai_lang)).map(anon),
                report_html: report.map(|h| amap.as_ref().map_or_else(|| h.clone(), |m| m.text(&h))),
                anonymized: amap.is_some(),
                btfviewer_version: APP_VERSION.into(),
                stamp: workspace::now_iso(),
            },
        )?;
        Ok(amap.is_some())
    }

    /// `build_statistics_html(full_labels=…)` for the active trace.
    fn statistics_report(&self, full_labels: bool) -> Option<String> {
        use btf_core::report::{statistics_html, ReportInput};
        let d = self.doc()?;
        let (_, scope, n) = self.stats_scope()?;
        let (sans, mono) = fonts::family_names();
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        Some(statistics_html(&ReportInput {
            stats_range: scope.map(|(lo, hi)| (lo, hi, n)),
            investigation: d.investigation.as_ref(),
            anonymize: self.stats.export_anonymize,
            full_labels,
            cpu_budget_pct: self.thresholds.cpu_budget_pct,
            task_deadlines_ns: self.thresholds.task_deadlines_ns.clone(),
            filter_label: d.filter_summary().map(|f| format!("Filtered: {f}")).unwrap_or_default(),
            sans_font_family: sans.into(),
            mono_font_family: mono.into(),
            ..ReportInput::new(&d.trace, export::basename(&d.path), stamp)
        }))
    }

    /// `_StatsPanel._export_html`; `path` skips the save dialog (tests).
    pub(crate) fn export_statistics_html(&mut self, path: Option<PathBuf>) {
        let default = format!("statistics-{}.html", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        let Some(path) = path.or_else(|| ask_save("Export Statistics HTML", &default, ("HTML files", &["html"]))) else { return };
        let Some(html) = self.statistics_report(false) else { return };
        match std::fs::write(&path, html) {
            Ok(()) => self.status(format!("Exported statistics: {}", path.display()), 4000),
            Err(e) => self.show_info("Export Error", format!("Could not export HTML:\n{e}")),
        }
    }

    /// `_build_portable_session_payload`
    pub(crate) fn view_payload(&self) -> Value {
        let Some(d) = self.doc() else { return Value::Null };
        let (lo, hi) = visible_ns_range(d);
        let n = self.cfg.max_cursors.max(d.cursors.len());
        let cursors: Vec<Option<i64>> = (0..n).map(|i| d.cursors.get(i).copied()).collect();
        let marks: Vec<Value> = d
            .all_marks()
            .iter()
            .map(|m| json!({"id": m.id, "ns": m.ns, "label": m.label, "type": if m.bookmark { "bookmark" } else { "annotation" }}))
            .collect();
        let mut cores: Vec<&String> = d.core_filter.iter().collect();
        cores.sort();
        let plot = self.plot.open.then(|| {
            let r = &self.plot.req;
            json!({
                "mk": if r.kind == "tick" { "__tick_dist__" } else { r.mk.as_str() },
                "kind": r.kind,
                "preemptor": r.preemptor,
                "intervalId": r.interval_id,
            })
        });
        let rows = d.scroll_y.round() as i64;
        let collapsed: Map<String, Value> =
            crate::stats_catalog::SECTIONS.iter().map(|s| (s.to_string(), json!(self.stats.is_collapsed(s)))).collect();
        json!({
            "version": 3,
            "traceName": export::basename(&d.path),
            "exportedAt": workspace::now_iso(),
            "cursors": cursors,
            "marks": marks,
            "markNextId": d.next_mark_id,
            "timelineViewport": {
                "timeStart": lo,
                "timeEnd": hi,
                "scrollY": if d.vertical { 0 } else { rows },
                "scrollX": if d.vertical { rows } else { 0 },
                "canvasW": d.screen_size().x.round() as i64,
                "canvasH": d.screen_size().y.round() as i64,
            },
            "timelineOptions": {
                "viewMode": if d.core_view { "core" } else { "task" },
                "orientation": if d.vertical { "v" } else { "h" },
                "showGrid": self.cfg.show_grid,
                "showSti": self.cfg.show_sti,
                "showCpuLoad": self.show_cpu_load,
                "darkMode": self.dark,
            },
            // The inspector's spotlight is never saved.
            "tabFilters": {
                "taskFilterText": d.legend_filter,
                "migratedOnlyFilter": d.migrated_only,
                "taskFilterKeys": null,
                "heatmapFilterLabel": null,
                "coreFilterKeys": if cores.is_empty() { Value::Null } else { json!(cores) },
            },
            "findQuery": d.find_query.trim(),
            "findMode": FIND_MODES.get(d.find_mode).unwrap_or(&FIND_MODES[0]),
            "pinnedHighlightKey": d.locked_task,
            "scopeToCursors": self.limit_to_cursors,
            "openPlot": plot,
            "statsSectionCollapsed": collapsed,
        })
    }

    // ------------------------------------------------------------ open .btfw

    /// `_open_workspace_file`: stages the package's trace and queues it; the
    /// state is restored when that trace has loaded.
    pub(crate) fn open_workspace(&mut self, path: &str) {
        let pkg = Path::new(path);
        let ws = match workspace::open(pkg) {
            Ok(w) => w,
            Err(e) => return self.show_info("Open Error", format!("Not a readable .btfw package:\n{e}")),
        };
        if ws.has_demo {
            return self.open_demo_package(pkg, ws);
        }
        let trace = match &ws.trace_bytes {
            Some(b) if !b.is_empty() => match stage_trace(b, &workspace::staged_trace_name(&ws, pkg)) {
                Ok(p) => p,
                Err(e) => return self.show_info("Open Error", format!("Cannot stage package trace:\n{e}")),
            },
            _ if ws.trace_embedded => return self.show_info("Open Error", "Package trace is missing or corrupt."),
            _ => match workspace::resolve_trace_ref(pkg, &ws.trace_ref) {
                Ok(p) => p,
                Err(e) => return self.show_info("Open Error", e),
            },
        };
        if let Some(w) = ws.warnings.last() {
            self.status(format!("Package: {w}"), 6000);
        }
        self.export.pending = Some((trace.clone(), ws));
        self.open_first(trace);
        self.start_pending_workspace();
    }

    /// A package with a guided tour: the trace and the files of `demo/` go
    /// into one temporary folder, and the tour starts when the trace is on
    /// screen.
    fn open_demo_package(&mut self, pkg: &Path, ws: workspace::Workspace) {
        let Some(bytes) = ws.trace_bytes.as_ref().filter(|b| !b.is_empty()) else {
            return self.show_info("Open Error", "Package trace is missing or corrupt.");
        };
        if !ws.demo.iter().any(|(n, _)| n == DEMO_SCRIPT) {
            return self.show_info("Open Error", "Demo package has no demo/script.xml.");
        }
        let staged = stage_trace(bytes, &workspace::staged_trace_name(&ws, pkg)).and_then(|trace| {
            let dir = Path::new(&trace).parent().unwrap_or(Path::new("")).join("demo");
            for (name, data) in ws.demo.iter().filter(|(n, _)| export::zip_container::is_safe_member(n)) {
                let to = dir.join(name);
                std::fs::create_dir_all(to.parent().unwrap_or(&dir))?;
                std::fs::write(to, data)?;
            }
            Ok((trace, dir.join(DEMO_SCRIPT)))
        });
        match staged {
            Ok((trace, xml)) => {
                self.status(format!("Opened demo pack {} — loaded trace {}", file_name(pkg), file_name(Path::new(&trace))), 5000);
                self.demo_queue(xml.to_string_lossy().into_owned(), trace, ws.ai_case);
            }
            Err(e) => self.show_info("Open Error", format!("Cannot stage package trace:\n{e}")),
        }
    }

    /// The trace failed to load: forget the state waiting for it.
    pub(crate) fn drop_pending_workspace(&mut self, path: &str) {
        self.export.pending.take_if(|p| p.0 == path);
    }

    /// `_start_pending_workspace`
    pub(crate) fn start_pending_workspace(&mut self) {
        let active = self.doc().map(|d| d.path.clone());
        let Some((_, ws)) = self.export.pending.take_if(|p| Some(&p.0) == active.as_ref()) else { return };
        let mut notes: Vec<String> = Vec::new();
        if let (Some(inv), Some(d)) = (&ws.investigation, self.doc_mut()) {
            let n = inv.get("bookmarks").and_then(Value::as_array).map_or(0, Vec::len);
            d.notebook_history = Some(nb::push_notebook_state(None, inv, 100));
            d.investigation = Some(inv.clone());
            notes.push(format!("investigation notebook ({n} bookmark{})", plural(n)));
        }
        if let Some(v) = &ws.view_state {
            self.apply_view_payload(v);
            let n = v.get("cursors").and_then(Value::as_array).map_or(0, |a| a.iter().filter(|c| c.is_number()).count());
            if n > 0 {
                notes.push(format!("{n} cursor{}", plural(n)));
            }
            if let Some(d) = self.doc().filter(|d| !d.bookmarks.is_empty() || !d.annotations.is_empty()) {
                notes.push(format!("{} bookmark(s), {} annotation(s)", d.bookmarks.len(), d.annotations.len()));
            }
        }
        if ws.ai_case.as_ref().is_some_and(|c| crate::ai_panel::restore_ai_case(self, c)) {
            notes.push("AI investigation".into());
        }
        let mut extras: Vec<String> = Vec::new();
        if py_true(ws.health.as_ref()) {
            extras.push("trace health".into());
        }
        if let Some(a) = ws.findings.as_ref().and_then(Value::as_array).filter(|a| !a.is_empty()) {
            extras.push(format!("{} finding(s)", a.len()));
        }
        if ws.report_html.as_ref().is_some_and(|h| !h.is_empty()) {
            extras.push("HTML report".into());
        }
        let restored = if notes.is_empty() { "trace only".to_string() } else { notes.join(", ") };
        let mut msg = format!("Workspace opened — restored {restored}");
        if !extras.is_empty() {
            msg += &format!("; also carries {}", extras.join(", "));
        }
        self.status(msg, 6000);
    }

    /// `_apply_portable_session_payload`, and the reduced state older Desktop
    /// versions wrote (cursors, marks, scope, `viewport_desktop`).
    pub(crate) fn apply_view_payload(&mut self, v: &Value) {
        let portable = workspace::has_portable_view_state(v);
        if portable && !matches!(v.get("version").and_then(Value::as_f64), Some(1.0 | 2.0 | 3.0)) {
            return;
        }
        let opts = v.get("timelineOptions").cloned().unwrap_or_default();
        match opts.get("viewMode").and_then(Value::as_str) {
            Some("core") => self.set_view_mode(true),
            Some("task") => self.set_view_mode(false),
            _ => {}
        }
        if portable {
            self.set_vertical(opts.get("orientation").and_then(Value::as_str) == Some("v"));
        }
        let flag = |k: &str| opts.get(k).map(|x| btf_core::ai::truthy(x));
        if let Some(b) = flag("showGrid") {
            self.cfg.show_grid = b;
        }
        if let Some(b) = flag("showSti") {
            self.cfg.show_sti = b;
        }
        if let Some(b) = flag("showCpuLoad") {
            self.show_cpu_load = b;
        }
        if let (Some(ctx), true) = (self.egui_ctx.clone(), flag("darkMode").is_some_and(|b| b != self.dark)) {
            self.toggle_theme(&ctx);
        }
        let old_view: Value = v.get("viewport_desktop").and_then(Value::as_str).and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
        let empty = vec![];
        let list = |k: &str| v.get(k).and_then(Value::as_array).unwrap_or(&empty);
        let mut cursors = list("cursors");
        if cursors.is_empty() {
            cursors = list("cursor_times");
        }
        let times: Vec<i64> = cursors.iter().filter_map(|c| as_int(Some(c))).collect();
        if !times.is_empty() {
            self.cfg.max_cursors = self.cfg.max_cursors.max(cursors.len()).min(MAX_CURSORS);
        }
        let max = self.cfg.max_cursors;
        let filters = [v.get("tabFilters"), old_view.get("filters")].into_iter().flatten().find(|f| f.is_object());
        let Some(d) = self.doc_mut() else { return };
        d.push_undo();
        if let Some(f) = filters {
            d.legend_filter = f.get("taskFilterText").and_then(Value::as_str).unwrap_or_default().into();
            d.migrated_only = py_true(f.get("migratedOnlyFilter"));
            d.core_filter = f.get("coreFilterKeys").and_then(Value::as_array).unwrap_or(&empty).iter().filter_map(|c| c.as_str().map(String::from)).collect();
        } else if portable {
            d.migrated_only = py_true(opts.get("migratedOnlyFilter"));
        }
        if let Some(vp) = v.get("timelineViewport") {
            let (a, b) = (as_int(vp.get("timeStart")).unwrap_or(0), as_int(vp.get("timeEnd")).unwrap_or(0));
            if b > a {
                let rows = if d.vertical { "scrollX" } else { "scrollY" };
                d.pending_view = Some((a as f64, b as f64, as_int(vp.get(rows)).unwrap_or(0) as f32));
            }
        } else if let (Some(false), Some(tpp)) = (old_view.get("fit_mode").and_then(Value::as_bool), old_view.get("zoom").and_then(Value::as_f64)) {
            if tpp > 0.0 {
                d.fit_mode = false;
                d.tpp = tpp;
            }
        }
        if portable || !times.is_empty() {
            d.cursors.clear();
            for t in times {
                d.add_cursor(t, max);
            }
        }
        d.bookmarks.clear();
        d.annotations.clear();
        let mut next = d.next_mark_id;
        for m in list("marks") {
            let (Some(id), Some(ns)) = (m.get("id").map_or(Some(next as i64), |i| as_int(Some(i))), as_int(m.get("ns"))) else { continue };
            let id = id.max(0) as u64;
            next = next.max(id + 1);
            let label = m.get("label").and_then(Value::as_str).unwrap_or_default().to_string();
            let bookmark = m.get("type").and_then(Value::as_str) != Some("annotation");
            let to = if bookmark { &mut d.bookmarks } else { &mut d.annotations };
            to.push(Mark { id, ns, label, bookmark });
        }
        d.bookmarks.sort_by_key(|m| m.ns);
        d.annotations.sort_by_key(|m| m.ns);
        // Never below an id in use, so new marks stay distinct.
        d.next_mark_id = next.max(as_int(v.get("markNextId")).unwrap_or(0).max(0) as u64);
        if portable {
            d.find_query = v.get("findQuery").and_then(Value::as_str).unwrap_or_default().into();
            let mode = v.get("findMode").and_then(Value::as_str).unwrap_or_default().to_lowercase();
            d.find_mode = FIND_MODES.iter().position(|m| *m == mode).unwrap_or(0);
            crate::panels::recompute_find(d);
            d.locked_segment = None;
            d.locked_task = v.get("pinnedHighlightKey").and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from);
        }
        if let Some(s) = v.get("scopeToCursors") {
            self.limit_to_cursors = btf_core::ai::truthy(s);
        }
        if let Some(m) = v.get("statsSectionCollapsed").and_then(Value::as_object) {
            for sid in crate::stats_catalog::SECTIONS {
                if let Some(c) = m.get(*sid) {
                    self.stats.collapsed.insert(sid.to_string(), btf_core::ai::truthy(c));
                }
            }
        }
        if portable {
            self.plot.close();
        }
        let plot = v.get("openPlot").filter(|p| p.is_object());
        let text = |k: &str| plot.and_then(|p| p.get(k)).and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from);
        if let Some(kind) = text("kind") {
            let mk = if kind == "tick" { Some("__tick_dist__".to_string()) } else { text("mk") };
            if let (Some(mut mk), Some((trace, scope, n))) = (mk, self.stats_scope()) {
                let interval_id = (kind == "interval").then(|| text("intervalId").unwrap_or_else(|| mk.clone()));
                if let Some(i) = &interval_id {
                    mk = i.clone();
                }
                let cx = btf_core::stats::StatsCtx::new(&trace, scope, n);
                let req = btf_core::plot::PlotRequest { kind, mk, preemptor: text("preemptor"), interval_id, mutex_object: None };
                self.plot.open_req(&cx, req);
            }
        }
    }

    /// `BTF_VIEWER_TEST_EXPORT=kind=path[;kind=path…]` runs exports without
    /// their dialogs, once the trace is on screen. Kinds: `svg`, `workspace`,
    /// `workspace-ref`, `workspace-anon`, `perfetto`, `perfetto-view`,
    /// `perfetto-anon`, `slice`, `slice-anon`, `html` (the Statistics report),
    /// `view` (the view state alone).
    /// `BTF_VIEWER_TEST_VIEW=state.json` applies a view state first and
    /// `BTF_VIEWER_TEST_EXPORT_DIALOG=workspace|perfetto|slice` opens the dialog.
    pub(crate) fn export_test_hooks(&mut self, frame: u32) {
        if frame == 2 {
            if let Some(v) = std::env::var("BTF_VIEWER_TEST_VIEW").ok().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str(&s).ok()) {
                self.apply_view_payload(&v);
            }
            if let Ok(k) = std::env::var("BTF_VIEWER_TEST_EXPORT_DIALOG") {
                self.open_export();
                if let Some(d) = &mut self.export.dlg {
                    d.target = ["workspace", "perfetto", "slice"].iter().position(|x| *x == k).unwrap_or(0);
                }
            }
        }
        if frame != 6 {
            return;
        }
        let Ok(list) = std::env::var("BTF_VIEWER_TEST_EXPORT") else { return };
        if let Some((title, text)) = self.dialog_text() {
            eprintln!("EXPORT_DIALOG {title}: {}", text.replace('\n', " / "));
        }
        if let Some(m) = self.status_text() {
            eprintln!("EXPORT_STATUS {m}");
        }
        for (kind, path) in list.split(';').filter_map(|e| e.split_once('=')) {
            let path = PathBuf::from(path);
            let (base, opt) = kind.split_once('-').unwrap_or((kind, ""));
            let c = |target| Choice { target, embed: opt != "ref", viewport: opt == "view", anonymize: opt == "anon" };
            match base {
                "svg" => self.export.svg_req = Some(path),
                "workspace" => self.run_export(c(WORKSPACE), Some(path)),
                "perfetto" => self.run_export(c(PERFETTO), Some(path)),
                "slice" => self.run_export(c(SLICE), Some(path)),
                "html" => self.export_statistics_html(Some(path)),
                "view" => {
                    let _ = std::fs::write(path, workspace::member_json(&self.view_payload()));
                }
                _ => eprintln!("BTF_VIEWER_TEST_EXPORT: unknown kind {kind}"),
            }
            if let Some(m) = self.status_text() {
                eprintln!("EXPORT_STATUS {m}");
            }
        }
    }
}

/// `_visible_time_ns_range`: the instants under the first and last pixel of
/// the plot area.
pub(crate) fn visible_ns_range(d: &Doc) -> (i64, i64) {
    let (tmin, tmax) = (d.trace.time_min, d.trace.time_max);
    let at = |t: f64| ((t - tmin as f64) as i64 + tmin).clamp(tmin, tmax);
    let lo = at(d.t0);
    let hi = at(d.t0 + f64::from((d.time_px() - 1.0).max(0.0)) * d.tpp);
    (lo, if hi <= lo { tmax.min(lo + 1) } else { hi })
}

/// Writes a package's trace into a new private temporary folder.
fn stage_trace(bytes: &[u8], name: &str) -> std::io::Result<String> {
    let mut n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()) ^ u128::from(std::process::id());
    let dir = loop {
        let dir = std::env::temp_dir().join(format!("{STAGE_PREFIX}{:012x}", n & 0xffff_ffff_ffff));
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
    let p = dir.join(name);
    std::fs::write(&p, bytes)?;
    Ok(p.to_string_lossy().into_owned())
}

// ---------------------------------------------------------------- dialog

/// One line of system-UI text, vertically centred in `r` like Qt.
fn sys_line(ui: &Ui, r: Rect, align: Align, s: &str, f: &FontId, c: Color32) {
    let g = ui.painter().layout_job(fonts::system_job(s, f, c, f32::INFINITY));
    let (asc, desc) = fonts::system_metrics(ui.ctx(), f);
    let h = asc.round() + desc.round();
    let base = g.rows.first().and_then(|r| r.row.glyphs.first().map(|gl| r.pos.y + gl.pos.y)).unwrap_or(asc);
    let x = match align {
        Align::Center => r.center().x - g.size().x / 2.0,
        _ => r.left(),
    };
    ui.painter().galley(Pos2::new(x, r.top() + (r.height() - h) / 2.0 + asc - base), g, c);
}

/// Word-wrapped lines of `s` in the system UI font.
fn sys_wrap(ctx: &egui::Context, s: &str, f: &FontId, w: f32) -> Vec<String> {
    let g = ctx.fonts_mut(|x| x.layout_job(fonts::system_job(s, f, Color32::WHITE, w)));
    g.rows.iter().map(|r| r.row.glyphs.iter().map(|g| g.chr).collect::<String>().trim_end().to_string()).collect()
}

/// Line height (`QFontMetrics.height()`).
fn sys_h(ctx: &egui::Context, f: &FontId) -> f32 {
    let (a, d) = fonts::system_metrics(ctx, f);
    a.round() + d.round()
}

fn sys_lines(ui: &Ui, at: Pos2, w: f32, lines: &[String], f: &FontId, c: Color32) {
    let h = sys_h(ui.ctx(), f);
    for (i, l) in lines.iter().enumerate() {
        sys_line(ui, Rect::from_min_size(at + Vec2::new(0.0, i as f32 * h), Vec2::new(w, h)), Align::Min, l, f, c);
    }
}

/// A native macOS `QRadioButton` (21 px row, 13 px system text).
fn radio(ui: &Ui, tk: &Tokens, r: Rect, s: &str, on: bool, enabled: bool, id: egui::Id) -> bool {
    let resp = ui.interact(r, id, if enabled { Sense::click() } else { Sense::hover() });
    let c = r.min + Vec2::new(7.0, 10.0);
    let p = ui.painter();
    if on {
        p.circle_filled(c, 7.0, tk.accent_ui);
        p.circle_filled(c, 2.75, Color32::WHITE);
    } else {
        p.circle(c, 6.5, tk.input_bg, Stroke::new(1.0, tk.control_border));
    }
    sys_line(ui, r.with_min_x(r.left() + 19.0), Align::Min, s, &fonts::system(13.0), tk.fg);
    resp.clicked()
}

/// A `QCheckBox` (18 px row).
fn check(ui: &Ui, tk: &Tokens, r: Rect, s: &str, f: &FontId, on: bool, id: egui::Id) -> egui::Response {
    let resp = ui.interact(r, id, Sense::click());
    let b = Rect::from_min_size(r.min, Vec2::splat(18.0));
    let (fill, border) = if on { (tk.accent, tk.accent) } else { (tk.input_bg, tk.control_border) };
    ui.painter().rect(b.shrink(1.0), 3.0, fill, Stroke::new(2.0, border), StrokeKind::Middle);
    sys_line(ui, r.with_min_x(r.left() + 24.0), Align::Min, s, f, tk.fg);
    resp
}

/// A dialog button: 6 × 16 padding, radius 9.
fn button(ui: &Ui, tk: &Tokens, r: Rect, s: &str, f: &FontId, accent: Option<Color32>, id: egui::Id) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    let fill = accent.unwrap_or(if resp.is_pointer_button_down_on() {
        tk.tb_pressed
    } else if resp.hovered() {
        tk.tb_hover
    } else {
        tk.mid
    });
    ui.painter().rect(r.shrink(0.5), 8.5, fill, Stroke::new(1.0, tk.control_border), StrokeKind::Middle);
    sys_line(ui, r, Align::Center, s, f, if accent.is_some() { Color32::WHITE } else { tk.fg });
    resp.clicked()
}

impl ExportDlg {
    fn summary(&self) -> [String; 5] {
        let note = |on: bool, s: &str| if on { String::new() } else { format!(" — {s}") };
        [
            "•  View state & cursors".into(),
            format!("•  Analysis findings{}", note(self.has_findings, "none in scope")),
            "•  Trace health status".into(),
            format!("•  Investigation notebook{}", note(self.has_investigation, "empty")),
            "•  Rendered statistics HTML report".into(),
        ]
    }

    /// Draws the dialog. `Some(None)` = cancelled, `Some(Some(choice))` = Export.
    fn show(&mut self, ctx: &egui::Context, tk: &Tokens, base: f32) -> Option<Option<Choice>> {
        // `_EXPORT_THEME`
        let (panel, border, dim, accent, hover) = if tk.dark {
            (hex(0x252526), hex(0x3C3C3C), hex(0x858585), hex(0x4F8BFF), rgba(255, 255, 255, 20))
        } else {
            (hex(0xF5F5F5), hex(0xDDDDDD), hex(0x666666), hex(0x0066CC), rgba(0, 0, 0, 15))
        };
        // `_ui_px(n)`: sizes are given for the 11 px default UI font.
        let px = |n: f32| (n * base / 11.0).round();
        let (f, f12, title_f, bold) = (fonts::system(px(11.0)), fonts::system(px(12.0)), fonts::system_semibold(px(14.0)), fonts::system_semibold(px(11.0)));
        let id = egui::Id::unique("export_dialog");
        crate::win::activate(ctx, egui::Order::Foreground, id, true);
        // Heights depend on the wrapped hints: measure, then place.
        let width = self.width.max(WIDTH);
        let inner = width - 32.0;
        let (ch, fh) = (18.0, sys_h(ctx, &f));
        let hints: Vec<Vec<String>> = (0..3)
            .map(|k| {
                let s = if k == SLICE && self.range.is_none() { SLICE_DISABLED } else { TARGETS[k].1 };
                sys_wrap(ctx, s, &f, inner - 22.0)
            })
            .collect();
        let anon = sys_wrap(ctx, ANONYMIZE_HINT, &f, inner);
        let card_h = |k: usize| 1.0 + 8.0 + 21.0 + 2.0 + hints[k].len() as f32 * fh + 10.0 + 1.0;
        let title_h = sys_h(ctx, &title_f);
        let opts_h = 10.0 + ch + 6.0 + 5.0 * fh + 10.0;
        let btn_h = fh + 14.0;
        let cards_h: f32 = (0..3).map(card_h).sum::<f32>() + 12.0;
        let height = 16.0 + title_h + 12.0 + cards_h + 12.0 + opts_h + 12.0 + ch + 12.0 + anon.len() as f32 * fh + 12.0 + btn_h + 12.0;
        let client = Vec2::new(width, height);
        let size = client + Vec2::new(2.0, 28.0 + self.title_fix + 1.0);
        let mut open = true;
        let mut out = None;
        let mut win = egui::Window::new("Export")
            .id(id)
            .order(egui::Order::Foreground)
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .fade_in(false)
            .fade_out(false)
            .frame(egui::Frame::window(&ctx.global_style()).fill(panel).inner_margin(0))
            .default_size(size)
            .min_size(Vec2::new(WIDTH + 2.0, size.y));
        if !self.placed {
            let o = crate::win::opening(ctx, egui::Order::Foreground, id, "Export", None, size);
            self.placed = o.resized; // else the title bar is still to be measured
            win = o.apply(win);
        }
        let mut got = 0.0;
        win.show(ctx, |ui| {
            let top = ui.max_rect().top();
            let pad = top.ceil() - top;
            if pad > 0.01 {
                ui.add_space(pad);
            }
            let full = ui.max_rect();
            got = full.height() - pad;
            let o = Pos2::new(full.left(), full.top() + pad);
            if std::env::var_os("BTF_VIEWER_TEST_EXPORT_DIALOG").is_some() {
                eprintln!("EXPORT_RECT {} {} {} {}", o.x, o.y, client.x, client.y);
            }
            // Claims the client area, which is what the window's frame fills.
            // Room below the content goes above the buttons.
            let spare = if self.placed { (got - height).max(0.0) } else { 0.0 };
            ui.allocate_rect(Rect::from_min_size(o, Vec2::new(client.x.min(full.width()), client.y + spare)), Sense::hover());
            if !ui.is_sizing_pass() && self.width != full.width() {
                self.width = full.width();
                ctx.request_repaint();
            }
            let ui = &*ui;
            let at = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(o + Vec2::new(x, y), Vec2::new(w, h));
            let mut y = 16.0;
            sys_line(ui, at(16.0, y, inner, title_h), Align::Min, "Export", &title_f, tk.fg);
            y += title_h + 12.0;
            for (k, hint) in hints.iter().enumerate() {
                let r = at(16.0, y, inner, card_h(k));
                let on = k != SLICE || self.range.is_some();
                let hot = on && ui.rect_contains_pointer(r);
                ui.painter().rect(r.shrink(0.5), 8.5, if hot { hover } else { Color32::TRANSPARENT }, Stroke::new(1.0, border), StrokeKind::Middle);
                if radio(ui, tk, at(27.0, y + 9.0, inner - 22.0, 21.0), TARGETS[k].0, self.target == k, on, id.with(("target", k))) {
                    self.target = k;
                }
                sys_lines(ui, o + Vec2::new(27.0, y + 32.0), inner - 22.0, hint, &f, dim);
                y += card_h(k) + 6.0;
            }
            y += 6.0;
            let box_ = at(16.0, y, inner, opts_h);
            ui.painter().rect_filled(box_, 0.0, tk.win_bg);
            ui.painter().rect_stroke(box_.shrink(0.5), 8.5, Stroke::new(1.0, border), StrokeKind::Middle);
            let (ox, oy, ow) = (26.0, y + 10.0, inner - 20.0);
            match self.target {
                PERFETTO => {
                    for (i, s) in ["Full loaded trace", "Current timeline viewport only"].iter().enumerate() {
                        if radio(ui, tk, at(ox, oy + i as f32 * 27.0, ow, 21.0), s, self.viewport == (i == 1), true, id.with(("scope", i))) {
                            self.viewport = i == 1;
                        }
                    }
                }
                SLICE => {
                    let s = match &self.range {
                        Some(r) => format!("Writes events in {r}  (earliest → latest cursor)."),
                        None => "Place at least two cursors to mark the range.".into(),
                    };
                    sys_lines(ui, o + Vec2::new(ox, oy), ow, &sys_wrap(ctx, &s, &f12, ow), &f12, tk.fg);
                }
                _ => {
                    if check(ui, tk, at(ox, oy, ow, ch), "Embed the trace file (portable — opens anywhere)", &f, self.embed, id.with("embed")).clicked() {
                        self.embed = !self.embed;
                    }
                    sys_lines(ui, o + Vec2::new(ox, oy + ch + 6.0), ow, &self.summary(), &f, dim);
                }
            }
            y += opts_h + 12.0;
            if check(ui, tk, at(16.0, y, inner, ch), ANONYMIZE, &f, self.anonymize, id.with("anon")).on_hover_text(ANONYMIZE_HINT).clicked() {
                self.anonymize = !self.anonymize;
            }
            y += ch + 12.0;
            sys_lines(ui, o + Vec2::new(16.0, y), inner, &anon, &f, dim);
            y += anon.len() as f32 * fh + 12.0 + spare;
            // QDialogButtonBox gives both buttons the wider one's width.
            let tw = |s: &str, f: &FontId| ui.painter().layout_job(fonts::system_job(s, f, tk.fg, f32::INFINITY)).size().x;
            let bw = (tw("Export", &bold).max(tw("Cancel", &f)) + 34.0).floor();
            let ok = at(width - 16.0 - bw, y, bw, btn_h);
            if button(ui, tk, ok.translate(Vec2::new(-bw - 6.0, 0.0)), "Cancel", &f, None, id.with("cancel")) {
                out = Some(None);
            }
            if button(ui, tk, ok, "Export", &bold, Some(accent), id.with("ok")) || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                out = Some(Some(Choice { target: self.target, embed: self.embed, viewport: self.viewport, anonymize: self.anonymize }));
            }
        });
        // The egui title bar's height is only known once shown.
        let err = client.y - got;
        if !self.placed && err.abs() > 0.01 && err.abs() < 20.0 {
            self.title_fix += err;
            ctx.request_repaint();
        } else {
            self.placed = true;
        }
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            out = Some(None);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dialog is shown again with the name that will really be written.
    #[test]
    fn an_added_ending_does_not_hide_an_old_file() {
        let old = std::env::temp_dir().join(format!("btf-ending-{}.txt", std::process::id()));
        std::fs::write(&old, "old").unwrap();
        let full = |p: PathBuf| if p.extension().is_some() { p } else { p.with_extension("txt") };
        let mut asked = vec![];
        let mut answers = vec![Some(old.clone()), Some(old.with_extension(""))];
        let picked = whole_name("name", |n| { asked.push(n.to_string()); answers.pop().unwrap() }, full);
        assert_eq!((picked, asked), (Some(old.clone()), vec!["name".into(), old.to_string_lossy().into_owned()]));
        let picked = whole_name("name", |n| (n == "name").then(|| old.with_extension("")), full);
        assert_eq!(picked, None, "cancelled the second time");
        std::fs::remove_file(&old).unwrap();
        assert_eq!(whole_name("name", |_| Some(old.with_extension("")), full), Some(old));
    }
    use egui::{Event, Key, Modifiers, PointerButton, RawInput};

    fn dlg(range: bool) -> ExportDlg {
        ExportDlg {
            target: WORKSPACE,
            embed: true,
            viewport: false,
            anonymize: false,
            range: range.then(|| "[1.0 s, 2.0 s)".to_string()),
            has_findings: true,
            has_investigation: false,
            placed: false,
            width: WIDTH,
            title_fix: 0.0,
        }
    }

    struct Ui1 {
        ctx: egui::Context,
        d: ExportDlg,
        out: Option<Option<Choice>>,
        origin: Pos2,
    }

    impl Ui1 {
        fn new(range: bool) -> Self {
            let ctx = egui::Context::default();
            fonts::install(&ctx);
            let mut u = Ui1 { ctx, d: dlg(range), out: None, origin: Pos2::ZERO };
            for _ in 0..4 {
                u.frame(vec![]);
            }
            u
        }

        fn frame(&mut self, events: Vec<Event>) {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0))),
                events,
                ..Default::default()
            };
            let tk = crate::theme::tokens(true);
            let mut out = self.ctx.clone().run_ui(input, |ui| {
                if self.out.is_none() {
                    self.out = self.d.show(ui.ctx(), &tk, 11.0);
                }
            });
            out.textures_delta.clear(); // nothing is painted
            if let Some(r) = self.ctx.memory(|m| m.area_rect(egui::Id::unique("export_dialog"))) {
                // 1 px frame; the client area is 478 px tall at the bottom.
                self.origin = Pos2::new(r.left() + 1.0, r.bottom() - 1.0 - 478.0);
            }
        }

        fn click(&mut self, x: f32, y: f32) {
            let pos = self.origin + Vec2::new(x, y);
            let b = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            self.frame(vec![Event::PointerMoved(pos)]);
            self.frame(vec![b(true)]);
            self.frame(vec![b(false)]);
        }

        fn key(&mut self, key: Key) {
            self.frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        }
    }

    #[test]
    fn dialog_choices() {
        let mut u = Ui1::new(true);
        // Perfetto card, viewport only, anonymized; Enter exports.
        u.click(80.0, 139.0);
        u.click(80.0, 297.0);
        u.click(60.0, 380.0);
        u.key(Key::Enter);
        assert_eq!(u.out, Some(Some(Choice { target: PERFETTO, embed: true, viewport: true, anonymize: true })));
        // Referenced workspace through the Export button.
        let mut u = Ui1::new(true);
        u.click(60.0, 269.0);
        u.click(410.0, 452.0);
        assert_eq!(u.out, Some(Some(Choice { target: WORKSPACE, embed: false, viewport: false, anonymize: false })));
        let mut u = Ui1::new(true);
        u.click(80.0, 201.0);
        u.key(Key::Enter);
        assert_eq!(u.out.flatten().map(|c| c.target), Some(SLICE));
    }

    #[test]
    fn dialog_cancel_and_disabled_range() {
        let mut u = Ui1::new(false);
        // Without two cursors the range export cannot be chosen.
        u.click(80.0, 201.0);
        assert_eq!(u.d.target, WORKSPACE);
        u.key(Key::Escape);
        assert_eq!(u.out, Some(None));
        let mut u = Ui1::new(false);
        u.click(325.0, 452.0);
        assert_eq!(u.out, Some(None));
    }

    #[test]
    fn staged_traces() {
        let p = stage_trace(b"#version 2.2.0\n", "a.btf").unwrap();
        assert!(is_staged(&p));
        assert!(!is_staged("/data/btfw_x/a.btf"));
        assert_eq!(save_base(&p, "workspace"), "a");
        assert_eq!(save_base("/data/run.btf.gz", "trace"), "/data/run");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(Path::new(&p).parent().unwrap()).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        std::fs::remove_file(&p).unwrap();
        std::fs::remove_dir(Path::new(&p).parent().unwrap()).unwrap();
    }
}
