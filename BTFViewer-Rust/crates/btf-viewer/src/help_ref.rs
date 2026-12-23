//! The Statistics Reference window (`stats_reference.py`): the page of
//! `btf_viewer.hlp` behind the "i" of every Statistics section, with a list
//! of the sections, a search field, back and forward, and two languages.

use egui::{Align, Color32, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::collections::HashMap;

use crate::app::BtfApp;
use crate::compare_dialog::qt_text;
use crate::help_doc::{self, Block, Doc, Item, Layout};
use crate::notebook_dialog::{bld, chevron, qt_scroll_bars, qt_scroll_style, qtool_at, reg, text_at, tool_w};
use crate::stats_catalog as cat;
use crate::theme::{control_h, row_h, Tokens, R_MD};

pub(crate) const HELP_FILENAME: &str = "btf_viewer.hlp";

pub(crate) fn window_id() -> Id {
    Id::unique("stats_reference_viewer")
}

/// One language of the help file.
struct Page {
    lang: String,
    html: String,
    doc: Doc,
}

pub struct HelpRef {
    pub(crate) open: bool,
    /// It was asked for: bring it to the front.
    raise: bool,
    /// `en` or `zh-tw`.
    pub(crate) lang: String,
    pages: Vec<Page>,
    pub(crate) section: Option<String>,
    /// The sub-heading chosen in the list.
    sub: Option<String>,
    history: Vec<String>,
    at: usize,
    pub(crate) search: String,
    /// The id to scroll to once the page is laid out.
    goto: Option<String>,
    list_w: f32,
    layout: Option<(LayoutKey, Layout)>,
    pictures: HashMap<(String, usize, bool, u32), egui::TextureHandle>,
    /// How far down the page is.
    pub(crate) offset: f32,
    pub(crate) opener: fn(&str) -> std::io::Result<()>,
}

/// Language, width, dark, pixels per point.
type LayoutKey = (String, u32, bool, u32, u32);

impl HelpRef {
    pub fn new(rc: &crate::settings::Rc) -> HelpRef {
        let lang = rc.get("help", "stats_ref_lang");
        HelpRef {
            open: false,
            raise: false,
            lang: if lang == "zh-tw" { lang } else { "en".into() },
            pages: vec![],
            section: None,
            sub: None,
            history: vec![],
            at: 0,
            search: String::new(),
            goto: None,
            list_w: 0.0,
            layout: None,
            pictures: HashMap::new(),
            offset: 0.0,
            opener: crate::outside::open,
        }
    }

    /// `_load_pages`; false when the file is missing or no help file.
    fn load(&mut self) -> bool {
        if self.pages.is_empty() {
            let text = help_file().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
            let pages: indexmap::IndexMap<String, String> = serde_json::from_str(&text).unwrap_or_default();
            self.pages = pages.into_iter().map(|(lang, html)| Page { lang, doc: help_doc::read(&html), html }).collect();
            if !self.pages.iter().any(|p| p.lang == self.lang) {
                let any = self.pages.iter().find(|p| p.lang == "en").or(self.pages.first());
                self.lang = any.map_or("en".into(), |p| p.lang.clone());
            }
        }
        !self.pages.is_empty()
    }

    fn page(&self) -> Option<usize> {
        self.pages.iter().position(|p| p.lang == self.lang)
    }

    fn show(&mut self) {
        self.open = true;
        self.raise = true;
        self.load();
    }

    /// `open_section`
    pub(crate) fn open_section(&mut self, sid: &str) {
        self.show();
        self.history.truncate(self.at + 1);
        self.history.push(sid.into());
        self.at = self.history.len() - 1;
        self.navigate();
    }

    /// Scrolls to a sub-heading.
    pub(crate) fn jump(&mut self, id: &str) {
        self.goto = Some(id.into());
        self.sub = Some(id.into());
    }

    fn navigate(&mut self) {
        let sid = self.history[self.at].clone();
        self.goto = Some(sid.clone());
        self.section = Some(sid);
        self.sub = None;
        self.load();
    }

    fn step(&mut self, by: isize) {
        self.at = self.at.saturating_add_signed(by).min(self.history.len().saturating_sub(1));
        self.navigate();
    }

    /// `_toggle_lang`; true when it changed.
    fn toggle_lang(&mut self) -> bool {
        let other = if self.lang == "en" { "zh-tw" } else { "en" };
        if !self.pages.iter().any(|p| p.lang == other) {
            return false;
        }
        self.lang = other.into();
        self.sub = None;
        self.pictures.clear();
        // The page is loaded again: at its start when no section was chosen.
        self.goto = Some(self.section.clone().unwrap_or_default());
        true
    }

    /// `_open_in_system_browser`
    fn open_in_browser(&self) -> std::io::Result<()> {
        let Some(p) = self.page() else { return Ok(()) };
        let path = std::env::temp_dir().join(format!("btf-viewer-reference-{}-{}.html", self.lang, std::process::id()));
        std::fs::write(&path, &self.pages[p].html)?;
        let path = path.to_string_lossy().replace('\\', "/").replace('%', "%25").replace(' ', "%20").replace('#', "%23").replace('?', "%3F");
        let part = self.section.as_ref().map(|s| format!("#statistics-{s}")).unwrap_or_default();
        (self.opener)(&format!("file://{}{path}{part}", if path.starts_with('/') { "" } else { "/" }))
    }

    pub(crate) fn crumb(&self) -> String {
        let mut s = String::from("Statistics Reference");
        if let Some(sid) = &self.section {
            s += &format!(" › {} › {}", cat::category_label(cat::category(sid)), cat::title(sid));
        }
        if self.pages.is_empty() {
            s += "  (reference not built)";
        }
        s
    }

    // --------------------------------------------------------------- drawing

    fn chrome(&mut self, ui: &mut Ui, tk: &Tokens, base: f32, r: Rect) -> bool {
        let id = window_id();
        let h = control_h(base);
        let top = r.top() + 9.0;
        let mut lang_changed = false;
        let tool = |ui: &mut Ui, x: f32, w: f32, s: &str, on: bool, tip: &str, key: &str| {
            let r = Rect::from_min_size(Pos2::new(x, top), Vec2::new(w, h));
            let resp = qtool_at(ui, tk, base, r, s, on, false, id.with(key));
            crate::win::mark(ui.ctx(), &format!("ref/{key}"), r);
            if s.is_empty() {
                let ink = if on { tk.fg } else { tk.tb_disabled };
                chevron(ui.painter(), r.center(), 11.0, if key == "back" { 0.25 } else { 0.75 }, ink);
            }
            resp.on_hover_text(tip).clicked() && on
        };
        let mut x = r.left() + 10.0;
        if tool(ui, x, h, "", self.at > 0, "Back", "back") {
            self.step(-1);
        }
        x += h + 2.0;
        if tool(ui, x, h, "", self.at + 1 < self.history.len(), "Forward", "forward") {
            self.step(1);
        }
        x += h + 8.0;
        // From the right.
        let mut end = r.right() - 10.0;
        let mut place = |w: f32| {
            end -= w + 6.0;
            end + 6.0
        };
        let w = tool_w(ui, base, "Open in browser");
        if tool(ui, place(w), w, "Open in browser", true, "Open this page in the system browser", "browser") {
            let _ = self.open_in_browser();
        }
        let (label, tip) = if self.lang == "zh-tw" { ("English", "Switch to English") } else { ("繁體中文", "Switch to 繁體中文") };
        let w = tool_w(ui, base, label);
        if tool(ui, place(w), w, label, true, tip, "lang") {
            lang_changed = self.toggle_lang();
        }
        let crumb = Rect::from_min_max(Pos2::new(x, top), Pos2::new(end - 6.0, top + h));
        let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(crumb));
        cu.set_clip_rect(crumb.intersect(ui.clip_rect()));
        text_at(&cu, crumb, &self.crumb(), reg(base), tk.fg_dim);
        lang_changed
    }

    /// The list of the sections, by category; those the search leaves.
    pub(crate) fn rows(&self) -> Vec<Row> {
        let q = self.search.trim().to_lowercase();
        let subs = self.page().map(|p| &self.pages[p].doc.subs);
        let mut out = vec![];
        for c in cat::CATEGORIES {
            out.push(Row::Head(cat::category_label(c).to_uppercase()));
            for sid in cat::SECTIONS.iter().filter(|s| cat::category(s) == *c) {
                let title = cat::title(sid);
                if q.is_empty() || title.to_lowercase().contains(&q) || cat::help(sid).to_lowercase().contains(&q) {
                    out.push(Row::Section(sid.to_string(), title.to_string()));
                }
                if self.section.as_deref() == Some(*sid) {
                    let subs = subs.and_then(|s| s.get(*sid)).into_iter().flatten();
                    out.extend(subs.filter(|(_, t)| q.is_empty() || t.to_lowercase().contains(&q)).map(|(id, t)| Row::Sub(id.clone(), t.clone())));
                }
            }
        }
        out
    }

    fn list(&mut self, ui: &mut Ui, tk: &Tokens, base: f32, r: Rect) {
        let field = Rect::from_min_size(r.min, Vec2::new(r.width(), control_h(base)));
        crate::form::search_at(ui, tk, base, field, window_id().with("search"), &mut self.search, "Search the reference");
        let r = r.with_min_y(field.bottom() + 8.0);
        let rows = self.rows();
        let small = (base * 0.92).round();
        let mut lu = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(Align::Min)));
        lu.set_clip_rect(r.intersect(ui.clip_rect()));
        qt_scroll_style(&mut lu, tk);
        let mut go = None;
        let out = egui::ScrollArea::vertical().id_salt("stats_ref_toc").auto_shrink([false, false]).show(&mut lu, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for row in &rows {
                let head = matches!(row, Row::Head(_));
                let (text, indent, font, chosen) = match row {
                    Row::Head(t) => (t, 0.0, bld((base * 0.82).round()), false),
                    Row::Section(id, t) => (t, 0.0, reg(base), self.sub.is_none() && self.section.as_ref() == Some(id)),
                    Row::Sub(id, t) => (t, 14.0, reg(small), self.sub.as_ref() == Some(id)),
                };
                let h = if head { row_h(base) + 8.0 } else { row_h(base) - 1.0 };
                let (rr, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), if head { Sense::hover() } else { Sense::click() });
                if !ui.is_rect_visible(rr) {
                    continue;
                }
                let pill = rr.with_max_x(rr.right() - 4.0);
                if chosen {
                    ui.painter().rect_filled(pill, R_MD, tk.selected);
                } else if !head && resp.hovered() {
                    ui.painter().rect_filled(pill, R_MD, tk.hover);
                }
                let at = if head { rr.with_min_y(rr.top() + 8.0) } else { rr };
                let ink = if chosen { tk.on_selected } else if head { tk.fg_dim } else { tk.fg };
                let room = pill.right() - 8.0 - (rr.left() + 9.0 + indent);
                let text = crate::compare_dialog::elide_f(ui, text, font.clone(), room.max(1.0));
                qt_text(ui, ui.painter(), rr.left() + 9.0 + indent, at, Align::Min, &text, font, ink);
                if resp.clicked() {
                    go = Some(row.clone());
                }
            }
        });
        qt_scroll_bars(&lu, &out, tk);
        match go {
            Some(Row::Section(id, _)) => self.open_section(&id),
            Some(Row::Sub(id, _)) => self.jump(&id),
            _ => {}
        }
    }

    /// The page; the document a link in it names.
    fn content(&mut self, ui: &mut Ui, tk: &Tokens, base: f32, r: Rect) -> Option<String> {
        let c = help_doc::colors(tk.dark);
        let tc = self.lang == "zh-tw";
        ui.painter().rect_filled(r, 0.0, c.bg);
        let page = self.page()?;
        if tc && !crate::fonts::with_tc(ui.ctx()) {
            return None;
        }
        let ctx = ui.ctx().clone();
        let ppp = ctx.pixels_per_point();
        let key: LayoutKey = (self.lang.clone(), r.width().to_bits(), tk.dark, ppp.to_bits(), base.to_bits());
        if self.layout.as_ref().is_none_or(|l| l.0 != key) {
            if self.layout.as_ref().is_some_and(|l| l.0 .4 != key.4) {
                // The formulas are drawn for the size of the text.
                self.pictures.clear();
            }
            self.layout = Some((key, help_doc::lay_out(&ctx, &self.pages[page].doc, r.width(), tk.dark, tc, base / crate::app::UI_FONT_PX)));
        }
        let lay = &self.layout.as_ref().expect("just made").1;
        let doc = &self.pages[page].doc;
        let mut area = egui::ScrollArea::vertical().id_salt("stats_ref_page").auto_shrink([false, false]);
        if let Some(id) = self.goto.take() {
            let y = lay.anchors.get(&format!("statistics-{id}")).copied();
            if y.is_some() || id.is_empty() {
                area = area.vertical_scroll_offset(y.unwrap_or(0.0).min((lay.height - r.height()).max(0.0)));
            }
        }
        let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(Align::Min)));
        cu.set_clip_rect(r.intersect(ui.clip_rect()));
        // As in a browser on a Mac: over the page.
        cu.spacing_mut().scroll = egui::style::ScrollStyle::floating();
        let pictures = &mut self.pictures;
        let lang = &self.lang;
        // A graphics card has a largest picture.
        let most = ctx.input(|i| i.max_texture_side) as f32;
        let fit = |s: Vec2| (most / s.max_elem()).min(1.0);
        let mut picture = |block: usize, svg: &str, size: Vec2, dark: bool| {
            let at = (lang.clone(), block, dark, ppp.to_bits());
            let t = pictures.entry(at).or_insert_with(|| ctx.load_texture(format!("help {block}"), draw_svg(svg, size * fit(size * ppp) * ppp), egui::TextureOptions::LINEAR));
            t.id()
        };
        let mut link = None;
        let out = area.show_viewport(&mut cu, |ui, view| {
            ui.set_height(lay.height);
            let origin = ui.max_rect().min;
            let shift = origin.to_vec2();
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            for (i, item) in lay.items.iter().enumerate() {
                let at = item.rect();
                if at.bottom() < view.top() - 40.0 || at.top() > view.bottom() + 40.0 {
                    continue;
                }
                let at = at.translate(shift);
                let ppp = ui.pixels_per_point();
                match item {
                    Item::Fill { color, radius, .. } => {
                        use egui::emath::GuiRounding as _;
                        ui.painter().rect_filled(at.round_to_pixels(ppp), *radius, *color);
                    }
                    Item::Dot { color, .. } => {
                        ui.painter().circle_filled(at.center(), 2.5, *color);
                    }
                    Item::Text { text, face, wrap, .. } => {
                        let mut g = help_doc::galley(ui.ctx(), help_doc::job(ui.ctx(), text, face, &c, *wrap, None), face.line);
                        let resp = ui.interact(at, ui.scope_id().with(("text", i)), Sense::click_and_drag());
                        let mut hot = None;
                        if text.iter().any(|s| s.href.is_some()) {
                            hot = resp.hover_pos().and_then(|q| span_at(text, &g, q - at.min));
                            hot = hot.filter(|i| text[*i].href.is_some());
                        }
                        if let Some(i) = hot {
                            g = help_doc::galley(ui.ctx(), help_doc::job(ui.ctx(), text, face, &c, *wrap, hot), face.line);
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            if resp.clicked() {
                                link = text[i].href.clone();
                            }
                        } else if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                        }
                        egui::text_selection::LabelSelectionState::label_text_selection(ui, &resp, at.min, g, c.bg, Stroke::NONE);
                    }
                    Item::Formula { block, color, .. } => {
                        if let Block::Formula(m) = &doc.blocks[*block] {
                            let t = picture(*block, &m.svg, at.size(), true);
                            ui.painter().image(t, at, uv, *color);
                        }
                    }
                    Item::Chart { block, .. } => {
                        let Block::Chart(charts) = &doc.blocks[*block] else { continue };
                        let Some(ch) = charts.get(usize::from(!tk.dark)).or(charts.first()) else { continue };
                        let t = picture(*block, &ch.svg, ch.size, tk.dark);
                        ui.painter().image(t, at, uv, Color32::WHITE);
                        let k = at.width() / ch.size.x;
                        for l in &ch.labels {
                            let r = Rect::from_min_size(at.min + l.rect.min.to_vec2() * k, l.rect.size() * k);
                            if l.edge {
                                ui.painter().rect_filled(r, 0.0, c.bg);
                            }
                            let mut job = egui::text::LayoutJob::default();
                            job.append(&l.text, 0.0, egui::TextFormat { font_id: crate::fonts::diagram(16.0 * k, tc), color: ch.color, line_height: Some(24.0 * k), ..Default::default() });
                            job.wrap.max_width = r.width() + 1.0;
                            job.halign = Align::Center;
                            let g = ui.fonts_mut(|f| f.layout_job(job));
                            ui.painter().galley(Pos2::new(r.center().x, r.center().y - g.size().y / 2.0), g, ch.color);
                        }
                    }
                }
            }
        });
        self.offset = out.state.clamped_offset().y;
        link
    }
}

