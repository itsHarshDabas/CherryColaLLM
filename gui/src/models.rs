//! The Models page, and what the rest of the window knows about a model.
use crate::*;
use eframe::egui::{Align, Frame, Layout, Margin, Popup};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub name: String,
    /// Size on disk; 0 when the engine doesn't say.
    pub size_gb: f32,
    pub quant: String,
    pub params: String,
}

/// `cherrycolallm models --json`, or its plain list of names.
pub fn parse(v: &Value) -> Vec<Model> {
    if let Some(lines) = v.as_str() {
        return lines.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| Model { name: l.into(), ..Default::default() }).collect();
    }
    let text = |m: &Value, k: &str| m[k].as_str().unwrap_or("").to_string();
    v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| Model { name: text(m, "name"), size_gb: m["size_gb"].as_f64().unwrap_or(0.0) as f32, quant: text(m, "quant"), params: text(m, "params") })
        .filter(|m| !m.name.is_empty())
        .collect()
}

pub fn gb(size: f32) -> String {
    if size < 1.0 {
        format!("{:.0} MB", size * 1024.0)
    } else {
        format!("{size:.1} GB")
    }
}

/// The end of a long name: `hf.co/owner/Some-Model-GGUF:Q4_K_M` is
/// `Some-Model-GGUF:Q4_K_M`. The part number of a split file goes too.
pub fn short_name(name: &str) -> &str {
    let end = name.trim_end_matches('/').rsplit(['/', '\\']).next().filter(|s| !s.is_empty()).unwrap_or(name);
    end.split_once("-00001-of-").map_or(end, |(s, _)| s)
}

/// Where a model of `size` GB runs on a PC with this much memory.
fn pour(size: f32, vram: f32, ram: f32, on_gpu: bool) -> (f32, Pour) {
    if size <= 0.0 {
        return (0.0, Pour::Unknown);
    }
    // room for the conversation; and for the desktop and other apps
    let (need, spare) = (size * 1.2, (ram - 2.5).max(0.0));
    if on_gpu && vram > 0.0 {
        let how = if need <= vram { Pour::Fits } else if need <= vram + spare { Pour::Spills } else { Pour::TooBig };
        (need / vram, how)
    } else {
        (need / spare.max(0.1), if need <= spare { Pour::Fits } else { Pour::TooBig })
    }
}

impl App {
    /// (how full the glass is, what that means, in words)
    pub fn fit(&self, size_gb: f32) -> (f32, Pour, &'static str) {
        let Some(r) = &self.recommend else { return (0.0, Pour::Unknown, "") };
        let n = |k: &str| r[k].as_f64().unwrap_or(0.0) as f32;
        let gpu = r["runs_on"] == "gpu";
        let (level, how) = pour(size_gb, n("vram_gb"), n("ram_gb"), gpu);
        let words = match how {
            Pour::Fits if gpu => "Fits your graphics card",
            Pour::Fits => "Runs on your processor",
            Pour::Spills => "Spills into RAM, so slower",
            Pour::TooBig => "Too big for this PC",
            Pour::Unknown => "",
        };
        (level, how, words)
    }

