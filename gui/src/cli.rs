//! Running the `cherrycolallm` command and streaming what it prints.
use eframe::egui;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

pub enum Event {
    Chunk(u64, String),
    /// What an answer is doing before its text comes: "Loading …", "Thinking…"
    Progress(u64, String),
    Done(u64, Option<End>),
    Models(Result<Value, String>),
    Status(Result<Value, String>),
    Recommend(Result<Value, String>),
    PullLine(String),
    PullDone(Option<String>, egui::Context),
    Note(String),
    /// Model settings panel: (what, JSON or plain text / error)
    Data(&'static str, Result<Value, String>),
}

/// Next to this exe if it's there (the installer puts them together), else PATH.
fn cli_path() -> PathBuf {
    let name = if cfg!(windows) { "cherrycolallm.exe" } else { "cherrycolallm" };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let next = dir.join(name);
            if next.is_file() {
                return next;
            }
        }
    }
    PathBuf::from(name)
}

fn command(args: &[String]) -> Command {
    let mut cmd = Command::new(cli_path());
    cmd.args(args).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

fn strs(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| s.to_string()).collect()
}

fn run_text(args: &[String]) -> Result<String, String> {
    let out = command(args).output().map_err(|e| format!("could not run cherrycolallm: {e}. Is it installed?"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let err = err.strip_prefix("CherryColaLLM: ").unwrap_or(&err);
        Err(if err.is_empty() { "cherrycolallm failed".into() } else { err.into() })
    }
}

/// Run a quick command and send its result as `make(Ok(json or text))`.
pub fn run_json_event(tx: &Sender<Event>, ctx: &egui::Context, args: &[&str], make: fn(Result<Value, String>) -> Event) {
    let (tx, ctx, args) = (tx.clone(), ctx.clone(), strs(args));
    std::thread::spawn(move || {
        let r = run_text(&args).map(|t| serde_json::from_str::<Value>(&t).unwrap_or(Value::String(t)));
        let _ = tx.send(make(r));
        ctx.request_repaint();
    });
}

/// Someone pressed Stop, so the answer's process didn't fail: we ended it.
static STOPPED: AtomicBool = AtomicBool::new(false);

/// Kill the answer that's streaming.
pub fn stop(slot: &Arc<Mutex<Option<Child>>>) {
    STOPPED.store(true, Ordering::SeqCst);
    if let Ok(mut g) = slot.lock() {
        if let Some(c) = g.as_mut() {
            let _ = c.kill();
        }
    }
}

fn wait(slot: &Arc<Mutex<Option<Child>>>) -> bool {
    loop {
        {
            let mut g = slot.lock().unwrap();
            match g.as_mut().map(|c| c.try_wait()) {
                Some(Ok(Some(st))) => {
                    *g = None;
                    return st.success();
                }
                Some(Ok(None)) => {}
                _ => {
                    *g = None;
                    return false;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
}

/// A line `ask` wrote on stderr: "(Thinking…)" says what is going on, and
/// "CherryColaLLM: …" is for the person reading. The rest (warnings from
/// Python, a traceback) is only worth showing when the command fails.
enum Note {
    Progress(String),
    Message(String),
    Other(String),
}

fn note(line: &str) -> Note {
    let line = line.trim_end();
    if let Some(inner) = line.strip_prefix('(').and_then(|l| l.strip_suffix(')')) {
        Note::Progress(inner.to_string())
    } else if let Some(text) = line.strip_prefix("CherryColaLLM: ") {
        Note::Message(text.to_string())
    } else {
        Note::Other(line.to_string())
    }
}

/// How an answer ended, when it didn't simply finish.
#[derive(Debug, PartialEq)]
pub enum End {
    /// The person pressed Stop.
    Stopped,
    /// A length limit ended it. What came is good to keep.
    Short(String),
    Failed(String),
}

fn outcome(ok: bool, stopped: bool, message: &str, other: &str) -> Option<End> {
    if stopped {
        return Some(End::Stopped);
    }
    if ok {
        return Some(message).filter(|m| !m.is_empty()).map(|m| End::Short(m.into()));
    }
    if !message.is_empty() {
        return Some(End::Failed(message.into()));
    }
    let last = other.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no reason given").trim();
    Some(End::Failed(format!("CherryColaLLM stopped unexpectedly ({last}). Try again.")))
}

#[allow(clippy::too_many_arguments)]
pub fn ask(
    tx: &Sender<Event>,
    ctx: &egui::Context,
    slot: Arc<Mutex<Option<Child>>>,
    id: u64,
    question: String,
    files: Vec<PathBuf>,
    history: Vec<(String, String)>,
    web: bool,
    model: Option<String>,
    preset: String,
) {
    STOPPED.store(false, Ordering::SeqCst);
    let (tx, ctx) = (tx.clone(), ctx.clone());
    std::thread::spawn(move || {
        let fail = |e: String| {
            let _ = tx.send(Event::Done(id, Some(End::Failed(e))));
            ctx.request_repaint();
        };
        // `history` is everything before this question.
        let past: Vec<Value> = history.iter().map(|(r, t)| serde_json::json!({"role": r, "content": t})).collect();
        let hist_path = std::env::temp_dir().join(format!("cherrycola-history-{id}.json"));
        if std::fs::write(&hist_path, serde_json::to_string(&past).unwrap_or_default()).is_err() {
            return fail("could not write the chat history".into());
        }
        let mut args = strs(&["ask", "--preset", &preset, "--history"]);
        args.push(hist_path.to_string_lossy().into_owned());
        if web {
            args.push("--web".into());
        }
        if let Some(m) = model {
            args.push("-m".into());
            args.push(m);
        }
        for f in &files {
            args.push("--attach".into());
            args.push(f.to_string_lossy().into_owned());
        }
        args.push("--".into());
        args.push(question);
        let mut child = match command(&args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
            Ok(c) => c,
            Err(e) => return fail(format!("could not run cherrycolallm: {e}. Is it installed?")),
        };
        let mut out = child.stdout.take();
        let err_pipe = child.stderr.take();
        *slot.lock().unwrap() = Some(child);
        if STOPPED.load(Ordering::SeqCst) {
            stop(&slot); // pressed while the command was starting
        }
        let (err_tx, err_ctx) = (tx.clone(), ctx.clone());
        let err_thread = std::thread::spawn(move || {
            // (message for the person, everything else)
            let (mut message, mut other) = (String::new(), String::new());
            let Some(pipe) = err_pipe else { return (message, other) };
            let mut in_message = false;
            for line in BufReader::new(pipe).split(b'\n').map_while(Result::ok) {
                let line = String::from_utf8_lossy(&line).into_owned();
                let (to, text) = match note(&line) {
                    Note::Progress(t) => {
                        in_message = false;
                        let _ = err_tx.send(Event::Progress(id, t));
                        err_ctx.request_repaint();
                        continue;
                    }
                    Note::Message(t) => {
                        in_message = true;
                        (&mut message, t)
                    }
                    // the lines after a message belong to it (an engine's log)
                    Note::Other(t) if in_message => (&mut message, t),
                    Note::Other(t) => (&mut other, t),
                };
                if !to.is_empty() {
                    to.push('\n');
                }
                to.push_str(&text);
            }
            (message, other)
        });
        if let Some(out) = out.as_mut() {
            let mut buf = [0u8; 1024];
            let mut pending: Vec<u8> = vec![];
            loop {
                match out.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        pending.extend_from_slice(&buf[..n]);
                        let keep = match std::str::from_utf8(&pending) {
                            Ok(_) => pending.len(),
                            Err(e) => e.valid_up_to(),
                        };
                        if keep > 0 {
                            let text = String::from_utf8_lossy(&pending[..keep]).into_owned();
                            pending.drain(..keep);
                            let _ = tx.send(Event::Chunk(id, text));
                            ctx.request_repaint();
                        }
                    }
                }
            }
        }
        let ok = wait(&slot);
        let (message, other) = err_thread.join().unwrap_or_default();
        let _ = std::fs::remove_file(&hist_path);
        let _ = tx.send(Event::Done(id, outcome(ok, STOPPED.load(Ordering::SeqCst), message.trim(), &other)));
        ctx.request_repaint();
    });
}

/// `cherrycolallm pull SPEC`, reporting its \r-separated progress lines.
pub fn pull(tx: &Sender<Event>, ctx: &egui::Context, spec: String) {
    job(tx, ctx, strs(&["pull", "--use", "--", &spec]));
}

/// A long command whose output lines show as progress (PullLine), then PullDone.
pub fn job(tx: &Sender<Event>, ctx: &egui::Context, args: Vec<String>) {
    let (tx, ctx) = (tx.clone(), ctx.clone());
    std::thread::spawn(move || {
        let mut child = match command(&args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(Event::PullDone(Some(format!("could not run cherrycolallm: {e}")), ctx.clone()));
                ctx.request_repaint();
                return;
            }
        };
        let mut readers = vec![];
        for pipe in [child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>), child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>)].into_iter().flatten() {
            let (tx, ctx) = (tx.clone(), ctx.clone());
            readers.push(std::thread::spawn(move || {
                let mut pipe = pipe;
                let (mut buf, mut line, mut last) = ([0u8; 512], Vec::<u8>::new(), String::new());
                while let Ok(n) = pipe.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    for &b in &buf[..n] {
                        if b == b'\r' || b == b'\n' {
                            let t = String::from_utf8_lossy(&line).trim().to_string();
                            line.clear();
                            if !t.is_empty() {
                                last = t.clone();
                                let _ = tx.send(Event::PullLine(t));
                                ctx.request_repaint();
                            }
                        } else {
                            line.push(b);
                        }
                    }
                }
                last
            }));
        }
        let ok = child.wait().map(|s| s.success()).unwrap_or(false);
        let lasts: Vec<String> = readers.into_iter().filter_map(|r| r.join().ok()).collect();
        let err = if ok { None } else { Some(lasts.into_iter().rev().find(|l| !l.is_empty()).unwrap_or_else(|| "download failed".into())) };
        let _ = tx.send(Event::PullDone(err, ctx.clone()));
        ctx.request_repaint();
    });
}

