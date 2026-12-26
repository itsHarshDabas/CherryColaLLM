//! Draws an answer: headings, lists, tables, quotes, code with colours,
//! links and simple maths. Parsing happens when the text changes, not on
//! every frame.
use crate::math;
use crate::theme::*;
use crate::widgets::{icon_button, On};
use eframe::egui::{
    self, pos2,
    text::{CCursor, LayoutJob, TextFormat},
    vec2, Align, Color32, CornerRadius, Frame, Label, Layout, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd, TextMergeStream};
use std::ops::Range;

/// Starts a code span that is really maths (a private-use character).
const MATH: char = '\u{F8FE}';

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    text: String,
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Text(Vec<Span>),
    Heading(u8, Vec<Span>),
    Code { lang: String, text: String },
    List { start: Option<u64>, items: Vec<(Option<bool>, Vec<Block>)> },
    Quote(Vec<Block>),
    Table { align: Vec<Alignment>, head: Vec<Vec<Span>>, rows: Vec<Vec<Vec<Span>>> },
    Rule,
}

// ---- parsing ---------------------------------------------------------------------

/// Turn \( \), \[ \], $$ $$ and obvious $ $ maths into marked code spans.
fn mark_maths(src: &str) -> String {
    if !src.contains('$') && !src.contains("\\(") && !src.contains("\\[") {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len());
    let mut fence = false;
    let mut prose = String::new();
    for line in src.split_inclusive('\n') {
        let t = line.trim_start();
        let edge = t.starts_with("```") || t.starts_with("~~~");
        if edge || fence {
            out += &maths_in(&prose);
            prose.clear();
            out += line;
            if edge {
                fence = !fence;
            }
        } else {
            prose += line;
        }
    }
    out + &maths_in(&prose)
}

/// `$…$` is also how prices and shell variables are written.
fn looks_like_maths(m: &str) -> bool {
    if m.contains('\n') || m.starts_with(' ') || m.ends_with(' ') {
        return false;
    }
    let words = m.split(|ch: char| !ch.is_alphabetic()).any(|w| w.chars().count() > 2);
    let whole = m.starts_with(char::is_alphabetic) && m.ends_with(|ch: char| ch.is_alphanumeric() || ch == ')');
    m.contains(['\\', '^', '_', '=']) || (whole && !words && !m.contains(' ') && (m.chars().count() == 1 || m.contains(['+', '-', '*', '/', '(', '<', '>', ','])))
}

fn maths_in(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find(['$', '\\', '`']) {
        out += &rest[..at];
        rest = &rest[at..];
        let (open, close, block) = if rest.starts_with("$$") {
            ("$$", "$$", true)
        } else if rest.starts_with("\\[") {
            ("\\[", "\\]", true)
        } else if rest.starts_with("\\(") {
            ("\\(", "\\)", false)
        } else if rest.starts_with('$') {
            ("$", "$", false)
        } else if rest.starts_with('`') {
            // leave code spans alone
            let n = rest.chars().take_while(|&ch| ch == '`').count();
            let end = rest[n..].find(&"`".repeat(n)).map_or(n, |e| n + e + n);
            out += &rest[..end];
            rest = &rest[end..];
            continue;
        } else {
            let n = 1 + rest[1..].chars().next().map_or(0, char::len_utf8);
            out += &rest[..n];
            rest = &rest[n..];
            continue;
        };
        let body = &rest[open.len()..];
        let inner = body.find(close).map(|e| &body[..e]);
        let ok = inner.is_some_and(|m| {
            !m.trim().is_empty()
                && !m.contains('`')
                && (open != "$" || looks_like_maths(m))
        });
        match inner {
            Some(m) if ok => {
                let text = math::to_text(m);
                let lines: Vec<String> = text.lines().map(|l| format!("`{MATH}{l}`")).collect();
                if block {
                    out += &format!("\n\n{}\n\n", lines.join("  \n"));
                } else {
                    out += &lines.join(" ");
                }
                rest = &body[m.len() + close.len()..];
            }
            _ => {
                out += open;
                rest = body;
            }
        }
    }
    out + rest
}

