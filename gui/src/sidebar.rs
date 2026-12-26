//! The sidebar: every chat, and the way to the Models and Settings pages.
use crate::*;
use eframe::egui::{Align, Frame, Layout, Margin, Popup, TextEdit};

const WIDTH: f32 = 258.0;

enum Act {
    Open(u64),
    Rename(u64),
    Named(Option<String>),
    Pin(u64),
    Copy(u64),
    Delete(u64),
}

/// The heading a chat is listed under.
fn group(chat: &Chat, today: chrono::NaiveDate) -> &'static str {
    if chat.pinned {
        return "Pinned";
    }
    let Some(t) = chrono::DateTime::from_timestamp_millis(chat.when() as i64) else { return "Older" };
    match (today - t.with_timezone(&chrono::Local).date_naive()).num_days() {
        ..=0 => "Today",
        1 => "Yesterday",
        2..=7 => "Last 7 days",
        8..=30 => "Last 30 days",
        _ => "Older",
    }
}

const GROUPS: [&str; 6] = ["Pinned", "Today", "Yesterday", "Last 7 days", "Last 30 days", "Older"];

impl App {
    /// Whether the window is wide enough for the sidebar next to the page.
    pub fn sidebar_fits(&self, ctx: &egui::Context) -> bool {
        let panel = self.panel.open && self.view == View::Chat && self.model.is_some();
        ctx.viewport_rect().width() > if panel { 1000.0 } else { 600.0 }
    }

