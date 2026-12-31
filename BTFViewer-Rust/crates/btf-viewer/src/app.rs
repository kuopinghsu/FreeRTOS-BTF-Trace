//! Main window shell — port of `mainwindow.MainWindow`.

use crate::cpuload;
use crate::doc::*;
use crate::icons::{self, ic, rg};
use crate::loader::LoadJob;
use crate::panels;
use crate::settings::{recent_label, Rc, Recent};
use crate::staged_traces;
use crate::theme::*;
use crate::themes::{Look, Mode};
use crate::timeline::{self, ColorCache, Interact, TlAction};
use btf_core::timefmt::{format_time, format_timescale_per_px};
use egui::{
    FontId,
    Align, Color32, CornerRadius, Key, KeyboardShortcut, Layout, Modifiers, Pos2, Rect,
    Sense, Stroke, StrokeKind, Ui, Vec2,
};
use std::time::{Duration, Instant};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const ACTIVITY_RAIL_W: f32 = 44.0;
/// The height of the row with the tabs of the traces.
fn tab_h(px: f32) -> f32 {
    control_h(px) + 6.0
}
/// The close button in a tab.
fn tab_close(tab: Rect) -> Rect {
    Rect::from_center_size(Pos2::new(tab.right() - 17.0, tab.center().y), Vec2::splat(18.0))
}
pub const ICON_RAIL_W: f32 = 44.0;
pub const RIGHT_DOCK_MIN_W: f32 = 180.0;
pub const RIGHT_DOCK_DEFAULT_W: f32 = 450.0;
pub const RIGHT_DOCK_MAX_W: f32 = 520.0;
/// `DEFAULT_DOCK_LAYOUT_VERSION`
const DOCK_LAYOUT_VERSION: &str = "12";

/// View configuration shared by the timeline and CPU-load painters.
#[derive(Clone)]
pub struct ViewCfg {
    pub row_h: f32,
    pub row_gap: f32,
    pub sti_row_h: f32,
    pub sti_waveform_h: f32,
    pub sti_step: bool,
    /// Timeline labels: Settings → Appearance, in pixels.
    pub font_px: f32,
    /// Width of the names' column.
    pub label_width: f32,
    /// Deepest zoom, and that of the 1:1 button, in nanoseconds per pixel.
    pub tpp_ns: f64,
    /// Mark the rows of the task whose label the pointer is on.
    pub hover_highlight: bool,
    /// The width of Qt's cosmetic pens: a pixel of the screen.
    pub hair: f32,
    /// Where the scroll bar of the rows ends, beside the CPU load graph.
    pub vbar_to: Option<f32>,
    pub time_decimals: usize,
    pub show_grid: bool,
    pub show_sti: bool,
    pub colorblind: bool,
    pub max_cursors: usize,
    pub cpu_row_h: f32,
    /// Timeline incident markers (findings + anomalies).
    pub incident_marks: bool,
    /// Draw the overview map; it stays out of saved pictures.
    pub overview_map: bool,
    /// The AI assistant is on.
    pub ai: bool,
    /// Text size of menus.
    pub ui_px: f32,
}

/// The built-in settings.
impl Default for ViewCfg {
    fn default() -> Self {
        Self {
            row_h: 22.0,
            row_gap: 4.0,
            sti_row_h: 18.0,
            sti_waveform_h: 80.0,
            sti_step: false,
            font_px: TIMELINE_FONT_PX,
            label_width: 160.0,
            tpp_ns: 2.0,
            hover_highlight: false,
            hair: 1.0,
            vbar_to: None,
            time_decimals: 3,
            show_grid: true,
            show_sti: true,
            colorblind: false,
            max_cursors: 4,
            cpu_row_h: 30.0,
            incident_marks: false,
            overview_map: true,
            ai: true,
            ui_px: UI_FONT_PX,
        }
    }
}

/// The pixels of a font of `pt` points, as the settings of the Python app
/// count them.
pub(crate) fn font_px(pt: f32) -> f32 {
    (11.0 * pt / 8.0).round_ties_even().max(6.0)
}

/// The text sizes the app starts with, in pixels.
pub(crate) const UI_FONT_PX: f32 = 13.0;
pub(crate) const TIMELINE_FONT_PX: f32 = 12.0;
/// The smallest and the largest text size that is taken from the settings file.
pub(crate) const FONT_PX: std::ops::RangeInclusive<f32> = 9.0..=28.0;
/// The stops of the text size sliders: so many times the usual size.
pub(crate) const TEXT_SCALES: [f32; 5] = [0.9, 1.0, 1.1, 1.2, 1.5];
/// The text sizes to pick from a list, in pixels.
pub(crate) const TEXT_SIZES: [f32; 13] = [9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 18.0, 20.0, 22.0, 24.0, 28.0];

/// The size of an icon beside text of `px` pixels: it grows less than the text.
pub(crate) fn icon_px(usual: f32, px: f32) -> f32 {
    (usual * (1.0 + (px / UI_FONT_PX - 1.0) * 0.6)).round()
}

/// `usual` pixels made larger or smaller, in whole pixels.
pub(crate) fn scaled_px(usual: f32, scale: f32) -> f32 {
    (usual * scale).round()
}