/// A row of the list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Row {
    Head(String),
    /// (section, title)
    Section(String, String),
    /// (id, title) of a sub-heading of the open section.
    Sub(String, String),
}

/// The span of `text` under `at`, a point of its galley.
fn span_at(text: &help_doc::Rich, g: &egui::Galley, at: Vec2) -> Option<usize> {
    let mut n = crate::ai_markdown::char_at(g, at)?;
    text.iter().position(|s| {
        let len = s.text.chars().count();
        let here = n < len;
        n = n.saturating_sub(len);
        here
    })
}

fn draw_svg(svg: &str, size: Vec2) -> egui::ColorImage {
    use resvg::{tiny_skia, usvg};
    let (w, h) = ((size.x.ceil() as u32).max(1), (size.y.ceil() as u32).max(1));
    let empty = || egui::ColorImage::filled([w as usize, h as usize], Color32::TRANSPARENT);
    let (Ok(tree), Some(mut pm)) = (usvg::Tree::from_str(svg, &usvg::Options::default()), tiny_skia::Pixmap::new(w, h)) else { return empty() };
    let s = tree.size();
    resvg::render(&tree, tiny_skia::Transform::from_scale(w as f32 / s.width(), h as f32 / s.height()), &mut pm.as_mut());
    egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], pm.data())
}

