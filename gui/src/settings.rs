//! The Settings page: how the app looks and what it uses by default.
use crate::*;
use eframe::egui::{Align, Layout, Margin, Popup};

const KEYS: [(&str, &str); 9] = [
    ("Enter", "Send"),
    ("Shift+Enter", "New line"),
    ("Esc", "Stop the answer, or go back to the chat"),
    ("Ctrl+N", "New chat"),
    ("Ctrl+F", "Search chats"),
    ("Ctrl+M", "Models"),
    ("Ctrl+,", "Model settings"),
    ("Ctrl+B", "Show or hide the sidebar"),
    ("Ctrl+Plus, Ctrl+Minus", "Bigger or smaller text"),
];

/// A setting: its name and what it does on the left, the control on the right.
fn setting(ui: &mut Ui, title: &str, about: &str, control: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 58.0), Layout::right_to_left(Align::Center), |ui| {
        ui.set_min_height(58.0);
        control(ui);
        ui.add_space(12.0);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let two = !about.is_empty();
                ui.add_space(if two { 9.0 } else { 19.0 });
                ui.label(RichText::new(title).size(14.5));
                if two {
                    note(ui, about);
                }
            });
        });
    });
}

fn group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    section(ui, title);
    ui.add_space(2.0);
    card().inner_margin(Margin::symmetric(16, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        add(ui);
    });
    ui.add_space(24.0);
}