pub fn parse(src: &str) -> Vec<Block> {
    let src = mark_maths(src);
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut p = Builder { events: TextMergeStream::new(Parser::new_ext(&src, opts)), style: Span::default(), task: None };
    p.blocks(None)
}

struct Builder<'a> {
    events: TextMergeStream<'a, Parser<'a>>,
    style: Span,
    task: Option<bool>,
}

impl<'a> Builder<'a> {
    fn blocks(&mut self, end: Option<TagEnd>) -> Vec<Block> {
        let mut out = vec![];
        let mut loose: Vec<Span> = vec![];
        while let Some(ev) = self.events.next() {
            let is_inline = matches!(
                ev,
                Event::Text(_) | Event::Code(_) | Event::SoftBreak | Event::HardBreak | Event::InlineHtml(_)
                    | Event::Start(Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. })
                    | Event::End(TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image)
            );
            if is_inline {
                self.inline(ev, &mut loose); // tight list items have no paragraph
                continue;
            }
            if let Event::TaskListMarker(done) = ev {
                self.task = Some(done);
                continue;
            }
            if !loose.is_empty() {
                out.push(Block::Text(std::mem::take(&mut loose)));
            }
            match ev {
                Event::End(e) if Some(e) == end => return out,
                Event::Start(Tag::Paragraph) => {
                    let s = self.spans(TagEnd::Paragraph);
                    if !s.is_empty() {
                        out.push(Block::Text(s));
                    }
                }
                Event::Start(Tag::Heading { level, .. }) => {
                    let n = match level {
                        HeadingLevel::H1 => 1,
                        HeadingLevel::H2 => 2,
                        HeadingLevel::H3 => 3,
                        _ => 4,
                    };
                    out.push(Block::Heading(n, self.spans(TagEnd::Heading(level))));
                }
                Event::Start(Tag::CodeBlock(kind)) => {
                    let lang = match kind {
                        CodeBlockKind::Fenced(l) => l.split([' ', ',', '{']).next().unwrap_or("").to_string(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    let mut text = String::new();
                    for ev in self.events.by_ref() {
                        match ev {
                            Event::Text(t) => text += &t,
                            Event::End(TagEnd::CodeBlock) => break,
                            _ => {}
                        }
                    }
                    out.push(Block::Code { lang, text: text.trim_end().replace('\t', "    ") });
                }
                Event::Start(Tag::List(start)) => {
                    let mut items = vec![];
                    while let Some(ev) = self.events.next() {
                        match ev {
                            Event::Start(Tag::Item) => {
                                self.task = None;
                                let b = self.blocks(Some(TagEnd::Item));
                                items.push((self.task.take(), b));
                            }
                            Event::End(TagEnd::List(_)) => break,
                            _ => {}
                        }
                    }
                    out.push(Block::List { start, items });
                }
                Event::Start(Tag::BlockQuote(k)) => {
                    let b = self.blocks(Some(TagEnd::BlockQuote(k)));
                    out.push(Block::Quote(b));
                }
                Event::Start(Tag::Table(align)) => out.push(self.table(align)),
                Event::Start(Tag::HtmlBlock) => {
                    let mut text = String::new();
                    for ev in self.events.by_ref() {
                        match ev {
                            Event::Html(t) | Event::Text(t) => text += &t,
                            Event::End(TagEnd::HtmlBlock) => break,
                            _ => {}
                        }
                    }
                    let text = text.trim().to_string();
                    if !text.is_empty() {
                        out.push(Block::Text(vec![Span { text, ..Default::default() }]));
                    }
                }
                Event::Rule => out.push(Block::Rule),
                _ => {}
            }
        }
        if !loose.is_empty() {
            out.push(Block::Text(loose));
        }
        out
    }

    fn table(&mut self, align: Vec<Alignment>) -> Block {
        let (mut head, mut rows, mut row) = (vec![], vec![], vec![]);
        while let Some(ev) = self.events.next() {
            match ev {
                Event::Start(Tag::TableCell) => row.push(self.spans(TagEnd::TableCell)),
                Event::End(TagEnd::TableHead) => head = std::mem::take(&mut row),
                Event::End(TagEnd::TableRow) => rows.push(std::mem::take(&mut row)),
                Event::End(TagEnd::Table) => break,
                _ => {}
            }
        }
        Block::Table { align, head, rows }
    }

    fn spans(&mut self, end: TagEnd) -> Vec<Span> {
        let mut out = vec![];
        while let Some(ev) = self.events.next() {
            if matches!(&ev, Event::End(e) if *e == end) {
                break;
            }
            self.inline(ev, &mut out);
        }
        out
    }

    fn inline(&mut self, ev: Event<'a>, out: &mut Vec<Span>) {
        match ev {
            Event::Text(t) => self.text(&t, out),
            Event::Code(t) => match t.strip_prefix(MATH) {
                Some(m) => out.push(Span { text: m.to_string(), italic: true, ..self.style.clone() }),
                None => out.push(Span { text: t.to_string(), code: true, ..self.style.clone() }),
            },
            Event::SoftBreak | Event::HardBreak => out.push(Span { text: "\n".into(), ..self.style.clone() }),
            Event::InlineHtml(t) => match t.to_lowercase().trim_matches(['<', '>', '/', ' ']) {
                "br" => out.push(Span { text: "\n".into(), ..Default::default() }),
                _ => out.push(Span { text: t.to_string(), ..self.style.clone() }),
            },
            Event::Start(Tag::Emphasis) => self.style.italic = true,
            Event::End(TagEnd::Emphasis) => self.style.italic = false,
            Event::Start(Tag::Strong) => self.style.bold = true,
            Event::End(TagEnd::Strong) => self.style.bold = false,
            Event::Start(Tag::Strikethrough) => self.style.strike = true,
            Event::End(TagEnd::Strikethrough) => self.style.strike = false,
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => self.style.link = Some(dest_url.to_string()),
            Event::End(TagEnd::Link | TagEnd::Image) => self.style.link = None,
            _ => {}
        }
    }

    /// Plain text; bare web addresses become links.
    fn text(&mut self, t: &str, out: &mut Vec<Span>) {
        let mut rest = t;
        while self.style.link.is_none() {
            let Some(at) = [rest.find("https://"), rest.find("http://")].into_iter().flatten().min() else { break };
            let url = &rest[at..];
            let end = url.find(|ch: char| ch.is_whitespace() || "<>\"|".contains(ch)).unwrap_or(url.len());
            let mut url = url[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', '\'']);
            if url.ends_with(')') && !url.contains('(') {
                url = url.trim_end_matches(')');
            }
            if at > 0 {
                out.push(Span { text: rest[..at].to_string(), ..self.style.clone() });
            }
            out.push(Span { text: url.to_string(), link: Some(url.to_string()), ..self.style.clone() });
            rest = &rest[at + url.len()..];
        }
        if !rest.is_empty() {
            out.push(Span { text: rest.to_string(), ..self.style.clone() });
        }
    }
}