/// A text size of the settings. `key` is this app's own; a size that was
/// chosen in the Python app (`old`, in points, 8 unless changed) is taken over
/// a little larger, as the usual size also is.
fn saved_font_px(rc: &Rc, key: &str, old: &str, usual: f32) -> f32 {
    let old = rc.get_int("view", old, 8) as f32;
    let start = if old == 8.0 { usual } else { font_px(old) + usual - font_px(8.0) };
    let px = rc.get_float("view", key, f64::from(start)) as f32;
    if px.is_nan() { usual } else { px.round().clamp(*FONT_PX.start(), *FONT_PX.end()) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RightTab {
    Stats = 0,
    Marks = 1,
    Find = 2,
    Legend = 3,
    Ai = 4,
}

impl RightTab {
    pub fn title(self) -> &'static str {
        match self {
            RightTab::Stats => "Statistics",
            RightTab::Marks => "Marks",
            RightTab::Find => "Find",
            RightTab::Legend => "Legend",
            RightTab::Ai => "AI Assistant",
        }
    }
}

pub struct Tab {
    pub doc: Doc,
    pub ix: Interact,
    pub(crate) evidence: crate::context_strip::Evidences,
}

#[derive(PartialEq)]
pub(crate) enum Dialog {
    None,
    About,
    Shortcuts,
    JumpToTime(String),
    Health,
    Settings,
    Theme,
    Info(String, String),
}

pub struct BtfApp {
    pub rc: Rc,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub(crate) loading: Option<LoadJob>,
    pub(crate) queue: Vec<String>,
    pub dark: bool,
    pub cfg: ViewCfg,
    pub show_cpu_load: bool,
    pub focus_mode: bool,
    pub panel_collapsed: bool,
    pub right_tab: RightTab,
    pub right_w: f32,
    panel_h: f32,
    /// `_report_expanded` / `_report_return_pending` / `_panel_pre_expand_width`.
    pub report_expanded: bool,
    pub report_return_pending: bool,
    panel_pre_expand_w: f32,
    /// `_resize_right_dock_column(w)` (icon rail included): force the right panel width next frame.
    force_right_w: Option<f32>,
    /// Window width last frame (`self.width()`).
    pub(crate) win_w: f32,
    pub show_stats: bool,
    pub show_marks: bool,
    pub show_find: bool,
    pub show_legend: bool,
    pub show_ai: bool,
    /// Another tab opens at the same part of its trace.
    pub(crate) link_viewports: bool,
    pub settings_ui: Option<crate::settings_dialog::SettingsUi>,
    pub(crate) theme_editor: Option<crate::theme_editor::ThemeEditor>,
    /// Light, dark or as the desktop is: decides `dark`.
    pub(crate) mode: Mode,
    pub(crate) look: Look,
    /// CPU budget and task deadlines in force (Settings → Display).
    pub(crate) thresholds: crate::settings::Thresholds,
    pub limit_to_cursors: bool,
    pub(crate) palette: Option<crate::palette::Palette>,
    pub(crate) strip: crate::context_strip::ContextStrip,
    pub(crate) health: crate::health_dialog::Health,
    pub(crate) status_msg: Option<(String, Instant, Duration)>,
    colors: ColorCache,
    pub(crate) dialog: Dialog,
    ui_font_pt: f32,
    cpu_pane_h: Option<f32>,
    startup: Instant,
    /// The first hint in the status bar is still to come.
    hint: bool,
    /// The window's title, and frames to draw before the window may rest.
    title: String,
    pub(crate) settle: u8,
    restored: bool,
    /// Traces of the last session that are not open yet.
    restoring: Vec<String>,
    /// The tab to show once all of the last session's are open.
    restore_active: Option<String>,
    pub panels: panels::PanelState,
    pub stats: crate::stats_panel::StatsPanelState,
    /// Statistics metrics plot dialog (`_MetricsPlotDialog`).
    pub plot: crate::plot_dialog::PlotDialog,
    pub(crate) tag_ui: crate::tag_menu::TagUi,
    /// Migration & Corridor Inspector (`_CorridorInspectorDialog`).
    pub inspector: crate::corridor::Inspector,
    /// Trace Compare (`_TraceCompareDialog`).
    pub compare: crate::compare_dialog::CompareDialog,
    /// Statistics Reference (`StatsReferenceViewer`).
    pub(crate) help: crate::help_ref::HelpRef,
    /// AI Assistant panel (`AiAssistantPanel`).
    pub ai: crate::ai_panel::AiPanel,
    /// What the AI tools keep between calls (Python's module-level stores
    /// and `_last_ai_compare`); empty in a new process.
    pub ai_stores: btf_core::ai::investigation::host::Stores,
    pub export: crate::export_host::ExportHost,
    /// Investigation Notebook (`_InvestigationNotebookDialog`) + its context.
    pub nb: crate::notebook_host::NbHost,
    pub(crate) analysis: crate::analysis_host::AnalysisHost,
    /// The guided demo (`_demo_*`).
    pub demo: crate::demo_host::DemoHost,
    /// Snapshot Editor (`SnapshotEditorDialog`) and its pending grab:
    /// frames to wait, then the window rects to capture (stacked).
    pub snap: Option<crate::snapshot_editor::SnapshotEditor>,
    snap_req: Option<(u8, Vec<Rect>)>,
    /// The pending grab goes to the clipboard (`_on_copy_image`).
    snap_copy: bool,
    snap_slot: std::sync::Arc<std::sync::Mutex<Option<(btf_core::snapshot::Image, f64)>>>,
    /// Timeline viewport / CPU-load pane as last drawn (`_capture_viewport_pixmap`).
    tl_capture: Option<Rect>,
    cpu_capture: Option<Rect>,
    /// For worker threads to request a repaint.
    pub egui_ctx: Option<egui::Context>,
    /// `_heatmap_view_snapshot`: the timeline's view when the inspector was
    /// opened, and the [`Doc::id`] it is of.
    inspector_snap: Option<(u64, crate::doc::ViewSnap)>,
    /// Self-screenshot hook (`BTF_VIEWER_SCREENSHOT=out.png`): capture the
    /// window once the trace is shown, then quit. Used for visual checks.
    shot: Option<(String, u32, std::sync::Arc<std::sync::atomic::AtomicBool>)>,
    /// Input frames replayed by `BTF_VIEWER_TEST_DRAG`.
    drag_step: usize,
    /// The size of the window is to be checked; whether none was open before.
    first_window: Option<bool>,
}

impl BtfApp {
    pub fn new(cc: &eframe::CreationContext<'_>, args: Vec<String>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        crate::fonts::install(&cc.egui_ctx);
        // eframe restores egui's memory (it keeps the dock width); scroll
        // positions must not survive a restart, they do not in Python.
        cc.egui_ctx.data_mut(|d| d.remove_by_type::<egui::containers::scroll_area::State>());
        let rc = Rc::load();
        crate::win::load_places(&cc.egui_ctx, &rc.section("dialogs"));
        let dark = rc.get("view", "theme") != "light";
        // Settings of an older layout do not fit this one.
        let dock = if rc.get("window", "dock_layout_version") == DOCK_LAYOUT_VERSION { rc.get("window", "dock_metrics") } else { String::new() };
        let dock: Vec<f32> = dock.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        let dock_w = if dock.len() == 5 && dock[0] > 0.0 { dock[0].clamp(RIGHT_DOCK_MIN_W, RIGHT_DOCK_MAX_W) } else { RIGHT_DOCK_DEFAULT_W };
        let ui_font_pt = saved_font_px(&rc, "interface_font_px", "ui_font_size", UI_FONT_PX) * 8.0 / 11.0;
        let timeline_px = saved_font_px(&rc, "timeline_font_px", "font_size", TIMELINE_FONT_PX);
        let cfg = ViewCfg {
            row_h: rc.get_int("view", "row_height", 22).clamp(12, 60) as f32,
            row_gap: rc.get_int("view", "row_gap", 4).clamp(0, 20) as f32,
            sti_row_h: rc.get_int("view", "sti_row_h", 18).clamp(12, 60) as f32,
            sti_waveform_h: rc.get_int("view", "sti_waveform_h", 80).clamp(40, 300) as f32,
            sti_step: rc.get("view", "sti_line_style") == "step",
            font_px: timeline_px,
            label_width: rc.get_int("view", "label_width", 160).clamp(60, 600) as f32,
            tpp_ns: Some(rc.get_float("view", "timescale_per_px_default", 2.0)).filter(|v| (0.5..=200.0).contains(v)).unwrap_or(2.0),
            hover_highlight: rc.get_bool("view", "hover_highlight"),
            time_decimals: rc.get_int("view", "time_decimals", 3).clamp(0, 9) as usize,
            show_grid: rc.get_bool("view", "show_grid"),
            show_sti: rc.get_bool("view", "show_sti"),
            colorblind: rc.get_bool("view", "colorblind_safe"),
            max_cursors: rc.get_int("view", "max_cursors", 4).clamp(4, 8) as usize,
            cpu_row_h: rc.get_int("view", "cpu_load_row_h", 30).clamp(16, 120) as f32,
            incident_marks: rc.get_bool("view", "show_incident_overlay"),
            ..Default::default()
        };
        let mut app = Self {
            dark,
            cfg,
            show_cpu_load: rc.get_bool("view", "show_cpu_load"),
            focus_mode: rc.get_bool("view", "focus_mode"),
            panel_collapsed: rc.get_bool("panel", "collapsed"),
            right_tab: RightTab::Stats,
            right_w: dock_w,
            panel_h: 0.0,
            report_expanded: false,
            report_return_pending: false,
            panel_pre_expand_w: 0.0,
            force_right_w: Some(dock_w),
            win_w: 0.0,
            show_stats: rc.get_bool("view", "show_stats"),
            show_marks: rc.get_bool("view", "show_marks"),
            show_find: rc.get_bool("view", "show_find"),
            show_legend: rc.get_bool("view", "show_legend"),
            show_ai: rc.get_bool("view", "show_ai"),
            link_viewports: rc.get_bool("view", "link_compare_viewports"),
            settings_ui: None,
            theme_editor: None,
            mode: if rc.get_bool("view", "follow_system") { Mode::System } else if dark { Mode::Dark } else { Mode::Light },
            look: Look::load(&rc),
            thresholds: crate::settings::Thresholds::load(&rc),
            limit_to_cursors: true,
            palette: None,
            strip: Default::default(),
            health: Default::default(),
            tabs: vec![],
            active: 0,
            loading: None,
            queue: vec![],
            status_msg: None,
            colors: ColorCache::default(),
            dialog: Dialog::None,
            ui_font_pt,
            cpu_pane_h: None,
            startup: Instant::now(),
            hint: !cfg!(test),
            title: String::new(),
            settle: 0,
            restored: false,
            restoring: vec![],
            restore_active: None,
            panels: panels::PanelState::default(),
            stats: crate::stats_panel::StatsPanelState::load(&rc),
            plot: Default::default(),
            tag_ui: Default::default(),
            inspector: Default::default(),
            compare: Default::default(),
            help: crate::help_ref::HelpRef::new(&rc),
            ai: Default::default(),
            ai_stores: Default::default(),
            export: Default::default(),
            nb: Default::default(),
            analysis: Default::default(),
            demo: Default::default(),
            snap: None,
            snap_req: None,
            snap_copy: false,
            snap_slot: Default::default(),
            tl_capture: None,
            cpu_capture: None,
            egui_ctx: Some(cc.egui_ctx.clone()),
            inspector_snap: None,
            drag_step: 0,
            first_window: cc.storage.filter(|_| std::env::var_os("BTF_VIEWER_TEST_SIZE").is_none()).map(|s| s.get_string("window").is_none()),
            shot: std::env::var("BTF_VIEWER_SCREENSHOT")
                .ok()
                .map(|p| (p, 0, Default::default())),
            rc,
        };
        app.apply_theme(&cc.egui_ctx);
        staged_traces::clean(app.rc.path(), &app.saved_tab_paths());
        if !args.is_empty() {
            app.restored = true;
            for a in args {
                app.open_file(a);
            }
        }
        app
    }

    pub(crate) fn ui_font_px(&self) -> f32 {
        font_px(self.ui_font_pt)
    }

    /// Settings → Interface text; call [`Self::apply_theme`] to show it.
    pub(crate) fn set_ui_font_px(&mut self, px: f32) {
        self.ui_font_pt = px * 8.0 / 11.0;
    }

    /// The user goes to another tab. With linked zoom it shows the same part
    /// of its trace, from beginning to end, as the one before.
    pub(crate) fn switch_tab(&mut self, i: usize) {
        if i == self.active || i >= self.tabs.len() {
            return;
        }
        let old = self.tabs.get(self.active).map(|t| &t.doc);
        let part = old.filter(|_| self.link_viewports).map(|d| {
            let (lo, hi) = d.visible_range();
            let at = |t: f64| (t - d.trace.time_min as f64) / d.span();
            // `pending_view` ends at the last pixel.
            let n = f64::from(d.time_px().max(2.0));
            (at(lo), at(lo + (hi - lo) * (n - 1.0) / n))
        });
        self.active = i;
        if let Some((lo, hi)) = part {
            let d = &mut self.tabs[i].doc;
            let at = |x: f64| d.trace.time_min as f64 + x * d.span();
            d.pending_view = Some((at(lo), at(hi), d.scroll_y));
        }
        self.stop_demo_off_its_tab();
    }

    pub(crate) fn ui_font_pt(&self) -> f32 {
        self.ui_font_pt
    }

    pub fn tokens(&self) -> Tokens {
        tokens(self.dark)
    }

    pub(crate) fn apply_theme(&mut self, ctx: &egui::Context) {
        if self.mode == Mode::System {
            self.dark = crate::themes::desktop_is_dark(ctx).unwrap_or(self.dark);
        }
        use_theme(self.look.theme().as_ref());
        crate::themes::set_window_theme(ctx, (self.mode != Mode::System).then_some(self.dark));
        apply_visuals(ctx, &self.tokens(), self.ui_font_px());
    }

    /// A window that takes all of the screen opens maximized: the first one,
    /// when the screen is smaller than its usual size, and a later one that
    /// would be partly outside.
    fn fit_first_window(&mut self, ctx: &egui::Context) {
        let (screen, window, full) = ctx.input(|i| (i.viewport().monitor_size, i.viewport().inner_rect, i.viewport().fullscreen == Some(true)));
        if let (Some(first), Some(screen), Some(window)) = (self.first_window, screen, window) {
            self.first_window = None;
            if full {
                return;
            }
            let all = window.width() >= screen.x && window.height() >= screen.y - 48.0;
            if all || first && (window.width() > screen.x - 16.0 || window.height() > screen.y - 90.0) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
        }
    }

    /// Settings dialog (`_open_settings("AI")`).
    pub fn open_settings(&mut self) {
        self.open_settings_at("Appearance");
    }

    /// `_open_settings(page)`.
    pub fn open_settings_at(&mut self, page: &str) {
        self.settings_ui = Some(crate::settings_dialog::SettingsUi::new(self, page));
        self.dialog = Dialog::Settings;
    }

    /// The theme editor, over the settings if they are open.
    pub(crate) fn open_theme_editor(&mut self) {
        self.theme_editor = Some(crate::theme_editor::ThemeEditor::new(self));
        self.dialog = Dialog::Theme;
    }

    /// `_on_stats_query_ai`: run a template on the AI tab (Settings → AI when off).
    pub fn on_stats_query_ai(&mut self, template_id: &str, extra: &str) {
        if !self.ai_feature_enabled() {
            self.open_settings_at("AI");
            return;
        }
        self.focus_ai_panel();
        crate::ai_panel::query_template(self, template_id, "", extra);
    }

    /// `_query_corridor_with_ai`: Inspector → Migration thrash template.
    pub fn query_corridor_with_ai(&mut self, extra: &str) {
        self.on_stats_query_ai("migrations", extra);
    }

    /// `_query_compare_with_ai(idx_a, idx_b, section)`.
    pub fn query_compare_with_ai(&mut self, idx_a: usize, idx_b: usize, section: &str) {
        if !self.ai_feature_enabled() {
            self.open_settings_at("AI");
            return;
        }
        if idx_a == idx_b || idx_a >= self.tabs.len() || idx_b >= self.tabs.len() {
            self.dialog = Dialog::Info("Trace Compare".into(), "Choose two different traces to compare.".into());
            return;
        }
        self.focus_ai_panel();
        crate::ai_panel::query_trace_compare(self, idx_a, idx_b, section);
    }

    /// `_validate_compare_with_ai(idx_a, idx_b)`.
    pub fn validate_compare_with_ai(&mut self, idx_a: usize, idx_b: usize) {
        if !self.ai_feature_enabled() {
            self.open_settings_at("AI");
            return;
        }
        if idx_a == idx_b || idx_a >= self.tabs.len() || idx_b >= self.tabs.len() {
            self.dialog = Dialog::Info("Trace Compare".into(), "Choose two different traces to compare.".into());
            return;
        }
        self.focus_ai_panel();
        crate::ai_panel::query_validate_experiment(self, idx_a, idx_b);
    }

    /// `report_expand_allowed(_report_expand_tab_id())`: Statistics and AI.
    fn report_expand_allowed(&self) -> bool {
        matches!(self.right_tab, RightTab::Stats | RightTab::Ai)
    }

    /// `_set_report_expanded`: widen Statistics / AI to ~82 % of the window
    /// (`expanded_report_width`), or restore the prior width.
    pub fn set_report_expanded(&mut self, expanded: bool, persist_width: bool) {
        self.report_return_pending = false;
        if expanded {
            if !self.report_expand_allowed() {
                return;
            }
            self.panel_collapsed = false;
            if persist_width && !self.report_expanded && self.right_w > ICON_RAIL_W + 8.0 {
                self.panel_pre_expand_w = self.right_w;
            }
            self.report_expanded = true;
            self.force_right_w = Some(RIGHT_DOCK_MIN_W.max(expanded_report_width(self.win_w, self.panel_pre_expand_w)));
        } else {
            self.report_expanded = false;
            let t = if self.panel_pre_expand_w > 0.0 { self.panel_pre_expand_w } else { RIGHT_DOCK_DEFAULT_W };
            self.force_right_w = Some(t.clamp(RIGHT_DOCK_MIN_W, RIGHT_DOCK_MAX_W));
        }
    }

    /// `_suspend_report_expansion_for_evidence`: evidence jumps need the
    /// timeline — drop to the normal layout and offer "Back to report".
    pub fn suspend_report_expansion_for_evidence(&mut self) {
        if !self.report_expanded {
            return;
        }
        self.set_report_expanded(false, true);
        self.report_return_pending = true;
    }

    /// Per-frame `_set_panel_collapsed` / `_on_panel_tab_changed` /
    /// `resizeEvent` / `_clear_panels_for_empty_session` reconciliation.
    fn sync_report_expansion(&mut self, win_w: f32) {
        let resized = (win_w - self.win_w).abs() > 0.5;
        self.win_w = win_w;
        if !self.report_expanded {
            if self.tabs.is_empty() {
                self.report_return_pending = false;
            }
            return;
        }
        if self.panel_collapsed {
            self.set_report_expanded(false, false);
            // `_set_panel_collapsed(True)` keeps the panel collapsed.
            self.force_right_w = None;
        } else if !self.report_expand_allowed() || self.tabs.is_empty() {
            self.set_report_expanded(false, true);
        } else if resized {
            self.force_right_w = Some(RIGHT_DOCK_MIN_W.max(expanded_report_width(win_w, self.panel_pre_expand_w)));
        }
    }

    /// `_focus_ai_panel`: show the AI tab (expanding a collapsed panel).
    pub fn focus_ai_panel(&mut self) {
        self.show_ai = true;
        self.panel_collapsed = false;
        self.right_tab = RightTab::Ai;
    }

    /// `_ai_feature_enabled`: `[ai] enabled` (default on).
    pub fn ai_feature_enabled(&self) -> bool {
        let v = self.rc.get("ai", "enabled").to_lowercase();
        !matches!(v.trim(), "0" | "false" | "no" | "off")
    }

    pub fn status(&mut self, msg: impl Into<String>, ms: u64) {
        self.status_msg = Some((msg.into(), Instant::now(), Duration::from_millis(ms)));
    }

    /// Title and text of the message box, if one is open.
    pub(crate) fn dialog_text(&self) -> Option<(&str, &str)> {
        match &self.dialog {
            Dialog::Info(title, text) => Some((title, text)),
            _ => None,
        }
    }

    /// The status-bar message, if one is showing.
    pub(crate) fn status_text(&self) -> Option<&str> {
        self.status_msg.as_ref().map(|m| m.0.as_str())
    }

    pub fn has_trace(&self) -> bool {
        !self.tabs.is_empty()
    }

    pub fn doc(&self) -> Option<&Doc> {
        self.tabs.get(self.active).map(|t| &t.doc)
    }
    pub fn doc_mut(&mut self) -> Option<&mut Doc> {
        self.tabs.get_mut(self.active).map(|t| &mut t.doc)
    }

    /// `QMessageBox.information` / `.warning(self, title, text)`.
    pub(crate) fn show_info(&mut self, title: impl Into<String>, text: impl Into<String>) {
        self.dialog = Dialog::Info(title.into(), text.into());
    }

    // ------------------------------------------------------------ file ops
    pub fn open_dialog(&mut self) {
        let mut dlg = rfd::FileDialog::new()
            .set_title("Open BTF trace or demo pack")
            .add_filter(
                "BTF traces, workspaces and demo packs",
                &["btf", "gz", "bz2", "zip", "btfw", "xml"],
            )
            .add_filter("Portable workspace / demo pack", &["btfw"])
            .add_filter("Demo script", &["xml"])
            .add_filter("All files", &["*"]);
        let last = self.rc.get("files", "last_dir");
        let dir = if last == "~" || last.is_empty() {
            std::env::var("HOME").unwrap_or_default()
        } else {
            last
        };
        if !dir.is_empty() {
            dlg = dlg.set_directory(dir);
        }
        if let Some(p) = crate::outside::pick_file(dlg) {
            self.open_file(p.to_string_lossy().to_string());
        }
    }

    pub fn open_file(&mut self, path: String) {
        let lower = path.to_lowercase();
        // A running demo ends when something else is opened.
        self.stop_demo();
        // It is shown, also when the last session is still being opened.
        self.restore_active = None;
        if lower.ends_with(".xml") || std::path::Path::new(&path).is_dir() {
            use btf_core::demo;
            if let Some((xml, trace)) = demo::discover_demo_pack(&path) {
                let case = demo::discover_demo_ai_case(&xml);
                return self.demo_queue(xml, trace, case);
            }
            if lower.ends_with(".xml") {
                return self.show_info("Open Error", "Not a demo pack XML, or no BTF trace was found next to it.");
            }
        }
        if lower.ends_with(btf_core::export::workspace::EXT) {
            // While a trace loads, packages wait their turn in the queue.
            if self.loading.is_some() || !self.queue.is_empty() {
                if !self.queue.contains(&path) {
                    self.queue.push(path);
                }
            } else {
                self.open_workspace(&path);
            }
            return;
        }
        let paths = match btf_core::io::expand_open_paths(&path) {
            Ok(p) => p,
            Err(e) => {
                self.dialog = Dialog::Info("Open Error".into(), e);
                return;
            }
        };
        if paths.len() > 1 {
            self.status(format!("Opening {} traces from ZIP…", paths.len()), 4000);
        }
        for p in paths {
            if let Some(i) = self.tabs.iter().position(|t| t.doc.path == p) {
                self.switch_tab(i);
                continue;
            }
            if !self.queue.contains(&p) && !self.is_loading(&p) {
                self.queue.push(p);
            }
        }
    }

    fn is_loading(&self, path: &str) -> bool {
        self.loading.as_ref().is_some_and(|j| j.path == path)
    }

    pub(crate) fn cancel_loading(&mut self) {
        if let Some(j) = self.loading.take() {
            self.restoring.retain(|p| *p != j.path);
            self.drop_pending_workspace(&j.path);
            self.drop_pending_demo(&j.path);
        }
    }

    /// Load `path` next, or show the tab that already has it.
    pub(crate) fn open_first(&mut self, path: String) {
        match self.tabs.iter().position(|t| t.doc.path == path) {
            Some(i) => self.switch_tab(i),
            None if self.is_loading(&path) => {}
            None => {
                self.queue.retain(|p| *p != path);
                self.queue.insert(0, path);
            }
        }
    }

    fn pump_loading(&mut self, ctx: &egui::Context) {
        if self.loading.is_none() && !self.queue.is_empty() {
            let p = self.queue.remove(0);
            if p.to_lowercase().ends_with(btf_core::export::workspace::EXT) {
                self.open_workspace(&p);
                ctx.request_repaint();
                return;
            }
            // Opened in the meantime.
            if let Some(i) = self.tabs.iter().position(|t| t.doc.path == p) {
                self.switch_tab(i);
                self.start_pending_workspace();
                ctx.request_repaint();
                return;
            }
            self.loading = Some(LoadJob::spawn(p, ctx.clone()));
        }
        if self.loading.is_none() {
            // `_continue_session_restore`
            if let Some(i) = self.restore_active.take().and_then(|p| self.tabs.iter().position(|t| t.doc.path == p)) {
                self.active = i;
            }
            self.start_pending_demo();
        }
        let Some(job) = &mut self.loading else { return };
        if let Some(res) = job.poll() {
            let path = job.path.clone();
            self.loading = None;
            self.restoring.retain(|p| *p != path);
            // The next in line starts in the next frame.
            self.settle = 3;
            match res {
                Ok(trace) => {
                    let saved = self.rc.get("tag_representations", &crate::settings::trace_key(&path));
                    btf_core::plot::misc::load_tag_settings(&trace, &saved);
                    let mut doc = Doc::new(trace, self.cfg.tpp_ns);
                    doc.core_view = self.rc.get("view", "view_mode") == "core";
                    doc.set_vertical(self.vertical());
                    doc.label_width = self.cfg.label_width;
                    crate::trace_memory::recall(&mut doc, &mut self.rc, self.cfg.max_cursors);
                    // Its cursors do not limit Statistics by themselves.
                    self.limit_to_cursors = false;
                    self.tabs.push(Tab {
                        doc,
                        ix: Interact::default(),
                        evidence: Default::default(),
                    });
                    staged_traces::keep_using(&path);
                    self.active = self.tabs.len() - 1;
                    self.right_tab = RightTab::Stats;
                    self.save_recent(&path);
                    // A package's trace sits in a temporary folder: not a
                    // place to start the next Open dialog in.
                    if let Some(parent) = std::path::Path::new(btf_core::io::split_zip_member_path(&path).0)
                        .parent()
                        .filter(|_| !crate::staged_traces::is_staged(&path))
                    {
                        self.rc.set("files", "last_dir", parent.to_string_lossy());
                    }
                    self.start_pending_workspace();
                }
                Err(e) => {
                    self.drop_pending_workspace(&path);
                    self.drop_pending_demo(&path);
                    self.dialog = Dialog::Info(
                        "Open Error".into(),
                        format!("Failed to parse:\n{path}\n\n{e}"),
                    );
                }
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    fn save_recent(&mut self, path: &str) {
        // (The trace of a package is a temporary copy: list the package.)
        let package = staged_traces::package_of(path);
        let path = package.as_deref().unwrap_or(path);
        self.rc.refresh("files", "recent_json");
        let mut list: Vec<Recent> =
            serde_json::from_str(&self.rc.get("files", "recent_json")).unwrap_or_default();
        list.retain(|r| r.path != path);
        let (fs_path, _) = btf_core::io::split_zip_member_path(path);
        let md = std::fs::metadata(fs_path).ok();
        let size = md.as_ref().map(|m| m.len()).unwrap_or(0);
        let mtime = md
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        list.insert(
            0,
            Recent {
                path: path.to_string(),
                size,
                mtime,
            },
        );
        list.truncate(8);
        self.rc.set(
            "files",
            "recent_json",
            serde_json::to_string(&list).unwrap(),
        );
    }

    pub fn close_tab(&mut self, i: usize) {
        if i < self.tabs.len() {
            self.remember_tabs();
            self.rc.flush();
            let path = self.tabs.remove(i).doc.path;
            if self.tabs.is_empty() {
                self.active = 0;
            } else {
                // The tab being looked at stays, its place in the row moves.
                self.active = if i < self.active { self.active - 1 } else { self.active.min(self.tabs.len() - 1) };
            }
            self.stop_demo_off_its_tab();
            if !self.demo.running() && self.tabs.iter().all(|t| t.doc.path != path) {
                staged_traces::leave(&path, self.rc.path());
            }
        }
    }

    fn close_all_tabs(&mut self) {
        while !self.tabs.is_empty() {
            self.close_tab(self.tabs.len() - 1);
        }
    }

    fn persist(&mut self) {
        let mut paths: Vec<&String> = self.tabs.iter().map(|t| &t.doc.path).collect();
        // Those of the last session that are still to be opened stay in it.
        paths.extend(self.restoring.iter().filter(|p| self.tabs.iter().all(|t| t.doc.path != **p)));
        let front = self.restore_active.as_ref().and_then(|p| paths.iter().position(|q| *q == p));
        let list = serde_json::to_string(&paths).unwrap();
        self.rc.set("files", "open_tabs_json", list);
        self.rc.set("files", "active_tab_index", front.unwrap_or(self.active));
        self.rc
            .set("view", "theme", if self.dark { "dark" } else { "light" });
        self.rc.set_bool("view", "show_grid", self.cfg.show_grid);
        self.rc.set_bool("view", "show_sti", self.cfg.show_sti);
        self.rc
            .set_bool("view", "show_cpu_load", self.show_cpu_load);
        self.rc.set_bool("view", "focus_mode", self.focus_mode);
        self.rc.set_bool("panel", "collapsed", self.panel_collapsed);
        self.rc.set_bool("view", "show_stats", self.show_stats);
        self.rc.set_bool("view", "show_marks", self.show_marks);
        self.rc.set_bool("view", "show_find", self.show_find);
        self.rc.set_bool("view", "show_legend", self.show_legend);
        self.rc.set_bool("view", "show_ai", self.show_ai);
        self.rc
            .set_bool("view", "colorblind_safe", self.cfg.colorblind);
        self.rc.set("view", "max_cursors", self.cfg.max_cursors);
        self.rc.set("view", "time_decimals", self.cfg.time_decimals);
        if let Some(d) = self.doc() {
            let vm = if d.core_view { "core" } else { "task" };
            self.rc.set("view", "view_mode", vm);
        }
        self.rc.set("view", "label_width", self.cfg.label_width.round() as i64);
        // `_collect_dock_metrics`: width,0,height,height,label width.
        let w = if self.report_expanded { self.panel_pre_expand_w } else { self.right_w }.round() as i64;
        let (h, lw) = (self.panel_h.round() as i64, self.rc.get_int("view", "label_width", 160));
        self.rc.set("window", "dock_metrics", format!("{w},0,{h},{h},{lw}"));
        self.rc.set("window", "dock_layout_version", DOCK_LAYOUT_VERSION);
        self.stats.save(&mut self.rc);
        self.remember_tabs();
        self.rc.flush();
    }

    /// The traces that the settings file lists as open.
    fn saved_tab_paths(&self) -> Vec<String> {
        serde_json::from_str(&self.rc.get("files", "open_tabs_json")).unwrap_or_default()
    }

    fn restore_session(&mut self) {
        if self.restored {
            return;
        }
        self.restored = true;
        let paths = self.saved_tab_paths();
        let at = self.rc.get_int("files", "active_tab_index", 0).max(0) as usize;
        let active = paths.get(at).cloned();
        for p in paths {
            let (fs, _) = btf_core::io::split_zip_member_path(&p);
            if std::path::Path::new(fs).is_file() {
                self.queue.push(p);
            }
        }
        self.restoring = self.queue.clone();
        self.restore_active = active.filter(|p| self.queue.contains(p)).or_else(|| self.queue.get(at.min(self.queue.len().max(1) - 1)).cloned());
    }

    // ------------------------------------------------------------ actions
    pub(crate) fn set_view_mode(&mut self, core: bool) {
        for t in &mut self.tabs {
            t.doc.core_view = core;
        }
        self.rc
            .set("view", "view_mode", if core { "core" } else { "task" });
    }

    /// `[view] horizontal`: the layout every timeline has.
    pub(crate) fn vertical(&self) -> bool {
        !self.rc.get_bool("view", "horizontal")
    }

    /// `_set_orientation`
    pub(crate) fn set_vertical(&mut self, vertical: bool) {
        for t in &mut self.tabs {
            t.doc.set_vertical(vertical);
        }
        self.rc.set_bool("view", "horizontal", !vertical);
    }

    pub(crate) fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.dark = !self.dark;
        self.mode = if self.dark { Mode::Dark } else { Mode::Light };
        self.rc.set("view", "theme", if self.dark { "dark" } else { "light" });
        self.rc.set_bool("view", "follow_system", false);
        self.apply_theme(ctx);
    }

    pub(crate) fn toggle_focus(&mut self) {
        self.focus_mode = !self.focus_mode;
        if self.focus_mode {
            self.status("Focus Mode — Shift+F or Esc to exit", 4000);
        }
    }

    fn zoom_to_cursors(&mut self) {
        let ok = self.doc_mut().map(|d| d.zoom_to_cursors()).unwrap_or(false);
        if !ok {
            self.status("Place at least 2 cursors to zoom to range", 3000);
        }
    }

    fn add_mark(&mut self, bookmark: bool) {
        let dec = self.cfg.time_decimals;
        if let Some(d) = self.doc_mut() {
            let ns = d.mark_anchor_ns();
            d.toggle_mark(ns, bookmark, dec);
        }
    }

    pub fn focus_find(&mut self) {
        self.show_find = true;
        self.panel_collapsed = false;
        self.right_tab = RightTab::Find;
        self.panels.find_focus = true;
    }

    /// Shows a tab of the right panel.
    pub(crate) fn focus_tab(&mut self, t: RightTab) {
        self.panel_collapsed = false;
        self.right_tab = t;
    }

    /// Tab / Shift+Tab on the timeline.
    pub(crate) fn cycle_task(&mut self, forward: bool) {
        let cfg = self.cfg.clone();
        let Some(d) = self.doc_mut() else { return };
        timeline::cycle_task(d, &cfg, forward);
    }

    /// Closes Shortcuts, About and Jump to Time.
    pub(crate) fn close_help_dialogs(&mut self) {
        if matches!(self.dialog, Dialog::Shortcuts | Dialog::About | Dialog::JumpToTime(_)) {
            self.dialog = Dialog::None;
        }
    }

    pub fn find_step(&mut self, forward: bool) {
        if let Some(d) = self.doc_mut() {
            panels::find_step(d, forward);
        }
    }

    fn right_panel_wanted(&self) -> bool {
        !self.focus_mode
            && (self.show_stats
                || self.show_marks
                || self.show_find
                || self.show_legend
                || (self.show_ai && self.ai_feature_enabled()))
    }

    fn tab_visible(&self, t: RightTab) -> bool {
        match t {
            RightTab::Stats => self.show_stats,
            RightTab::Marks => self.show_marks,
            RightTab::Find => self.show_find,
            RightTab::Legend => self.show_legend,
            RightTab::Ai => self.show_ai && self.ai_feature_enabled(),
        }
    }

    // ------------------------------------------------------------ shortcuts
    fn shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let cmd = Modifiers::COMMAND;
        let sc = |m: Modifiers, k: Key| {
            ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)))
        };
        // These work while typing, too, but for those a text field uses itself
        // (undo, redo, to the start and the end): it gets them, as in Qt.
        if sc(cmd, Key::O) {
            self.open_dialog();
        }
        if sc(cmd | Modifiers::SHIFT, Key::S) && self.has_trace() {
            self.save_svg();
        }
        if sc(cmd | Modifiers::SHIFT, Key::E) && self.has_trace() {
            self.open_export();
        }
        if sc(cmd, Key::W) && self.has_trace() {
            let a = self.active;
            self.close_tab(a);
        }
        if sc(cmd, Key::Q) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if !typing && (sc(cmd | Modifiers::SHIFT, Key::Z) || sc(cmd, Key::Y)) {
            if let Some(d) = self.doc_mut() {
                d.redo();
            }
        }
        if !typing && sc(cmd, Key::Z) {
            if let Some(d) = self.doc_mut() {
                d.undo();
            }
        }
        if sc(cmd, Key::Num0) {
            if let Some(d) = self.doc_mut() {
                d.zoom_fit();
            }
        }
        if sc(cmd, Key::Plus) || sc(cmd, Key::Equals) {
            if let Some(d) = self.doc_mut() {
                d.zoom_center(1.0 / 0.7);
            }
        }
        if sc(cmd, Key::Minus) {
            if let Some(d) = self.doc_mut() {
                d.zoom_center(1.0 / 1.43);
            }
        }
        if sc(cmd, Key::R) {
            self.zoom_to_cursors();
        }
        if sc(cmd | Modifiers::SHIFT, Key::B) {
            self.add_mark(false);
        }
        if sc(cmd, Key::B) {
            self.add_mark(true);
        }
        if sc(cmd, Key::F) {
            self.focus_find();
        }
        if sc(cmd, Key::G) {
            if self.has_trace() {
                self.dialog = Dialog::JumpToTime(String::new());
            }
        }
        if sc(cmd, Key::Comma) {
            self.open_settings();
        }
        if !typing && sc(cmd, Key::Home) {
            if let Some(d) = self.doc_mut() {
                let t = d.trace.time_min as f64;
                d.jump_to(t);
            }
        }
        if !typing && sc(cmd, Key::End) {
            if let Some(d) = self.doc_mut() {
                let t = d.trace.time_max as f64;
                d.jump_to(t);
            }
        }
        if sc(Modifiers::SHIFT, Key::F3) {
            self.find_step(false);
        }
        if sc(Modifiers::NONE, Key::F3) {
            self.find_step(true);
        }
        if sc(cmd, Key::K) {
            self.open_palette();
        }
        if sc(Modifiers::SHIFT, Key::F1) {
            self.open_stats_reference("");
        }
        if sc(Modifiers::NONE, Key::F1) {
            self.dialog = Dialog::Shortcuts;
        }
        if sc(cmd, Key::Tab) || sc(cmd | Modifiers::SHIFT, Key::Tab) {
            let shift = ctx.input(|i| i.modifiers.shift);
            if self.tabs.len() >= 2 {
                let n = self.tabs.len();
                self.switch_tab(if shift { (self.active + n - 1) % n } else { (self.active + 1) % n });
            }
        }
        if typing {
            return;
        }
        // single-key shortcuts (suppressed while a text field has focus)
        let sh = Modifiers::SHIFT;
        let none = Modifiers::NONE;
        if sc(sh, Key::F) {
            self.toggle_focus();
        }
        if sc(sh, Key::C) {
            if let Some(d) = self.doc_mut() {
                d.clear_cursors();
            }
        }
        if sc(sh, Key::B) {
            if let Some(d) = self.doc_mut() {
                if !d.bookmarks.is_empty() {
                    d.push_undo();
                    d.bookmarks.clear();
                }
            }
        }
        if sc(sh, Key::A) {
            if let Some(d) = self.doc_mut() {
                if !d.annotations.is_empty() {
                    d.push_undo();
                    d.annotations.clear();
                }
            }
        }
        // An open menu closes first, and needs the key for it.
        if self.focus_mode && !egui::Popup::is_any_open(ctx) && sc(none, Key::Escape) {
            self.focus_mode = false;
        }
        if sc(none, Key::Plus) || sc(none, Key::Equals) || sc(sh, Key::Plus) {
            if let Some(d) = self.doc_mut() {
                d.zoom_center(1.0 / 0.7);
            }
        }
        if sc(none, Key::Minus) || sc(sh, Key::Minus) {
            if let Some(d) = self.doc_mut() {
                d.zoom_center(1.0 / 1.43);
            }
        }
        if sc(none, Key::F) {
            if let Some(d) = self.doc_mut() {
                d.zoom_fit();
            }
        }
        if sc(none, Key::Num1) {
            self.set_view_mode(false);
        }
        if sc(none, Key::Num2) {
            self.set_view_mode(true);
        }
        if sc(none, Key::D) {
            self.toggle_theme(ctx);
        }
        if sc(none, Key::G) {
            self.cfg.show_grid = !self.cfg.show_grid;
        }
        if sc(none, Key::I) {
            self.cfg.show_sti = !self.cfg.show_sti;
        }
        if sc(none, Key::H) {
            self.set_vertical(false);
        }
        if sc(none, Key::V) {
            self.set_vertical(true);
        }
        if sc(none, Key::C) {
            let maxc = self.cfg.max_cursors;
            if let Some(d) = self.doc_mut() {
                let ns = d
                    .hover_ns
                    .unwrap_or_else(|| (d.t0 + d.time_px() as f64 * d.tpp / 2.0) as i64);
                d.toggle_cursor_at(ns, maxc);
            }
        }
        if sc(none, Key::B) {
            self.add_mark(true);
        }
        if sc(none, Key::A) {
            self.add_mark(false);
        }
        let shift = ctx.input(|i| i.modifiers.shift);
        if sc(cmd | Modifiers::SHIFT, Key::C) && self.has_trace() {
            self.copy_viewport_image();
        }
        if (sc(none, Key::S) || (!shift && sc(cmd, Key::S))) && self.has_trace() {
            self.open_snapshot_editor();
        }
        if sc(sh, Key::Questionmark) || sc(none, Key::Questionmark) {
            self.dialog = Dialog::Shortcuts;
        }
        // arrows: pan 20 % ; Shift+arrows along the time: jump to segment
        // boundary
        if let Some(d) = self.doc_mut() {
            let (dt, dy) = ((d.vp_w * 0.2).floor(), (d.vp_h * 0.2).floor());
            let time = [Key::ArrowLeft, Key::ArrowRight];
            let rows = [Key::ArrowUp, Key::ArrowDown];
            let ([back, on], [up, down]) = if d.vertical { (rows, time) } else { (time, rows) };
            for (key, forward) in [(back, false), (on, true)] {
                if sc(sh, key) {
                    panels::jump_boundary(d, forward);
                }
                if sc(none, key) {
                    d.pan_time_px(f64::from(if forward { dt } else { -dt }));
                }
            }
            if sc(none, up) {
                d.scroll_y = (d.scroll_y - dy).max(0.0);
            }
            if sc(none, down) {
                d.scroll_y += dy;
            }
        }
    }

    // ------------------------------------------------------------ menu bar
    fn menu_bar(&mut self, ui: &mut Ui) {
        let has = self.has_trace();
        let w = menu_w(ui);
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                ui.set_width(w);
                if ui.add(egui::Button::new("Open…").shortcut_text(sc_text(ui, Modifiers::COMMAND, Key::O))).clicked() {
                    self.open_dialog();
                    ui.close();
                }
                ui.menu_button("Open Recent", |ui| {
                    ui.set_width(w);
                    let list: Vec<Recent> = serde_json::from_str(&self.rc.get("files", "recent_json")).unwrap_or_default();
                    if list.is_empty() {
                        ui.add_enabled(false, egui::Button::new("No recent files"));
                    }
                    for r in list {
                        if ui.button(recent_label(&r)).on_hover_text(&r.path).clicked() {
                            self.open_file(r.path.clone());
                            ui.close();
                        }
                    }
                });
                ui.separator();
                for (label, s) in [("Snapshot Editor…", "Ctrl+S"), ("Save as SVG…", "Ctrl+Shift+S"), ("Copy Image to Clipboard", "Ctrl+Shift+C"), ("Export…", "Ctrl+Shift+E")] {
                    if ui.add_enabled(has, egui::Button::new(label).shortcut_text(s)).clicked() {
                        if label.starts_with("Snapshot") {
                            self.open_snapshot_editor();
                        } else if label.starts_with("Copy Image") {
                            self.copy_viewport_image();
                        } else if label.starts_with("Save as SVG") {
                            self.save_svg();
                        } else {
                            self.open_export();
                        }
                        ui.close();
                    }
                }
                if ui.add_enabled(has, egui::Button::new("Close Tab").shortcut_text(sc_text(ui, Modifiers::COMMAND, Key::W))).clicked() {
                    let a = self.active;
                    self.close_tab(a);
                    ui.close();
                }
                if ui.add_enabled(has, egui::Button::new("Close All Tabs")).clicked() {
                    self.close_all_tabs();
                    ui.close();
                }
                ui.separator();
                if ui.add(egui::Button::new("Exit").shortcut_text(sc_text(ui, Modifiers::COMMAND, Key::Q))).clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Edit", |ui| {
                ui.set_width(w);
                let (cu, cr) = self.doc().map(|d| (d.can_undo(), d.can_redo())).unwrap_or((false, false));
                if ui.add_enabled(cu, egui::Button::new("Undo").shortcut_text(sc_text(ui, Modifiers::COMMAND, Key::Z))).clicked() {
                    self.doc_mut().unwrap().undo();
                    ui.close();
                }
                if ui.add_enabled(cr, egui::Button::new("Redo").shortcut_text(sc_text(ui, Modifiers::COMMAND, Key::Y))).clicked() {
                    self.doc_mut().unwrap().redo();
                    ui.close();
                }
            });
            ui.menu_button("View", |ui| {
                ui.set_width(w);
                for (vertical, name, key) in [(false, "Horizontal layout", "H"), (true, "Vertical layout", "V")] {
                    if ui.add(egui::Button::selectable(self.vertical() == vertical, name).shortcut_text(key)).clicked() {
                        self.set_vertical(vertical);
                        ui.close();
                    }
                }
                ui.separator();
                if ui.add(egui::Button::new("Zoom In").shortcut_text("Ctrl++")).clicked() {
                    if let Some(d) = self.doc_mut() {
                        d.zoom_center(1.0 / 0.7);
                    }
                }
                let can_out = self.doc().map(|d| !d.at_fit()).unwrap_or(false);
                if ui.add_enabled(can_out, egui::Button::new("Zoom Out").shortcut_text("Ctrl+-")).clicked() {
                    if let Some(d) = self.doc_mut() {
                        d.zoom_center(1.0 / 1.43);
                    }
                }
                if ui.add(egui::Button::new("Fit Trace").shortcut_text("Ctrl+0")).clicked() {
                    if let Some(d) = self.doc_mut() {
                        d.zoom_fit();
                    }
                    ui.close();
                }
                ui.separator();
                let core = self.doc().map(|d| d.core_view).unwrap_or(self.rc.get("view", "view_mode") == "core");
                if ui.add(egui::Button::selectable(!core, "Task View").shortcut_text("1")).clicked() {
                    self.set_view_mode(false);
                    ui.close();
                }
                if ui.add(egui::Button::selectable(core, "Core View").shortcut_text("2")).clicked() {
                    self.set_view_mode(true);
                    ui.close();
                }
                ui.separator();
                let tl = if self.dark { "Switch to Light Theme" } else { "Switch to Dark Theme" };
                if ui.add(egui::Button::new(tl).shortcut_text("D")).clicked() {
                    self.toggle_theme(ui.ctx());
                    ui.close();
                }
                if ui.add(egui::Button::new("Toggle Grid lines").shortcut_text("G")).clicked() {
                    self.cfg.show_grid = !self.cfg.show_grid;
                }
                if ui.add(egui::Button::new("Toggle STI events").shortcut_text("I")).clicked() {
                    self.cfg.show_sti = !self.cfg.show_sti;
                }
                ui.separator();
                if ui
                    .add(egui::Button::selectable(self.focus_mode, "Focus Mode").shortcut_text("Shift+F"))
                    .on_hover_text("Hide the side panel, activity rail and trace tabs — timeline only (Shift+F or Esc to exit)")
                    .clicked()
                {
                    self.toggle_focus();
                    ui.close();
                }
                ui.separator();
                if ui.add_enabled(has, egui::Button::new("Investigation Notebook…")).clicked() {
                    self.open_investigation_notebook();
                    ui.close();
                }
                ui.separator();
                if ui.button("Theme Editor…").clicked() {
                    self.open_theme_editor();
                    ui.close();
                }
                if ui.add(egui::Button::new("Settings…").shortcut_text("Ctrl+,")).clicked() {
                    self.open_settings();
                    ui.close();
                }
                ui.separator();
                ui.checkbox(&mut self.show_legend, "Show Legend Panel");
                ui.checkbox(&mut self.show_marks, "Show Marks Panel");
                ui.checkbox(&mut self.show_find, "Show Find Panel");
                ui.checkbox(&mut self.show_ai, "Show AI Assistant");
            });
            ui.menu_button("Cursors", |ui| {
                ui.set_width(w);
                if ui.add(egui::Button::new("Place cursor at pointer").shortcut_text("C")).clicked() {
                    let maxc = self.cfg.max_cursors;
                    if let Some(d) = self.doc_mut() {
                        let ns = d.hover_ns.unwrap_or_else(|| (d.t0 + d.time_px() as f64 * d.tpp / 2.0) as i64);
                        d.toggle_cursor_at(ns, maxc);
                    }
                    ui.close();
                }
                if ui.add(egui::Button::new("Clear all cursors").shortcut_text("Shift+C")).clicked() {
                    if let Some(d) = self.doc_mut() {
                        d.clear_cursors();
                    }
                    ui.close();
                }
                ui.separator();
                // Longer than the entries: they get more lines, not a wider menu.
                for tip in ["Tip: Left-click on timeline to place cursor", "Right-click on timeline for context menu (Remove nearest cursor)"] {
                    ui.add_enabled(false, egui::Button::new(tip).wrap());
                }
            });
            ui.menu_button("Navigate", |ui| {
                ui.set_width(w);
                if ui.add(egui::Button::new("Add Bookmark").shortcut_text("Ctrl+B")).clicked() {
                    self.add_mark(true);
                    ui.close();
                }
                if ui.add(egui::Button::new("Add Annotation…").shortcut_text("Ctrl+Shift+B")).clicked() {
                    self.add_mark(false);
                    ui.close();
                }
                if ui.add(egui::Button::new("Clear all Bookmarks").shortcut_text("Shift+B")).clicked() {
                    if let Some(d) = self.doc_mut() {
                        if !d.bookmarks.is_empty() {
                            d.push_undo();
                            d.bookmarks.clear();
                        }
                    }
                    ui.close();
                }
                if ui.add(egui::Button::new("Clear all Annotations").shortcut_text("Shift+A")).clicked() {
                    if let Some(d) = self.doc_mut() {
                        if !d.annotations.is_empty() {
                            d.push_undo();
                            d.annotations.clear();
                        }
                    }
                    ui.close();
                }
                if ui.button("Clear all Measurements").clicked() {
                    if let Some(d) = self.doc_mut() {
                        d.clear_measurements();
                    }
                    ui.close();
                }
                ui.separator();
                let c2 = self.doc().map(|d| d.cursor_range().is_some()).unwrap_or(false);
                if ui.add_enabled(c2, egui::Button::new("Fit Cursors").shortcut_text("Ctrl+R")).clicked() {
                    self.zoom_to_cursors();
                    ui.close();
                }
                ui.separator();
                if ui.add(egui::Button::new("Jump to Start").shortcut_text("Ctrl+Home")).clicked() {
                    if let Some(d) = self.doc_mut() {
                        let t = d.trace.time_min as f64;
                        d.jump_to(t);
                    }
                    ui.close();
                }
                if ui.add(egui::Button::new("Jump to End").shortcut_text("Ctrl+End")).clicked() {
                    if let Some(d) = self.doc_mut() {
                        let t = d.trace.time_max as f64;
                        d.jump_to(t);
                    }
                    ui.close();
                }
                if ui.add(egui::Button::new("Jump to Time…").shortcut_text("Ctrl+G")).clicked() {
                    self.dialog = Dialog::JumpToTime(String::new());
                    ui.close();
                }
                ui.separator();
                if ui.add(egui::Button::new("Find").shortcut_text("Ctrl+F")).clicked() {
                    self.focus_find();
                    ui.close();
                }
                if ui.add(egui::Button::new("Find Next").shortcut_text("F3")).clicked() {
                    self.find_step(true);
                    ui.close();
                }
                if ui.add(egui::Button::new("Find Previous").shortcut_text("Shift+F3")).clicked() {
                    self.find_step(false);
                    ui.close();
                }
            });
            ui.menu_button("Help", |ui| {
                ui.set_width(w);
                if ui.add(egui::Button::new("Keyboard & Mouse Shortcuts…").shortcut_text("F1")).clicked() {
                    self.dialog = Dialog::Shortcuts;
                    ui.close();
                }
                if ui.add(egui::Button::new("Statistics Reference…").shortcut_text("Shift+F1")).clicked() {
                    self.open_stats_reference("");
                    ui.close();
                }
                ui.separator();
                if ui.button("Open Guided Demo…").clicked() {
                    self.open_guided_demo();
                    ui.close();
                }
                ui.separator();
                if ui.button("About").clicked() {
                    self.dialog = Dialog::About;
                    ui.close();
                }
            });
        });
    }

    // ------------------------------------------------------------ toolbar
    fn tool_btn(
        &self,
        ui: &mut Ui,
        name: &'static str,
        data: &'static str,
        text: Option<&str>,
        checked: bool,
        enabled: bool,
        tip: &str,
    ) -> bool {
        let (tk, px) = (self.tokens(), self.ui_font_px());
        let f = FontId::proportional(px);
        let h = control_h(px);
        let text_w = text.map_or(0.0, |t| crate::notebook_dialog::adv(ui, t, &f).ceil() + 14.0);
        let (slot, resp) = ui.allocate_exact_size(Vec2::new(h + text_w, ui.max_rect().height()), if enabled { Sense::click() } else { Sense::hover() });
        let rect = Rect::from_center_size(slot.center(), Vec2::new(slot.width(), h));
        if let Some(n) = crate::demo_host::toolbar_name(name) {
            crate::demo_host::mark(ui.ctx(), n, rect);
        }
        let bg = if enabled && resp.is_pointer_button_down_on() {
            Some(tk.pressed)
        } else if checked {
            Some(tk.selected)
        } else if enabled && resp.hovered() {
            Some(tk.hover)
        } else {
            None
        };
        if let Some(bg) = bg {
            ui.painter().rect_filled(rect, R_MD, bg);
        }
        if resp.has_focus() {
            crate::notebook_dialog::focus_ring(ui.painter(), &tk, rect, R_MD);
        }
        let icon = Rect::from_center_size(Pos2::new(rect.left() + h / 2.0, rect.center().y), Vec2::splat(icon_px(17.0, px)));
        let ink = if !enabled { tk.tb_disabled } else if checked { tk.accent_ui } else { tk.icon_tint };
        ic(name, data, ink, icon.width()).paint_at(ui, icon);
        if let Some(t) = text {
            let c = if !enabled { tk.tb_disabled } else if checked { tk.on_selected } else { tk.fg };
            crate::compare_dialog::qt_text(ui, ui.painter(), icon.right() + 6.0, rect, Align::Min, t, f, c);
        }
        let resp = resp.on_hover_text(tip);
        enabled && resp.clicked()
    }

    fn tb_sep(&self, ui: &mut Ui) {
        let (r, _) = ui.allocate_exact_size(Vec2::new(9.0, ui.max_rect().height()), Sense::hover());
        let line = Rect::from_center_size(r.center(), Vec2::new(1.0, 18.0));
        ui.painter().rect_filled(line, 0.0, self.tokens().sep);
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        let has = self.has_trace();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if self.tool_btn(ui, "open", icons::IC_OPEN, None, false, true, "Open BTF trace file  (Ctrl+O)") {
                self.open_dialog();
            }
            if self.tool_btn(ui, "svg", icons::IC_SAVE_SVG, None, false, has, "Save viewport as SVG  (Ctrl+Shift+S)") {
                self.save_svg();
            }
            if self.tool_btn(ui, "export", icons::IC_EXPORT_OUT, None, false, has, "Export… — workspace (.btfw), Perfetto JSON, or cursor-range BTF  (Ctrl+Shift+E)") {
                self.open_export();
            }
            self.tb_sep(ui);
            let vertical = self.vertical();
            if self.tool_btn(ui, "horiz", icons::IC_HORIZ, None, !vertical, true, "Horizontal layout — time runs left → right") {
                self.set_vertical(false);
            }
            if self.tool_btn(ui, "vert", icons::IC_VERT, None, vertical, true, "Vertical layout — time runs top → bottom") {
                self.set_vertical(true);
            }
            self.tb_sep(ui);
            if self.tool_btn(ui, "zin", icons::IC_ZIN, None, false, true, "Zoom in  (Ctrl++)") {
                if let Some(d) = self.doc_mut() {
                    d.zoom_center(1.0 / 0.7);
                }
            }
            let at_fit = self.doc().map(|d| d.at_fit()).unwrap_or(true);
            if self.tool_btn(ui, "zout", icons::IC_ZOUT, None, false, !at_fit, if at_fit { "Already fitted to window" } else { "Zoom out  (Ctrl+-)" }) {
                if let Some(d) = self.doc_mut() {
                    d.zoom_center(1.0 / 1.43);
                }
            }
            let one_tip = self
                .doc()
                .map(|d| format!("Zoom to {}", format_timescale_per_px(d.tpp_min, &d.trace.time_scale).replace("/px", "/pixel")))
                .unwrap_or_else(|| "Zoom to 1:1 scale".into());
            if self.tool_btn(ui, "1to1", icons::IC_1TO1, None, false, true, &one_tip) {
                if let Some(d) = self.doc_mut() {
                    d.zoom_1to1();
                }
            }
            if self.tool_btn(ui, "fit", icons::IC_FIT, None, false, true, "Fit Trace — zoom to show the entire trace  (Ctrl+0)") {
                if let Some(d) = self.doc_mut() {
                    d.zoom_fit();
                }
            }
            let c2 = self.doc().map(|d| d.cursor_range().is_some()).unwrap_or(false);
            if self.tool_btn(ui, "fitcur", icons::IC_EXPAND, None, false, c2, "Fit Cursors — zoom to the C1–Cn cursor Scope  (Ctrl+R)") {
                self.zoom_to_cursors();
            }
            self.zoom_combo(ui);
            self.tb_sep(ui);
            let core = self.doc().map(|d| d.core_view).unwrap_or(self.rc.get("view", "view_mode") == "core");
            if self.tool_btn(ui, "task", icons::IC_TASK, Some("Task"), !core, true, "Task View — one row per task, merges across cores") {
                self.set_view_mode(false);
            }
            if self.tool_btn(ui, "core", icons::IC_CORE, Some("Core"), core, true, "Core View — one expandable row per CPU core") {
                self.set_view_mode(true);
            }
            let all_exp = self.doc().map(|d| d.expanded_cores.len() == d.trace.core_names.len()).unwrap_or(true);
            if self.tool_btn(ui, "expall", icons::IC_EXPAND_ALL, None, all_exp, core, "Expand / collapse all cores  (only in Core View)") {
                if let Some(d) = self.doc_mut() {
                    if all_exp {
                        d.expanded_cores.clear();
                    } else {
                        d.expanded_cores = d.trace.core_names.iter().cloned().collect();
                    }
                }
            }
            if self.tool_btn(ui, "load", icons::IC_CPU_LOAD, Some("Load"), self.show_cpu_load, true, "Show / hide CPU load graph") {
                self.show_cpu_load = !self.show_cpu_load;
            }
            self.tb_sep(ui);
            if self.tool_btn(ui, "find", icons::IC_FIND, None, false, true, "Find task, annotation, or migration  (Ctrl+F)") {
                self.focus_find();
            }
            let filt = self.doc().map(|d| d.migrated_only || d.heatmap_filter.is_some()).unwrap_or(false);
            if filt && self.tool_btn(ui, "alltasks", icons::IC_HEATMAP, Some("All tasks"), true, true, "Clear Migration Filter and show all tasks") {
                if self.doc().is_some_and(|d| d.heatmap_filter.is_some()) {
                    self.clear_timeline_filter();
                }
                if let Some(d) = self.doc_mut() {
                    d.migrated_only = false;
                }
            }
            self.tb_sep(ui);
            let (tn, td, tt) = if self.dark { ("light", icons::IC_THEME_LIGHT, "Switch to light theme") } else { ("dark", icons::IC_THEME_DARK, "Switch to dark theme") };
            if self.tool_btn(ui, tn, td, None, false, true, tt) {
                self.toggle_theme(ui.ctx());
            }
            // right-aligned badges
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let tk = self.tokens();
                if let Some(fl) = self.doc().and_then(|d| d.filter_summary()) {
                    if pill(ui, &tk, "Filtered", tk.sem_warn).on_hover_text(format!("Filtered: {fl} — click to clear all filters")).clicked() {
                        if self.doc().is_some_and(|d| d.heatmap_filter.is_some()) {
                            self.clear_timeline_filter();
                        }
                        if let Some(d) = self.doc_mut() {
                            d.migrated_only = false;
                            d.core_filter.clear();
                        }
                    }
                }
                let c2 = self.doc().map(|d| d.cursor_range().is_some()).unwrap_or(false);
                if c2 && self.limit_to_cursors {
                    let r = pill(ui, &tk, "C1–Cn", tk.accent);
                    crate::demo_host::mark(ui.ctx(), "tb:limit", r.rect);
                    if r.on_hover_text("Limit to C1–Cn is On — Statistics use the cursor range. Click to turn off.").clicked() {
                        self.limit_to_cursors = false;
                    }
                }
            });
        });
    }

    fn zoom_combo(&mut self, ui: &mut Ui) {
        let (tk, px) = (self.tokens(), self.ui_font_px());
        let w = 72.0 + 2.0 * px;
        let (slot, _) = ui.allocate_exact_size(Vec2::new(w + 8.0, ui.max_rect().height()), Sense::hover());
        let slot = Rect::from_center_size(slot.center(), Vec2::new(w, control_h(px) - 2.0));
        let id = ui.scope_id().with("zoom_preset");
        let combo = |ui: &mut Ui, items: &[String], sel: usize| crate::notebook_dialog::qcombo_padded(ui, &tk, px, slot, items, sel, id, crate::notebook_dialog::Combo { tip: "Zoom preset — pick a fixed scale or Fit", ..Default::default() });
        let Some(d) = self.doc() else {
            combo(ui, &["Fit".into()], 0);
            return;
        };
        let presets: Vec<(String, Option<f64>)> = [1, 2, 5, 10, 25, 50, 75]
            .iter()
            .map(|p| (format!("{p}%"), d.tpp_fit * *p as f64 / 100.0))
            .filter(|(_, t)| *t >= d.tpp_min)
            .map(|(l, t)| (l, Some(t)))
            .chain(std::iter::once(("Fit".to_string(), None)))
            .collect();
        let near = |t: &Option<f64>| t.is_some_and(|t| ((t - d.tpp) / t).abs() <= 0.01);
        // Nothing is shown at a scale that is none of these.
        let sel = if d.at_fit() { presets.len() - 1 } else { presets.iter().position(|(_, t)| near(t)).unwrap_or(usize::MAX) };
        let names: Vec<String> = presets.iter().map(|p| p.0.clone()).collect();
        let chosen = combo(ui, &names, sel).map(|i| presets[i].1);
        if let Some(c) = chosen {
            if let Some(d) = self.doc_mut() {
                match c {
                    None => d.zoom_fit(),
                    Some(t) => {
                        let center = d.t0 + d.time_px() as f64 * d.tpp / 2.0;
                        d.fit_mode = false;
                        d.tpp = t.clamp(d.tpp_min, d.tpp_fit);
                        d.t0 = center - d.time_px() as f64 * d.tpp / 2.0;
                        d.clamp_view();
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ rails
    fn rail_button(
        &self,
        ui: &mut Ui,
        name: &'static str,
        glyph: &'static str,
        tip: &str,
        enabled: bool,
        checked: bool,
    ) -> bool {
        let tk = self.tokens();
        let (slot, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), if enabled { Sense::click() } else { Sense::hover() });
        let rect = Rect::from_center_size(slot.center(), Vec2::splat(36.0));
        if let Some(n) = crate::demo_host::rail_name(name) {
            crate::demo_host::mark(ui.ctx(), n, rect);
        }
        let hot = resp.hovered() && enabled;
        if checked || hot {
            ui.painter().rect_filled(rect, R_MD + 1.0, if checked { tk.selected } else { tk.hover });
        }
        if resp.has_focus() {
            crate::notebook_dialog::focus_ring(ui.painter(), &tk, rect, R_MD + 1.0);
        }
        let ink = if checked { tk.accent_ui } else if hot { tk.fg } else { tk.icon_tint };
        let side = icon_px(19.0, self.ui_font_px());
        rg(name, glyph, ink, side, if enabled { 1.0 } else { 0.38 }).paint_at(ui, Rect::from_center_size(rect.center(), Vec2::splat(side)));
        let resp = resp.on_hover_text(tip);
        if !enabled && resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::NotAllowed);
        }
        enabled && resp.clicked()
    }

    fn activity_rail(&mut self, ui: &mut Ui) {
        let has = self.has_trace();
        let multi = self.doc().map(|d| d.trace.is_multi_core()).unwrap_or(true);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(4.0);
            let insp = self.inspector.open;
            if (!has || multi)
                && self.rail_button(ui, "heatmap", icons::RG_HEATMAP, "Migration & Corridor Inspector", has, insp)
            {
                self.open_inspector("heatmap");
            }
            if self.rail_button(ui, "analysis", icons::RG_ANALYSIS, "Analysis findings", true, false) {
                self.open_analysis();
            }
            if self.rail_button(ui, "notebook", icons::RG_NOTEBOOK, "Investigation notebook", true, false) {
                self.open_investigation_notebook();
            }
            let two = self.tabs.len() >= 2;
            let tip = if two || !has {
                "Compare traces"
            } else {
                "Compare traces — open a second trace to enable"
            };
            if self.rail_button(ui, "compare", icons::RG_COMPARE, tip, two || !has, false) {
                self.open_trace_compare();
            }
            if self.rail_button(ui, "snapshot", icons::RG_SNAPSHOT, "Snapshot Editor", true, false) {
                self.open_snapshot_editor();
            }
            let rest = ui.available_height() - 2.0 * 42.0 - 4.0;
            ui.add_space(rest.max(0.0));
            if self.rail_button(ui, "help", icons::RG_HELP, "Help & keyboard shortcuts", true, false) {
                self.dialog = Dialog::Shortcuts;
            }
            if self.rail_button(ui, "settings", icons::RG_SETTINGS, "Settings", true, false) {
                self.open_settings();
            }
        });
    }

    fn icon_rail(&mut self, ui: &mut Ui) {
        let tabs = [
            (RightTab::Stats, "stats", icons::RG_STATS),
            (RightTab::Marks, "marks", icons::RG_MARKS),
            (RightTab::Find, "findr", icons::RG_FIND),
            (RightTab::Legend, "legend", icons::RG_LEGEND),
            (RightTab::Ai, "ai", icons::RG_AI),
        ];
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(4.0);
            for (t, n, g) in tabs {
                if !self.tab_visible(t) {
                    continue;
                }
                let checked = !self.panel_collapsed && self.right_tab == t;
                if self.rail_button(ui, n, g, t.title(), true, checked) {
                    self.panel_collapsed = false;
                    self.right_tab = t;
                    if t == RightTab::Find {
                        self.panels.find_focus = true;
                    }
                }
            }
            ui.add_space((ui.available_height() - 46.0).max(0.0));
            let (name, g, tip) = if self.panel_collapsed { ("expandp", icons::RG_EXPAND, "Expand panel") } else { ("collapsep", icons::RG_COLLAPSE, "Collapse panel") };
            if self.rail_button(ui, name, g, tip, true, false) {
                self.panel_collapsed = !self.panel_collapsed;
            }
        });
    }

    /// The button in the head of the side panel that gives a report most of
    /// the window. Where `room` is small its name is a single word.
    fn report_expand_button(&mut self, ui: &mut Ui, tk: &Tokens, room: f32) {
        let (label, tip) = if self.report_expanded {
            ("Restore layout", "Restore the previous panel width")
        } else if self.report_return_pending {
            ("Back to report", "Re-expand the report you were reading")
        } else {
            ("Expand report", "Give the report most of the workspace")
        };
        let px = self.ui_font_px();
        let short = label.split(' ').next().unwrap_or(label);
        let label = if crate::notebook_dialog::btn_w(ui, px, label) <= room { label } else { short };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(crate::notebook_dialog::btn_w(ui, px, label), control_h(px) - 2.0), Sense::hover());
        let resp = crate::notebook_dialog::qbtn_at(ui, tk, px, rect, label, true, ui.scope_id().with("report_expand"));
        if resp.on_hover_text(tip).clicked() {
            // `_toggle_report_expanded`.
            let on = !self.report_expanded;
            self.set_report_expanded(on, true);
        }
    }

    // ------------------------------------------------------------ status bar
    // ------------------------------------------------------------ central
    fn tab_bar(&mut self, ui: &mut Ui) {
        let (tk, px) = (self.tokens(), self.ui_font_px());
        let mut close: Option<usize> = None;
        let mut go = self.active;
        let row = ui.available_rect_before_wrap();
        let row = row.with_max_y(row.top() + tab_h(px));
        ui.painter().rect_filled(row, 0.0, tk.bar);
        ui.painter().rect_filled(row.with_min_y(row.bottom() - 1.0), 0.0, tk.sep);
        ui.allocate_ui_with_layout(row.size(), Layout::left_to_right(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.add_space(6.0);
            let f = FontId::proportional(px);
            // Many tabs share the row.
            let room = ((row.width() - 12.0) / self.tabs.len().max(1) as f32 - 2.0).max(70.0);
            for (i, t) in self.tabs.iter().enumerate() {
                let sel = i == self.active;
                let w = (crate::notebook_dialog::adv(ui, &t.doc.name, &f).ceil() + 48.0).min(room);
                let (slot, resp) = ui.allocate_exact_size(Vec2::new(w, row.height()), Sense::click());
                let rect = slot.with_min_y(slot.top() + 4.0);
                let top = CornerRadius { nw: R_MD as u8, ne: R_MD as u8, sw: 0, se: 0 };
                let p = ui.painter();
                if sel {
                    p.rect(rect.with_max_y(rect.bottom() + 1.0), top, tk.win_bg, Stroke::new(1.0, tk.sep), StrokeKind::Inside);
                    p.rect_filled(Rect::from_min_max(Pos2::new(rect.left() + 1.0, rect.bottom() - 1.0), Pos2::new(rect.right() - 1.0, rect.bottom() + 1.0)), 0.0, tk.win_bg);
                    p.rect_filled(Rect::from_min_size(rect.min + Vec2::new(R_MD, 0.0), Vec2::new(rect.width() - 2.0 * R_MD, 2.0)), 1.0, tk.accent);
                } else if resp.hovered() {
                    p.rect_filled(rect.with_max_y(rect.bottom() - 1.0), top, tk.hover);
                }
                let name = crate::compare_dialog::elide_f(ui, &t.doc.name, f.clone(), w - 46.0);
                crate::compare_dialog::qt_text(ui, p, rect.left() + 14.0, rect, Align::Min, &name, f.clone(), if sel { tk.fg } else { tk.fg_dim });
                let cr = tab_close(rect);
                let chov = crate::win::pointer(ui).is_some_and(|q| cr.contains(q));
                if chov {
                    p.rect_filled(cr, R_SM, if sel { tk.hover } else { tk.pressed });
                }
                if sel || resp.hovered() {
                    crate::win::cross(p, cr.center(), 3.6, if chov { tk.fg } else { tk.fg_dim });
                }
                let resp = resp.on_hover_text(if chov { "Close tab  (Ctrl+W)" } else { &t.doc.path });
                if resp.middle_clicked() || (resp.clicked() && chov) {
                    close = Some(i);
                } else if resp.clicked() {
                    go = i;
                }
            }
        });
        self.switch_tab(go);
        if let Some(i) = close {
            self.close_tab(i);
        }
    }

    /// What the window shows before a trace is open.
    fn welcome(&mut self, ui: &mut Ui) {
        use crate::notebook_dialog::{adv, btn_w, label_h, qbtn_at, qprimary_at, reg, semi, text_at};
        let (tk, px) = (self.tokens(), self.ui_font_px());
        let page = ui.available_rect_before_wrap();
        ui.allocate_rect(page, Sense::hover());
        let recent: Vec<Recent> = serde_json::from_str(&self.rc.get("files", "recent_json")).unwrap_or_default();
        let (btn, row) = (control_h(px) + 4.0, row_h(px) + 4.0);
        let shown = recent.len().min(6).min(((page.height() - 300.0) / row).max(0.0) as usize);
        let list_h = if shown > 0 { 28.0 + label_h(ui, px) + 8.0 + shown as f32 * row } else { 0.0 };
        let title_px = (px * 1.7).round();
        let h = 64.0 + 18.0 + label_h(ui, title_px) + 8.0 + label_h(ui, px) + 22.0 + btn + list_h;
        let w = 460.0_f32.min(page.width() - 32.0);
        let mut y = (page.top() + (page.height() - h) * 0.42).max(page.top() + 16.0).round();
        let left = (page.center().x - w / 2.0).round();
        let mut line = |h: f32, gap: f32| {
            let r = Rect::from_min_size(Pos2::new(left, y), Vec2::new(w, h));
            y += h + gap;
            r
        };
        let center = |ui: &Ui, r: Rect, s: &str, f: FontId, c: Color32| {
            crate::compare_dialog::qt_text(ui, ui.painter(), r.center().x, r, Align::Center, s, f, c);
        };
        let icon = line(64.0, 18.0);
        crate::help_dialogs::app_icon(ui, Rect::from_center_size(icon.center(), Vec2::splat(64.0)));
        let r = line(label_h(ui, title_px), 8.0);
        center(ui, r, "BTF Trace Viewer", semi(title_px), tk.fg);
        let r = line(label_h(ui, px), 22.0);
        center(ui, r, "Open a BTF trace to begin, or drop one here.", reg(px), tk.fg_dim);
        let r = line(btn, 28.0);
        let (open_w, demo_w) = ((adv(ui, "Open…", &semi(px)).ceil() + 34.0).max(110.0), btn_w(ui, px, "Load bundled demo") + 8.0);
        let first = Rect::from_min_size(Pos2::new((r.center().x - (open_w + demo_w + 10.0) / 2.0).round(), r.top()), Vec2::new(open_w, btn));
        let second = Rect::from_min_size(Pos2::new(first.right() + 10.0, r.top()), Vec2::new(demo_w, btn));
        let id = ui.scope_id();
        if qprimary_at(ui, &tk, px, first, "Open…", true, id.with("welcome_open")).on_hover_text("Open a BTF trace, demo pack, or workspace").clicked() {
            self.open_dialog();
        }
        if qbtn_at(ui, &tk, px, second, "Load bundled demo", true, id.with("welcome_demo")).on_hover_text("Load the bundled demo trace").clicked() {
            match bundled_demo() {
                Some(p) => self.open_file(p),
                None => self.open_guided_demo(),
            }
        }
        if shown == 0 {
            return;
        }
        let r = line(label_h(ui, px), 8.0);
        text_at(ui, r, "Recent", semi(px), tk.fg_dim);
        for (i, item) in recent.iter().take(shown).enumerate() {
            let r = line(row, 0.0);
            let resp = ui.interact(r, id.with(("welcome_recent", i)), Sense::click());
            let r = r.expand2(Vec2::new(10.0, 0.0));
            if resp.hovered() {
                ui.painter().rect_filled(r, R_MD, tk.hover);
            }
            ic("open", icons::IC_OPEN, tk.icon_tint, 16.0).paint_at(ui, Rect::from_center_size(Pos2::new(r.left() + 18.0, r.center().y), Vec2::splat(16.0)));
            let text = r.with_min_x(r.left() + 36.0).with_max_x(r.right() - 10.0);
            let label = crate::compare_dialog::elide_f(ui, &recent_label(item), reg(px), text.width());
            text_at(ui, text, &label, reg(px), tk.fg);
            if resp.on_hover_text(&item.path).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.open_file(item.path.clone());
            }
        }
    }

    fn skeleton(&self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        let p = ui.painter_at(rect);
        let tk = self.tokens();
        let (fill, track, seg) = (tk.c_row_even, with_alpha(tk.fg, 15), with_alpha(tk.accent, 46));
        p.rect_filled(rect, 0.0, fill);
        let (x0, y0, w, h) = (rect.left(), rect.top(), rect.width(), rect.height());
        p.rect_filled(
            Rect::from_min_size(Pos2::new(x0 + 76.0, y0 + 8.0), Vec2::new(w - 88.0, 14.0)),
            3.0,
            track,
        );
        let row_h = ((h - 26.0 - 12.0) / 9.0).max(14.0);
        let seg_h = 16f32.min(row_h - 6.0);
        for i in 0..9u64 {
            let y = y0 + 26.0 + i as f32 * row_h;
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(x0 + 12.0, y + seg_h / 2.0 - 6.0),
                    Vec2::new(52.0, 12.0),
                ),
                3.0,
                track,
            );
            p.rect_filled(
                Rect::from_min_size(Pos2::new(x0 + 76.0, y), Vec2::new(w - 88.0, seg_h)),
                3.0,
                track,
            );
            let mut s = i * 9973 + 7;
            let mut rnd = || {
                s = s
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((s >> 33) as f32) / (1u64 << 31) as f32
            };
            let mut x = x0 + 76.0 + rnd() * 30.0;
            while x < x0 + w - 12.0 {
                let sw = 20.0 + rnd() * 120.0;
                let e = (x + sw).min(x0 + w - 14.0);
                if e > x {
                    p.rect_filled(
                        Rect::from_min_max(Pos2::new(x, y + 2.0), Pos2::new(e, y + seg_h - 2.0)),
                        2.0,
                        seg,
                    );
                }
                x += sw + 12.0 + rnd() * 80.0;
            }
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if matches!(self.dialog, Dialog::Settings) {
            if crate::settings_dialog::show(self, ctx) {
                self.dialog = Dialog::None;
            }
            return;
        }
        if matches!(self.dialog, Dialog::Theme) {
            if crate::theme_editor::show(self, ctx) {
                self.dialog = if self.settings_ui.is_some() { Dialog::Settings } else { Dialog::None };
            }
            return;
        }
        let mut open = true;
        let mut close = false;
        match &mut self.dialog {
            Dialog::None => return,
            Dialog::Health => {
                let r = self.trace_health().clone();
                open = crate::health_dialog::show(ctx, &r, &self.tokens(), self.ui_font_px());
            }
            Dialog::About => open = crate::help_dialogs::about(ctx, &tokens(self.dark), self.ui_font_px()),
            Dialog::Shortcuts => match crate::help_dialogs::shortcuts(ctx, &tokens(self.dark), self.ui_font_px()) {
                crate::help_dialogs::Shortcuts::Open => {}
                crate::help_dialogs::Shortcuts::Closed => close = true,
                crate::help_dialogs::Shortcuts::Reference => {
                    close = true;
                    self.open_stats_reference("");
                }
            },
            Dialog::JumpToTime(text) => {
                let mut go: Option<String> = None;
                crate::win::dialog(ctx, egui::Id::unique("jump_dialog"), "Jump to Time", &mut open, 360.0, None, |ui| {
                        use crate::notebook_dialog::line_edit_at;
                        let px = crate::fonts::px(ui);
                        ui.label("Time (e.g. 1.5 ms, 1500 us, 1500000):");
                        let (field, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), control_h(px)), Sense::hover());
                        let tk = tokens(ui.visuals().dark_mode);
                        let r = line_edit_at(ui, &tk, field, text, ui.scope_id().with("time"), "", px);
                        r.request_focus();
                        if crate::win::buttons(ui, &[], "Go").is_some()
                            || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                        {
                            go = Some(text.clone());
                        }
                    });
                if let Some(s) = go {
                    let ok = self.doc_mut().and_then(|d| {
                        let ns = crate::panels::parse_time_input(&s, &d.trace.time_scale)?;
                        d.center_on(ns);
                        Some(())
                    });
                    if ok.is_some() {
                        close = true;
                    } else {
                        self.status("Could not parse time", 3000);
                    }
                }
            }
            Dialog::Settings | Dialog::Theme => unreachable!(),
            Dialog::Info(title, msg) => {
                let (t, m) = (title.clone(), msg.clone());
                crate::win::dialog(ctx, egui::Id::unique(("info_dialog", &t)), &t, &mut open, 420.0, None, |ui| {
                        crate::win::body(ui, |ui| {
                            ui.label(m);
                            ui.add_space(4.0);
                        });
                        if crate::win::buttons(ui, &[], "OK").is_some() {
                            close = true;
                        }
                    });
            }
        }
        if !open || close {
            self.dialog = Dialog::None;
        }
    }
}