    /// "5.2 GB, Q4_K_M"
    pub fn details(m: &Model) -> String {
        let size = if m.size_gb > 0.0 { gb(m.size_gb) } else { String::new() };
        [m.params.clone(), size, m.quant.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
    }

    pub fn models_view(&mut self, ui: &mut Ui) {
        page(ui, "models", |ui| {
            page_title(ui, "Models", &self.pc_line());
            self.get_a_model(ui);
            self.airllm_card(ui);
            ui.add_space(26.0);
            self.installed(ui);
            self.for_this_pc(ui);
        });
    }

    fn pc_line(&self) -> String {
        let Some(r) = &self.recommend else { return "Checking what this PC can run…".into() };
        let (ram, vram) = (r["ram_gb"].as_f64().unwrap_or(0.0), r["vram_gb"].as_f64().unwrap_or(0.0));
        if r["runs_on"] == "gpu" {
            format!("This PC has {vram:.0} GB of graphics memory and {ram:.0} GB of RAM. Models that fit in graphics memory answer fastest.")
        } else {
            format!("This PC has {ram:.0} GB of RAM and runs models on its processor. Smaller models answer faster.")
        }
    }

    fn get_a_model(&mut self, ui: &mut Ui) {
        let p = c();
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section(ui, "Get a model");
            note(ui, "Type a name like qwen3:8b, a Hugging Face repo like owner/repo:Q4_K_M, or paste a link to a .gguf file.");
            ui.add_space(4.0);
            let mut start = None;
            let h = 36.0;
            ui.allocate_ui_with_layout(vec2(ui.available_width(), h), Layout::right_to_left(Align::Center), |ui| {
                let busy = self.pull.running;
                let ready = !busy && !self.pull.text.trim().is_empty();
                let mut go = false;
                ui.add_enabled_ui(ready, |ui| {
                    go = button_sized(ui, Kind::Primary, icon::DOWNLOAD_SIMPLE, "Download", vec2(112.0, h)).clicked();
                });
                let edit = ui.add(field(&mut self.pull.text, "qwen3:8b").desired_width(ui.available_width()));
                if go || (ready && edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
                    start = Some(self.pull.text.trim().to_string());
                }
            });
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!self.pull.running, |ui| {
                    ui.label(RichText::new("Already have one?").size(13.0).color(p.muted));
                    if button(ui, Kind::Plain, icon::FILE, "Use a file…").on_hover_text("Use a .gguf model file from this PC. It runs where it is: nothing is downloaded or copied.").clicked() {
                        start = pick_model_file();
                    }
                    if button(ui, Kind::Plain, icon::FOLDER, "Use a folder…")
                        .on_hover_text("Use a folder of models where it is: .gguf files (LM Studio's models folder works), or a Hugging Face model with config.json and .safetensors, which AirLLM runs. Nothing is copied.")
                        .clicked()
                    {
                        start = rfd::FileDialog::new().set_title("Pick a model folder").pick_folder().map(|d| d.to_string_lossy().into_owned());
                    }
                });
            });
            if let Some(spec) = start {
                self.start_pull(ui.ctx(), spec);
            }
            if self.pull.running {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Label::new(RichText::new(self.pull.title()).font(semibold(13.5))).truncate());
                    if let Some(f) = self.pull.frac {
                        ui.label(RichText::new(format!("{:.0}%", f * 100.0)).size(13.0).color(p.muted));
                    }
                });
                progress(ui, self.pull.frac, ui.available_width(), p.surface2, p.accent);
                ui.add(egui::Label::new(RichText::new(&self.pull.log).size(12.5).color(p.muted)).truncate());
            } else if self.pull.failed {
                ui.add_space(8.0);
                error_box(ui, &format!("Couldn't get {}", file_name(&self.pull.spec)), &self.pull.log);
            }
        });
    }

    fn airllm_card(&mut self, ui: &mut Ui) {
        if self.engine() != "airllm" {
            return;
        }
        ui.add_space(12.0);
        if self.status.as_ref().is_some_and(|s| s["reachable"] == true) {
            note(ui, "AirLLM splits a model into one file per layer the first time it loads it, in its own folder, which takes as much disk space again. Your model folder stays as it is.");
            return;
        }
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section(ui, "AirLLM isn't installed yet");
            note(ui, "AirLLM runs big Hugging Face models one layer at a time, so a 70B model works with 4 GB of graphics memory, slowly. It needs Python 3.9 or newer and downloads PyTorch, about 1 GB (3 GB with an NVIDIA card).");
            ui.add_space(4.0);
            ui.add_enabled_ui(!self.pull.running, |ui| {
                if button(ui, Kind::Primary, icon::DOWNLOAD_SIMPLE, "Install AirLLM").clicked() {
                    self.start_job(ui.ctx(), "AirLLM", vec!["airllm".into(), "install".into()]);
                }
            });
        });
    }

    fn installed(&mut self, ui: &mut Ui) {
        section(ui, "On this PC");
        ui.add_space(2.0);
        if !self.models_error.is_empty() {
            let msg = self.models_error.clone();
            error_box(ui, "The engine didn't answer", &msg);
            ui.add_space(4.0);
            if button(ui, Kind::Plain, icon::ARROW_CLOCKWISE, "Try again").clicked() {
                self.refresh(ui.ctx());
            }
            return;
        }
        if self.models.is_empty() {
            let text = if self.models_known { "No models yet. Download one below, or use a file you already have." } else { "Looking for models…" };
            note(ui, text);
            return;
        }
        let default = self.status.as_ref().and_then(|s| s["model"].as_str()).unwrap_or("").to_string();
        let mut chat_with = None;
        list(ui, self.models.clone(), |ui, m| {
            let loaded = self.loaded() == Some(m.name.as_str());
            let (level, how, words) = self.fit(m.size_gb);
            glass(ui, vec2(26.0, 38.0), level, how).on_hover_text(glass_tip(how));
            ui.add_space(4.0);
            let engine = self.engine().to_string();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let dots = icon_button(ui, icon::DOTS_THREE, "More", false, On::Page);
                Popup::menu(&dots).width(216.0).show(|ui| {
                    if m.name != default && menu_item(ui, icon::STAR, "Make it the default", false).clicked() {
                        cli::change_then(&self.tx, ui.ctx(), &["use", &m.name], vec![(&["status", "--json"], Event::Status)]);
                        ui.close();
                    }
                    if menu_item(ui, icon::SLIDERS_HORIZONTAL, "Model settings", false).clicked() {
                        self.pick_model(&m.name);
                        self.panel.open = true;
                        self.view = View::Chat;
                        ui.close();
                    }
                    if loaded && menu_item(ui, icon::EJECT, "Free its memory", false).clicked() {
                        self.free_memory(ui.ctx());
                        ui.close();
                    }
                    if engine != "lmstudio" && engine != "airllm" && menu_item(ui, icon::TRASH, "Delete", true).clicked() {
                        self.confirm = Some(Confirm::RemoveModel(m.name.clone()));
                        ui.close();
                    }
                });
                if button(ui, Kind::Plain, "", "Chat").on_hover_text("Start a new chat with this model").clicked() {
                    chat_with = Some(m.name.clone());
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.spacing_mut().interact_size.y = 20.0;
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let tags = if loaded { 66.0 } else { 0.0 } + if m.name == default { 66.0 } else { 0.0 };
                        name_label(ui, short_name(&m.name), &m.name, ui.available_width() - tags);
                        if loaded {
                            badge(ui, "Loaded", c().green, c().surface2).on_hover_text("In memory, so it answers right away");
                        }
                        if m.name == default {
                            badge(ui, "Default", c().muted, c().surface2).on_hover_text("Used by CherryColaLLM everywhere, also in the terminal and other apps");
                        }
                    });
                    fit_line(ui, &Self::details(m), how, words);
                });
            });
        });
        if let Some(m) = chat_with {
            self.pick_model(&m);
            self.new_chat();
        }
    }

    pub fn free_memory(&self, ctx: &egui::Context) {
        cli::change_then(&self.tx, ctx, &["unload", "--all"], vec![(&["status", "--json"], Event::Status)]);
    }

    fn for_this_pc(&mut self, ui: &mut Ui) {
        let Some(r) = self.recommend.clone() else { return };
        // AirLLM and LM Studio get their models elsewhere
        if self.engine() == "airllm" || self.engine() == "lmstudio" {
            return;
        }
        let best = r["recommended"].as_str().unwrap_or("").to_string();
        let all = r["models"].as_array().cloned().unwrap_or_default();
        let have = |name: &str| self.models.iter().any(|m| m.name == name);
        let (mut good, big): (Vec<Value>, Vec<Value>) = all.into_iter().filter(|m| !have(m["model"].as_str().unwrap_or(""))).partition(|m| m["fits"] == true);
        good.reverse(); // strongest first
        if let Some(i) = good.iter().position(|m| m["model"] == best.as_str()) {
            let b = good.remove(i);
            good.insert(0, b);
        }
        if !good.is_empty() {
            ui.add_space(26.0);
            section(ui, "Good on this PC");
            ui.add_space(2.0);
            self.catalog(ui, good, &best);
        }
        if big.is_empty() {
            return;
        }
        ui.add_space(14.0);
        let caret = if self.show_big { icon::CARET_DOWN } else { icon::CARET_RIGHT };
        if button(ui, Kind::Ghost, caret, &format!("{} bigger models", big.len())).clicked() {
            self.show_big = !self.show_big;
        }
        if self.show_big {
            self.catalog(ui, big, "");
        }
    }

    fn catalog(&mut self, ui: &mut Ui, rows: Vec<Value>, best: &str) {
        let mut get = None;
        list(ui, rows, |ui, m| {
            let name = m["model"].as_str().unwrap_or("").to_string();
            let size = m["size_gb"].as_f64().unwrap_or(0.0) as f32;
            let (level, how, words) = self.fit(size);
            glass(ui, vec2(26.0, 38.0), level, how).on_hover_text(glass_tip(how));
            ui.add_space(4.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(!self.pull.running, |ui| {
                    let kind = if name == best { Kind::Primary } else { Kind::Plain };
                    if button_sized(ui, kind, icon::DOWNLOAD_SIMPLE, &gb(size), vec2(104.0, 32.0)).on_hover_text(format!("Download {name}")).clicked() {
                        get = Some(name.clone());
                    }
                });
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.spacing_mut().interact_size.y = 20.0;
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(RichText::new(&name).font(semibold(14.5)));
                        if name == best {
                            badge(ui, "Best fit", c().accent_text, c().accent_soft);
                        }
                    });
                    let words = if m["slow"] == true { "Slow without a graphics card" } else { words };
                    let how = if m["slow"] == true { Pour::Spills } else { how };
                    fit_line(ui, m["note"].as_str().unwrap_or(""), how, words);
                });
            });
        });
        if let Some(name) = get {
            self.start_pull(ui.ctx(), name);
        }
    }
}