/// A button that opens a menu to pick from.
fn dropdown(ui: &mut Ui, text: &str, width: f32) -> egui::Response {
    let p = c();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, enabled, text));
    let hot = resp.hovered() || resp.has_focus();
    ui.painter().rect(rect, CornerRadius::same(9), if hot { p.hover } else { p.surface2 }, Stroke::new(1.0_f32, if hot { p.faint } else { p.border }), egui::StrokeKind::Inside);
    text_cut(ui.painter(), pos2(rect.left() + 12.0, rect.center().y), width - 40.0, text, regular(13.5), p.text);
    ui.painter().text(pos2(rect.right() - 16.0, rect.center().y), Align2::CENTER_CENTER, icon::CARET_DOWN, regular(12.0), p.muted);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl App {
    pub fn settings_view(&mut self, ui: &mut Ui) {
        models::page(ui, "settings", |ui| {
            page_title(ui);
            self.appearance(ui);
            self.engines(ui);
            self.defaults(ui);
            self.chats_on_disk(ui);
            group(ui, "Shortcuts", |ui| {
                ui.add_space(8.0);
                egui::Grid::new("keys").num_columns(2).spacing(vec2(28.0, 9.0)).show(ui, |ui| {
                    for (key, what) in KEYS {
                        ui.label(RichText::new(key).font(semibold(13.0)));
                        ui.label(RichText::new(what).size(13.5).color(c().muted));
                        ui.end_row();
                    }
                });
                ui.add_space(8.0);
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("CherryColaLLM {}", env!("CARGO_PKG_VERSION").trim_end_matches(".0"))).size(13.0).color(c().faint));
                if button(ui, Kind::Ghost, icon::ARROW_SQUARE_OUT, "GitHub").clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab("https://github.com/itsHarshDabas/CherryColaLLM"));
                }
            });
        });
    }

    fn appearance(&mut self, ui: &mut Ui) {
        group(ui, "Appearance", |ui| {
            setting(ui, "Theme", "", |ui| {
                let now = match self.prefs.theme.as_str() {
                    "light" => "light",
                    "system" => "system",
                    _ => "dark",
                };
                let system = if cfg!(windows) { "Same as Windows" } else { "Same as system" };
                if let Some(t) = segmented(ui, &[("dark", "Cola"), ("light", "Cream soda"), ("system", system)], now, 372.0) {
                    self.prefs.theme = t.into();
                    self.apply_prefs(ui.ctx());
                }
            });
            rule(ui);
            setting(ui, "Text size", "", |ui| {
                // Ctrl+Plus and Ctrl+Minus land between these
                let sizes = [(90, "Small"), (100, "Normal"), (115, "Large"), (130, "Larger")];
                if let Some(z) = segmented(ui, &sizes, (self.prefs.zoom * 100.0).round() as i32, 372.0) {
                    self.prefs.zoom = z as f32 / 100.0;
                    self.apply_prefs(ui.ctx());
                }
            });
            rule(ui);
            setting(ui, "Bubbles", "The fizz while you wait and on an empty chat.", |ui| {
                if switch(ui, &mut self.prefs.motion, "Bubbles").changed() {
                    self.apply_prefs(ui.ctx());
                }
            });
        });
    }

    fn engines(&mut self, ui: &mut Ui) {
        let mut pick = None;
        group(ui, "What runs your models", |ui| {
            for (i, (key, name, about)) in settings_panel::ENGINES.iter().enumerate() {
                if i > 0 {
                    rule(ui);
                }
                let on = *key == self.backend;
                let p = c();
                let w = ui.available_width();
                let text = ui.painter().layout(about.to_string(), regular(13.0), p.muted, w - 50.0);
                let (rect, resp) = ui.allocate_exact_size(vec2(w, text.size().y + 44.0), Sense::click());
                let enabled = ui.is_enabled();
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, on, *name));
                let mid = pos2(rect.left() + 12.0, rect.top() + 22.0);
                let hot = resp.hovered() || resp.has_focus();
                ui.painter().circle_stroke(mid, 8.5, Stroke::new(if on { 2.0_f32 } else { 1.5 }, if on { p.accent } else if hot { p.text } else { p.faint }));
                if on {
                    ui.painter().circle_filled(mid, 4.5, p.accent);
                }
                let mut title = name.to_string();
                if *key == "auto" && on && !self.engine().is_empty() {
                    title += &format!(" (using {})", engine_name(self.engine()));
                }
                ui.painter().text(pos2(rect.left() + 36.0, mid.y), Align2::LEFT_CENTER, title, semibold(14.5), p.text);
                ui.painter().galley(pos2(rect.left() + 36.0, rect.top() + 34.0), text, p.muted);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
                    pick = Some(*key);
                }
            }
        });
        if let Some(k) = pick {
            self.set_engine(ui.ctx(), k);
        }
    }

    fn defaults(&mut self, ui: &mut Ui) {
        group(ui, "Defaults", |ui| {
            let default = self.status.as_ref().and_then(|s| s["model"].as_str()).unwrap_or("").to_string();
            setting(ui, "Default model", "Also used in the terminal and by apps that ask CherryColaLLM.", |ui| {
                let shown = if default.is_empty() { "None yet" } else { models::short_name(&default) };
                let d = dropdown(ui, shown, 240.0);
                Popup::menu(&d).width(320.0).show(|ui| {
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for m in &self.models {
                            let icon = if m.name == default { icon::CHECK } else { "" };
                            if menu_item(ui, icon, &short(models::short_name(&m.name), 40), false).clicked() {
                                cli::change_then(&self.tx, ui.ctx(), &["use", &m.name], vec![(&["status", "--json"], Event::Status)]);
                                ui.close();
                            }
                        }
                        if self.models.is_empty() {
                            note(ui, "Get a model on the Models page first.");
                        }
                    });
                });
            });
            rule(ui);
            setting(ui, "Answer style", "How freely the model answers. You can change it for each message.", |ui| {
                let now = chat::PRESETS.iter().find(|x| x.0 == self.prefs.preset).unwrap_or(&chat::PRESETS[1]);
                let d = dropdown(ui, now.1, 240.0);
                Popup::menu(&d).width(260.0).show(|ui| {
                    for (key, name, about) in chat::PRESETS {
                        if chat::choice(ui, name, about, key == now.0).clicked() {
                            self.prefs.preset = key.into();
                            ui.close();
                        }
                    }
                });
            });
        });
    }

    fn chats_on_disk(&mut self, ui: &mut Ui) {
        group(ui, "Your chats", |ui| {
            let n = self.chats.iter().filter(|c| !c.msgs.is_empty()).count();
            let about = match n {
                0 => "Chats are saved on this PC only.".to_string(),
                1 => "1 chat, saved on this PC only.".to_string(),
                _ => format!("{n} chats, saved on this PC only."),
            };
            setting(ui, "Saved chats", &about, |ui| {
                ui.add_enabled_ui(n > 0, |ui| {
                    if button(ui, Kind::Danger, icon::TRASH, "Delete all").clicked() {
                        self.confirm = Some(Confirm::DeleteChats);
                    }
                });
                if button(ui, Kind::Plain, icon::FOLDER_OPEN, "Open folder").clicked() {
                    let _ = std::fs::create_dir_all(store::dir());
                    open_folder(&store::dir());
                }
            });
        });
    }
}

fn page_title(ui: &mut Ui) {
    ui.label(RichText::new("Settings").font(display(34.0)));
    ui.add_space(14.0);
}
