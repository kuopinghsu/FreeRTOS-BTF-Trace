//! What the command line (`btf_core::cli`) needs from the app: its settings,
//! its fonts and, for `snapshot`, its windows, drawn into a file without one
//! on the screen (`_cli_snapshot_*`).
use crate::app::ViewCfg;
use crate::corridor::{Inspector, InspectorInput};
use crate::doc::{Doc, Reveal, RevealHow};
use crate::settings::Rc;
use crate::svg_export::{self, Area};
use crate::theme::{tokens, Tokens};
use crate::{cpuload, icons, raster, timeline};
use btf_core::ai::settings::AiSettingsMap;
use btf_core::cli::snapshot::{Shot, View};
use btf_core::cli::Host;
use btf_core::plot::PlotRequest;
use btf_core::stats::StatsCtx;
use btf_core::BtfTrace;
use egui::epaint::ClippedShape;
use egui::{Pos2, Rect, Ui, Vec2};
use std::path::Path;
use std::sync::Arc;

pub struct App;

impl Host for App {
    fn ai_settings(&self) -> AiSettingsMap {
        crate::ai_panel::read_ai_settings(&Rc::load())
    }

    fn fonts(&self) -> (String, String) {
        let (ui, mono) = crate::fonts::family_names();
        (ui.into(), mono.into())
    }

    fn snapshot(&self, t: Arc<BtfTrace>, shot: &Shot) -> Result<(), String> {
        let mut page = Page::new(shot);
        match &shot.view {
            View::Timeline { task, cores, cpu_load } => page.timeline(t, task.as_deref(), *cores, *cpu_load),
            View::Inspector { chord, drill } => page.inspector(&t, *chord, *drill),
            View::Plot { req, none } => page.plot(&t, req, none),
        }
    }
}

/// Frames until a layout that depends on the one before stays as it is.
const SETTLE: usize = 6;

struct Page<'a> {
    shot: &'a Shot,
    ctx: egui::Context,
    textures: raster::Textures,
    frames: u32,
    tk: Tokens,
}

impl<'a> Page<'a> {
    fn new(shot: &'a Shot) -> Self {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        let tk = tokens(shot.dark);
        crate::theme::apply_visuals(&ctx, &tk, ViewCfg::default().ui_px);
        Page { shot, ctx, textures: Default::default(), frames: 0, tk }
    }

    fn size(&self) -> Vec2 {
        let (w, h) = self.shot.size;
        Vec2::new(w as f32, h as f32)
    }

