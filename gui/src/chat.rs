//! The chat page: the messages, the composer and the model picker.
use crate::*;
use eframe::egui::{scroll_area::ScrollBarVisibility, Align, Frame, Layout, Margin, Popup, PopupCloseBehavior, TextEdit, UiBuilder};

/// Width of the text column.
const COLUMN: f32 = 740.0;

/// (icon, label, what it starts the message with); empty picks files.
const STARTERS: [(&str, &str, &str); 4] = [
    (icon::FILE_TEXT, "Summarize a file", ""),
    (icon::LIGHTBULB, "Explain something", "Explain this to me like I'm new to it: "),
    (icon::PENCIL_SIMPLE, "Write an email", "Write a short, friendly email to "),
    (icon::CODE, "Fix some code", "Find the bug in this code and explain the fix:\n\n"),
];

pub const PRESETS: [(&str, &str, &str); 4] = [
    ("precise", "Precise", "Sticks to the facts"),
    ("balanced", "Balanced", "Good for most things"),
    ("creative", "Creative", "More surprising"),
    ("code", "Code", "Careful with code"),
];

/// A message laid out before: its Markdown and how tall it was.
#[derive(Default)]
pub struct Seen {
    hash: u64,
    blocks: std::rc::Rc<Vec<markdown::Block>>,
    /// (width, pixels per point, height)
    size: Option<(f32, f32, f32)>,
}

pub type Parsed = HashMap<(u64, usize), Seen>;

enum Act {
    Copy(String),
    Edit(usize),
    Regenerate,
}

/// An answer without the source list the command prints after it, and those
/// sources.
fn split_sources(text: &str) -> (&str, Vec<(&str, &str)>) {
    let Some(at) = text.rfind("\nSources:\n") else { return (text, vec![]) };
    let mut out = vec![];
    for line in text[at + 10..].lines().map(str::trim).filter(|l| !l.is_empty()) {
        match line.strip_prefix('[').and_then(|l| l.split_once("] ")) {
            Some((n, url)) if url.starts_with("http") => out.push((n, url)),
            _ => return (text, vec![]),
        }
    }
    if out.is_empty() {
        return (text, vec![]);
    }
    (text[..at].trim_end(), out)
}

fn site(url: &str) -> &str {
    let host = url.split("://").nth(1).unwrap_or(url).split(['/', '?', '#']).next().unwrap_or(url);
    host.strip_prefix("www.").unwrap_or(host)
}

fn took(secs: f32) -> String {
    let s = secs.round() as u64;
    if s < 60 {
        format!("{} s", s.max(1))
    } else {
        format!("{} min {:02} s", s / 60, s % 60)
    }
}

fn file_icon(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => icon::IMAGE,
        "mp3" | "wav" | "m4a" | "flac" | "ogg" | "opus" => icon::MUSIC_NOTE,
        "mp4" | "mkv" | "mov" | "webm" | "avi" => icon::FILM_STRIP,
        "pdf" => icon::FILE_PDF,
        "py" | "rs" | "js" | "ts" | "c" | "cpp" | "h" | "cs" | "java" | "go" | "html" | "css" | "json" | "sh" => icon::FILE_CODE,
        "txt" | "md" | "docx" | "odt" | "csv" => icon::FILE_TEXT,
        _ => icon::FILE,
    }
}

/// A file on a message; returns whether its x was clicked.
fn file_chip(ui: &mut Ui, path: &str, removable: bool) -> bool {
    let p = c();
    let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.into());
    let g = ui.painter().layout_no_wrap(short(&name, 34), regular(13.0), p.text);
    let w = 34.0 + g.size().x + if removable { 30.0 } else { 12.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::hover());
    ui.painter().rect(rect, CornerRadius::same(9), p.surface, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
    ui.painter().text(pos2(rect.left() + 18.0, rect.center().y), Align2::CENTER_CENTER, file_icon(path), regular(17.0), p.accent_text);
    ui.painter().galley(pos2(rect.left() + 32.0, rect.center().y - g.size().y / 2.0), g, p.text);
    let mut gone = false;
    if removable {
        let x = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), Vec2::splat(22.0));
        let hit = ui.interact(x, resp.id.with("x"), Sense::click());
        ui.painter().text(x.center(), Align2::CENTER_CENTER, icon::X, regular(12.0), if hit.hovered() { p.text } else { p.muted });
        gone = hit.on_hover_text("Remove").on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    }
    resp.on_hover_text(path);
    gone
}