/// The strip between two parts of a window that can be dragged: a thin line
/// with a short grip in the middle.
pub(crate) fn splitter(p: &egui::Painter, tk: &Tokens, r: Rect, hot: bool) {
    let across = r.width() > r.height();
    let line = Rect::from_center_size(r.center(), if across { Vec2::new(r.width(), 1.0) } else { Vec2::new(1.0, r.height()) });
    p.rect_filled(r, 0.0, tk.win_bg);
    p.rect_filled(line, 0.0, if hot { tk.accent } else { tk.sep });
    let grip = Rect::from_center_size(r.center(), if across { Vec2::new(36.0, 3.0) } else { Vec2::new(3.0, 36.0) });
    p.rect_filled(grip, 1.5, if hot { tk.accent } else { tk.sb_handle });
}

/// The width of every menu of the menu bar: what the longest entries need, so
/// that a menu with short ones is not narrower than the others.
fn menu_w(ui: &Ui) -> f32 {
    let f = egui::TextStyle::Button.resolve(ui.style());
    let entries = [("Copy Image to Clipboard", "Ctrl+Shift+C"), ("Keyboard & Mouse Shortcuts…", "F1")];
    let text = entries.iter().map(|(name, key)| crate::notebook_dialog::adv(ui, name, &f) + crate::notebook_dialog::adv(ui, key, &f)).fold(0.0, f32::max);
    let sp = ui.spacing();
    // The gap keeps the shortcut apart from the name.
    (text + 2.0 * sp.button_padding.x + 2.0 * f.size).ceil()
}

