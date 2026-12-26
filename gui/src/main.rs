//! CherryColaLLM: one window for chatting, managing models and settings.
//!
//! The window never talks to an engine itself. Everything goes through the
//! `cherrycolallm` command, so Ollama, llama.cpp and LM Studio behave exactly
//! as they do in a terminal and the command line stays the one stable API.
//!
//! `theme` is the look, `widgets` the controls, `sidebar`, `chat`, `models`,
//! `settings` and `settings_panel` the parts of the window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod chat;
mod cli;
mod markdown;
mod math;
mod models;
mod settings;
mod settings_panel;
mod sidebar;
mod store;
mod theme;
mod widgets;

use cli::{End, Event};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Key, Modifiers, Rect, RichText, Sense, Stroke, Ui, Vec2};
use models::Model;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use store::{Chat, Msg, Prefs, Who};
use theme::*;
use widgets::*;

const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
const MARK_PNG: &[u8] = include_bytes!("../assets/mark.png");

#[derive(PartialEq, Clone, Copy)]
enum View {
    Chat,
    Models,
    Settings,
}

/// The answer that's on its way.
struct Answering {
    chat: u64,
    since: Instant,
    /// The person asked it to stop.
    stopping: bool,
}

/// The error of an answer the person stopped.
const STOPPED: &str = "stopped";

/// A line that shows for a few seconds at the bottom of the window.
struct Toast {
    text: String,
    bad: bool,
    until: Instant,
    /// Puts a deleted chat back.
    undo: Option<Box<Chat>>,
}

/// A question before something that can't be undone.
#[derive(Clone)]
enum Confirm {
    RemoveModel(String),
    DeleteChats,
}

/// A model being fetched, or another long job on the same line.
#[derive(Default)]
struct Pull {
    text: String,
    log: String,
    frac: Option<f32>,
    spec: String,
    running: bool,
    /// A model file on this PC: it loads, it doesn't download.
    local: bool,
    /// Another long job (installing AirLLM).
    job: bool,
    failed: bool,
}

struct App {
    view: View,
    prefs: Prefs,
    saved: Prefs,
    save_at: Option<Instant>,
    /// The window has been checked against the screen's size.
    fitted: bool,
    mark: Option<egui::TextureHandle>,
    // chats
    chats: Vec<Chat>,
    /// The id of the chat that's open.
    cur: u64,
    search: String,
    focus_search: bool,
    renaming: Option<(u64, String)>,
    parsed: chat::Parsed,
    // the message being written
    input: String,
    attachments: Vec<PathBuf>,
    /// Sending replaces the chat from this message on.
    editing: Option<usize>,
    web: bool,
    focus_input: bool,
    /// Frames left in which the chat jumps to its end (its height settles
    /// after the first).
    to_bottom: u8,
    home_since: Option<Instant>,
    // the answer
    answering: Option<Answering>,
    /// What the engine is doing before the first word arrives.
    progress: String,
    stop: Arc<Mutex<Option<std::process::Child>>>,
    // models and engine
    models: Vec<Model>,
    models_error: String,
    /// The engine has said which models there are, or that it can't.
    models_known: bool,
    model: Option<String>,
    model_search: String,
    pull: Pull,
    recommend: Option<Value>,
    show_big: bool,
    status: Option<Value>,
    backend: String,
    panel: settings_panel::Panel,
    toast: Option<Toast>,
    confirm: Option<Confirm>,
    tx: std::sync::mpsc::Sender<Event>,
    rx: std::sync::mpsc::Receiver<Event>,
}