/// Something that opens to show more.
fn fold(ui: &mut Ui, icon: &str, title: &str, add: impl FnOnce(&mut Ui)) {
    let p = c();
    let id = ui.make_persistent_id("fold");
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let g = ui.painter().layout_no_wrap(title.to_string(), regular(13.5), Color32::PLACEHOLDER);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 48.0, 26.0), Sense::click());
    let color = if resp.hovered() { p.text } else { p.muted };
    ui.painter().text(pos2(rect.left() + 9.0, rect.center().y), Align2::CENTER_CENTER, icon, regular(16.0), color);
    ui.painter().text(pos2(rect.right() - 12.0, rect.center().y), Align2::CENTER_CENTER, if open { icon::CARET_UP } else { icon::CARET_DOWN }, regular(12.0), color);
    ui.painter().galley(pos2(rect.left() + 23.0, rect.center().y - g.size().y / 2.0), g, color);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    if open {
        ui.add_space(2.0);
        let r = Frame::new().inner_margin(Margin { left: 18, right: 0, top: 2, bottom: 6 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
        let r = r.response.rect;
        ui.painter().rect_filled(Rect::from_min_max(pos2(r.left() + 8.0, r.top()), pos2(r.left() + 10.0, r.bottom() - 4.0)), CornerRadius::same(1), p.border);
    }
}

impl App {
    pub fn chat_view(&mut self, ui: &mut Ui) {
        egui::Panel::top("chat-top")
            .show_separator_line(false)
            .resizable(false)
            .frame(Frame::new().fill(c().bg).inner_margin(Margin { left: 14, right: 14, top: 10, bottom: 8 }))
            .show(ui, |ui| self.chat_top(ui));
        self.model_settings(ui);
        if self.chat().msgs.is_empty() {
            egui::CentralPanel::default().frame(Frame::new().fill(c().bg)).show(ui, |ui| self.home(ui));
            return;
        }
        egui::Panel::bottom("composer")
            .show_separator_line(false)
            .resizable(false)
            .frame(Frame::new().fill(c().bg).inner_margin(Margin { left: 24, right: 24, top: 0, bottom: 10 }))
            .show(ui, |ui| {
                centered(ui, COLUMN, |ui| {
                    self.composer(ui);
                    ui.add_space(6.0);
                    ui.vertical_centered(|ui| ui.label(RichText::new("Local models can be wrong. Check anything important.").size(12.0).color(c().faint)));
                });
            });
        egui::CentralPanel::default().frame(Frame::new().fill(c().bg)).show(ui, |ui| self.messages(ui));
    }

    /// The model settings panel on the right.
    fn model_settings(&mut self, ui: &mut Ui) {
        let Some(model) = self.model.clone().filter(|_| self.panel.open) else { return };
        let backend = self.engine().to_string();
        let ctx = ui.ctx().clone();
        self.panel.ensure_loaded(&self.tx, &ctx, &model, &backend, false);
        let mut engine = None;
        let p = c();
        egui::Panel::right("model-settings")
            .resizable(true)
            .default_size(384.0)
            .size_range(340.0..=560.0)
            .frame(Frame::new().fill(p.surface).inner_margin(Margin { left: 18, right: 12, top: 14, bottom: 8 }))
            .show(ui, |ui| self.panel.ui(ui, &self.tx, &ctx, &model, &self.backend, &backend, &mut engine));
        if let Some(k) = engine {
            self.set_engine(&ctx, &k);
        }
    }

    fn chat_top(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if !(self.prefs.sidebar && self.sidebar_fits(ui.ctx())) {
                if icon_button(ui, icon::SIDEBAR_SIMPLE, "Show the sidebar (Ctrl+B)", false, On::Page).clicked() {
                    self.prefs.sidebar = true;
                    if !self.sidebar_fits(ui.ctx()) {
                        self.panel.open = false;
                    }
                }
                if icon_button(ui, icon::NOTE_PENCIL, "New chat (Ctrl+N)", false, On::Page).clicked() {
                    self.new_chat();
                }
            }
            self.model_picker(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(self.model.is_some(), |ui| {
                    if icon_button(ui, icon::SLIDERS_HORIZONTAL, "Model settings: context length, graphics card, sampling and more (Ctrl+,)", self.panel.open, On::Page).clicked() {
                        self.panel.open = !self.panel.open;
                    }
                });
            });
        });
    }

    fn model_picker(&mut self, ui: &mut Ui) {
        let p = c();
        let name = match &self.model {
            Some(m) => short(models::short_name(m), 44),
            None if !self.models_known => "Looking for models…".into(),
            None => "Get a model".into(),
        };
        let g = ui.painter().layout_no_wrap(name, semibold(14.5), p.text);
        let (rect, chip) = ui.allocate_exact_size(vec2(g.size().x + 38.0, 32.0), Sense::click());
        let enabled = ui.is_enabled();
        chip.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, enabled, "Model"));
        if chip.hovered() || chip.has_focus() || Popup::is_id_open(ui.ctx(), Popup::default_response_id(&chip)) {
            ui.painter().rect_filled(rect, CornerRadius::same(9), p.surface2);
        }
        ui.painter().galley(pos2(rect.left() + 11.0, rect.center().y - g.size().y / 2.0), g, p.text);
        ui.painter().text(pos2(rect.right() - 15.0, rect.center().y), Align2::CENTER_CENTER, icon::CARET_DOWN, regular(12.0), p.muted);
        let chip = chip.on_hover_cursor(egui::CursorIcon::PointingHand);
        if self.models.is_empty() {
            if chip.clicked() {
                self.view = View::Models;
            }
            return;
        }
        let was_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&chip));
        if chip.clicked() && !was_open {
            self.model_search.clear();
        }
        Popup::menu(&chip).width(400.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(388.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            if self.models.len() > 6 {
                let r = ui.add(field(&mut self.model_search, "Search models").desired_width(f32::INFINITY));
                if !was_open {
                    r.request_focus();
                }
                ui.add_space(4.0);
            }
            let q = self.model_search.trim().to_lowercase();
            let mut pick = None;
            egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                let mut any = false;
                for m in self.models.iter().filter(|m| q.is_empty() || m.name.to_lowercase().contains(&q)) {
                    any = true;
                    if self.model_row(ui, m).clicked() {
                        pick = Some(m.name.clone());
                    }
                }
                if !any {
                    note(ui, "No model by that name.");
                }
            });
            if let Some(m) = pick {
                self.pick_model(&m);
                self.focus_input = true;
                ui.close();
            }
            ui.add_space(3.0);
            rule(ui);
            ui.add_space(3.0);
            if menu_item(ui, icon::DOWNLOAD_SIMPLE, "Get more models", false).clicked() {
                self.view = View::Models;
                ui.close();
            }
            if self.loaded().is_some() && menu_item(ui, icon::EJECT, "Free the loaded model's memory", false).clicked() {
                self.free_memory(ui.ctx());
                ui.close();
            }
        });
    }

    fn model_row(&self, ui: &mut Ui, m: &Model) -> egui::Response {
        let p = c();
        let on = self.model.as_ref() == Some(&m.name);
        let (level, how, words) = self.fit(m.size_gb);
        let details = Self::details(m);
        let two = !details.is_empty() || !words.is_empty();
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), if two { 52.0 } else { 40.0 }), Sense::click());
        let enabled = ui.is_enabled();
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListBoxOption, enabled, on, &m.name));
        if on || resp.hovered() || resp.has_focus() {
            ui.painter().rect_filled(rect, CornerRadius::same(9), if resp.hovered() || resp.has_focus() { p.hover } else { p.surface2 });
        }
        let g = Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), if two { vec2(20.0, 30.0) } else { vec2(17.0, 25.0) });
        paint_glass(ui.painter(), g, level, how, p.muted, None);
        let mut right = rect.right() - 12.0;
        if on {
            ui.painter().text(pos2(right - 8.0, rect.center().y), Align2::CENTER_CENTER, icon::CHECK, regular(17.0), p.accent_text);
            right -= 28.0;
        }
        if self.loaded() == Some(m.name.as_str()) {
            let r = ui.painter().text(pos2(right, rect.center().y), Align2::RIGHT_CENTER, "Loaded", semibold(12.0), p.green);
            right = r.left() - 10.0;
        }
        let x = rect.left() + 46.0;
        let y = rect.center().y;
        text_cut(ui.painter(), pos2(x, if two { y - 9.0 } else { y }), right - x, models::short_name(&m.name), semibold(14.0), p.text);
        if two {
            let color = match how {
                Pour::Fits => p.green,
                Pour::Spills => p.amber,
                _ => p.faint,
            };
            let r = text_cut(ui.painter(), pos2(x, y + 11.0), right - x, &details, regular(12.5), p.muted);
            let gap = if details.is_empty() { 0.0 } else { 10.0 };
            if right - r.right() - gap > 40.0 {
                text_cut(ui.painter(), pos2(r.right() + gap, y + 11.0), right - r.right() - gap, words, regular(12.5), color);
            }
        }
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if models::short_name(&m.name) != m.name {
            resp.on_hover_text(&m.name)
        } else {
            resp
        }
    }

    // ---- an empty chat -----------------------------------------------------------------

    fn home(&mut self, ui: &mut Ui) {
        let p = c();
        let area = ui.max_rect();
        if let Some(t) = self.home_since.filter(|_| motion()) {
            // a glass being poured; once, then nothing moves
            if bubbles(&ui.painter().with_clip_rect(area), area, t.elapsed().as_secs_f32()) {
                ui.ctx().request_repaint_after(Duration::from_millis(33));
            } else {
                self.home_since = None;
            }
        }
        let empty = self.models_known && self.models.is_empty();
        egui::ScrollArea::vertical().id_salt("home").auto_shrink([false, false]).show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(28, 0)).show(ui, |ui| {
                centered(ui, if empty { 560.0 } else { COLUMN }, |ui| {
                    ui.add_space((area.height() * if empty { 0.16 } else { 0.27 }).max(20.0));
                    if empty {
                        self.first_model(ui);
                        return;
                    }
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("Ask away.").font(display(46.0)));
                        let line = match &self.model {
                            Some(m) => format!("{} answers from this PC, even offline.", models::short_name(m)),
                            None => "Finding the models on this PC…".into(),
                        };
                        ui.label(RichText::new(line).size(15.0).color(p.muted));
                    });
                    ui.add_space(20.0);
                    self.composer(ui);
                    ui.add_space(12.0);
                    self.starters(ui);
                    ui.add_space(24.0);
                });
            });
        });
    }

    fn starters(&mut self, ui: &mut Ui) {
        let p = c();
        let sizes: Vec<_> = STARTERS.iter().map(|(_, label, _)| ui.painter().layout_no_wrap(label.to_string(), regular(13.5), Color32::PLACEHOLDER)).collect();
        let width = |n: usize| sizes[..n].iter().map(|g| g.size().x + 46.0).sum::<f32>() + 8.0 * (n as f32 - 1.0);
        let n = (1..=STARTERS.len()).rev().find(|n| width(*n) <= ui.available_width()).unwrap_or(1);
        let left = ((ui.available_width() - width(n)) / 2.0).max(0.0);
        let mut hit = None;
        ui.horizontal(|ui| {
            ui.add_space(left);
            for (i, g) in sizes.into_iter().take(n).enumerate() {
                let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 46.0, 34.0), Sense::click());
                let enabled = ui.is_enabled();
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, STARTERS[i].1));
                let hot = resp.hovered() || resp.has_focus();
                ui.painter().rect(rect, CornerRadius::same(17), if hot { p.surface2 } else { p.bg }, Stroke::new(1.0_f32, if hot { p.faint } else { p.border }), egui::StrokeKind::Inside);
                ui.painter().text(pos2(rect.left() + 21.0, rect.center().y), Align2::CENTER_CENTER, STARTERS[i].0, regular(16.0), p.accent_text);
                ui.painter().galley(pos2(rect.left() + 34.0, rect.center().y - g.size().y / 2.0), g, if hot { p.text } else { p.muted });
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    hit = Some(i);
                }
            }
        });
        if let Some(i) = hit {
            if STARTERS[i].2.is_empty() {
                self.pick_files();
                if !self.attachments.is_empty() && self.input.is_empty() {
                    self.input = "Summarize this for me.".into();
                }
            } else {
                self.input = STARTERS[i].2.into();
            }
            self.focus_input = true;
        }
    }

    /// No model yet: get the one that suits this PC.
    fn first_model(&mut self, ui: &mut Ui) {
        let p = c();
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("First, a model.").font(display(40.0)));
            note(ui, "It's one download. After that everything runs on this PC, even offline.");
        });
        ui.add_space(20.0);
        if self.pull.running {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    fizzing(ui, vec2(34.0, 50.0));
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.add_space(2.0);
                        ui.add(egui::Label::new(RichText::new(self.pull.title()).font(semibold(15.0))).truncate());
                        progress(ui, self.pull.frac, ui.available_width(), p.surface2, p.accent);
                        ui.add(egui::Label::new(RichText::new(&self.pull.log).size(12.5).color(p.muted)).truncate());
                    });
                });
            });
            return;
        }
        if self.pull.failed || !self.models_error.is_empty() {
            let (title, text) = if self.pull.failed { (format!("Couldn't get {}", file_name(&self.pull.spec)), self.pull.log.clone()) } else { ("The engine didn't answer".into(), self.models_error.clone()) };
            models::error_box(ui, &title, &text);
            ui.add_space(6.0);
        }
        let best = self.recommend.as_ref().and_then(|r| {
            let name = r["recommended"].as_str()?;
            r["models"].as_array()?.iter().find(|m| m["model"] == name).cloned()
        });
        let mut start = None;
        if let Some(m) = best {
            let name = m["model"].as_str().unwrap_or("").to_string();
            let size = m["size_gb"].as_f64().unwrap_or(0.0) as f32;
            let (level, how, words) = self.fit(size);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    glass(ui, vec2(34.0, 50.0), level, how);
                    ui.add_space(6.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button_sized(ui, Kind::Primary, icon::DOWNLOAD_SIMPLE, &format!("Download, {}", models::gb(size)), vec2(0.0, 38.0)).clicked() {
                            start = Some(name.clone());
                        }
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.add_space(5.0);
                            ui.label(RichText::new(&name).font(semibold(16.0)));
                            models::fit_line(ui, m["note"].as_str().unwrap_or(""), how, words);
                        });
                    });
                });
            });
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if button(ui, Kind::Plain, icon::FILE, "Use a file I have").on_hover_text("Pick a .gguf model file. It runs where it is, without copying it.").clicked() {
                start = models::pick_model_file();
            }
            if button(ui, Kind::Ghost, "", "See every model").clicked() {
                self.view = View::Models;
            }
            if !self.models_error.is_empty() && button(ui, Kind::Ghost, icon::ARROW_CLOCKWISE, "Look again").clicked() {
                self.refresh(ui.ctx());
            }
        });
        if let Some(s) = start {
            self.start_pull(ui.ctx(), s);
        }
    }

    // ---- the messages ------------------------------------------------------------------

    fn messages(&mut self, ui: &mut Ui) {
        let i = self.index();
        let id = self.chats[i].id;
        let mut parsed = std::mem::take(&mut self.parsed);
        parsed.retain(|k, _| k.0 == id);
        let mut act = None;
        let jump = self.to_bottom > 0;
        if jump {
            self.to_bottom -= 1;
            ui.ctx().request_repaint();
        }
        let n = self.chats[i].msgs.len();
        let live = self.answering.as_ref().is_some_and(|a| a.chat == id);
        let area = ui.max_rect();
        let out = egui::ScrollArea::vertical().id_salt(("chat", id)).stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(24, 0)).show(ui, |ui| {
                centered(ui, COLUMN, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add_space(18.0);
                    for k in 0..n {
                        let m = &self.chats[i].msgs[k];
                        let hash = egui::util::hash((&m.text, &m.files, &m.error, &m.note, m.secs.to_bits(), k + 1 == n));
                        let seen = parsed.entry((id, k)).or_default();
                        if seen.hash != hash {
                            let body = split_sources(store::split_thinking(&m.text).1).0;
                            let blocks = if m.who == Who::Ai { markdown::parse(body) } else { vec![] };
                            *seen = Seen { hash, blocks: blocks.into(), size: None };
                        }
                        let key = (ui.available_width(), ui.pixels_per_point());
                        let known = seen.size.filter(|s| (s.0, s.1) == key && !(live && k + 1 == n)).map(|s| s.2);
                        ui.push_id(k, |ui| {
                            let top = ui.cursor().top();
                            // far above or below the window: keep its place, skip the work
                            if let Some(h) = known.filter(|h| top + h < ui.clip_rect().top() - 200.0 || top > ui.clip_rect().bottom() + 200.0) {
                                ui.allocate_space(vec2(1.0, h));
                                return;
                            }
                            let blocks = seen.blocks.clone();
                            let a = if m.who == Who::Me { self.mine(ui, m, k) } else { self.theirs(ui, m, &blocks, k + 1 == n, live && k + 1 == n) };
                            act = a.or(act.take());
                            seen.size = Some((key.0, key.1, ui.min_rect().height()));
                        });
                    }
                    ui.add_space(20.0);
                    if jump {
                        ui.scroll_to_cursor_animation(Some(Align::BOTTOM), egui::style::ScrollAnimation::none());
                    }
                });
            });
        });
        self.parsed = parsed;
        // back to the newest words
        let below = out.content_size.y - out.state.clamped_offset().y - out.inner_rect.height();
        if below > 140.0 {
            let r = Rect::from_center_size(pos2(area.center().x, area.bottom() - 26.0), Vec2::splat(36.0));
            let hit = ui.interact(r, ui.scope_id().with("newest"), Sense::click());
            let p = c();
            ui.painter().rect(r, CornerRadius::same(18), if hit.hovered() { p.hover } else { p.surface2 }, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, icon::ARROW_DOWN, regular(17.0), p.text);
            if hit.on_hover_text("Go to the end").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.to_bottom = 3;
            }
        }
        match act {
            Some(Act::Copy(t)) => ui.ctx().copy_text(t),
            Some(Act::Edit(k)) => {
                let m = &self.chats[i].msgs[k];
                self.input = m.text.clone();
                self.attachments = m.files.iter().map(PathBuf::from).collect();
                self.editing = Some(k);
                self.focus_input = true;
            }
            Some(Act::Regenerate) => self.regenerate(ui.ctx()),
            None => {}
        }
    }

    /// A message of the person's: a bubble on the right.
    fn mine(&self, ui: &mut Ui, m: &Msg, k: usize) -> Option<Act> {
        let p = c();
        let mut act = None;
        let full = ui.available_width();
        let top = ui.cursor().top();
        for f in &m.files {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| file_chip(ui, f, false));
            ui.add_space(6.0);
        }
        let dim = self.editing.is_some_and(|e| k > e);
        let format = egui::TextFormat { font_id: regular(15.0), color: if dim { p.faint } else { p.text }, line_height: Some(22.0), ..Default::default() };
        let mut job = egui::text::LayoutJob::single_section(m.text.clone(), format);
        job.wrap.max_width = full * 0.8 - 32.0;
        let text = ui.painter().layout_job(job.clone());
        let size = text.size() + vec2(33.0, 22.0);
        let (row, _) = ui.allocate_exact_size(vec2(full, size.y), Sense::hover());
        let bubble = Rect::from_min_size(pos2(row.right() - size.x, row.top()), size);
        ui.painter().rect_filled(bubble, CornerRadius { nw: 18, ne: 18, sw: 18, se: 5 }, if self.editing == Some(k) { p.accent_soft } else { p.surface2 });
        ui.new_child(UiBuilder::new().max_rect(bubble.shrink2(vec2(16.0, 11.0)))).add(egui::Label::new(job).wrap());
        // copy and edit, while the pointer is here
        let (tools, _) = ui.allocate_exact_size(vec2(full, 34.0), Sense::hover());
        let zone = Rect::from_min_max(pos2(row.left(), top), tools.max);
        if ui.rect_contains_pointer(zone) {
            let mut ui = ui.new_child(UiBuilder::new().max_rect(tools.translate(vec2(0.0, 2.0))).layout(Layout::right_to_left(Align::Min)));
            ui.spacing_mut().item_spacing.x = 0.0;
            if self.answering.is_none() && icon_button(&mut ui, icon::PENCIL_SIMPLE, "Edit and send again", false, On::Page).clicked() {
                act = Some(Act::Edit(k));
            }
            if markdown::copy_button(&mut ui, "copy", "Copy") {
                act = Some(Act::Copy(m.text.clone()));
            }
        }
        act
    }

    /// An answer: the full width of the column, no bubble.
    fn theirs(&self, ui: &mut Ui, m: &Msg, blocks: &[markdown::Block], last: bool, live: bool) -> Option<Act> {
        let p = c();
        let mut act = None;
        let (think, rest) = store::split_thinking(&m.text);
        let (body, sources) = split_sources(rest);
        if let Some(t) = think.filter(|t| !t.is_empty()) {
            let title = if live && body.is_empty() { "Thinking…" } else { "What it was thinking" };
            fold(ui, icon::BRAIN, title, |ui| {
                ui.add(egui::Label::new(RichText::new(t).size(13.5).color(p.muted)).wrap());
            });
            ui.add_space(8.0);
        }
        if !body.is_empty() {
            ui.push_id("body", |ui| markdown::show(ui, blocks));
        }
        if live {
            if !body.is_empty() {
                ui.add_space(12.0);
            }
            self.waiting(ui, body.is_empty());
        }
        if !sources.is_empty() {
            ui.add_space(14.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (n, url) in sources {
                    let g = ui.painter().layout_no_wrap(format!("{n}  {}", short(site(url), 32)), regular(12.5), p.muted);
                    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 20.0, 26.0), Sense::click());
                    ui.painter().rect(r, CornerRadius::same(13), if resp.hovered() { p.surface2 } else { p.surface }, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
                    ui.painter().galley(pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0), g, p.muted);
                    if resp.on_hover_text(url).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                    }
                }
            });
        }
        if let Some(e) = m.error.as_deref().filter(|_| !live) {
            if !m.text.is_empty() {
                ui.add_space(12.0);
            }
            if e == STOPPED {
                ui.label(RichText::new("You stopped this answer.").size(13.5).color(p.faint));
            } else {
                models::error_box(ui, if body.is_empty() { "No answer this time" } else { "The answer was cut off" }, &capitalize(e));
            }
            if last {
                ui.add_space(8.0);
                if button(ui, Kind::Plain, icon::ARROW_CLOCKWISE, "Try again").clicked() {
                    act = Some(Act::Regenerate);
                }
            }
        }
        if let Some(why) = m.note.as_deref().filter(|_| !live) {
            ui.add_space(12.0);
            ui.label(RichText::new(why).size(13.5).color(p.muted));
        }
        if !live && !body.is_empty() {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if markdown::copy_button(ui, "copy", "Copy the answer") {
                    act = Some(Act::Copy(body.to_string()));
                }
                if last && m.error.is_none() && self.answering.is_none() && icon_button(ui, icon::ARROW_CLOCKWISE, "Answer again", false, On::Page).clicked() {
                    act = Some(Act::Regenerate);
                }
                if !m.model.is_empty() {
                    ui.add_space(8.0);
                    let time = if m.secs > 0.0 { format!(", {}", took(m.secs)) } else { String::new() };
                    ui.label(RichText::new(format!("{}{time}", short(models::short_name(&m.model), 40))).size(12.5).color(p.faint));
                }
            });
        }
        ui.add_space(20.0);
        act
    }

    /// What's happening until the first word, and that it's still going after it.
    fn waiting(&self, ui: &mut Ui, no_words: bool) {
        let p = c();
        let Some(a) = &self.answering else { return };
        let secs = a.since.elapsed().as_secs();
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        if !no_words {
            fizzing(ui, vec2(15.0, 22.0));
            return;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            fizzing(ui, vec2(28.0, 42.0));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let loading = self.loaded().is_none();
                let what = if !self.progress.is_empty() { self.progress.clone() } else if loading { "Loading the model…".into() } else { "Thinking…".into() };
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(RichText::new(what).size(14.5));
                    if secs >= 2 {
                        ui.label(RichText::new(took(secs as f32)).size(13.0).color(p.faint));
                    }
                });
                if secs >= 15 && loading {
                    ui.label(RichText::new("The first answer is the slowest, because the model has to load from disk.").size(13.0).color(p.muted));
                }
            });
        });
    }

    // ---- the composer ------------------------------------------------------------------

    fn composer(&mut self, ui: &mut Ui) {
        let p = c();
        let id = egui::Id::unique("composer-input");
        let focused = ui.memory(|m| m.has_focus(id));
        let busy_here = self.answering.as_ref().is_some_and(|a| a.chat == self.cur);
        let mut send = false;
        if self.editing.is_some() {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new(icon::PENCIL_SIMPLE).size(15.0).color(p.accent_text));
                ui.label(RichText::new("Sending replaces this message and everything after it.").size(13.0).color(p.muted));
                if button(ui, Kind::Ghost, "", "Cancel").clicked() {
                    self.editing = None;
                    self.input.clear();
                    self.attachments.clear();
                }
            });
        }
        let edge = if focused { p.accent_text.gamma_multiply(0.75) } else { p.border };
        Frame::new()
            .fill(if is_light() { Color32::WHITE } else { p.surface })
            .stroke(Stroke::new(1.0_f32, edge))
            .corner_radius(CornerRadius::same(20))
            .inner_margin(Margin { left: 10, right: 10, top: 8, bottom: 9 })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                if !self.attachments.is_empty() {
                    let mut gone = None;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for (i, f) in self.attachments.iter().enumerate() {
                            if file_chip(ui, &f.to_string_lossy(), true) {
                                gone = Some(i);
                            }
                        }
                    });
                    if let Some(i) = gone {
                        self.attachments.remove(i);
                    }
                }
                let hint = if self.chat().msgs.is_empty() { "Ask anything, or drop in a file" } else { "Reply" };
                egui::ScrollArea::vertical().id_salt("composer-scroll").max_height(200.0).scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded).show(ui, |ui| {
                    let edit = ui.add(
                        TextEdit::multiline(&mut self.input)
                            .id(id)
                            .hint_text(RichText::new(hint).color(p.faint))
                            .desired_rows(1)
                            .desired_width(f32::INFINITY)
                            .frame(Frame::new().inner_margin(Margin::symmetric(8, 6)))
                            .font(regular(15.0))
                            // Enter sends
                            .return_key(egui::KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)),
                    );
                    if std::mem::take(&mut self.focus_input) {
                        edit.request_focus();
                        let mut s = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
                        s.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(self.input.chars().count()))));
                        s.store(ui.ctx(), id);
                    }
                    send = edit.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift);
                });
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 36.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_height(36.0);
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if icon_button(ui, icon::PAPERCLIP, "Attach images, documents, audio or video. You can also drop files on the window.", false, On::Page).clicked() {
                        self.pick_files();
                        self.focus_input = true;
                    }
                    if pill(ui, self.web, icon::GLOBE, "Web search", false).on_hover_text("Search the web first and answer with sources").clicked() {
                        self.web = !self.web;
                        self.focus_input = true;
                    }
                    let now = PRESETS.iter().find(|x| x.0 == self.prefs.preset).unwrap_or(&PRESETS[1]);
                    let style = pill(ui, false, icon::THERMOMETER, now.1, true).on_hover_text("How freely the model answers");
                    Popup::menu(&style).width(250.0).show(|ui| {
                        for (key, name, about) in PRESETS {
                            if choice(ui, name, about, key == now.0).clicked() {
                                self.prefs.preset = key.into();
                                self.focus_input = true;
                                ui.close();
                            }
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
                        let has = !self.input.trim().is_empty() || !self.attachments.is_empty();
                        let ready = has && self.answering.is_none() && self.model.is_some();
                        let enabled = busy_here || ready;
                        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, if busy_here { "Stop" } else { "Send" }));
                        let hot = resp.hovered() && enabled;
                        let (fill, color) = if busy_here {
                            (if hot { p.hover } else { p.surface2 }, p.text)
                        } else if ready {
                            (if hot { p.accent_hover } else { p.accent }, Color32::WHITE)
                        } else {
                            (p.surface2, p.faint)
                        };
                        ui.painter().circle_filled(rect.center(), 18.0, fill);
                        if resp.has_focus() {
                            ui.painter().circle_stroke(rect.center(), 20.0, Stroke::new(2.0_f32, p.accent_text));
                        }
                        if busy_here {
                            ui.painter().text(rect.center(), Align2::CENTER_CENTER, phosphor::fill::STOP, egui::FontId::new(16.0, phosphor::fill::family()), color);
                        } else {
                            ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon::ARROW_UP, regular(19.0), color);
                        }
                        let clicked = resp.clicked();
                        let tip = if busy_here {
                            "Stop (Esc)"
                        } else if self.answering.is_some() {
                            "Another chat is still getting its answer"
                        } else {
                            "Send (Enter). Shift+Enter starts a new line."
                        };
                        let resp = resp.on_hover_text(tip);
                        if enabled {
                            resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                        if busy_here && clicked {
                            self.stop_answer();
                        }
                        send = !busy_here && ready && (clicked || send);
                    });
                });
            });
        if send {
            self.send(ui.ctx());
            self.focus_input = true;
        }
    }
}