/// `help_file_path`: in the source tree this program was built in, else
/// beside the program.
pub(crate) fn help_file() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let tree = exe.ancestors().skip(1).map(|a| a.join("BTFViewer").join("builds").join(HELP_FILENAME));
    tree.chain([exe.with_file_name(HELP_FILENAME)]).find(|p| p.is_file())
}

/// A document of the source tree, by the name a link gives it.
fn document(name: &str) -> Option<std::path::PathBuf> {
    let name = name.split('#').next().filter(|n| n.ends_with(".md") && !n.contains(['/', '\\', ':']))?;
    let exe = std::env::current_exe().ok()?;
    let path = exe.ancestors().skip(1).map(|a| a.join("BTFViewer").join(name)).find(|p| p.is_file());
    path
}

impl BtfApp {
    /// `_open_stats_reference`: at `section`, or as it was left when "".
    pub(crate) fn open_stats_reference(&mut self, section: &str) {
        if section.is_empty() {
            self.help.show();
        } else {
            self.help.open_section(section);
        }
    }

    pub(crate) fn help_window(&mut self, ctx: &egui::Context) {
        if !self.help.open {
            return;
        }
        let (tk, base) = (self.tokens(), self.ui_font_px());
        let id = window_id();
        let mut open = true;
        let (mut lang, mut link) = (false, None);
        let opened = !ctx.memory(|m| m.areas().visible_last_frame(&egui::LayerId::new(egui::Order::Middle, id)));
        let w = crate::win::Client { id, title: "Statistics Reference", size: Vec2::new(1100.0, 780.0), min: Vec2::new(720.0, 320.0), modal: false, fill: tk.win_bg };
        let h = &mut self.help;
        crate::win::client(ctx, w, &mut open, |ui, c| {
            let (bar, body) = c.split_top_bottom_at_y(c.top() + control_h(base) + 18.0);
            lang = h.chrome(ui, &tk, base, bar);
            const HANDLE: f32 = 9.0;
            // Wide enough for the names, until it is dragged.
            let k = (base / crate::app::UI_FONT_PX).max(1.0);
            let usual = h.list_w == 0.0;
            let list_w = if usual { (280.0 * k).round() } else { h.list_w };
            // The list, and a line that can be dragged beside it.
            let split = Rect::from_min_size(Pos2::new(body.left() + list_w, body.top()), Vec2::new(HANDLE, body.height()));
            let drag = ui.interact(split, id.with("splitter"), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if drag.dragged() || !usual {
                h.list_w = (list_w + drag.drag_delta().x).clamp(220.0, 360.0 * k);
            }
            let page = body.with_min_x(split.right());
            ui.painter().hline(c.x_range(), body.top() - 0.5, Stroke::new(1.0, tk.sep));
            h.list(ui, &tk, base, Rect::from_min_max(body.min + Vec2::new(12.0, 10.0), Pos2::new(split.left(), body.bottom() - 6.0)));
            link = h.content(ui, &tk, base, page);
            let hot = drag.hovered() || drag.dragged();
            ui.painter().vline(split.right() - 0.5, body.y_range(), Stroke::new(if hot { 2.0 } else { 1.0 }, if hot { tk.accent_ui } else { tk.sep }));
        });
        h.open &= open;
        if std::mem::take(&mut h.raise) {
            if opened {
                ctx.memory_mut(|m| m.request_focus(id.with("search")));
            }
            crate::win::raise(ctx, id);
        }
        if lang {
            let lang = self.help.lang.clone();
            self.rc.set("help", "stats_ref_lang", lang);
        }
        if let Some(path) = link.and_then(|l| document(&l)) {
            let _ = (self.help.opener)(&path.to_string_lossy());
        }
    }
}