// ---- drawing ---------------------------------------------------------------------

const BODY: f32 = 15.0;
const LINE: f32 = 24.0;

/// The text, and which characters of it are links.
fn job(spans: &[Span], size: f32, line: f32, strong: bool, color: Color32) -> (LayoutJob, Vec<(Range<usize>, String)>) {
    let p = c();
    let mut job = LayoutJob::default();
    let mut links = vec![];
    let mut at = 0;
    for s in spans {
        let bold = s.bold || strong;
        let mut f = TextFormat { font_id: if bold { semibold(size) } else { regular(size) }, color, line_height: Some(line), italics: s.italic, valign: Align::Center, ..Default::default() };
        if s.code {
            f.font_id = mono(size - 1.8);
            f.color = p.code_name;
            f.background = p.surface2;
            f.background_margin = Margin::symmetric(4, 0);
            f.background_corner_radius = CornerRadius::same(5);
        }
        if s.strike {
            f.strikethrough = Stroke::new(1.0_f32, color);
        }
        let n = s.text.chars().count();
        if let Some(url) = &s.link {
            f.color = p.accent_text;
            f.underline = Stroke::new(1.0_f32, p.accent_text.gamma_multiply(0.5));
            links.push((at..at + n, url.clone()));
        }
        at += n;
        job.append(&s.text, 0.0, f);
    }
    (job, links)
}