/// A choice in a menu with a line that explains it.
pub fn choice(ui: &mut Ui, title: &str, about: &str, on: bool) -> egui::Response {
    let p = c();
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, on, title));
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect, CornerRadius::same(8), p.surface2);
    }
    ui.painter().text(pos2(rect.left() + 12.0, rect.center().y - 9.0), Align2::LEFT_CENTER, title, semibold(13.5), p.text);
    text_cut(ui.painter(), pos2(rect.left() + 12.0, rect.center().y + 9.0), rect.width() - 48.0, about, regular(12.5), p.muted);
    if on {
        ui.painter().text(pos2(rect.right() - 18.0, rect.center().y), Align2::CENTER_CENTER, icon::CHECK, regular(16.0), p.accent_text);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_are_split_off() {
        let (body, s) = split_sources("It rained [1].\n\nSources:\n[1] https://www.example.com/a?b\n[2] https://x.org\n");
        assert_eq!(body, "It rained [1].");
        assert_eq!(s, [("1", "https://www.example.com/a?b"), ("2", "https://x.org")]);
        assert_eq!(site(s[0].1), "example.com");
        // a list the model wrote itself stays in the answer
        let own = "Read more.\nSources:\n- a book\n";
        assert_eq!(split_sources(own), (own, vec![]));
    }

    #[test]
    fn times_read_well() {
        assert_eq!(took(0.2), "1 s");
        assert_eq!(took(12.4), "12 s");
        assert_eq!(took(75.0), "1 min 15 s");
    }
}