/// Run quick commands in order and hand each result to the settings panel.
pub fn load(tx: &Sender<Event>, ctx: &egui::Context, jobs: Vec<(&'static str, Vec<String>)>) {
    let (tx, ctx) = (tx.clone(), ctx.clone());
    std::thread::spawn(move || {
        for (tag, args) in jobs {
            let r = run_text(&args).map(|t| serde_json::from_str::<Value>(&t).unwrap_or(Value::String(t)));
            let _ = tx.send(Event::Data(tag, r));
            ctx.request_repaint();
        }
    });
}

/// Run a command that changes something, report its last line (or its
/// error) as a panel note, then reload what it changed.
pub fn change(tx: &Sender<Event>, ctx: &egui::Context, args: Vec<String>, reload: Vec<(&'static str, Vec<String>)>) {
    change_all(tx, ctx, vec![args], reload)
}

/// Like `change`, for several commands that must run one after another.
/// Stops at the first one that fails.
pub fn change_all(tx: &Sender<Event>, ctx: &egui::Context, cmds: Vec<Vec<String>>, reload: Vec<(&'static str, Vec<String>)>) {
    let (tx, ctx) = (tx.clone(), ctx.clone());
    std::thread::spawn(move || {
        let mut note = Ok(Value::String("Saved.".into()));
        for args in cmds {
            match run_text(&args) {
                Ok(t) => {
                    let lines: Vec<&str> = t.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                    if !lines.is_empty() {
                        note = Ok(Value::String(lines[lines.len().saturating_sub(2)..].join(" ")));
                    }
                }
                Err(e) => {
                    note = Err(e);
                    break;
                }
            }
        }
        let _ = tx.send(Event::Data("note", note));
        ctx.request_repaint();
        for (tag, args) in reload {
            let r = run_text(&args).map(|t| serde_json::from_str::<Value>(&t).unwrap_or(Value::String(t)));
            let _ = tx.send(Event::Data(tag, r));
            ctx.request_repaint();
        }
    });
}

type Reload = (&'static [&'static str], fn(Result<Value, String>) -> Event);

/// Run a command that changes something, report it as a note, then reload
/// what it changed.
pub fn change_then(tx: &Sender<Event>, ctx: &egui::Context, args: &[&str], reload: Vec<Reload>) {
    let (tx, ctx, args) = (tx.clone(), ctx.clone(), strs(args));
    std::thread::spawn(move || {
        let note = match run_text(&args) {
            Ok(t) => t.lines().next().unwrap_or("").to_string(),
            Err(e) => format!("⚠ {e}"),
        };
        let _ = tx.send(Event::Note(note));
        ctx.request_repaint();
        for (args, make) in reload {
            let r = run_text(&strs(args)).map(|t| serde_json::from_str::<Value>(&t).unwrap_or(Value::String(t)));
            let _ = tx.send(make(r));
            ctx.request_repaint();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stderr_lines_are_sorted() {
        assert!(matches!(note("(Thinking…)\r"), Note::Progress(t) if t == "Thinking…"));
        assert!(matches!(note("CherryColaLLM: no model"), Note::Message(t) if t == "no model"));
        assert!(matches!(note("Traceback (most recent call last):"), Note::Other(_)));
    }

    #[test]
    fn an_answer_ends_with_a_reason_a_person_can_use() {
        assert_eq!(outcome(true, false, "", "some warning"), None);
        assert_eq!(outcome(true, false, "It stopped at your limit.", ""), Some(End::Short("It stopped at your limit.".into())));
        assert_eq!(outcome(false, false, "No model.", "a warning"), Some(End::Failed("No model.".into())));
        assert_eq!(outcome(false, true, "", ""), Some(End::Stopped));
        let crash = outcome(false, false, "", "Traceback (most recent call last):\n  File x\nUnicodeEncodeError: no\n").unwrap();
        assert_eq!(crash, End::Failed("CherryColaLLM stopped unexpectedly (UnicodeEncodeError: no). Try again.".into()));
    }
}
