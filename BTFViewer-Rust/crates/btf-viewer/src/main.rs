//! BTFViewer — Rust + egui port of the PySide6 desktop viewer.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod ai_diagram;
mod ai_log_menu;
mod ai_markdown;
mod ai_panel;
mod ai_undo;
mod analysis_dialog;
mod analysis_host;
mod settings_dialog;
mod app;
mod cli_host;
mod compare_dialog;
mod corridor;
mod cpuload;
mod context_strip;
mod demo_host;
mod health_dialog;
mod help_dialogs;
mod help_doc;
mod help_ref;
mod doc;
mod fonts;
mod form;
mod kde;
mod icons;
#[allow(dead_code)]
mod icons_gen;
mod loader;
mod marks_panel;
mod measure;
mod navigator;
mod emoji;
mod export_host;
mod notebook_dialog;
mod notebook_host;
mod outside;
mod snapshot_canvas;
mod snapshot_editor;
mod staged_traces;
mod palette;
mod panels;
mod plot_dialog;
mod raster;
mod settings;
mod stats_catalog;
mod stats_panel;
mod stats_view;
mod status_bar;
mod svg_export;
mod tag_menu;
mod theme;
mod theme_editor;
mod themes;
mod timeline;
mod timeline_menu;
mod trace_memory;
mod win;

fn app_icon() -> Option<egui::IconData> {
    let tree =
        resvg::usvg::Tree::from_str(icons::APP_ICON_SVG, &resvg::usvg::Options::default()).ok()?;
    let size = 256u32;
    let mut pm = resvg::tiny_skia::Pixmap::new(size, size)?;
    let s = tree.size();
    let tf =
        resvg::tiny_skia::Transform::from_scale(size as f32 / s.width(), size as f32 / s.height());
    resvg::render(&tree, tf, &mut pm.as_mut());
    Some(egui::IconData {
        rgba: pm.data().to_vec(),
        width: size,
        height: size,
    })
}

/// A Windows program with windows has no console: print to the one that
/// started it.
#[cfg(windows)]
fn attach_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process: u32) -> i32;
    }
    const PARENT: u32 = u32::MAX;
    // SAFETY: takes a number, and only fails when there is no such console.
    unsafe { AttachConsole(PARENT) };
}

fn main() -> eframe::Result<()> {
    // The Finder may add a process number.
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).filter(|a| !a.starts_with("-psn_")).collect();
    #[cfg(windows)]
    attach_console();
    let args = match btf_core::cli::run(&args, &cli_host::App, &mut btf_core::cli::Io { out: &mut std::io::stdout(), err: &mut std::io::stderr() }) {
        btf_core::cli::Request::Window(files) => files,
        btf_core::cli::Request::Done(code) => std::process::exit(code),
    };
    let rc = settings::Rc::load();
    let w = rc.get_int("window", "width", 1916).max(800) as f32;
    let h = rc.get_int("window", "height", 1088).max(500) as f32;
    let mut vp = egui::ViewportBuilder::default()
        .with_title("BTFViewer")
        .with_inner_size([w, h])
        .with_min_inner_size([800.0, 500.0])
        .with_drag_and_drop(true);
    if let Some(icon) = app_icon() {
        vp = vp.with_icon(icon);
    }
    let opts = eframe::NativeOptions {
        viewport: vp,
        // A test run's window size is not worth remembering.
        persist_window: std::env::var_os("BTF_VIEWER_TEST_SIZE").is_none(),
        // The first one is in the middle, the next ones are where it was.
        centered: eframe::storage_dir("BTFViewer").is_none_or(|d| !d.join("app.ron").exists()),
        ..Default::default()
    };
    eframe::run_native(
        "BTFViewer",
        opts,
        Box::new(move |cc| Ok(Box::new(app::BtfApp::new(cc, args)))),
    )
}