fn sc_text(ui: &Ui, m: Modifiers, k: Key) -> String {
    ui.ctx().format_shortcut(&KeyboardShortcut::new(m, k))
}

/// A round button in a wash of `c`.
fn pill(ui: &mut Ui, tk: &Tokens, text: &str, c: Color32) -> egui::Response {
    let px = crate::fonts::px(ui);
    let f = crate::fonts::semibold((px * 0.92).round());
    let h = control_h(px) - 6.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(crate::notebook_dialog::adv(ui, text, &f).ceil() + 22.0, h), Sense::click());
    let fill = if resp.hovered() { tk.wash_border(c) } else { tk.wash(c) };
    ui.painter().rect(r, h / 2.0, fill, Stroke::new(1.0, tk.wash_border(c)), StrokeKind::Inside);
    crate::compare_dialog::qt_text(ui, ui.painter(), r.center().x, r, Align::Center, text, f, readable_on(fill, c, 4.5));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn bundled_demo() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let mut cands = vec![];
    for anc in exe.ancestors().take(6) {
        cands.push(anc.join("web/example-2cores.btf.gz"));
        cands.push(anc.join("BTFViewer/web/example-2cores.btf.gz"));
        cands.push(anc.join("tracedata/example-8cores.btf.gz"));
    }
    cands.push(std::path::PathBuf::from(
        "../tracedata/example-8cores.btf.gz",
    ));
    cands
        .into_iter()
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().to_string())
}