fn draw(ui: &mut Ui, (job, links): (LayoutJob, Vec<(Range<usize>, String)>)) {
    let label = Label::new(job).wrap().selectable(true);
    if links.is_empty() {
        ui.add(label);
        return;
    }
    let (pos, galley, resp) = label.sense(Sense::click()).layout_in_ui(ui);
    let hit = resp.hover_pos().and_then(|m| {
        let CCursor { index, .. } = galley.cursor_from_pos(m - pos);
        // the cursor sits between characters: check the pointer is on the text
        let near = galley.pos_from_cursor(CCursor::new(index)).translate(pos.to_vec2()).expand2(vec2(12.0, 3.0)).contains(m);
        links.iter().find(|(r, _)| near && r.start <= index.0 && index.0 <= r.end).map(|(_, u)| u.clone())
    });
    egui::text_selection::LabelSelectionState::label_text_selection(ui, &resp, pos, galley, c().text, Stroke::NONE);
    if let Some(url) = hit {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let web = url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:");
        if resp.on_hover_text(&url).clicked() && web {
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
    }
}

pub fn show(ui: &mut Ui, blocks: &[Block]) {
    show_in(ui, blocks, c().text, 0);
}

fn show_in(ui: &mut Ui, blocks: &[Block], color: Color32, depth: usize) {
    let p = c();
    ui.spacing_mut().item_spacing.y = 0.0;
    for (i, b) in blocks.iter().enumerate() {
        if i > 0 {
            let gap = match b {
                Block::Heading(..) => 18.0,
                Block::List { .. } if depth > 0 => 2.0,
                Block::List { .. } => 6.0,
                Block::Code { .. } | Block::Table { .. } | Block::Rule => 12.0,
                _ => 10.0,
            };
            ui.add_space(gap);
        }
        match b {
            Block::Text(s) => draw(ui, job(s, BODY, LINE, false, color)),
            Block::Heading(n, s) => {
                let (size, line) = [(22.0, 30.0), (19.0, 27.0), (16.5, 25.0), (15.0, 24.0)][(*n as usize - 1).min(3)];
                draw(ui, job(s, size, line, true, color));
            }
            Block::Rule => {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0_f32, p.border));
            }
            Block::Code { lang, text } => code_block(ui, lang, text, i),
            Block::Quote(inner) => {
                let left = ui.cursor().left();
                let r = ui.scope(|ui| {
                    ui.horizontal_top(|ui| {
                        ui.add_space(14.0);
                        ui.vertical(|ui| show_in(ui, inner, p.muted, depth));
                    });
                });
                let y = r.response.rect.y_range();
                ui.painter().rect_filled(Rect::from_x_y_ranges(left..=left + 3.0, y), CornerRadius::same(2), p.accent);
            }
            Block::List { start, items } => list(ui, *start, items, color, depth),
            Block::Table { align, head, rows } => table(ui, align, head, rows, color, i),
        }
    }
}