impl Pull {
    pub fn title(&self) -> String {
        let verb = if self.job { "Installing" } else if self.local { "Adding" } else { "Downloading" };
        format!("{verb} {}", short_name(&file_name(&self.spec)))
    }
}

pub fn pick_model_file() -> Option<String> {
    rfd::FileDialog::new().set_title("Pick a model file").add_filter("GGUF model", &["gguf"]).pick_file().map(|f| f.to_string_lossy().into_owned())
}

fn glass_tip(how: Pour) -> &'static str {
    match how {
        Pour::Fits => "How much of this PC's memory for models it takes, with room to talk",
        Pour::Spills => "Part of it runs from ordinary memory, so answers come slower",
        Pour::TooBig => "It needs more memory than this PC has",
        Pour::Unknown => "The engine doesn't say how big this model is",
    }
}

pub fn name_label(ui: &mut Ui, text: &str, full: &str, width: f32) {
    let g = ui.painter().layout_no_wrap(text.to_string(), semibold(14.5), c().text);
    let w = g.size().x.min(width.max(40.0));
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
    text_cut(ui.painter(), pos2(rect.left(), rect.center().y), w + 0.5, text, semibold(14.5), c().text);
    if text != full || w < g.size().x {
        resp.on_hover_text(full);
    }
}

