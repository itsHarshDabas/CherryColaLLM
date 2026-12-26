//! What the app keeps between runs: one JSON file per chat, and the
//! window's own preferences, in the CherryCola data folder.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Who {
    Me,
    Ai,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Msg {
    pub who: Who,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// The model that wrote this answer, and how long it took in seconds.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub secs: f32,
    /// Why there's no answer, or only a part of one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Why a good answer ends where it does (a length limit).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

impl Msg {
    pub fn new(who: Who, text: impl Into<String>) -> Self {
        Msg { who, text: text.into(), files: vec![], model: String::new(), secs: 0.0, error: None, note: None }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Chat {
    pub id: u64,
    #[serde(default)]
    pub title: String,
    pub msgs: Vec<Msg>,
    #[serde(default)]
    pub pinned: bool,
    /// When it was last written to, in ms; older chats only have their id.
    #[serde(default)]
    pub updated: u64,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl Chat {
    pub fn new() -> Self {
        Chat { id: now_ms(), title: String::new(), msgs: vec![], pinned: false, updated: 0 }
    }

    pub fn when(&self) -> u64 {
        self.updated.max(self.id)
    }

    /// Earlier turns for `ask --history` (the last, unanswered pair excluded).
    pub fn history(&self) -> Vec<(String, String)> {
        self.msgs
            .iter()
            .map(|m| (m, split_thinking(&m.text).1))
            .filter(|(_, text)| !text.is_empty())
            .map(|(m, text)| {
                let role = if m.who == Who::Me { "user" } else { "assistant" };
                let mut text = text.to_string();
                if !m.files.is_empty() {
                    let names: Vec<String> = m.files.iter().map(|f| f.rsplit(['/', '\\']).next().unwrap_or(f).to_string()).collect();
                    text = format!("[attached: {}]\n{}", names.join(", "), text);
                }
                (role.to_string(), text)
            })
            .collect()
    }

    /// The whole chat as Markdown, for Copy as Markdown.
    pub fn markdown(&self) -> String {
        let mut out = format!("# {}\n", self.title);
        for m in &self.msgs {
            let who = match (m.who, m.model.as_str()) {
                (Who::Me, _) => "You",
                (Who::Ai, "") => "CherryColaLLM",
                (Who::Ai, model) => model,
            };
            out += &format!("\n**{who}:**\n\n{}\n", split_thinking(&m.text).1);
        }
        out
    }

    pub fn matches(&self, query: &str) -> bool {
        self.title.to_lowercase().contains(query) || self.msgs.iter().any(|m| m.text.to_lowercase().contains(query))
    }
}

/// (what the model thought to itself, its answer). Reasoning models write
/// the first part between <think> tags.
pub fn split_thinking(text: &str) -> (Option<&str>, &str) {
    let t = text.trim_start();
    match t.strip_prefix("<think>") {
        Some(rest) => match rest.split_once("</think>") {
            Some((think, answer)) => (Some(think.trim()), answer.trim_start()),
            None => (Some(rest.trim()), ""),
        },
        None => (None, t),
    }
}

/// The preferences behind Settings, and where the window was.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// dark, light or system
    pub theme: String,
    pub zoom: f32,
    pub motion: bool,
    pub sidebar: bool,
    pub preset: String,
    /// The model picked in this window; empty follows the default model.
    pub model: String,
    pub size: [f32; 2],
    pub maximized: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { theme: "dark".into(), zoom: 1.0, motion: true, sidebar: true, preset: "balanced".into(), model: String::new(), size: [1240.0, 800.0], maximized: false }
    }
}

impl Prefs {
    fn path() -> PathBuf {
        dir().parent().map(Path::to_path_buf).unwrap_or_default().join("window.json")
    }

    pub fn load() -> Self {
        let mut p: Prefs = std::fs::read_to_string(Self::path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        p.zoom = p.zoom.clamp(0.8, 1.6);
        p.size = [p.size[0].clamp(760.0, 8000.0), p.size[1].clamp(480.0, 8000.0)];
        p
    }

    pub fn save(&self) {
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(), t);
        }
    }
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            if cfg!(windows) {
                std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("CherryCola"))
            } else {
                std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
            }
        })
        .unwrap_or_else(|| PathBuf::from("."));
    let d = base.join("cherrycola").join("gui-chats");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn load_all() -> Vec<Chat> {
    let mut chats: Vec<Chat> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|t| serde_json::from_str::<Chat>(&t).ok())
        .filter(|c| !c.msgs.is_empty())
        .collect();
    chats.sort_by_key(|c| std::cmp::Reverse(c.when()));
    chats
}

/// Written to a side file first, so a crash can't leave half a chat.
pub fn save(c: &Chat) {
    if c.msgs.is_empty() {
        return;
    }
    if let Ok(t) = serde_json::to_string_pretty(c) {
        let path = dir().join(format!("{}.json", c.id));
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, t).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

pub fn remove(c: &Chat) {
    let _ = std::fs::remove_file(dir().join(format!("{}.json", c.id)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_chats_from_older_versions() {
        let old = r#"{"id": 1764150000000, "title": "Hi", "msgs": [{"who": "Me", "text": "hi", "files": []}, {"who": "Ai", "text": "hello"}]}"#;
        let c: Chat = serde_json::from_str(old).unwrap();
        assert_eq!((c.when(), c.pinned, c.msgs.len()), (1764150000000, false, 2));
        assert!(c.msgs[1].error.is_none());
        let p: Prefs = serde_json::from_str("{}").unwrap();
        assert!(p == Prefs::default());
    }

    #[test]
    fn thinking_stays_out_of_history() {
        assert_eq!(split_thinking("<think>\nhm\n</think>\n\nHi"), (Some("hm"), "Hi"));
        assert_eq!(split_thinking("<think>still going"), (Some("still going"), ""));
        assert_eq!(split_thinking("Hi"), (None, "Hi"));
        let mut c = Chat::new();
        c.msgs = vec![Msg::new(Who::Me, "q"), Msg::new(Who::Ai, "<think>x</think>a"), Msg::new(Who::Ai, "<think>cut off")];
        assert_eq!(c.history(), [("user".to_string(), "q".to_string()), ("assistant".to_string(), "a".to_string())]);
    }
}