fn list(ui: &mut Ui, start: Option<u64>, items: &[(Option<bool>, Vec<Block>)], color: Color32, depth: usize) {
    let p = c();
    let last = start.unwrap_or(0) + items.len() as u64;
    let indent = if start.is_some() { 14.0 + 8.5 * last.to_string().len() as f32 } else { 20.0 };
    for (k, (task, blocks)) in items.iter().enumerate() {
        if k > 0 {
            ui.add_space(if blocks.len() > 1 && depth == 0 { 6.0 } else { 3.0 });
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (r, _) = ui.allocate_exact_size(vec2(indent, LINE), Sense::hover());
            let mid = r.top() + LINE / 2.0;
            match (task, start) {
                (Some(done), _) => {
                    let b = Rect::from_center_size(pos2(r.left() + 8.0, mid), Vec2::splat(14.0));
                    ui.painter().rect(b, CornerRadius::same(4), if *done { p.accent } else { Color32::TRANSPARENT }, Stroke::new(1.3_f32, if *done { p.accent } else { p.faint }), StrokeKind::Inside);
                    if *done {
                        ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, icon::CHECK, regular(11.0), Color32::WHITE);
                    }
                }
                (None, Some(n)) => {
                    ui.painter().text(pos2(r.right() - 7.0, mid), egui::Align2::RIGHT_CENTER, format!("{}.", n + k as u64), semibold(BODY - 1.0), p.accent_text);
                }
                (None, None) => {
                    let at = pos2(r.left() + 7.0, mid + 0.5);
                    if depth == 0 {
                        ui.painter().circle_filled(at, 2.6, p.accent_text);
                    } else {
                        ui.painter().circle_stroke(at, 2.4, Stroke::new(1.2_f32, p.accent_text));
                    }
                }
            }
            ui.vertical(|ui| {
                ui.set_max_width(ui.available_width());
                show_in(ui, blocks, color, depth + 1);
            });
        });
    }
}

fn table(ui: &mut Ui, align: &[Alignment], head: &[Vec<Span>], rows: &[Vec<Vec<Span>>], color: Color32, salt: usize) {
    let p = c();
    const PAD: Vec2 = vec2(12.0, 8.0);
    const SIZE: f32 = 14.0;
    let cols = head.len().max(1);
    // natural widths, then share what's available
    let mut want = vec![40.0_f32; cols];
    for (r, row) in std::iter::once(head).chain(rows.iter().map(|r| &r[..])).enumerate() {
        for (k, cell) in row.iter().take(cols).enumerate() {
            let mut j = job(cell, SIZE, 21.0, r == 0, color).0;
            j.wrap.max_width = f32::INFINITY;
            want[k] = want[k].max(ui.painter().layout_job(j).size().x + PAD.x * 2.0 + 1.0);
        }
    }
    let avail = ui.available_width();
    let total: f32 = want.iter().sum();
    let widths: Vec<f32> = if total <= avail {
        want
    } else {
        // narrow columns keep their size; the wide ones shrink and wrap
        let (mut left, mut n) = (avail, cols as f32);
        let mut w = vec![0.0; cols];
        let mut order: Vec<usize> = (0..cols).collect();
        order.sort_by(|a, b| want[*a].total_cmp(&want[*b]));
        for k in order {
            w[k] = want[k].min(left / n).max(64.0);
            left -= w[k];
            n -= 1.0;
        }
        w
    };
    let width: f32 = widths.iter().sum();
    let body = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let bg = ui.painter().add(egui::Shape::Noop);
        let top = ui.cursor().min;
        for (r, row) in std::iter::once(head).chain(rows.iter().map(|r| &r[..])).enumerate() {
            let mut h = 21.0_f32;
            for (k, cell) in row.iter().take(cols).enumerate() {
                let mut j = job(cell, SIZE, 21.0, r == 0, color).0;
                j.wrap.max_width = widths[k] - PAD.x * 2.0;
                h = h.max(ui.painter().layout_job(j).size().y);
            }
            let (rect, _) = ui.allocate_exact_size(vec2(width, h + PAD.y * 2.0), Sense::hover());
            if r > 0 {
                ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0_f32, p.border));
            }
            let mut x = rect.left();
            for (k, cell) in row.iter().take(cols).enumerate() {
                let at = Rect::from_min_size(pos2(x, rect.top()) + PAD, vec2(widths[k] - PAD.x * 2.0, h));
                x += widths[k];
                let side = match align.get(k) {
                    Some(Alignment::Right) => Align::Max,
                    Some(Alignment::Center) => Align::Center,
                    _ => Align::Min,
                };
                ui.scope_builder(UiBuilder::new().max_rect(at).layout(Layout::top_down(side)), |ui| draw(ui, job(cell, SIZE, 21.0, r == 0, color)));
            }
            ui.advance_cursor_after_rect(rect);
        }
        let all = Rect::from_min_max(top, pos2(top.x + width, ui.cursor().top()));
        ui.painter().set(bg, egui::epaint::RectShape::new(all, CornerRadius::same(10), p.surface, Stroke::new(1.0_f32, p.border), StrokeKind::Outside));
    };
    if width > avail + 1.0 {
        egui::ScrollArea::horizontal().id_salt(("table", salt)).show(ui, body);
    } else {
        body(ui);
    }
}