/// "5.2 GB, Q4_K_M" and how it runs here, in the colour of its glass.
pub fn fit_line(ui: &mut Ui, details: &str, how: Pour, words: &str) {
    let p = c();
    let color = match how {
        Pour::Fits => p.green,
        Pour::Spills => p.amber,
        _ => p.faint,
    };
    let mut job = egui::text::LayoutJob::default();
    let mut add = |t: &str, color| job.append(t, 0.0, egui::TextFormat { font_id: regular(13.0), color, ..Default::default() });
    if !details.is_empty() {
        add(details, p.muted);
    }
    if !words.is_empty() {
        if !details.is_empty() {
            add("   ", p.muted);
        }
        add(words, color);
    }
    ui.add(egui::Label::new(job).truncate());
}

/// Rows in one box, with a line between them.
fn list<T>(ui: &mut Ui, rows: Vec<T>, mut add: impl FnMut(&mut Ui, &T)) {
    card().inner_margin(Margin::symmetric(16, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, r) in rows.iter().enumerate() {
            if i > 0 {
                rule(ui);
            }
            ui.push_id(i, |ui| {
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 62.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_height(62.0);
                    add(ui, r);
                });
            });
        }
    });
}

/// What went wrong, and the words of the engine underneath.
pub fn error_box(ui: &mut Ui, title: &str, text: &str) {
    let p = c();
    Frame::new().fill(p.accent_soft).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(14, 11)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.label(phosphor::fill::rich(phosphor::fill::WARNING_CIRCLE).size(18.0).color(p.accent_text));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                if !title.is_empty() {
                    ui.label(RichText::new(title).font(semibold(14.0)));
                }
                ui.add(egui::Label::new(RichText::new(capitalize(text)).size(13.5).color(p.text)).wrap());
            });
        });
    });
}