/// `loading_state` stage mapping.
pub(crate) fn loading_stage(msg: &str) -> &'static str {
    let m = msg.to_lowercase();
    if m.contains("reading file") {
        "Reading trace…"
    } else if m.contains("preparing") || m.contains("statistics") {
        "Computing Statistics…"
    } else if m.contains("lod")
        || m.contains("building")
        || m.contains("culling")
        || m.contains("finalising")
    {
        "Building Timeline…"
    } else {
        "Parsing events…"
    }
}

pub fn trace_summary(d: &Doc, dec: usize) -> String {
    let t = &d.trace;
    let mut parts = vec![];
    if let Some(c) = t
        .meta
        .get("creator")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        parts.push(c.to_string());
    }
    parts.push(format!("{} tasks", t.tasks.len()));
    parts.push(format!(
        "{} segments",
        btf_core::io::fmt_thousands(t.segments.len() as i64)
    ));
    parts.push(format!(
        "{} STI events",
        btf_core::io::fmt_thousands(t.sti_events.len() as i64)
    ));
    parts.push(format!(
        "{} total",
        format_time((t.time_max - t.time_min) as f64, &t.time_scale, dec)
    ));
    parts.join(" · ")
}

pub(crate) fn scope_text(d: &Doc) -> String {
    let Some((lo, hi)) = d.cursor_range() else {
        return "Scope: Full Trace".into();
    };
    let ts = &d.trace.time_scale;
    let n = d.cursors.len();
    let mut durs: Vec<i64> = vec![];
    for segs in d.trace.core_segs.values() {
        let a = segs.partition_point(|s| s.start < lo);
        for s in &segs[a..] {
            if s.start > hi {
                break;
            }
            if s.end <= hi {
                durs.push(s.end - s.start);
            }
        }
    }
    let span = format_time((hi - lo) as f64, ts, 1);
    if durs.is_empty() {
        return format!("Scope C1-C{n}: {span}  (no segments)");
    }
    let mn = *durs.iter().min().unwrap();
    let mx = *durs.iter().max().unwrap();
    let avg = durs.iter().sum::<i64>() as f64 / durs.len() as f64;
    format!(
        "Scope C1-C{n}: {span}  min {}  max {}  avg {}",
        format_time(mn as f64, ts, 1),
        format_time(mx as f64, ts, 1),
        format_time(avg, ts, 1)
    )
}