fn code_block(ui: &mut Ui, lang: &str, text: &str, salt: usize) {
    let p = c();
    Frame::new().fill(p.code_bg).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(CornerRadius::same(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.set_height(34.0);
            ui.add_space(14.0);
            ui.label(RichText::new(if lang.is_empty() { "text" } else { lang }).size(12.5).color(p.muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(4.0);
                if copy_button(ui, ("code", salt), "Copy code") {
                    ui.ctx().copy_text(text.to_string());
                }
            });
        });
        egui::ScrollArea::horizontal().id_salt(("code", salt)).show(ui, |ui| {
            Frame::new().inner_margin(Margin { left: 14, right: 14, top: 0, bottom: 12 }).show(ui, |ui| {
                type Cache = egui::cache::FrameCache<LayoutJob, Highlighter>;
                let j = ui.memory_mut(|m| m.caches.cache::<Cache>().get((lang, text, is_light())).clone());
                ui.add(Label::new(j).extend());
            });
        });
    });
}

/// A copy button that turns into a tick for a moment.
pub fn copy_button(ui: &mut Ui, salt: impl egui::AsIdSalt, tip: &str) -> bool {
    let id = ui.make_persistent_id(salt);
    let now = ui.input(|i| i.time);
    let done = ui.data(|d| d.get_temp::<f64>(id)).is_some_and(|t| now - t < 1.6);
    let hit = icon_button(ui, if done { icon::CHECK } else { icon::COPY }, if done { "Copied" } else { tip }, false, On::Page).clicked();
    if hit {
        ui.data_mut(|d| d.insert_temp(id, now));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(1700));
    }
    hit
}

// ---- code colours ------------------------------------------------------------------

#[derive(Default)]
struct Highlighter;

impl egui::cache::ComputerMut<(&str, &str, bool), LayoutJob> for Highlighter {
    fn compute(&mut self, (lang, text, _): (&str, &str, bool)) -> LayoutJob {
        highlight(lang, text)
    }
}

const KEYWORDS: &str = " as async await break case catch class const continue def default del delete do done echo elif else end enum esac except export extends extern fi final finally fn for from func function global go if impl import in inline instanceof interface is lambda let local loop match mod module mut namespace new nonlocal not null None nil or and override package pass private protected pub public raise readonly ref return select self static struct super switch template then this throw throws trait True False true false try type typedef typeof union unless unsafe until use using var virtual void where while with yield ";
const SQL: &str = " select from where insert into values update set delete create table drop alter join left right inner outer on group by order having limit offset as and or not null primary key references distinct union all count sum avg min max index view case when then else end ";
const TYPES: &str = " int float double char bool boolean long short byte string str String Vec Option Result usize isize u8 u16 u32 u64 i8 i16 i32 i64 f32 f64 list dict set tuple object number any unsigned signed size_t ";