fn texture(ctx: &egui::Context, name: &str, png: &[u8]) -> Option<egui::TextureHandle> {
    let d = eframe::icon_data::from_png_bytes(png).ok()?;
    let img = egui::ColorImage::from_rgba_unmultiplied([d.width as usize, d.height as usize], &d.rgba);
    let opts = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
    Some(ctx.load_texture(name, img, opts))
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, prefs: Prefs) -> Self {
        let ctx = &cc.egui_ctx;
        theme::install(ctx);
        let (tx, rx) = std::sync::mpsc::channel();
        let mut chats = store::load_all();
        let blank = Chat::new();
        let cur = blank.id;
        chats.insert(0, blank);
        let app = App {
            view: View::Chat,
            saved: prefs.clone(),
            model: Some(prefs.model.clone()).filter(|m| !m.is_empty()),
            prefs,
            save_at: None,
            fitted: false,
            mark: texture(ctx, "mark", MARK_PNG),
            chats,
            cur,
            search: String::new(),
            focus_search: false,
            renaming: None,
            parsed: HashMap::new(),
            input: String::new(),
            attachments: vec![],
            editing: None,
            web: false,
            focus_input: true,
            to_bottom: 0,
            home_since: Some(Instant::now()),
            answering: None,
            progress: String::new(),
            stop: Arc::new(Mutex::new(None)),
            models: vec![],
            models_error: String::new(),
            models_known: false,
            model_search: String::new(),
            pull: Pull::default(),
            recommend: None,
            show_big: false,
            status: None,
            backend: "auto".into(),
            panel: Default::default(),
            toast: None,
            confirm: None,
            tx,
            rx,
        };
        app.apply_prefs(ctx);
        app.refresh(ctx);
        cli::run_json_event(&app.tx, ctx, &["recommend", "--json"], Event::Recommend);
        app
    }

    /// On a small screen the window would reach under the taskbar, with the
    /// box to write in: maximize it instead.
    fn fit_screen(&mut self, ctx: &egui::Context) {
        if self.fitted {
            return;
        }
        let (screen, window) = ctx.input(|i| (i.viewport().monitor_size, i.viewport().inner_rect));
        if let (Some(screen), Some(window)) = (screen, window) {
            self.fitted = true;
            if screen.y > 1.0 && (window.height() > screen.y - 90.0 || window.width() > screen.x) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
        }
    }

    fn apply_prefs(&self, ctx: &egui::Context) {
        ctx.set_theme(match self.prefs.theme.as_str() {
            "light" => egui::ThemePreference::Light,
            "system" => egui::ThemePreference::System,
            _ => egui::ThemePreference::Dark,
        });
        ctx.set_zoom_factor(self.prefs.zoom);
        set_motion(self.prefs.motion);
    }

    fn refresh(&self, ctx: &egui::Context) {
        cli::run_json_event(&self.tx, ctx, &["models", "--json"], Event::Models);
        self.refresh_status(ctx);
    }

    fn refresh_status(&self, ctx: &egui::Context) {
        cli::run_json_event(&self.tx, ctx, &["status", "--json"], Event::Status);
    }

    // ---- chats -------------------------------------------------------------------

    fn index(&self) -> usize {
        self.chats.iter().position(|c| c.id == self.cur).unwrap_or(0)
    }

    fn chat(&self) -> &Chat {
        &self.chats[self.index()]
    }

    fn open_chat(&mut self, id: u64) {
        if self.cur != id {
            self.cur = id;
            self.editing = None;
            self.to_bottom = 3;
        }
        self.view = View::Chat;
        self.focus_input = true;
    }

    fn new_chat(&mut self) {
        let id = match self.chats.iter().find(|c| c.msgs.is_empty()) {
            Some(c) => c.id,
            None => {
                self.chats.insert(0, Chat::new());
                self.chats[0].id
            }
        };
        self.home_since = Some(Instant::now());
        self.open_chat(id);
    }

    /// Newest first; the blank chat stays on top.
    fn sort_chats(&mut self) {
        self.chats.sort_by_key(|c| (!c.msgs.is_empty(), std::cmp::Reverse(c.when())));
    }

    fn delete_chat(&mut self, id: u64) {
        if self.answering.as_ref().is_some_and(|a| a.chat == id) {
            self.stop_answer();
        }
        let Some(i) = self.chats.iter().position(|c| c.id == id) else { return };
        let gone = self.chats.remove(i);
        store::remove(&gone);
        if self.cur == id || self.chats.is_empty() {
            self.new_chat();
        }
        self.toast = Some(Toast { text: format!("Deleted \u{201c}{}\u{201d}", short(&gone.title, 34)), bad: false, until: Instant::now() + Duration::from_secs(7), undo: Some(Box::new(gone)) });
    }

    fn send(&mut self, ctx: &egui::Context) {
        let q = self.input.trim().to_string();
        if (q.is_empty() && self.attachments.is_empty()) || self.answering.is_some() {
            return;
        }
        let q = if q.is_empty() { "Describe the attached file(s).".to_string() } else { q };
        let files = std::mem::take(&mut self.attachments);
        let (web, model, preset) = (self.web, self.model.clone(), self.prefs.preset.clone());
        let edit = self.editing.take();
        let i = self.index();
        let chat = &mut self.chats[i];
        if let Some(at) = edit {
            chat.msgs.truncate(at);
        }
        let history = chat.history();
        let mut mine = Msg::new(Who::Me, q.clone());
        mine.files = files.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let mut answer = Msg::new(Who::Ai, "");
        answer.model = model.clone().unwrap_or_default();
        chat.msgs.extend([mine, answer]);
        if chat.title.is_empty() {
            chat.title = short(q.lines().next().unwrap_or(""), 60);
        }
        chat.updated = store::now_ms();
        store::save(chat); // so a crash can't lose the question
        let id = chat.id;
        self.input.clear();
        self.progress = "Starting…".into();
        self.to_bottom = 3;
        self.answering = Some(Answering { chat: id, since: Instant::now(), stopping: false });
        self.sort_chats();
        cli::ask(&self.tx, ctx, self.stop.clone(), id, q, files, history, web, model, preset);
    }

    fn stop_answer(&mut self) {
        if let Some(a) = &mut self.answering {
            a.stopping = true;
            cli::stop(&self.stop);
        }
    }

    /// Ask the last question again.
    fn regenerate(&mut self, ctx: &egui::Context) {
        let i = self.index();
        let Some(at) = self.chats[i].msgs.iter().rposition(|m| m.who == Who::Me) else { return };
        if self.answering.is_some() {
            return;
        }
        let (draft, files) = (std::mem::take(&mut self.input), std::mem::take(&mut self.attachments));
        let m = &self.chats[i].msgs[at];
        self.input = m.text.clone();
        self.attachments = m.files.iter().map(PathBuf::from).collect();
        self.editing = Some(at);
        self.send(ctx);
        (self.input, self.attachments) = (draft, files); // keep what was being typed
    }

    fn add_files(&mut self, files: impl IntoIterator<Item = PathBuf>) {
        for f in files {
            if !self.attachments.contains(&f) {
                self.attachments.push(f);
            }
        }
    }

    fn pick_files(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .set_title("Attach files")
            .add_filter("Everything", &["*"])
            .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp", "bmp"])
            .add_filter("Documents", &["txt", "md", "pdf", "docx", "pptx", "xlsx", "odt", "csv", "json"])
            .add_filter("Audio", &["mp3", "wav", "m4a", "flac", "ogg", "opus"])
            .add_filter("Video", &["mp4", "mkv", "mov", "webm", "avi"])
            .pick_files()
        {
            self.add_files(files);
        }
    }

    // ---- models and engine -------------------------------------------------------

    /// Use a model in this window, and remember it for next time.
    fn pick_model(&mut self, name: &str) {
        self.model = Some(name.to_string());
        self.prefs.model = name.to_string();
    }

    fn engine(&self) -> &str {
        self.status.as_ref().and_then(|s| s["backend"].as_str()).unwrap_or("")
    }

    fn loaded(&self) -> Option<&str> {
        self.status.as_ref().and_then(|s| s["running"].as_str())
    }

    fn set_engine(&mut self, ctx: &egui::Context, key: &str) {
        self.backend = key.to_string();
        self.status = None;
        self.models_error.clear();
        self.models.clear();
        self.models_known = false;
        // the panel reloads once status says which engine is in use
        self.panel.loaded = Default::default();
        cli::change_then(&self.tx, ctx, &["backend", key], vec![(&["models", "--json"], Event::Models), (&["status", "--json"], Event::Status)]);
    }

    /// A long command (like installing AirLLM) on the same line as a download.
    fn start_job(&mut self, ctx: &egui::Context, what: &str, args: Vec<String>) {
        self.pull = Pull { text: std::mem::take(&mut self.pull.text), log: "starting…".into(), spec: what.into(), running: true, job: true, ..Default::default() };
        cli::job(&self.tx, ctx, args);
    }

    fn start_pull(&mut self, ctx: &egui::Context, spec: String) {
        let local = std::path::Path::new(&spec).exists();
        self.pull = Pull { log: "starting…".into(), spec: spec.clone(), running: true, local, ..Default::default() };
        cli::pull(&self.tx, ctx, spec);
    }

    fn say(&mut self, text: impl Into<String>, bad: bool) {
        self.toast = Some(Toast { text: text.into(), bad, until: Instant::now() + Duration::from_secs(if bad { 9 } else { 4 }), undo: None });
    }

    fn handle(&mut self, ev: Event, ctx: &egui::Context) {
        match ev {
            Event::Progress(id, text) => {
                if self.answering.as_ref().is_some_and(|a| a.chat == id) {
                    self.progress = text;
                }
            }
            Event::Chunk(id, t) => {
                if let Some(m) = self.chats.iter_mut().find(|c| c.id == id).and_then(|c| c.msgs.last_mut()) {
                    m.text.push_str(&t);
                }
            }
            Event::Done(id, end) => {
                let (took, stopped) = self.answering.take().map_or((0.0, false), |a| (a.since.elapsed().as_secs_f32(), a.stopping));
                self.progress.clear();
                let (error, note) = match end {
                    _ if stopped => (Some(STOPPED.to_string()), None),
                    Some(End::Stopped) => (Some(STOPPED.to_string()), None),
                    Some(End::Failed(e)) => (Some(e), None),
                    Some(End::Short(why)) => (None, Some(why)),
                    None => (None, None),
                };
                if let Some(c) = self.chats.iter_mut().find(|c| c.id == id) {
                    if let Some(m) = c.msgs.last_mut().filter(|m| m.who == Who::Ai) {
                        m.secs = took;
                        (m.error, m.note) = (error, note);
                        m.text.truncate(m.text.trim_end().len());
                    }
                    c.updated = store::now_ms();
                    store::save(c);
                }
                // which model is in memory now
                self.refresh_status(ctx);
            }
            Event::Models(Ok(v)) => {
                self.models_known = true;
                self.models_error.clear();
                self.models = models::parse(&v);
                let known = |m: &String| self.models.iter().any(|x| x.name == *m);
                if !self.model.as_ref().is_some_and(known) {
                    let default = self.status.as_ref().and_then(|s| s["model"].as_str()).map(String::from);
                    self.model = default.filter(known).or_else(|| self.models.first().map(|m| m.name.clone()));
                }
            }
            Event::Models(Err(e)) => {
                self.models_known = true;
                self.models.clear();
                self.models_error = e;
            }
            Event::Status(Ok(v)) => {
                if let Some(b) = v["configured_backend"].as_str() {
                    self.backend = b.to_string();
                }
                let default = v["model"].as_str().filter(|m| self.models.iter().any(|x| x.name == *m)).map(String::from);
                if self.model.is_none() || (self.prefs.model.is_empty() && default.is_some()) {
                    self.model = default.or_else(|| self.model.take());
                }
                self.status = Some(v);
            }
            Event::Status(Err(_)) | Event::Recommend(Err(_)) => {}
            Event::Recommend(Ok(v)) => self.recommend = Some(v),
            Event::PullLine(l) => {
                self.pull.frac = l
                    .rsplit(' ')
                    .find_map(|w| w.strip_suffix('%'))
                    .and_then(|n| n.trim().parse::<f32>().ok())
                    .map(|p| (p / 100.0).clamp(0.0, 1.0))
                    .or(self.pull.frac);
                self.pull.log = l;
            }
            Event::PullDone(err, ctx) => {
                let what = file_name(&self.pull.spec);
                self.pull.running = false;
                self.pull.frac = None;
                self.pull.failed = err.is_some();
                match err {
                    Some(e) => {
                        self.pull.log = e;
                        if self.view != View::Models {
                            self.say(format!("Couldn't get {what}. See the Models page."), true);
                        }
                    }
                    None => {
                        self.pull.log.clear();
                        if self.pull.job {
                            self.say(format!("{what} is installed."), false);
                        } else {
                            self.say(format!("{what} is ready to chat."), false);
                            // pull --use made it the default (and may have
                            // switched the engine): follow the next status.
                            self.prefs.model.clear();
                            self.model = None;
                        }
                    }
                }
                self.refresh(&ctx);
            }
            Event::Note(t) => {
                let bad = t.starts_with('⚠');
                self.say(t.trim_start_matches(['⚠', ' ']), bad);
            }
            Event::Data(tag, r) => self.panel.handle(tag, r),
        }
    }

    // ---- on top of everything ------------------------------------------------------

    fn draw_toast(&mut self, ui: &Ui) {
        let Some(t) = &self.toast else { return };
        let now = Instant::now();
        if now > t.until {
            self.toast = None;
            return;
        }
        ui.ctx().request_repaint_after(t.until - now + Duration::from_millis(20));
        let (mut close, mut undo) = (false, false);
        egui::Area::new(egui::Id::unique("toast")).order(egui::Order::Foreground).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -22.0)).show(ui.ctx(), |ui| {
            let p = c();
            let (bg, fg) = if is_light() { (p.text, p.bg) } else { (p.text, p.bg) };
            egui::Frame::new().fill(bg).corner_radius(CornerRadius::same(12)).inner_margin(egui::Margin::symmetric(14, 9)).shadow(ui.visuals().popup_shadow).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_max_width(560.0);
                    if t.bad {
                        ui.label(phosphor::fill::rich(phosphor::fill::WARNING_CIRCLE).size(18.0).color(p.accent));
                    }
                    ui.add(egui::Label::new(RichText::new(&t.text).color(fg)).wrap());
                    if t.undo.is_some() {
                        undo = ui.add(egui::Button::new(RichText::new("Undo").font(semibold(14.0)).color(if is_light() { p.foam } else { p.accent })).frame(false)).clicked();
                    }
                    close = ui.add(egui::Button::new(RichText::new(icon::X).size(13.0).color(fg.gamma_multiply(0.7))).frame(false)).on_hover_text("Dismiss").clicked();
                });
            });
        });
        if undo {
            if let Some(chat) = self.toast.take().and_then(|t| t.undo) {
                store::save(&chat);
                let id = chat.id;
                self.chats.push(*chat);
                self.sort_chats();
                self.open_chat(id);
            }
        } else if close {
            self.toast = None;
        }
    }

    fn draw_confirm(&mut self, ui: &Ui) {
        let Some(what) = self.confirm.clone() else { return };
        let saved = self.chats.iter().filter(|c| !c.msgs.is_empty()).count();
        let (title, body, yes) = match &what {
            Confirm::RemoveModel(m) => {
                let size = self.models.iter().find(|x| x.name == *m).map_or(0.0, |x| x.size_gb);
                let gb = if size > 0.0 { format!(" and frees {}", models::gb(size)) } else { String::new() };
                (format!("Delete {}?", models::short_name(m)), format!("This removes the model from this PC{gb}. You can download it again later."), "Delete model")
            }
            Confirm::DeleteChats => ("Delete every chat?".into(), format!("This deletes all {saved} saved chats from this PC. It can't be undone."), "Delete all chats"),
        };
        let mut done = None;
        let r = egui::Modal::new(egui::Id::unique("confirm"))
            .frame(egui::Frame::new().fill(ui.visuals().window_fill).stroke(ui.visuals().window_stroke).corner_radius(CornerRadius::same(16)).inner_margin(egui::Margin::same(22)).shadow(ui.visuals().window_shadow))
            .show(ui.ctx(), |ui| {
                ui.set_width(380.0);
                ui.label(RichText::new(title).font(semibold(18.0)));
                note(ui, body);
                ui.add_space(10.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(ui, Kind::Danger, icon::TRASH, yes).clicked() {
                        done = Some(true);
                    }
                    if button(ui, Kind::Plain, "", "Keep").clicked() {
                        done = Some(false);
                    }
                });
            });
        if r.should_close() {
            done = Some(false);
        }
        match done {
            Some(true) => {
                self.confirm = None;
                match what {
                    Confirm::RemoveModel(m) => {
                        cli::change_then(&self.tx, ui.ctx(), &["remove", &m], vec![(&["models", "--json"], Event::Models), (&["status", "--json"], Event::Status)]);
                    }
                    Confirm::DeleteChats => {
                        self.stop_answer();
                        self.chats.iter().for_each(store::remove);
                        self.chats = vec![Chat::new()];
                        self.cur = self.chats[0].id;
                        self.say("Deleted every chat.", false);
                    }
                }
            }
            Some(false) => self.confirm = None,
            None => {}
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let hit = |key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
        if hit(Key::N) {
            self.new_chat();
        }
        if hit(Key::B) {
            self.prefs.sidebar = !self.prefs.sidebar;
        }
        if hit(Key::F) {
            self.prefs.sidebar = true;
            self.focus_search = true;
        }
        if hit(Key::M) {
            self.view = if self.view == View::Models { View::Chat } else { View::Models };
        }
        if hit(Key::Comma) && self.model.is_some() {
            self.panel.open = !(self.panel.open && self.view == View::Chat);
            self.view = View::Chat;
        }
        // Esc: stop the answer, or go back to the chat
        let free = !egui::Popup::is_any_open(ctx) && self.confirm.is_none() && self.renaming.is_none();
        if free && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.view != View::Chat {
                self.view = View::Chat;
                self.focus_input = true;
            } else if self.answering.as_ref().is_some_and(|a| a.chat == self.cur) {
                self.stop_answer();
            } else if self.editing.take().is_some() {
                self.input.clear();
                self.attachments.clear();
            }
        }
    }

    fn keep_prefs(&mut self, ctx: &egui::Context) {
        ctx.input(|i| {
            let v = i.viewport();
            self.prefs.maximized = v.maximized.unwrap_or(false) || v.fullscreen.unwrap_or(false);
            if let (Some(r), false, false) = (v.inner_rect, self.prefs.maximized, v.minimized.unwrap_or(false)) {
                // the window's size without the text size setting
                let size = r.size() * i.pixels_per_point() / i.viewport().native_pixels_per_point.unwrap_or(1.0);
                if size.x > 200.0 {
                    self.prefs.size = [size.x.round(), size.y.round()];
                }
            }
        });
        if self.prefs != self.saved {
            // once it settles, not on every step of a slider or a resize
            let at = *self.save_at.get_or_insert_with(|| Instant::now() + Duration::from_millis(600));
            if Instant::now() >= at {
                self.prefs.save();
                self.saved = self.prefs.clone();
                self.save_at = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(650));
            }
        }
    }
}