    pub fn sidebar(&mut self, ui: &mut Ui) {
        let mut open = self.prefs.sidebar && self.sidebar_fits(ui.ctx());
        egui::Panel::left("sidebar")
            .exact_size(WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(c().side).inner_margin(Margin { left: 10, right: 10, top: 12, bottom: 8 }))
            .show_collapsible(ui, &mut open, |ui| {
                // the sidebar keeps its own colours in both themes
                let p = c();
                let v = ui.visuals_mut();
                v.text_edit_bg_color = Some(p.side_hover);
                v.override_text_color = Some(p.side_text);
                v.weak_text_color = Some(p.side_faint);
                v.selection.bg_fill = p.accent;
                for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
                    w.bg_stroke = Stroke::NONE;
                }
                self.sidebar_top(ui);
                egui::Panel::bottom("sidebar-foot")
                    .show_separator_line(false)
                    .resizable(false)
                    .frame(Frame::new().inner_margin(Margin { left: 0, right: 0, top: 8, bottom: 0 }))
                    .show(ui, |ui| self.sidebar_foot(ui));
                self.chat_list(ui);
            });
    }

    fn sidebar_top(&mut self, ui: &mut Ui) {
        let p = c();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            ui.add_space(4.0);
            if let Some(t) = &self.mark {
                ui.add(egui::Image::new(t).fit_to_exact_size(Vec2::splat(27.0)));
            }
            ui.label(RichText::new("CherryCola").font(display(20.0)).color(p.side_text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, icon::SIDEBAR_SIMPLE, "Hide the sidebar (Ctrl+B)", false, On::Sidebar).clicked() {
                    self.prefs.sidebar = false;
                }
            });
        });
        ui.add_space(8.0);
        let blank = self.view == View::Chat && self.chat().msgs.is_empty();
        if row(ui, icon::NOTE_PENCIL, "New chat", blank).on_hover_text("Ctrl+N").clicked() {
            self.new_chat();
        }
        ui.add_space(4.0);
        let id = egui::Id::unique("chat-search");
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        let edit = TextEdit::singleline(&mut self.search)
            .id(id)
            .hint_text(RichText::new("Search chats").color(p.side_faint))
            .margin(Margin { left: 38, right: 30, top: 8, bottom: 8 })
            .text_color(p.side_text)
            .desired_width(rect.width());
        let r = ui.put(rect, edit);
        ui.painter().text(pos2(rect.left() + 20.0, rect.center().y), Align2::CENTER_CENTER, icon::MAGNIFYING_GLASS, regular(16.0), p.side_muted);
        if std::mem::take(&mut self.focus_search) {
            r.request_focus();
        }
        if !self.search.is_empty() {
            let x = Rect::from_center_size(pos2(rect.right() - 17.0, rect.center().y), Vec2::splat(24.0));
            let hit = ui.interact(x, id.with("clear"), Sense::click());
            paint_icon_button(ui, x, &hit, icon::X, false, On::Sidebar);
            if hit.on_hover_text("Clear").clicked() || (r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape))) {
                self.search.clear();
            }
        }
        ui.add_space(4.0);
    }

    fn chat_list(&mut self, ui: &mut Ui) {
        let p = c();
        let today = chrono::Local::now().date_naive();
        let q = self.search.trim().to_lowercase();
        let mut act = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let listed: Vec<(usize, &str)> = self
                .chats
                .iter()
                .enumerate()
                .filter(|(_, c)| !c.msgs.is_empty() && (q.is_empty() || c.matches(&q)))
                .map(|(i, c)| (i, group(c, today)))
                .collect();
            if listed.is_empty() {
                ui.add_space(14.0);
                let text = if q.is_empty() { "Your chats will be listed here.".to_string() } else { format!("No chat mentions \u{201c}{}\u{201d}.", self.search.trim()) };
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.add(egui::Label::new(RichText::new(text).size(13.0).color(p.side_muted)).wrap());
                });
                return;
            }
            for name in GROUPS {
                let mut first = true;
                for (i, _) in listed.iter().filter(|(_, g)| *g == name) {
                    if std::mem::take(&mut first) {
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.add_space(10.0);
                            ui.label(RichText::new(name).size(12.0).color(p.side_faint));
                        });
                        ui.add_space(2.0);
                    }
                    let id = self.chats[*i].id;
                    ui.push_id(id, |ui| {
                        if let Some(a) = self.chat_row(ui, *i) {
                            act = Some(a);
                        }
                    });
                }
            }
            ui.add_space(12.0);
        });
        match act {
            Some(Act::Open(id)) => self.open_chat(id),
            Some(Act::Rename(id)) => {
                let title = self.chats.iter().find(|c| c.id == id).map(|c| c.title.clone()).unwrap_or_default();
                self.renaming = Some((id, title));
            }
            Some(Act::Named(name)) => {
                if let (Some((id, _)), Some(name)) = (self.renaming.take(), name.filter(|n| !n.trim().is_empty())) {
                    if let Some(c) = self.chats.iter_mut().find(|c| c.id == id) {
                        c.title = name.trim().to_string();
                        store::save(c);
                    }
                }
            }
            Some(Act::Pin(id)) => {
                if let Some(c) = self.chats.iter_mut().find(|c| c.id == id) {
                    c.pinned = !c.pinned;
                    store::save(c);
                }
            }
            Some(Act::Copy(id)) => {
                if let Some(c) = self.chats.iter().find(|c| c.id == id) {
                    ui.ctx().copy_text(c.markdown());
                    self.say("Copied the chat as Markdown.", false);
                }
            }
            Some(Act::Delete(id)) => self.delete_chat(id),
            None => {}
        }
    }

    fn chat_row(&mut self, ui: &mut Ui, i: usize) -> Option<Act> {
        let p = c();
        let (id, pinned) = (self.chats[i].id, self.chats[i].pinned);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
        let mut act = None;

        if let Some((_, text)) = self.renaming.as_mut().filter(|(r, _)| *r == id) {
            let edit_id = ui.scope_id().with("rename");
            let r = ui.put(rect, TextEdit::singleline(text).id(edit_id).margin(Margin::symmetric(9, 8)).text_color(p.side_text).desired_width(rect.width()));
            let cancel = ui.input(|i| i.key_pressed(Key::Escape));
            if r.lost_focus() {
                return Some(Act::Named((!cancel).then(|| text.clone())));
            }
            if !r.has_focus() {
                r.request_focus();
                let mut s = egui::text_edit::TextEditState::load(ui.ctx(), edit_id).unwrap_or_default();
                s.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()))));
                s.store(ui.ctx(), edit_id);
            }
            return None;
        }

        let title = &self.chats[i].title;
        let open = self.view == View::Chat && self.cur == id;
        let enabled = ui.is_enabled();
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListBoxOption, enabled, open, title));
        let dots = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), Vec2::splat(26.0));
        let menu = ui.interact(dots, ui.scope_id().with("menu"), Sense::click());
        let menu_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&menu));
        let hot = ui.rect_contains_pointer(rect) || menu_open || resp.has_focus();
        if open || hot {
            ui.painter().rect_filled(rect, CornerRadius::same(9), if open { p.side_active } else { p.side_hover });
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.5_f32, p.side_muted), egui::StrokeKind::Inside);
        }
        let answering = self.answering.as_ref().is_some_and(|a| a.chat == id);
        let tail = if hot || answering || pinned { 36.0 } else { 10.0 };
        text_cut(ui.painter(), pos2(rect.left() + 10.0, rect.center().y), rect.width() - 10.0 - tail, title, regular(13.5), p.side_text);
        if hot {
            paint_icon_button(ui, dots, &menu, icon::DOTS_THREE, menu_open, On::Sidebar);
        } else if answering {
            let g = Rect::from_center_size(dots.center(), vec2(13.0, 18.0));
            let t = motion().then(|| ui.input(|i| i.time));
            paint_glass(ui.painter(), g, 0.8, Pour::Fits, p.side_muted, t);
        } else if pinned {
            ui.painter().text(dots.center(), Align2::CENTER_CENTER, phosphor::fill::PUSH_PIN, egui::FontId::new(13.0, phosphor::fill::family()), p.side_faint);
        }
        let mut rows = |ui: &mut Ui| {
            let pick = |ui: &mut Ui, icon, text, danger, a: Act, act: &mut Option<Act>| {
                if menu_item(ui, icon, text, danger).clicked() {
                    *act = Some(a);
                    ui.close();
                }
            };
            page_colours(ui);
            pick(ui, icon::PENCIL_SIMPLE, "Rename", false, Act::Rename(id), &mut act);
            pick(ui, icon::PUSH_PIN, if pinned { "Unpin" } else { "Pin to the top" }, false, Act::Pin(id), &mut act);
            pick(ui, icon::COPY, "Copy as Markdown", false, Act::Copy(id), &mut act);
            pick(ui, icon::TRASH, "Delete", true, Act::Delete(id), &mut act);
        };
        Popup::menu(&menu).width(200.0).show(&mut rows);
        resp.context_menu(&mut rows);
        if resp.double_clicked() {
            act = Some(Act::Rename(id));
        } else if resp.clicked() {
            act = Some(Act::Open(id));
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        act
    }

    fn sidebar_foot(&mut self, ui: &mut Ui) {
        let p = c();
        ui.spacing_mut().item_spacing.y = 2.0;
        if self.pull.running {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(rect, CornerRadius::same(9), p.side_hover);
            }
            let pct = self.pull.frac.map(|f| format!("{:.0}%", f * 100.0)).unwrap_or_default();
            let y = rect.top() + 15.0;
            let r = ui.painter().text(pos2(rect.right() - 10.0, y), Align2::RIGHT_CENTER, pct, regular(12.5), p.side_muted);
            text_cut(ui.painter(), pos2(rect.left() + 10.0, y), r.left() - rect.left() - 18.0, &self.pull.title(), regular(12.5), p.side_text);
            let bar = Rect::from_min_max(pos2(rect.left() + 10.0, rect.top() + 30.0), pos2(rect.right() - 10.0, rect.top() + 36.0));
            progress(&mut ui.new_child(egui::UiBuilder::new().max_rect(bar)), self.pull.frac, bar.width(), p.side_active, p.accent_hover);
            if resp.on_hover_text("Open the Models page").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.view = View::Models;
            }
        }
        if row(ui, icon::CUBE, "Models", self.view == View::Models).on_hover_text("Ctrl+M").clicked() {
            self.view = View::Models;
        }
        if row(ui, icon::GEAR, "Settings", self.view == View::Settings).clicked() {
            self.view = View::Settings;
        }
        ui.add_space(4.0);
        let (color, text, tip) = self.engine_line();
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        ui.painter().circle_filled(pos2(rect.left() + 20.0, rect.center().y), 4.0, color);
        text_cut(ui.painter(), pos2(rect.left() + 38.0, rect.center().y), rect.width() - 44.0, &text, regular(12.5), p.side_muted);
        resp.on_hover_text(tip);
    }

    /// (colour, short text, explanation) for the engine at the bottom.
    fn engine_line(&self) -> (Color32, String, String) {
        let p = c();
        let Some(s) = &self.status else { return (p.side_faint, "Finding the engine…".into(), "Looking for what runs models on this PC.".into()) };
        let name = engine_name(self.engine());
        if s["reachable"] != true {
            return (p.amber, format!("{name} isn't running"), format!("{name} runs your models. It starts by itself when you send a message; Settings lets you pick another engine."));
        }
        match self.loaded() {
            Some(m) => (if is_light() { rgb(0x9AD6A4) } else { p.green }, format!("{name}, {} loaded", models::short_name(m)), format!("{m} is in memory, so answers start right away.")),
            None => (p.side_muted, format!("{name}, nothing loaded"), "The first answer takes longer: the model has to load into memory.".into()),
        }
    }
}