impl eframe::App for BtfApp {
    /// `BTF_VIEWER_TEST_DRAG=x0,y0:x1,y1[;…]` with `BTF_VIEWER_SCREENSHOT`:
    /// drags the mouse (points), one drag every 6 frames from frame 8 on.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.demo_input(raw);
        self.tab_key(ctx, raw);
        // On a Mac egui zooms with ⌘ and the wheel only. Ctrl does it, too.
        // Only up and down zoom; egui would add a sideways movement to it.
        for e in &mut raw.events {
            if let egui::Event::MouseWheel { modifiers, delta, .. } = e {
                modifiers.command |= modifiers.ctrl;
                if modifiers.command {
                    delta.x = 0.0;
                }
            }
        }
        let Some(n) = self.shot.as_ref().map(|s| s.1) else { return };
        let Ok(v) = std::env::var("BTF_VIEWER_TEST_DRAG") else { return };
        let point = |s: &str| s.split_once(',').and_then(|(x, y)| Some(Pos2::new(x.parse().ok()?, y.parse().ok()?)));
        let drags: Vec<(Pos2, Pos2)> = v.split(';').filter_map(|d| d.split_once(':')).filter_map(|(a, b)| Some((point(a)?, point(b)?))).collect();
        if n < 8 {
            return;
        }
        // Not `n`: that also counts the passes egui repeats within a frame.
        let k = self.drag_step;
        self.drag_step += 1;
        let Some(&(a, b)) = drags.get(k / 6) else { return };
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        raw.events = match k % 6 {
            0 => vec![egui::Event::PointerMoved(a)],
            1 => vec![button(a, true)],
            2 => vec![egui::Event::PointerMoved(a + (b - a) * 0.5)],
            3 => vec![egui::Event::PointerMoved(b)],
            4 => vec![button(b, false)],
            _ => vec![egui::Event::PointerGone],
        };
    }

    fn ui(&mut self, root: &mut Ui, _frame: &mut eframe::Frame) {
        // `_sync_ai_menu` → Statistics / plot / compare `set_ai_enabled`.
        crate::ai_panel::set_ai_enabled(self.ai_feature_enabled());
        let ctx = root.ctx().clone();
        self.sync_report_expansion(ctx.content_rect().width());
        if !self.restored {
            self.restore_session();
        }
        self.pump_loading(&ctx);
        self.demo_frame(&ctx);
        crate::ai_panel::tick(self, &ctx);
        // Not for each step while an annotation is dragged.
        if !ctx.input(|i| i.pointer.any_down()) {
            if let Some(d) = self.doc_mut() {
                panels::sync_find(d);
            }
        }
        // drag & drop
        let dropped: Vec<String> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_string_lossy().to_string())
                .filter(|p| !p.is_empty())
                .collect()
        });
        for p in dropped {
            // A folder or an XML can stand for several files: the first one that opens.
            if let Some(p) = btf_core::demo::drop_candidate_paths(&p).into_iter().next() {
                self.open_file(p);
            } else {
                self.dialog = Dialog::Info("Open".into(), "Drop a .btf / .btf.gz file, a .btfw package (workspace or demo), a demo .xml next to its trace, or a folder that contains a BTF trace.".into());
            }
        }
        if self.hint {
            let left = Duration::from_millis(500).saturating_sub(self.startup.elapsed());
            if !left.is_zero() {
                ctx.request_repaint_after(left);
            } else {
                self.hint = false;
                if self.status_msg.is_none() {
                    self.status("Left-click: cursor  |  Ctrl+Wheel: zoom  |  Scroll: pan", 6000);
                }
            }
        }
        // What one part of the window changes, another that is drawn before it
        // shows in the next frame; some need one more to find their size.
        if ctx.input(|i| !i.raw.events.is_empty() || i.pointer.any_down()) || self.demo.running() {
            self.settle = 3;
        }
        if self.settle > 0 {
            self.settle -= 1;
            ctx.request_repaint();
        }
        crate::win::track_active(&ctx);
        if let Some((k, v)) = crate::win::track_places(&ctx) {
            self.rc.set("dialogs", &k, v);
        }
        if self.dialog == Dialog::None && self.snap.is_none() && self.export.dlg.is_none() && crate::win::main_active(&ctx) {
            self.shortcuts(&ctx);
        }
        let title = match self.doc() {
            Some(d) => format!("BTFViewer – {}", d.name),
            None => "BTFViewer".into(),
        };
        // Each command makes egui draw another frame.
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        crate::themes::note_system_theme(&ctx);
        crate::themes::settle_title_bar(&ctx);
        self.fit_first_window(&ctx);
        if self.mode == Mode::System && self.theme_editor.is_none() && crate::themes::desktop_is_dark(&ctx).is_some_and(|d| d != self.dark) {
            self.apply_theme(&ctx);
        }
        let tk = self.tokens();

        // The heights of the toolbar and the status bar.
        let bar_h = {
            let px = self.ui_font_px();
            (control_h(px) + 10.0, control_h(px))
        };
        egui::Panel::top("menubar")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(tk.bar)
                    .inner_margin(egui::Margin { left: 6, right: 6, top: 4, bottom: 0 }),
            )
            .show(root, |ui| self.menu_bar(ui));
        egui::Panel::top("toolbar")
            .frame(
                egui::Frame::new()
                    .fill(tk.bar)
                    .inner_margin(egui::Margin::symmetric(8, 0)),
            )
            .show_separator_line(false)
            .exact_size(bar_h.0)
            .show(root, |ui| {
                let line = ui.max_rect().expand2(Vec2::new(8.0, 0.0));
                ui.painter().with_clip_rect(line).rect_filled(line.with_min_y(line.bottom() - 1.0), 0.0, tk.sep);
                self.toolbar(ui)
            });
        egui::Panel::bottom("statusbar")
            .frame(
                egui::Frame::new()
                    .fill(tk.bar)
                    .inner_margin(egui::Margin { left: 4, right: 12, top: 0, bottom: 0 }),
            )
            .show_separator_line(false)
            .exact_size(bar_h.1)
            .show(root, |ui| {
                let line = ui.max_rect().expand2(Vec2::new(12.0, 0.0));
                ui.painter().with_clip_rect(line).rect_filled(line.with_max_y(line.top() + 1.0), 0.0, tk.sep);
                self.status_bar(ui)
            });
        if self.right_panel_wanted() {
            if !self.tab_visible(self.right_tab) {
                for t in [
                    RightTab::Stats,
                    RightTab::Marks,
                    RightTab::Find,
                    RightTab::Legend,
                    RightTab::Ai,
                ] {
                    if self.tab_visible(t) {
                        self.right_tab = t;
                        break;
                    }
                }
            }
            egui::Panel::right("icon_rail")
                .frame(egui::Frame::new().fill(tk.bar))
                .show_separator_line(false)
                .exact_size(ICON_RAIL_W)
                .resizable(false)
                .show(root, |ui| {
                    let r = ui.max_rect();
                    ui.painter().rect_filled(r.with_max_x(r.left() + 1.0), 0.0, tk.sep);
                    self.icon_rail(ui)
                });
            if !self.panel_collapsed {
                let max_w = if self.report_expanded { f32::INFINITY } else { RIGHT_DOCK_MAX_W };
                let mut panel = egui::Panel::right("right_panel")
                    .frame(egui::Frame::new().fill(tk.win_bg))
                    .default_size(self.right_w - ICON_RAIL_W)
                    .size_range(RIGHT_DOCK_MIN_W - ICON_RAIL_W..=max_w - ICON_RAIL_W)
                    .show_separator_line(false)
                    .resizable(true);
                if let Some(w) = self.force_right_w.take() {
                    panel = panel.exact_size(w - ICON_RAIL_W);
                }
                let resp = panel
                    .show(root, |ui| {
                        // Narrow content does not narrow the panel.
                        ui.set_min_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let px = self.ui_font_px();
                        let (head, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), control_h(px) + 14.0), Sense::hover());
                        ui.painter().rect_filled(head.with_min_y(head.bottom() - 1.0), 0.0, tk.sep);
                        let inner = head.shrink2(Vec2::new(14.0, 4.0));
                        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)));
                        let title = crate::fonts::semibold((px * 1.1).round());
                        if self.report_expand_allowed() {
                            let room = inner.width() - crate::notebook_dialog::adv(ui, self.right_tab.title(), &title) - 10.0;
                            self.report_expand_button(&mut row, &tk, room);
                        }
                        let left = (inner.width() - row.min_rect().width() - 6.0).max(1.0);
                        let name = crate::compare_dialog::elide_f(ui, self.right_tab.title(), title.clone(), left);
                        crate::notebook_dialog::text_at(ui, inner, &name, title, tk.fg);
                        let edge = head.with_max_y(ui.max_rect().bottom()).with_max_x(head.left() + 1.0);
                        ui.painter().rect_filled(edge, 0.0, tk.sep);
                        ui.reset_style();
                        panels::right_panel(ui, self);
                    });
                self.right_w = resp.response.rect.width() + ICON_RAIL_W;
                self.panel_h = resp.response.rect.height();
            }
        }
        self.demo_banner(root);
        self.context_strip(root);
        if !self.focus_mode {
            egui::Panel::left("activity_rail")
                .frame(egui::Frame::new().fill(tk.bar))
                .show_separator_line(false)
                .exact_size(ACTIVITY_RAIL_W)
                .resizable(false)
                .show(root, |ui| {
                    let r = ui.max_rect();
                    ui.painter().rect_filled(r.with_min_x(r.right() - 1.0), 0.0, tk.sep);
                    self.activity_rail(ui)
                });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(tk.win_bg))
            .show(root, |ui| {
                if self.tabs.is_empty() {
                    if self.loading.is_some() || !self.queue.is_empty() {
                        self.skeleton(ui);
                    } else {
                        self.welcome(ui);
                    }
                    return;
                }
                if !self.focus_mode {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    self.tab_bar(ui);
                    if self.tabs.is_empty() {
                        // The last one has just been closed there.
                        ui.ctx().request_repaint();
                        return;
                    }
                }
                self.refresh_incident_marks(ui.ctx());
                let avail = ui.available_rect_before_wrap();
                let mut cfg = self.cfg.clone();
                if self.export.svg_req.is_none() {
                    cfg.hair = 1.0 / ui.ctx().pixels_per_point();
                }
                cfg.overview_map &= self.export.svg_req.is_none() && self.snap_req.is_none();
                cfg.ai = self.ai_feature_enabled();
                cfg.ui_px = self.ui_font_px();
                let dark = self.dark;
                let show_cpu = self.show_cpu_load;
                let cpu_h_user = self.cpu_pane_h;
                let tab = &mut self.tabs[self.active];
                tab.doc.label_width = cfg.label_width;
                tab.doc.tpp_ns = cfg.tpp_ns;
                let cpu_rows = cpuload::rows(&tab.doc, dark, cfg.colorblind);
                let pref = cpuload::preferred_height(&tab.doc, &cpu_rows, cfg.cpu_row_h);
                let cpu_h = if show_cpu {
                    cpu_h_user
                        .unwrap_or(pref)
                        .clamp(40.0, (avail.height() - 100.0).max(40.0))
                } else {
                    0.0
                };
                let handle_h = if show_cpu { 7.0 } else { 0.0 };
                let tl_rect = Rect::from_min_max(
                    avail.min,
                    Pos2::new(avail.right(), if show_cpu { avail.bottom() - cpu_h - handle_h } else { avail.bottom() }),
                );
                cfg.vbar_to = (show_cpu && !tab.doc.vertical).then_some(avail.bottom() - VSCROLL_W);
                let shape0 = ui.ctx().graphics(|g| g.get(ui.layer_id()).map_or(0, |l| l.all_entries().len()));
                let actions = timeline::show(
                    ui,
                    &mut tab.doc,
                    &mut tab.ix,
                    &mut self.colors,
                    &tk,
                    &cfg,
                    tl_rect,
                );
                // Dragged: all tabs have the new width.
                self.cfg.label_width = tab.doc.label_width;
                self.tl_capture = Some(Rect::from_min_size(tl_rect.min, tab.doc.screen_size()));
                self.cpu_capture = None;
                let mut new_cpu_h = None;
                if show_cpu {
                    let hr = Rect::from_min_max(
                        Pos2::new(avail.left(), tl_rect.bottom()),
                        Pos2::new(avail.right() - doc_vscroll(), tl_rect.bottom() + handle_h),
                    );
                    let hresp = ui.interact(hr, ui.scope_id().with("cpu_handle"), Sense::drag());
                    splitter(ui.painter(), &tk, hr, hresp.hovered() || hresp.dragged());
                    if hresp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                    }
                    if hresp.dragged() {
                        new_cpu_h = Some((cpu_h - hresp.drag_delta().y).clamp(40.0, 480.0));
                    }
                    let cr = Rect::from_min_max(
                        Pos2::new(avail.left(), hr.bottom()),
                        Pos2::new(avail.right() - doc_vscroll(), avail.bottom()),
                    );
                    ui.painter().rect_filled(Rect::from_min_max(Pos2::new(avail.left(), cr.top()), cr.max), 0.0, tk.win_bg);
                    let plot_right = tl_rect.left() + tab.doc.screen_size().x;
                    cpuload::show(ui, &mut tab.doc, &tk, &cfg, cr, plot_right);
                    self.cpu_capture = Some(cr);
                } else {
                    tab.doc.load_rect = Rect::NOTHING;
                }
                if new_cpu_h.is_some() {
                    self.cpu_pane_h = new_cpu_h;
                }
                let tl = self.tl_capture.unwrap_or(tl_rect);
                self.svg_capture(ui, &tk, shape0, tl, self.cpu_capture, tl.right());
                for a in actions {
                    match a {
                        TlAction::TagMenu { channel, at } => self.open_tag_menu(&ctx, &channel, at),
                        TlAction::AddMark { ns, bookmark } => {
                            let dec = self.cfg.time_decimals;
                            if let Some(d) = self.doc_mut() {
                                d.add_mark(ns, bookmark, dec);
                            }
                            if bookmark {
                                self.focus_tab(RightTab::Marks);
                            }
                        }
                        TlAction::AskAi { seg, ns } => {
                            self.focus_ai_panel();
                            crate::ai_panel::ask_event(self, &seg, ns);
                        }
                        TlAction::ExplainRegion => self.on_stats_query_ai("explain_region", ""),
                        TlAction::AddRegion => self.add_region_to_investigation(),
                        TlAction::ClearAllMarks => {
                            if let Some(d) = self.doc_mut() {
                                d.push_undo();
                                d.cursors.clear();
                                d.bookmarks.clear();
                                d.annotations.clear();
                                d.measurements.clear();
                            }
                        }
                        TlAction::ClearBookmarks => {
                            if let Some(d) = self.doc_mut() {
                                d.push_undo();
                                d.bookmarks.clear();
                            }
                        }
                        TlAction::ClearAnnotations => {
                            if let Some(d) = self.doc_mut() {
                                d.push_undo();
                                d.annotations.clear();
                            }
                        }
                        TlAction::ClearMeasurements => {
                            if let Some(d) = self.doc_mut() {
                                d.clear_measurements();
                            }
                        }
                    }
                }
                let _ = StrokeKind::Inside;
            });
        self.plot_window(&ctx);
        self.inspector_window(&ctx);
        self.compare_window(&ctx);
        self.analysis_window(&ctx);
        self.notebook_window(&ctx);
        self.help_window(&ctx);
        self.palette_window(&ctx);
        self.tag_windows(&ctx);
        self.dialogs(&ctx);
        self.export_window(&ctx);
        self.snapshot_window(&ctx);
        self.demo_overlays(root);
        self.save_changed_marks(&ctx);
        self.screenshot_hook(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.stop_demo();
        // What a dialog only previews is not kept without its OK.
        if let Some(ctx) = self.egui_ctx.clone() {
            crate::theme_editor::cancel(self, &ctx);
            crate::settings_dialog::cancel(self, &ctx);
        }
        self.persist();
        staged_traces::leave_all(self.rc.path(), &self.saved_tab_paths());
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        if self.settings_ui.is_none() && self.theme_editor.is_none() {
            self.persist();
        }
    }
}

impl BtfApp {
    /// `_stats_range` scope for the active trace: `(trace, scope, n_cursors)`.
    pub fn stats_scope(
        &self,
    ) -> Option<(
        std::sync::Arc<btf_core::BtfTrace>,
        Option<(i64, i64)>,
        usize,
    )> {
        let d = self.doc()?;
        let scope = if self.limit_to_cursors {
            d.cursor_range()
        } else {
            None
        };
        Some((d.trace.clone(), scope, d.cursors.len()))
    }

    /// `_open_plot` from a Statistics click.
    pub fn open_plot(&mut self, kind: &str, key: &str) {
        let Some((trace, scope, n)) = self.stats_scope() else {
            return;
        };
        let cx = btf_core::stats::StatsCtx::new(&trace, scope, n);
        self.plot
            .open_req(&cx, btf_core::plot::PlotRequest::from_action(kind, key));
    }

    pub(crate) fn refresh_plot(&mut self) {
        if let Some((trace, scope, n)) = self.stats_scope() {
            self.plot.refresh(&btf_core::stats::StatsCtx::new(&trace, scope, n));
        }
    }

    fn plot_window(&mut self, ctx: &egui::Context) {
        let Some((trace, scope, n)) = self.stats_scope() else {
            self.plot.close();
            return;
        };
        if !self.plot.wanted(trace.uid()) {
            return;
        }
        let tk = self.tokens();
        let cb = self.cfg.colorblind;
        let cx = btf_core::stats::StatsCtx::new(&trace, scope, n);
        self.plot.refresh_if_scope_changed(&cx);
        let events = self.plot.show(ctx, Some(&cx), &tk, cb);
        for e in events {
            self.plot_event(ctx, e);
        }
    }

    /// Active trace's view as the inspector reads it.
    fn inspector_state(
        &self,
    ) -> Option<(
        std::sync::Arc<btf_core::BtfTrace>,
        Vec<i64>,
        Option<(i64, i64)>,
        bool,
        Option<(String, usize)>,
    )> {
        let d = self.doc()?;
        // `_visible_time_ns_range` (clamped, truncated) and `_at_fit_zoom`.
        let (a, b) = d.visible_range();
        let (tmin, tmax) = (d.trace.time_min, d.trace.time_max);
        let vp = Some(((a as i64).clamp(tmin, tmax), (b as i64).clamp(tmin, tmax)));
        let tl = d.heatmap_filter.as_ref().map(|(m, l)| (l.clone(), m.len()));
        Some((
            d.trace.clone(),
            d.cursors.clone(),
            vp,
            d.fit_mode || d.at_fit(),
            tl,
        ))
    }

    /// `_open_corridor_inspector(initial_mode)`.
    pub fn open_inspector(&mut self, mode: &str) {
        let Some((trace, cursors, viewport, fit, tl_filter)) = self.inspector_state() else {
            return;
        };
        if !trace.is_multi_core() {
            return;
        }
        if !(self.inspector.open && self.inspector.trace_id() == trace.uid()) {
            self.inspector_snap = self.doc().map(|d| (d.id, d.view_snapshot()));
        }
        let inp = crate::corridor::InspectorInput {
            trace: &trace,
            cursors,
            viewport,
            fit,
            tl_filter,
        };
        self.inspector.open_for(&inp, &self.rc, mode);
    }