fn highlight(lang: &str, text: &str) -> LayoutJob {
    let p = c();
    let lang = lang.to_lowercase();
    let mut job = LayoutJob::default();
    let mut push = |s: &str, color: Color32| {
        job.append(s, 0.0, TextFormat { font_id: mono(13.2), color, line_height: Some(20.0), ..Default::default() });
    };
    if matches!(lang.as_str(), "" | "text" | "txt" | "plaintext" | "output" | "log" | "markdown" | "md") || text.len() > 60_000 {
        push(text, p.code_text);
        return job;
    }
    let sql = lang.contains("sql");
    let hash = !matches!(lang.as_str(), "c" | "cpp" | "c++" | "h" | "hpp" | "cs" | "csharp" | "java" | "js" | "javascript" | "ts" | "typescript" | "tsx" | "jsx" | "rust" | "rs" | "go" | "swift" | "kotlin" | "css" | "scss" | "json" | "html" | "xml" | "php");
    let slashes = !hash || lang == "php";
    let dashes = sql || matches!(lang.as_str(), "lua" | "haskell" | "hs");
    let markup = matches!(lang.as_str(), "html" | "xml" | "svg");
    let s: Vec<(usize, char)> = text.char_indices().collect();
    let byte = |i: usize| s.get(i).map_or(text.len(), |x| x.0);
    let at = |i: usize| s.get(i).map(|x| x.1);
    let starts = |i: usize, t: &str| text[byte(i)..].starts_with(t);
    let (mut i, mut plain) = (0, 0);
    while i < s.len() {
        let ch = s[i].1;
        let mut end = i;
        let mut color = p.code_text;
        if (hash && ch == '#') || (slashes && starts(i, "//")) || (dashes && starts(i, "--")) {
            while end < s.len() && s[end].1 != '\n' {
                end += 1;
            }
            color = p.code_comment;
        } else if starts(i, "/*") || (markup && starts(i, "<!--")) {
            let close = if markup { "-->" } else { "*/" };
            while end < s.len() && !starts(end, close) {
                end += 1;
            }
            end = (end + close.len()).min(s.len());
            color = p.code_comment;
        } else if ch == '"' || ch == '`' || (ch == '\'' && !(matches!(lang.as_str(), "rust" | "rs") && at(i + 2) != Some('\''))) {
            let triple = (ch != '`') && at(i + 1) == Some(ch) && at(i + 2) == Some(ch);
            end += if triple { 3 } else { 1 };
            while end < s.len() {
                if s[end].1 == '\\' {
                    end += 2;
                    continue;
                }
                if triple && s[end].1 == ch && at(end + 1) == Some(ch) && at(end + 2) == Some(ch) {
                    end += 3;
                    break;
                }
                if !triple && s[end].1 == ch {
                    end += 1;
                    break;
                }
                if !triple && s[end].1 == '\n' && ch != '`' {
                    break;
                }
                end += 1;
            }
            end = end.min(s.len());
            color = p.code_string;
        } else if ch.is_ascii_digit() {
            while end < s.len() && (s[end].1.is_ascii_alphanumeric() || s[end].1 == '.' || s[end].1 == '_') {
                end += 1;
            }
            color = p.code_number;
        } else if ch.is_alphabetic() || ch == '_' {
            while end < s.len() && (s[end].1.is_alphanumeric() || s[end].1 == '_') {
                end += 1;
            }
            let word = format!(" {} ", &text[byte(i)..byte(end)]);
            let keyword = if sql { SQL.contains(&word.to_lowercase()) } else { !markup && KEYWORDS.contains(&word) };
            if keyword {
                color = p.code_keyword;
            } else if TYPES.contains(&word) || at(end) == Some('(') || (markup && i > 0 && matches!(s[i - 1].1, '<' | '/')) {
                color = p.code_name;
            }
        } else {
            i += 1;
            continue;
        }
        if color == p.code_text {
            i = end;
            continue;
        }
        if plain < i {
            push(&text[byte(plain)..byte(i)], p.code_text);
        }
        push(&text[byte(i)..byte(end)], color);
        i = end;
        plain = end;
    }
    if plain < s.len() {
        push(&text[byte(plain)..], p.code_text);
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(b: &Block) -> String {
        match b {
            Block::Text(s) | Block::Heading(_, s) => s.iter().map(|x| x.text.as_str()).collect(),
            _ => String::new(),
        }
    }

    #[test]
    fn blocks() {
        let b = parse("# Title\n\nSome **bold** and `code`.\n\n- one\n- two\n  - deeper\n\n```py\nx = 1\n```\n\n| a | b |\n|---|--:|\n| 1 | 2 |\n");
        assert!(matches!(&b[0], Block::Heading(1, _)));
        assert_eq!(plain(&b[1]), "Some bold and code.");
        assert!(matches!(&b[2], Block::List { start: None, items } if items.len() == 2 && items[1].1.len() == 2));
        assert_eq!(b[3], Block::Code { lang: "py".into(), text: "x = 1".into() });
        assert!(matches!(&b[4], Block::Table { head, rows, .. } if head.len() == 2 && rows.len() == 1));
    }

    #[test]
    fn half_an_answer_still_draws() {
        // what a stream looks like while it arrives
        let full = "Try **this**:\n\n```rust\nfn main() {}\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n1. x\n2. \\(y^2\\)\n";
        for n in 0..=full.len() {
            parse(&full[..n]);
        }
        assert_eq!(parse("```py\nprint(1)"), vec![Block::Code { lang: "py".into(), text: "print(1)".into() }]);
    }

    #[test]
    fn maths_but_not_money() {
        assert_eq!(plain(&parse(r"so \(x^2\) is")[0]), "so x² is");
        assert_eq!(plain(&parse("so $x^2$ is")[0]), "so x² is");
        assert_eq!(plain(&parse("costs $5 and $10, or $5-$10")[0]), "costs $5 and $10, or $5-$10");
        assert_eq!(plain(&parse("`$x^2$`")[0]), "$x^2$");
        assert_eq!(plain(&parse("size $s$ and $f(x)$ for $n-1$")[0]), "size s and f(x) for n-1");
        assert_eq!(plain(&parse("set $HOME/bin and $PATH:$USER, $a-$b")[0]), "set $HOME/bin and $PATH:$USER, $a-$b");
        let b = parse("Then:\n\\[ a = \\frac{1}{2} \\]\ndone");
        assert_eq!(b.iter().map(plain).collect::<Vec<_>>(), ["Then:", "a = 1/2", "done"]);
    }

    #[test]
    fn bare_links() {
        let b = parse("See https://example.com/a_(b), then (https://x.org).");
        let Block::Text(s) = &b[0] else { panic!() };
        let links: Vec<_> = s.iter().filter_map(|x| x.link.as_deref()).collect();
        assert_eq!(links, ["https://example.com/a_(b)", "https://x.org"]);
        assert_eq!(plain(&b[0]), "See https://example.com/a_(b), then (https://x.org).");
    }

    #[test]
    fn highlighting_keeps_every_character() {
        for (lang, code) in [("python", "def f(x):  # hé\n    return 'a\\'b' + \"\"\"doc\"\"\" + 0x1F\n"), ("rust", "fn f<'a>(x: &'a str) -> char { 'x' /* y */ }"), ("sql", "SELECT * FROM t -- all"), ("html", "<p class=\"a\">hi</p><!-- x"), ("js", "`unclosed ${a}")] {
            assert_eq!(highlight(lang, code).text, code, "{lang}");
        }
    }
}