/// Menus opened from the sidebar look like the ones on the page.
fn page_colours(ui: &mut Ui) {
    ui.visuals_mut().override_text_color = None;
    ui.visuals_mut().weak_text_color = Some(c().faint);
}

/// A row with an icon that goes somewhere.
fn row(ui: &mut Ui, icon: &str, text: &str, selected: bool) -> egui::Response {
    let p = c();
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, text));
    if selected || resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(9), if selected { p.side_active } else { p.side_hover });
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.5_f32, p.side_muted), egui::StrokeKind::Inside);
    }
    ui.painter().text(pos2(rect.left() + 20.0, rect.center().y), Align2::CENTER_CENTER, icon, regular(18.0), if selected { p.side_text } else { p.side_muted });
    ui.painter().text(pos2(rect.left() + 38.0, rect.center().y), Align2::LEFT_CENTER, text, regular(14.0), p.side_text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chats_are_grouped_by_day() {
        let now = chrono::Local::now();
        let mut chat = Chat::new();
        let mut at = |days: i64| {
            chat.id = (now - chrono::Duration::days(days)).timestamp_millis() as u64;
            group(&chat, now.date_naive())
        };
        assert_eq!([at(0), at(1), at(5), at(20), at(90)], ["Today", "Yesterday", "Last 7 days", "Last 30 days", "Older"]);
        chat.pinned = true;
        assert_eq!(group(&chat, now.date_naive()), "Pinned");
    }
}