// ---- helpers ---------------------------------------------------------------------

fn short(text: &str, max: usize) -> String {
    if text.chars().count() > max {
        text.chars().take(max.saturating_sub(1)).collect::<String>().trim_end().to_string() + "…"
    } else {
        text.to_string()
    }
}

fn file_name(path: &str) -> String {
    if path.starts_with("http") || !path.contains(['/', '\\']) || !std::path::Path::new(path).exists() {
        return path.trim_end_matches('/').to_string();
    }
    std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.into())
}

fn engine_name(key: &str) -> &'static str {
    match key {
        "ollama" => "Ollama",
        "llamacpp" => "llama.cpp",
        "lmstudio" => "LM Studio",
        "airllm" => "AirLLM",
        _ => "Engine",
    }
}

fn capitalize(s: &str) -> String {
    if s.starts_with("llama") {
        return s.into(); // llama.cpp and llama-server are names
    }
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Show a folder in Explorer (or the file manager).
fn open_folder(path: &std::path::Path) {
    let cmd = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = std::process::Command::new(cmd).arg(path).spawn();
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.fit_screen(ctx);
        while let Ok(ev) = self.rx.try_recv() {
            self.handle(ev, ctx);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        theme::sync(ctx);
        ui.painter().rect_filled(ctx.viewport_rect(), CornerRadius::ZERO, c().bg);
        let (dropped, hovering) = ctx.input(|i| (i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<_>>(), !i.raw.hovered_files.is_empty()));
        if !dropped.is_empty() {
            self.add_files(dropped);
            self.view = View::Chat;
            self.focus_input = true;
        }
        self.shortcuts(ctx);
        self.sidebar(ui);
        match self.view {
            View::Chat => self.chat_view(ui),
            View::Models => self.models_view(ui),
            View::Settings => self.settings_view(ui),
        }
        self.draw_toast(ui);
        self.draw_confirm(ui);
        if hovering {
            let screen = ctx.viewport_rect();
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop")));
            p.rect_filled(screen, CornerRadius::ZERO, c().side.gamma_multiply(0.88));
            p.rect_stroke(screen.shrink(18.0), CornerRadius::same(20), Stroke::new(2.0_f32, c().side_muted), egui::StrokeKind::Inside);
            p.text(screen.center(), Align2::CENTER_CENTER, "Drop to attach", display(38.0), c().side_text);
        }
        self.keep_prefs(ctx);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        cli::stop(&self.stop);
        self.prefs.save();
        if let Some(a) = &self.answering {
            if let Some(chat) = self.chats.iter().find(|c| c.id == a.chat) {
                store::save(chat);
            }
        }
    }
}

fn main() -> eframe::Result {
    let prefs = Prefs::load();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("CherryColaLLM")
        .with_inner_size(prefs.size)
        .with_maximized(prefs.maximized)
        .with_min_inner_size([720.0, 480.0])
        .with_drag_and_drop(true);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(ICON_PNG) {
        viewport = viewport.with_icon(icon);
    }
    let opts = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Glow, ..Default::default() };
    eframe::run_native("CherryColaLLM", opts, Box::new(|cc| Ok(Box::new(App::new(cc, prefs)))))
}