    /// `_on_open_pair_heatmap` / `_on_open_pair_chord`.
    pub fn open_pair_inspector(&mut self, from: &str, to: &str, bounce: bool, chord: bool) {
        self.open_inspector(if chord { "chord" } else { "heatmap" });
        if !self.inspector.open {
            return;
        }
        let Some(trace) = self.doc().map(|d| d.trace.clone()) else {
            return;
        };
        if !self.inspector.focus_pair(&trace, from, to, bounce) {
            self.status(
                format!(
                    "No {} data for {from}→{to} in scope",
                    if chord { "chord" } else { "heatmap" }
                ),
                4000,
            );
        }
    }

    /// `_on_stats_filter_timeline`: Task view, only these tasks.
    pub fn filter_timeline_tasks(&mut self, mks: Vec<String>, label: &str) {
        if mks.is_empty() {
            return;
        }
        let label = if label.is_empty() {
            mks[0].clone()
        } else {
            label.to_string()
        };
        let Some(d) = self.doc_mut() else { return };
        d.core_view = false;
        d.set_heatmap_filter(mks.into_iter().collect(), &label);
    }

    /// `_clear_heatmap_task_filter`.
    pub fn clear_timeline_filter(&mut self) {
        let id = self.doc().map(|d| d.id);
        let snap = self.inspector_snap.take_if(|s| Some(s.0) == id).map(|s| s.1);
        // The inspector was opened on another trace: this one did not move.
        let other = self.inspector_snap.is_some();
        let had = self.doc().is_some_and(|d| d.heatmap_filter.is_some());
        let restored = snap.is_some();
        if let Some(d) = self.doc_mut() {
            if other {
                d.drop_heatmap_filter();
            } else {
                d.clear_heatmap_filter(snap.as_ref());
            }
        }
        if had || restored {
            self.status("Showing all tasks", 3000);
        }
    }

    /// Tab belongs to the timeline while no text field has the focus and no
    /// dialog is in front (`focusNextPrevChild`), else egui moves the focus.
    fn tab_key(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let free = self.has_trace() && self.dialog == Dialog::None && self.snap.is_none() && self.export.dlg.is_none();
        if !free || !crate::win::main_active(ctx) || ctx.memory(|m| m.focused()).is_some() {
            return;
        }
        let mut go = vec![];
        raw.events.retain(|e| match e {
            egui::Event::Key { key: Key::Tab, pressed, modifiers: m, .. } if !m.command && !m.ctrl && !m.alt => {
                if *pressed {
                    go.push(!m.shift);
                }
                false
            }
            _ => true,
        });
        for forward in go {
            self.cycle_task(forward);
        }
    }

    /// `_focus_statistics_panel(force=True)`.
    pub(crate) fn focus_stats(&mut self) {
        self.show_stats = true;
        self.panel_collapsed = false;
        self.right_tab = RightTab::Stats;
    }

    /// `_open_trace_compare`.
    pub(crate) fn open_trace_compare(&mut self) {
        if self.tabs.len() < 2 {
            self.dialog = Dialog::Info(
                "Trace Compare".into(),
                "Open at least two trace tabs to compare traces.".into(),
            );
            return;
        }
        self.compare.open_with(None, None, self.tabs.len());
    }

    fn compare_window(&mut self, ctx: &egui::Context) {
        if !self.compare.open {
            return;
        }
        let tabs: Vec<crate::compare_dialog::CompareTab> = self
            .tabs
            .iter()
            .map(|t| {
                let d = &t.doc;
                let range = (d.cursors.len() >= 2).then(|| {
                    let lo = *d.cursors.iter().min().unwrap();
                    let hi = *d.cursors.iter().max().unwrap();
                    (lo, hi)
                });
                let name = std::path::Path::new(&d.path)
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| d.name.clone());
                crate::compare_dialog::CompareTab {
                    name,
                    trace: d.trace.clone(),
                    range,
                }
            })
            .collect();
        let tk = self.tokens();
        let events = self.compare.show(ctx, &tabs, &self.thresholds.task_deadlines_ns, &tk);
        for e in events {
            self.compare_event(e);
        }
    }

    fn compare_event(&mut self, e: crate::compare_dialog::CompareEvent) {
        use crate::compare_dialog::CompareEvent as E;
        match e {
            E::Compared { a, b, range_a, range_b } => crate::ai_panel::remember_compare(self, (a, range_a), (b, range_b)),
            E::Investigate {
                tab,
                section_id,
                task,
                section_label,
                tab_name,
            } => {
                // `_investigate_compare_side`: switch tab, open the Statistics
                // section, lock-highlight the task.
                if tab >= self.tabs.len() {
                    return;
                }
                self.switch_tab(tab);
                let sid = if section_id.trim().is_empty() {
                    "response".to_string()
                } else {
                    section_id.trim().to_string()
                };
                self.focus_stats();
                self.stats.scroll_to_section(&sid);
                let task = task.trim().to_string();
                if !task.is_empty() {
                    if let Some(d) = self.doc_mut() {
                        let want = task.to_lowercase();
                        let mk = d
                            .trace
                            .tasks
                            .iter()
                            .find(|mk| {
                                let raw = d.trace.task_repr.get(*mk).map(|s| s.as_str()).unwrap_or(mk);
                                btf_core::names::task_display_name(raw) == task
                            })
                            .or_else(|| {
                                d.trace.tasks.iter().find(|mk| {
                                    let raw = d.trace.task_repr.get(*mk).map(|s| s.as_str()).unwrap_or(mk);
                                    btf_core::names::task_display_name(raw).to_lowercase() == want
                                })
                            })
                            .cloned();
                        if let Some(mk) = mk {
                            d.locked_task = Some(mk.clone());
                            d.reveal = Some(crate::doc::Reveal::Task { mk, core: None });
                        }
                    }
                }
                let label = if section_label.trim().is_empty() { sid.clone() } else { section_label.trim().to_string() };
                let name = if tab_name.trim().is_empty() { "trace".to_string() } else { tab_name.trim().to_string() };
                self.status(format!("Opened {label} on {name}"), 4000);
            }
            E::AskAi { a, b, section } => self.query_compare_with_ai(a, b, &section),
            E::ValidateAi { a, b } => self.validate_compare_with_ai(a, b),
            E::ExportHtml { html, default_name } => {
                let path = std::env::var("BTF_VIEWER_TEST_COMPARE_EXPORT")
                    .ok()
                    .map(std::path::PathBuf::from)
                    .or_else(|| {
                        let dialog = rfd::FileDialog::new()
                            .set_title("Export Trace Compare HTML")
                            .set_file_name(&default_name)
                            .add_filter("HTML files", &["html"])
                            .add_filter("All files", &["*"]);
                        crate::outside::save_file(dialog)
                    });
                let Some(path) = path else {
                    return;
                };
                match std::fs::write(&path, html) {
                    Ok(()) => self.status(format!("Exported trace compare: {}", path.display()), 4000),
                    Err(err) => {
                        self.dialog = Dialog::Info(
                            "Export Error".into(),
                            format!("Could not export HTML:\n{err}"),
                        )
                    }
                }
            }
            // `_save_as_baseline`, `_score_vs_baseline`
            E::Baseline { a, save } => {
                let Some(trace) = self.tabs.get(a).map(|t| t.doc.trace.clone()) else { return };
                let findings = crate::ai_panel::ai_context(self).findings;
                let text = if save {
                    btf_core::ai::investigation::add_to_baseline(&trace, &findings, &mut crate::ai_panel::RcAi(&mut self.rc));
                    self.rc.flush();
                    "Saved Trace A metrics as the regression baseline.".to_string()
                } else {
                    let profile = self.rc.get("ai", "baseline_profile");
                    btf_core::ai::investigation::baseline_score_message(&trace, &findings, &profile).unwrap_or_else(|e| e)
                };
                self.show_info(if save { "Baseline" } else { "Baseline score" }, text);
            }
            E::Info(title, text) => self.dialog = Dialog::Info(title, text),
        }
    }

    fn inspector_window(&mut self, ctx: &egui::Context) {
        if !self.inspector.open {
            return;
        }
        let Some((trace, cursors, viewport, fit, tl_filter)) = self.inspector_state() else {
            self.inspector.close();
            return;
        };
        // Another trace tab (or a closed one) closes the inspector.
        if trace.uid() != self.inspector.trace_id() {
            self.inspector.close();
            return;
        }
        let tk = self.tokens();
        let inp = crate::corridor::InspectorInput {
            trace: &trace,
            cursors,
            viewport,
            fit,
            tl_filter,
        };
        let events = self.inspector.show(ctx, &inp, &tk, self.cfg.colorblind);
        self.inspector.save_layout(&mut self.rc);
        for e in events {
            self.inspector_event(e);
        }
    }

    /// `_on_corridor_jump` / `_on_heatmap_drill` / `on_clear` / Inspect task.
    fn inspector_event(&mut self, e: crate::corridor::InspectorEvent) {
        use crate::corridor::InspectorEvent as E;
        let ts = self
            .doc()
            .map(|d| d.trace.time_scale.clone())
            .unwrap_or_default();
        let ft = |ns: i64| btf_core::timefmt::format_time(ns as f64, &ts, 3);
        // Cursors C1–C2 on the bin, zoom there and centre (inside
        // `begin_programmatic_viewport`: the inspector keeps its scope).
        let place = |d: &mut Doc, lo: i64, hi: i64| {
            d.fit_mode = false;
            d.set_range_cursors(lo, hi);
            d.zoom_to_range(lo as f64, hi as f64);
            d.center_on(((lo + hi) / 2) as f64);
        };
        match e {
            E::Jump { lo, hi, lock_mk } => {
                let Some(d) = self.doc_mut() else { return };
                place(d, lo, hi);
                if let Some(mk) = &lock_mk {
                    d.locked_task = Some(mk.clone());
                }
                self.show_cpu_load = true;
                self.limit_to_cursors = true;
                self.focus_stats();
                self.stats.scroll_to_section("core_pairs");
                self.status(format!("Jumped to hotspot {}–{}", ft(lo), ft(hi)), 5000);
            }
            E::Spotlight {
                label,
                lo,
                hi,
                mks,
                primary,
            } => {
                let n = mks.len();
                let lock = primary.or_else(|| (n == 1).then(|| mks[0].clone()));
                let Some(d) = self.doc_mut() else { return };
                d.core_view = false;
                d.set_heatmap_filter(mks.into_iter().collect(), &label);
                place(d, lo, hi);
                d.locked_task = lock;
                self.show_cpu_load = true;
                self.status(format!("Spotlight {label}: showing {n} task(s) · {}–{}. Toolbar All tasks or Legend Clear to show all.", ft(lo), ft(hi)), 8000);
            }
            E::ClearTimelineFilter => self.clear_timeline_filter(),
            E::AskAi(action) => {
                let Some(t) = self.doc().map(|d| d.trace.clone()) else { return };
                let extra = self.inspector.ai_query_extra(&t, &action);
                if action == "compare" && self.tabs.len() >= 2 {
                    self.query_compare_with_ai(0, 1, "");
                } else {
                    self.query_corridor_with_ai(&extra);
                }
            }
            E::InspectTask(mk) => {
                // `_ai_highlight_task`: lock + reveal the task row.
                if let Some(d) = self.doc_mut() {
                    d.locked_task = Some(mk.clone());
                    d.reveal = Some(crate::doc::Reveal::Task { mk, core: None });
                }
            }
            E::OpenLoadBalance => {
                self.focus_stats();
                self.stats.scroll_to_section("cores");
            }
        }
        if let Some((_, _, vp, fit, _)) = self.inspector_state() {
            self.inspector.absorb_viewport(vp, fit);
        }
    }

    /// `_on_stats_plot_point_clicked` and the dialog's buttons.
    fn plot_event(&mut self, ctx: &egui::Context, e: crate::plot_dialog::PlotEvent) {
        use crate::plot_dialog::PlotEvent;
        match e {
            PlotEvent::Point {
                payload,
                mark_ns,
                note,
                ends,
            } => {
                if let Some(d) = self.doc_mut() {
                    plot_jump(d, &payload, mark_ns);
                    match ends {
                        Some((a, b)) if b > a => {
                            let (n0, n1) = btf_core::plot::endpoint_notes(&note);
                            d.ensure_annotation(a, &n0);
                            d.ensure_annotation(b, &n1);
                        }
                        _ => d.ensure_annotation(mark_ns, &note),
                    }
                }
            }
            PlotEvent::Inspector { from, to, chord } => {
                // `_pair_bounce_prefer` uses the Statistics scope.
                let bounce = self
                    .stats_scope()
                    .map(|(t, scope, _)| {
                        crate::corridor::pair_bounce_prefer(
                            &t,
                            &from,
                            &to,
                            scope.map(|s| s.0),
                            scope.map(|s| s.1),
                        )
                    })
                    .unwrap_or(false);
                self.open_pair_inspector(&from, &to, bounce, chord);
            }
            PlotEvent::TagMenu { channel, at } => self.open_tag_menu(ctx, &channel, at),
            PlotEvent::QueryAi { extra } => self.on_stats_query_ai("investigate", &extra),
            PlotEvent::ExportSvg { svg, title, path } => {
                let name = format!("{}.svg", title.replace(' ', "_"));
                let path = path.or_else(|| {
                    let dialog = rfd::FileDialog::new().set_title("Export SVG").set_file_name(&name).add_filter("SVG files", &["svg"]);
                    crate::outside::save_file(dialog)
                });
                if let Some(p) = path {
                    if let Err(err) = std::fs::write(&p, svg) {
                        self.dialog = Dialog::Info("SVG Export Error".into(), err.to_string());
                    }
                }
            }
            PlotEvent::ExportPng { rect, title, path } => {
                // `_export_png`: the grab opens in the Snapshot Editor (a test
                // hook path saves it directly instead).
                let _ = title;
                let Some(path) = path else {
                    self.snap_req = Some((0, vec![rect]));
                    self.snap_copy = false;
                    return;
                };
                let ppp = ctx.pixels_per_point();
                ctx.request_screenshot(move |img| {
                    let [w, h] = img.resolution();
                    let x0 = ((rect.left() * ppp).round().max(0.0) as usize).min(w);
                    let y0 = ((rect.top() * ppp).round().max(0.0) as usize).min(h);
                    let x1 = ((rect.right() * ppp).round() as usize).clamp(x0, w);
                    let y1 = ((rect.bottom() * ppp).round() as usize).clamp(y0, h);
                    if let Some(mut pm) =
                        resvg::tiny_skia::Pixmap::new((x1 - x0) as u32, (y1 - y0) as u32)
                    {
                        let px = img.pixels();
                        for (i, dst) in pm.pixels_mut().iter_mut().enumerate() {
                            let (x, y) = (x0 + i % (x1 - x0), y0 + i / (x1 - x0));
                            let c = px[y * w + x];
                            *dst = resvg::tiny_skia::PremultipliedColorU8::from_rgba(
                                c.r(),
                                c.g(),
                                c.b(),
                                255,
                            )
                            .unwrap();
                        }
                        let _ = pm.save_png(&path);
                    }
                });
            }
        }
    }

    fn test_snapshot(&mut self, ctx: &egui::Context, path: &str) {
        if path == "grab" {
            self.open_snapshot_editor();
            return;
        }
        let img = match std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| btf_core::snapshot::render::decode_png(&b)) {
            Ok(i) => i,
            Err(e) => {
                eprintln!("BTF_VIEWER_TEST_SNAPSHOT: {e}");
                return;
            }
        };
        let mut se = crate::snapshot_editor::SnapshotEditor::new(img, 1.0, ctx.content_rect().size());
        let var = |k: &str| std::env::var(format!("BTF_VIEWER_TEST_SNAPSHOT_{k}")).ok();
        if let Some(f) = var("FIT").and_then(|v| v.parse().ok()) {
            se.ed.set_fit_scale(f);
        }
        if let Some((w, h)) = var("SIZE").and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))) {
            se.test_size = Some(Vec2::new(w, h));
        }
        if let Some(ops) = var("OPS").and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) {
            let mut run = btf_core::snapshot::ops::Run::default();
            for op in ops.as_array().map(Vec::as_slice).unwrap_or(&[]) {
                btf_core::snapshot::ops::run_op(&mut se.ed, &mut run, op);
            }
            se.shortcuts_open = run.shortcuts;
        }
        if var("SHORTCUTS").is_some() {
            se.shortcuts_open = true;
        }
        if let Some(m) = var("TOAST") {
            se.show_toast(ctx, &m);
        }
        self.snap = Some(se);
    }

    /// `_open_snapshot_editor`: grab the timeline viewport (plus the CPU-load
    /// pane when shown) and open it in the Snapshot Editor.
    fn open_snapshot_editor(&mut self) {
        self.request_grab(false);
    }

    /// `_on_copy_image`: the same grab, straight to the clipboard.
    fn copy_viewport_image(&mut self) {
        self.request_grab(true);
    }

    fn request_grab(&mut self, copy: bool) {
        if !self.has_trace() || self.snap.is_some() || self.snap_req.is_some() {
            return;
        }
        let Some(tl) = self.tl_capture else {
            return;
        };
        let mut rects = vec![tl];
        if self.show_cpu_load {
            rects.extend(self.cpu_capture);
        }
        // Wait a frame so a menu that was open is not in the grab.
        self.snap_req = Some((1, rects));
        self.snap_copy = copy;
    }

    fn snapshot_window(&mut self, ctx: &egui::Context) {
        let grab = self.snap_slot.lock().ok().and_then(|mut g| g.take());
        if let Some((img, dpr)) = grab {
            if std::mem::take(&mut self.snap_copy) {
                ctx.copy_image(egui::ColorImage::from_rgba_unmultiplied([img.w as usize, img.h as usize], &img.px));
                self.status("Copied to clipboard!", 4000);
            } else {
                self.snap = Some(crate::snapshot_editor::SnapshotEditor::new(img, dpr, ctx.content_rect().size()));
            }
        }
        if let Some(mut se) = self.snap.take() {
            let tk = self.tokens();
            let inp = crate::snapshot_editor::SnapInput { tk: &tk, base: self.ui_font_px() };
            se.show(ctx, &inp);
            if se.open {
                self.snap = Some(se);
            }
        }
        if let Some((n, rects)) = self.snap_req.take() {
            if n > 0 {
                self.snap_req = Some((n - 1, rects));
                ctx.request_repaint();
            } else {
                grab_rects(ctx, rects, self.snap_slot.clone());
            }
        }
    }

    fn screenshot_hook(&mut self, ctx: &egui::Context) {
        let ready = self.loading.is_none() && self.queue.is_empty();
        let Some((_, _, done)) = &self.shot else {
            return;
        };
        if done.load(std::sync::atomic::Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        ctx.request_repaint();
        if !ready {
            return;
        }
        // `BTF_VIEWER_TEST_SIZE=WxH`: a fixed window, whatever eframe restored.
        if let Some((w, h)) = std::env::var("BTF_VIEWER_TEST_SIZE").ok().and_then(|s| {
            let (a, b) = s.split_once('x')?;
            Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?))
        }) {
            let now = ctx.content_rect().size();
            if self.shot.as_ref().is_some_and(|s| s.1 == 0) && ((now.x - w).abs() > 1.0 || (now.y - h).abs() > 1.0) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
                return;
            }
        }
        let n = {
            let f = &mut self.shot.as_mut().unwrap().1;
            *f += 1;
            *f
        };
        self.export_test_hooks(n);
        if n == 2 {
            if let Ok(v) = std::env::var("BTF_VIEWER_TEST_CURSORS") {
                let maxc = self.cfg.max_cursors;
                if let Some(d) = self.tabs.get_mut(self.active).map(|t| &mut t.doc) {
                    for f in v.split(',').filter_map(|x| x.trim().parse::<f64>().ok()) {
                        let ns = d.trace.time_min
                            + ((d.trace.time_max - d.trace.time_min) as f64 * f) as i64;
                        d.add_cursor(ns, maxc);
                    }
                }
            }
            match std::env::var("BTF_VIEWER_TEST_TAB").as_deref() {
                Ok("marks") => self.right_tab = RightTab::Marks,
                Ok("find") => self.right_tab = RightTab::Find,
                Ok("legend") => self.right_tab = RightTab::Legend,
                Ok("ai") => self.right_tab = RightTab::Ai,
                _ => {}
            }
            // BTF_VIEWER_TEST_SNAPSHOT=img.png [+ _FIT / _SIZE / _OPS / _TOAST /
            // _SHORTCUTS] — open the Snapshot Editor on an image and replay ops
            // (tools/snapshot_render.py renders the same state in Python).
            if let Ok(v) = std::env::var("BTF_VIEWER_TEST_SNAPSHOT") {
                self.test_snapshot(ctx, &v);
            }
            // BTF_VIEWER_TEST_SETTINGS=AI[:preset] — open Settings on a page.
            if let Ok(v) = std::env::var("BTF_VIEWER_TEST_SETTINGS") {
                let (page, preset) = v.split_once(':').unwrap_or((v.as_str(), ""));
                self.open_settings_at(page);
                if !preset.is_empty() {
                    if let Some(st) = self.settings_ui.as_mut() {
                        st.ai.select_preset(preset);
                    }
                }
            }
            // BTF_VIEWER_TEST_DIALOG=about|shortcuts|jump|info — a plain dialog;
            // knowledge — the AI panel's "Save to knowledge".
            match std::env::var("BTF_VIEWER_TEST_DIALOG").as_deref() {
                Ok("about") => self.dialog = Dialog::About,
                Ok("health") => self.dialog = Dialog::Health,
                Ok("palette") => self.open_palette(),
                Ok("analysis") => {
                    self.open_analysis();
                    let h = &mut self.analysis;
                    if let (Some(d), Ok(s)) = (&mut h.dlg, std::env::var("BTF_VIEWER_TEST_ANALYSIS")) {
                        d.test_script(&s, &mut h.triage);
                    }
                }
                Ok("knowledge") => {
                    self.right_tab = RightTab::Ai;
                    self.ai.test_ask_knowledge();
                }
                Ok("shortcuts") => self.dialog = Dialog::Shortcuts,
                Ok(v) if v.starts_with("reference") => {
                    // reference[:section[:search]]
                    let mut v = v.split(':').skip(1);
                    self.open_stats_reference(v.next().unwrap_or(""));
                    self.help.search = v.next().unwrap_or("").into();
                }
                Ok("jump") => self.dialog = Dialog::JumpToTime("1.5 ms".into()),
                Ok("info") => self.show_info("Open Error", "Failed to parse:\ntrace.btf\n\nline 3: bad field"),
                _ => {}
            }
            // BTF_VIEWER_TEST_REPORT_EXPAND=stats|ai — Expand report on that tab.
            if let Ok(v) = std::env::var("BTF_VIEWER_TEST_REPORT_EXPAND") {
                self.right_tab = if v == "ai" { RightTab::Ai } else { RightTab::Stats };
                self.set_report_expanded(true, true);
            }
            // BTF_VIEWER_TEST_AI_QUERY=template:ID[:extra] | compare:SECTION |
            // validate — run an AI entry point once (Stats / Trace Compare
            // "Ask AI" buttons).
            if let Ok(v) = std::env::var("BTF_VIEWER_TEST_AI_QUERY") {
                let (k, rest) = v.split_once(':').unwrap_or((v.as_str(), ""));
                match k {
                    "template" => {
                        let (tid, extra) = rest.split_once(':').unwrap_or((rest, ""));
                        self.on_stats_query_ai(tid, extra);
                    }
                    "compare" => self.query_compare_with_ai(0, 1, rest),
                    "validate" => self.validate_compare_with_ai(0, 1),
                    _ => {}
                }
            }
            // BTF_VIEWER_TEST_PLOT=kind:key — open the metrics plot (key: merge
            // key or task display name; core pairs as `Core_0>Core_1`).
            if let Ok(v) = std::env::var("BTF_VIEWER_TEST_PLOT") {
                if let Some((kind, key)) = v.split_once(':') {
                    let key = self
                        .doc()
                        .map(|d| test_plot_key(&d.trace, key))
                        .unwrap_or_else(|| key.to_string());
                    self.open_plot(kind, &key);
                }
                // BTF_VIEWER_TEST_PLOT_CLICK=i — click point i (jump + annotate).
                if let Some(i) = std::env::var("BTF_VIEWER_TEST_PLOT_CLICK")
                    .ok()
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    let trace = self.doc().map(|d| d.trace.clone());
                    if let Some(e) = self.plot.click_point(i, trace.as_deref()) {
                        self.plot_event(ctx, e);
                    }
                }
            }
            // BTF_VIEWER_TEST_INSPECTOR=heatmap|chord|pair:Core_0>Core_1[:row[:bin]]
            // — open the Migration & Corridor Inspector (row/bin select a
            // heatmap cell like `snapshot --drill-row/--drill-bin`);
            // BTF_VIEWER_TEST_INSPECTOR_ACTION=jump|spotlight then runs it.
            if let Ok(v) = std::env::var("BTF_VIEWER_TEST_INSPECTOR") {
                // BTF_VIEWER_TEST_INSPECTOR_SIZE=WxH (points).
                if let Some((w, h)) = std::env::var("BTF_VIEWER_TEST_INSPECTOR_SIZE")
                    .ok()
                    .and_then(|s| {
                        let (w, h) = s.split_once('x')?;
                        Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
                    })
                {
                    self.inspector.test_size = Some(egui::Vec2::new(w, h));
                }
                let parts: Vec<&str> = v.split(':').collect();
                let mut rest = &parts[1..];
                if parts[0] == "pair" {
                    if let Some((f, t)) = parts.get(1).and_then(|p| p.split_once('>')) {
                        self.open_pair_inspector(f, t, false, false);
                    }
                    rest = &parts[2.min(parts.len())..];
                } else {
                    self.open_inspector(parts[0]);
                }
                let row = rest.first().and_then(|s| s.parse::<usize>().ok());
                let bin = rest.get(1).and_then(|s| s.parse::<usize>().ok());
                if let (Some(row), Some(t)) = (row, self.doc().map(|d| d.trace.clone())) {
                    self.inspector.test_select(&t, row, bin);
                }
                if let Ok(a) = std::env::var("BTF_VIEWER_TEST_INSPECTOR_ACTION") {
                    for a in a.split(',') {
                        for e in self.inspector.test_action(a) {
                            self.inspector_event(e);
                        }
                    }
                }
            }
            // BTF_VIEWER_TEST_COMPARE=page — open Trace Compare (tabs 0 / 1) on
            // page `page` (0 = Summary … 11 = Trends);
            // BTF_VIEWER_TEST_COMPARE_SIZE=WxH; BTF_VIEWER_TEST_COMPARE_EXPORT=path
            // clicks Export HTML and writes there.
            if let Ok(v) = std::env::var("BTF_VIEWER_TEST_COMPARE") {
                if let Some((w, h)) = std::env::var("BTF_VIEWER_TEST_COMPARE_SIZE")
                    .ok()
                    .and_then(|s| {
                        let (w, h) = s.split_once('x')?;
                        Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
                    })
                {
                    self.compare.test_size = Some(egui::Vec2::new(w, h));
                }
                self.open_trace_compare();
                self.compare.set_page(v.parse::<usize>().unwrap_or(0));
                self.compare.test_export = std::env::var_os("BTF_VIEWER_TEST_COMPARE_EXPORT").is_some();
            }
            self.notebook_test_hooks();
            // BTF_VIEWER_TEST_STATS=all | id,id,… — expand these Statistics
            // sections (collapsing the rest) and scroll to the first one.
            if let Ok(list) = std::env::var("BTF_VIEWER_TEST_STATS") {
                let ids: Vec<String> = if list == "all" {
                    crate::stats_catalog::SECTIONS
                        .iter()
                        .map(|s| s.to_string())
                        .collect()
                } else {
                    list.split(',').map(|s| s.trim().to_string()).collect()
                };
                self.stats.pins.clear();
                for s in crate::stats_catalog::SECTIONS {
                    self.stats
                        .collapsed
                        .insert(s.to_string(), !ids.iter().any(|x| x == s));
                }
                if let Some(first) = ids.first() {
                    self.stats.scroll_to_section(first);
                }
            }
        }
        // BTF_VIEWER_TEST_PLOT_EXPORT=dir — write dir/plot.{svg,png} once the
        // dialog has finished fading in.
        if n == 12 {
            if let Ok(dir) = std::env::var("BTF_VIEWER_TEST_PLOT_EXPORT") {
                self.plot.test_export = Some(dir.into());
            }
        }
        let delay: u32 = std::env::var("BTF_VIEWER_SCREENSHOT_FRAMES")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(20);
        if n == delay {
            let (p, d) = self
                .shot
                .as_ref()
                .map(|s| (s.0.clone(), s.2.clone()))
                .unwrap();
            save_screenshot(ctx, p, move || d.store(true, std::sync::atomic::Ordering::SeqCst));
        }
    }
}