/// A page that scrolls, with its column in the middle.
pub fn page(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::CentralPanel::default().frame(Frame::new().fill(c().bg)).show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(28, 0)).show(ui, |ui| {
                centered(ui, 740.0, |ui| {
                    ui.add_space(34.0);
                    add(ui);
                    ui.add_space(48.0);
                })
            });
        });
    });
}

pub fn page_title(ui: &mut Ui, title: &str, sub: &str) {
    ui.label(RichText::new(title).font(display(34.0)));
    note(ui, sub);
    ui.add_space(14.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_json_and_plain_lists() {
        let v = serde_json::json!({"models": [{"name": "qwen3:8b", "size_gb": 5.2, "quant": "Q4_K_M", "params": "8.2B"}, {"name": "x"}]});
        let m = parse(&v);
        assert_eq!(m[0], Model { name: "qwen3:8b".into(), size_gb: 5.2, quant: "Q4_K_M".into(), params: "8.2B".into() });
        assert_eq!(m[1].size_gb, 0.0);
        assert_eq!(parse(&Value::String("a\nb\n".into())).len(), 2);
    }

    #[test]
    fn glass_follows_the_pc() {
        // 8 GB card, 16 GB of memory
        assert_eq!(pour(5.2, 8.0, 16.0, true).1, Pour::Fits);
        assert_eq!(pour(9.0, 8.0, 16.0, true).1, Pour::Spills);
        assert_eq!(pour(20.0, 8.0, 16.0, true).1, Pour::TooBig);
        assert_eq!(pour(5.2, 0.0, 16.0, false).1, Pour::Fits);
        assert_eq!(pour(14.0, 0.0, 16.0, false).1, Pour::TooBig);
        assert_eq!(pour(0.0, 8.0, 16.0, true).1, Pour::Unknown);
    }

    #[test]
    fn long_names_are_cut_to_their_end() {
        assert_eq!(short_name("hf.co/a/Some-Model-GGUF:Q4_K_M"), "Some-Model-GGUF:Q4_K_M");
        assert_eq!(short_name("qwen3:8b"), "qwen3:8b");
        assert_eq!(short_name("LM Studio/Big-70B-Q4_K_M-00001-of-00003"), "Big-70B-Q4_K_M");
    }
}