    /// One frame of `show`, `size` large.
    fn frame(&mut self, size: Vec2, mut show: impl FnMut(&mut Ui, &Tokens)) -> Vec<ClippedShape> {
        self.frames += 1;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(f64::from(self.frames) / 60.0),
            ..Default::default()
        };
        let tk = &self.tk;
        let mut out = self.ctx.run_ui(input, |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, tk.win_bg);
            show(ui, tk);
        });
        self.textures.update(&out.textures_delta);
        out.textures_delta.clear();
        out.shapes
    }

    /// The parts `rects` of a frame, one below the other.
    fn save(&self, shapes: Vec<ClippedShape>, rects: &[Rect], title: &str) -> Result<(), String> {
        let path = Path::new(&self.shot.path);
        let failed = |e: &std::io::Error| btf_core::export::os_error(e, &self.shot.path);
        if self.shot.svg {
            let areas: Vec<Area> = rects.iter().map(|&rect| Area { rect, shapes: shapes.clone() }).collect();
            let svg = svg_export::document(&areas, title, &|r| icons::markup_of(&self.ctx, r));
            return std::fs::write(path, svg).map_err(|e| failed(&e));
        }
        let meshes = self.ctx.tessellate(shapes, 1.0);
        let parts: Vec<_> = rects.iter().map(|r| self.textures.paint(&meshes, *r, 1.0)).collect();
        raster::save(&raster::stack(&parts), path).map_err(|e| failed(&e))
    }

    /// `_cli_snapshot_timeline`
    fn timeline(&mut self, t: Arc<BtfTrace>, task: Option<&str>, cores: bool, cpu_load: bool) -> Result<(), String> {
        let cfg = ViewCfg { overview_map: false, ..Default::default() };
        let mut doc = Doc::new(t.clone(), cfg.tpp_ns);
        doc.core_view = cores;
        doc.expanded_cores = t.core_names.iter().cloned().collect();
        doc.locked_task = task.map(str::to_string);
        let (mut ix, mut colors) = Default::default();
        let size = self.size();
        // The part without the scroll bars is to have that size.
        let mut outer = size;
        let mut range = self.shot.range;
        for i in 1.. {
            let cpu = cpu_load.then(|| {
                let rows = cpuload::rows(&doc, self.shot.dark, cfg.colorblind);
                let h = cpuload::preferred_height(&doc, &rows, cfg.cpu_row_h).max(cfg.cpu_row_h + cpuload::TITLE_H);
                Rect::from_min_size(Pos2::new(0.0, outer.y), Vec2::new(size.x, h))
            });
            let page = Vec2::new(outer.x, cpu.map_or(outer.y, |r| r.bottom()));
            let shapes = self.frame(page, |ui, tk| {
                timeline::show(ui, &mut doc, &mut ix, &mut colors, tk, &cfg, Rect::from_min_size(Pos2::ZERO, outer));
                if let Some(r) = cpu {
                    cpuload::show(ui, &mut doc, tk, &cfg, r, size.x);
                }
            });
            let rects: Vec<Rect> = std::iter::once(Rect::from_min_size(Pos2::ZERO, size)).chain(cpu).collect();
            if i == SETTLE {
                return self.save(shapes, &rects, "BTF Timeline");
            }
            outer += size - doc.screen_size();
            if i == 2 {
                if let Some((lo, hi)) = range.take() {
                    doc.zoom_to_range(lo as f64, hi as f64);
                }
                doc.reveal_how = RevealHow::IfCut;
                doc.reveal = task.map(|mk| Reveal::Task { mk: mk.into(), core: first_core(&t, mk) });
            }
        }
        unreachable!()
    }

    /// `_cli_snapshot_inspector`
    fn inspector(&mut self, t: &Arc<BtfTrace>, chord: bool, drill: Option<(i64, Option<i64>)>) -> Result<(), String> {
        let inp = InspectorInput {
            trace: t,
            cursors: vec![],
            viewport: self.shot.range.or(Some((t.time_min, t.time_max))),
            fit: self.shot.range.is_none(),
            tl_filter: None,
        };
        let mut dlg = Inspector::default();
        dlg.open_still(&inp, &Rc::load(), chord, drill)?;
        let size = self.size();
        let mut shapes = vec![];
        for _ in 0..SETTLE {
            shapes = self.frame(size, |ui, tk| {
                let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)));
                dlg.body(&mut inner, &inp, tk, false, &mut vec![]);
            });
        }
        self.save(shapes, &[Rect::from_min_size(Pos2::ZERO, size)], "Migration & Corridor Inspector")
    }

    /// `_cli_snapshot_plot`: the scatter plot and the histogram of the window.
    fn plot(&mut self, t: &BtfTrace, req: &PlotRequest, none: &str) -> Result<(), String> {
        let cx = StatsCtx::new(t, self.shot.range, 2);
        let mut dlg = crate::plot_dialog::PlotDialog::default();
        if !dlg.open_req(&cx, req.clone()) {
            return Err(none.into());
        }
        // The window's margins, and its scope banner and buttons.
        let size = self.size() - Vec2::new(16.0, 82.0);
        if self.shot.svg {
            // The fonts are there from the first frame on.
            self.frame(size, |_, _| {});
            let svg = dlg.render_svg(&self.ctx, size, &self.tk, false);
            return std::fs::write(&self.shot.path, svg).map_err(|e| btf_core::export::os_error(&e, &self.shot.path));
        }
        let page = Rect::from_min_size(Pos2::ZERO, size);
        let mut shapes = vec![];
        for _ in 0..SETTLE {
            shapes = self.frame(size, |ui, tk| dlg.content_ui(ui, page, tk, false, &mut vec![]));
        }
        self.save(shapes, &[page], "")
    }
}

/// The first core that ran the task.
fn first_core(t: &BtfTrace, mk: &str) -> Option<String> {
    let ran = |core: &&String| t.core_task_order.get(*core).is_some_and(|all| all.iter().any(|raw| btf_core::names::task_merge_key(raw) == mk));
    t.core_names.iter().find(ran).cloned()
}