/// Write the next frame to `path`, then call `done`.
pub(crate) fn save_screenshot(ctx: &egui::Context, path: String, done: impl FnOnce() + Send + Sync + 'static) {
    ctx.request_screenshot(move |img| {
        let [w, h] = img.resolution();
        if let Some(mut pm) = resvg::tiny_skia::Pixmap::new(w as u32, h as u32) {
            for (dst, c) in pm.pixels_mut().iter_mut().zip(img.pixels().iter()) {
                *dst = resvg::tiny_skia::PremultipliedColorU8::from_rgba(c.r(), c.g(), c.b(), 255).unwrap();
            }
            let _ = pm.save_png(&path);
        }
        done();
    });
}

/// Screenshot `rects` (points) of this frame, stacked vertically like
/// `_stack_pixmaps_vertically` (the wider sets the width, the rest is
/// transparent), into `slot` with the grab's device pixel ratio.
fn grab_rects(ctx: &egui::Context, rects: Vec<Rect>, slot: std::sync::Arc<std::sync::Mutex<Option<(btf_core::snapshot::Image, f64)>>>) {
    let ppp = ctx.pixels_per_point();
    let ctx2 = ctx.clone();
    ctx.request_screenshot(move |img| {
        let [w, h] = img.resolution();
        let px = img.pixels();
        let dev: Vec<[usize; 4]> = rects
            .iter()
            .map(|r| {
                let x0 = ((r.left() * ppp).round().max(0.0) as usize).min(w);
                let y0 = ((r.top() * ppp).round().max(0.0) as usize).min(h);
                let x1 = ((r.right() * ppp).round().max(0.0) as usize).clamp(x0, w);
                let y1 = ((r.bottom() * ppp).round().max(0.0) as usize).clamp(y0, h);
                [x0, y0, x1, y1]
            })
            .collect();
        let gw = dev.iter().map(|d| d[2] - d[0]).max().unwrap_or(0);
        let gh: usize = dev.iter().map(|d| d[3] - d[1]).sum();
        if gw == 0 || gh == 0 {
            return;
        }
        let mut out = vec![0u8; gw * gh * 4];
        let mut oy = 0;
        for [x0, y0, x1, y1] in dev {
            for y in y0..y1 {
                let row = &mut out[(oy + y - y0) * gw * 4..];
                for x in x0..x1 {
                    let c = px[y * w + x];
                    row[(x - x0) * 4..(x - x0) * 4 + 4].copy_from_slice(&[c.r(), c.g(), c.b(), 255]);
                }
            }
            oy += y1 - y0;
        }
        if let Ok(mut s) = slot.lock() {
            *s = Some((btf_core::snapshot::Image { w: gw as u32, h: gh as u32, px: out }, ppp as f64));
        }
        ctx2.request_repaint();
    });
}

fn doc_vscroll() -> f32 {
    VSCROLL_W
}

/// Navigate the timeline to a clicked plot point (`_scroll_to_segment`,
/// `_scroll_to_interval`, `_scroll_to_tag_sample`,
/// `_scroll_to_priority_episode`, `_scroll_to_sync_issue`, endpoint zoom,
/// else `scroll_to_ns`).
pub(crate) fn plot_jump(d: &mut Doc, payload: &btf_core::plot::Payload, mark_ns: i64) {
    use crate::doc::{Reveal, SegKey};
    use btf_core::plot::Payload;
    let (tmin, tmax) = (d.trace.time_min, d.trace.time_max);
    let pad_zoom = |d: &mut Doc, a: i64, b: i64| {
        let margin = ((b - a) / 10).max(1);
        d.zoom_to_range((tmin.max(a - margin)) as f64, (tmax.min(b + margin)) as f64);
    };
    let span_zoom = |d: &mut Doc, c: i64| {
        let span = 1000.max((tmax - tmin) / 200);
        d.zoom_to_range((tmin.max(c - span)) as f64, (tmax.min(c + span)) as f64);
    };
    let core_view = d.core_view;
    match payload {
        Payload::Segment {
            task,
            start,
            end,
            core,
        } => {
            d.jump_to(*start as f64);
            let mk = btf_core::names::task_merge_key(task);
            d.reveal = Some(Reveal::Task {
                mk: mk.clone(),
                core: core_view.then(|| core.clone()),
            });
            d.locked_task = Some(mk.clone());
            d.locked_segment = Some(SegKey {
                mk,
                start: *start,
                end: *end,
                core: core.clone(),
            });
        }
        Payload::Interval {
            id,
            start_ns,
            stop_ns,
            ..
        } => {
            pad_zoom(d, *start_ns, *stop_ns);
            d.center_on(mark_ns as f64);
            d.reveal = Some(Reveal::Interval(id.clone()));
        }
        Payload::Tag { channel, .. } => {
            span_zoom(d, mark_ns);
            d.center_on(mark_ns as f64);
            d.reveal = Some(Reveal::Sti(channel.clone()));
        }
        Payload::Priority(ep) => {
            pad_zoom(d, ep.start_ns, ep.stop_ns);
            d.locked_task = Some(ep.mk.clone());
            d.center_on(mark_ns as f64);
            d.reveal = Some(Reveal::Task {
                mk: ep.mk.clone(),
                core: None,
            });
        }
        Payload::SyncIssue { time_ns, core } => {
            // `_segment_at_core_time`: at a switch, the slice that ends there.
            let seg = d.trace.core_segs.get(core).and_then(|segs| {
                let i = segs.partition_point(|s| s.start < *time_ns).saturating_sub(1);
                segs[i..].iter().take_while(|s| s.start <= *time_ns).find(|s| s.end >= *time_ns).cloned()
            });
            match seg {
                Some(s) => {
                    pad_zoom(d, s.start, s.end);
                    d.center_on(mark_ns as f64);
                    let mk = btf_core::names::task_merge_key(&s.task);
                    d.reveal = Some(Reveal::Task {
                        mk: mk.clone(),
                        core: core_view.then(|| s.core.to_string()),
                    });
                    d.locked_task = Some(mk.clone());
                    d.locked_segment = Some(SegKey {
                        mk,
                        start: s.start,
                        end: s.end,
                        core: s.core.to_string(),
                    });
                }
                None => {
                    span_zoom(d, *time_ns);
                    d.center_on(mark_ns as f64);
                    d.locked_segment = None;
                }
            }
        }
        Payload::Other {
            ends: Some((a, b)), ..
        } => pad_zoom(d, *a, *b),
        _ => d.jump_to(mark_ns as f64),
    }
}

/// `BTF_VIEWER_TEST_PLOT` key: a task display name becomes its merge key,
/// `A>B` a core-pair key.
fn test_plot_key(t: &btf_core::BtfTrace, key: &str) -> String {
    if let Some((a, b)) = key.split_once('>') {
        return format!("{a}\u{0}{b}");
    }
    let (head, tail) = match key.split_once('|') {
        Some((h, r)) => (h, Some(r)),
        None => (key, None),
    };
    let mk = if t.seg_map_by_merge_key.contains_key(head) {
        head.to_string()
    } else {
        t.task_repr
            .iter()
            .find(|(_, raw)| btf_core::names::task_display_name(raw) == head)
            .map(|(mk, _)| mk.clone())
            .unwrap_or_else(|| head.to_string())
    };
    match tail {
        Some(r) => format!("{mk}|{r}"),
        None => mk,
    }
}

/// `ui_theme.expanded_report_width`: ~82 % of the workspace, leaving the
/// timeline 240 px, never below 180 px nor narrower than *current*.
fn expanded_report_width(avail: f32, current: f32) -> f32 {
    let avail = avail.max(0.0).trunc();
    let wanted = (avail * 0.82).trunc().min(avail - 240.0);
    180f32.max(wanted).max(current.trunc())
}

#[cfg(test)]
#[path = "app_window_tests.rs"]
mod window_tests;
