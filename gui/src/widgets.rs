//! The controls the window is built from, painted to match the theme.
use crate::theme::*;
use eframe::egui::{
    self, pos2, text::LayoutJob, vec2, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Painter, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, TextFormat, Ui,
    UiBuilder, Vec2, WidgetInfo, Role,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static MOTION: AtomicBool = AtomicBool::new(true);

/// Bubbles and other decoration; off in Settings > Appearance.
pub fn set_motion(on: bool) {
    MOTION.store(on, Ordering::Relaxed);
}

pub fn motion() -> bool {
    MOTION.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// The one thing to do here.
    Primary,
    /// A bordered button.
    Plain,
    /// Text that lights up on hover.
    Ghost,
    /// Deletes something.
    Danger,
}

fn focus_ring(ui: &Ui, rect: Rect, resp: &Response, radius: u8) {
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), CornerRadius::same(radius + 2), Stroke::new(2.0_f32, c().accent_text), StrokeKind::Outside);
    }
}

pub fn button_sized(ui: &mut Ui, kind: Kind, icon: &str, text: &str, min: Vec2) -> Response {
    let p = c();
    let enabled = ui.is_enabled();
    let font = if kind == Kind::Ghost { regular(13.5) } else { semibold(13.5) };
    let label = ui.painter().layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER);
    let glyph = (!icon.is_empty()).then(|| ui.painter().layout_no_wrap(icon.to_string(), regular(16.0), Color32::PLACEHOLDER));
    let gap = if glyph.is_some() && !text.is_empty() { 7.0 } else { 0.0 };
    let inner = label.size().x + gap + glyph.as_ref().map_or(0.0, |g| g.size().x);
    let pad = if kind == Kind::Ghost { 9.0 } else { 13.0 };
    let size = vec2((inner + pad * 2.0).max(min.x), min.y.max(28.0));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    if ui.is_rect_visible(rect) {
        let hot = resp.hovered() && enabled;
        let down = resp.is_pointer_button_down_on() && enabled;
        let (fill, stroke, color) = match kind {
            Kind::Primary if !enabled => (p.surface2, Stroke::NONE, p.faint),
            Kind::Primary => (if hot { p.accent_hover } else { p.accent }, Stroke::NONE, Color32::WHITE),
            Kind::Plain => (if hot { p.hover } else { p.surface2 }, Stroke::new(1.0_f32, p.border), if enabled { p.text } else { p.faint }),
            Kind::Ghost => (if hot { p.surface2 } else { Color32::TRANSPARENT }, Stroke::NONE, if hot { p.text } else { p.muted }),
            Kind::Danger => (if hot { p.accent_soft } else { Color32::TRANSPARENT }, Stroke::new(1.0_f32, if hot { p.accent_text } else { p.border }), p.accent_text),
        };
        let r = if down { rect.shrink(0.5) } else { rect };
        ui.painter().rect(r, CornerRadius::same(9), fill, stroke, StrokeKind::Inside);
        let mut x = rect.center().x - inner / 2.0;
        if let Some(g) = glyph {
            ui.painter().galley(pos2(x, rect.center().y - g.size().y / 2.0), g.clone(), color);
            x += g.size().x + gap;
        }
        ui.painter().galley(pos2(x, rect.center().y - label.size().y / 2.0), label, color);
        focus_ring(ui, rect, &resp, 9);
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn button(ui: &mut Ui, kind: Kind, icon: &str, text: &str) -> Response {
    button_sized(ui, kind, icon, text, vec2(0.0, if kind == Kind::Ghost { 28.0 } else { 32.0 }))
}

/// How an icon button is coloured.
#[derive(Clone, Copy, PartialEq)]
pub enum On {
    Page,
    Sidebar,
}

/// A square button with just an icon; `tip` says what it does.
pub fn icon_button(ui: &mut Ui, icon: &str, tip: &str, selected: bool, on: On) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let enabled = ui.is_enabled();
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, tip));
    paint_icon_button(ui, rect, &resp, icon, selected, on);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if tip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tip)
    }
}

pub fn paint_icon_button(ui: &Ui, rect: Rect, resp: &Response, icon: &str, selected: bool, on: On) {
    let p = c();
    let hot = resp.hovered();
    let (fill_hot, fill_on, color, color_hot) = match on {
        On::Page => (p.surface2, p.surface2, p.muted, p.text),
        On::Sidebar => (p.side_active, p.side_active, p.side_muted, p.side_text),
    };
    if hot || selected {
        ui.painter().rect_filled(rect, CornerRadius::same(8), if selected { fill_on } else { fill_hot });
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, regular(17.0), if hot || selected { color_hot } else { color });
    focus_ring(ui, rect, resp, 8);
}

/// A row in a menu.
pub fn menu_item(ui: &mut Ui, icon: &str, text: &str, danger: bool) -> Response {
    let p = c();
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(170.0), 32.0), Sense::click());
    let enabled = ui.is_enabled();
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    if (resp.hovered() || resp.has_focus()) && enabled {
        ui.painter().rect_filled(rect, CornerRadius::same(8), if danger { p.accent_soft } else { p.surface2 });
    }
    let color = if !enabled { p.faint } else if danger { p.accent_text } else { p.text };
    ui.painter().text(pos2(rect.left() + 20.0, rect.center().y), Align2::CENTER_CENTER, icon, regular(16.0), color);
    ui.painter().text(pos2(rect.left() + 38.0, rect.center().y), Align2::LEFT_CENTER, text, regular(13.5), color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A small coloured label.
pub fn badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) -> Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), semibold(11.5), fg);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 14.0, 20.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
    ui.painter().galley(pos2(rect.left() + 7.0, rect.center().y - g.size().y / 2.0), g, fg);
    resp
}

/// An on/off switch.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let p = c();
    let (rect, mut resp) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let (state, enabled) = (*on, ui.is_enabled());
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, state, label));
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    ui.painter().rect(rect, CornerRadius::same(12), lerp(p.surface2, p.accent, t), Stroke::new(1.0_f32, lerp(p.faint, p.accent, t)), StrokeKind::Inside);
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
    ui.painter().circle_filled(pos2(x, rect.center().y), 8.0, if *on { Color32::WHITE } else { p.muted });
    focus_ring(ui, rect, &resp, 12);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t)
}

/// A pill that turns something on for the next message.
pub fn pill(ui: &mut Ui, on: bool, icon: &str, text: &str, caret: bool) -> Response {
    let p = c();
    let color = |hot: bool| if on { p.accent_text } else if hot { p.text } else { p.muted };
    let g = ui.painter().layout_no_wrap(text.to_string(), regular(13.0), Color32::PLACEHOLDER);
    let w = 14.0 + 16.0 + 6.0 + g.size().x + if caret { 18.0 } else { 0.0 } + 12.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
    let enabled = ui.is_enabled();
    resp.widget_info(|| WidgetInfo::selected(Role::Button, enabled, on, text));
    let hot = resp.hovered();
    ui.painter().rect_filled(rect, CornerRadius::same(15), if on { p.accent_soft } else if hot { p.surface2 } else { Color32::TRANSPARENT });
    let y = rect.center().y;
    ui.painter().text(pos2(rect.left() + 20.0, y), Align2::CENTER_CENTER, icon, regular(16.0), color(hot));
    ui.painter().galley(pos2(rect.left() + 34.0, y - g.size().y / 2.0), g, color(hot));
    if caret {
        ui.painter().text(pos2(rect.right() - 16.0, y), Align2::CENTER_CENTER, icon::CARET_DOWN, regular(12.0), color(hot));
    }
    focus_ring(ui, rect, &resp, 15);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Pick one of a few.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, options: &[(T, &str)], current: T, width: f32) -> Option<T> {
    let p = c();
    let mut pick = None;
    let (rect, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
    ui.painter().rect(rect, CornerRadius::same(10), p.surface, Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
    let w = (width - 6.0) / options.len() as f32;
    for (i, (value, label)) in options.iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.left() + 3.0 + i as f32 * w, rect.top() + 3.0), vec2(w, 28.0));
        let resp = ui.interact(r, ui.scope_id().with(("seg", rect.top() as i32, i)), Sense::click());
        let on = *value == current;
        let enabled = ui.is_enabled();
        resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, on, *label));
        if on {
            ui.painter().rect_filled(r, CornerRadius::same(8), if is_light() { Color32::WHITE } else { p.hover });
        }
        let color = if on || resp.hovered() { p.text } else { p.muted };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, *label, if on { semibold(13.0) } else { regular(13.0) }, color);
        focus_ring(ui, r, &resp, 8);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
            pick = Some(*value);
        }
    }
    pick
}

/// A slider over `lo..=hi` that stops at multiples of `step`. `strong` is
/// for a value the person picked, rather than the default.
/// Works like egui's own: `dragged` from the first press, `drag_stopped`
/// when it's let go.
pub fn slider(ui: &mut Ui, v: &mut f64, lo: f64, hi: f64, step: f64, strong: bool, label: &str) -> Response {
    let p = c();
    let (rect, mut resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::drag() | Sense::focusable_noninteractive());
    let (left, right) = (rect.left() + 8.0, rect.right() - 8.0);
    let snap = |x: f64| ((x - lo) / step).round().mul_add(step, lo).clamp(lo, hi);
    let before = *v;
    if let Some(at) = resp.interact_pointer_pos() {
        resp.request_focus();
        *v = snap(egui::remap_clamp(at.x, left..=right, 0.0..=1.0) as f64 * (hi - lo) + lo);
    } else if resp.has_focus() {
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
        let keys = ui.input(|i| i.num_presses(egui::Key::ArrowRight) as f64 - i.num_presses(egui::Key::ArrowLeft) as f64);
        if keys != 0.0 {
            *v = snap(*v + keys * step);
        }
    }
    if *v != before {
        resp.mark_changed();
    }
    let (enabled, value) = (ui.is_enabled(), *v);
    resp.widget_info(|| WidgetInfo::slider(enabled, value, label));
    let x = egui::lerp(left..=right, ((*v - lo) / (hi - lo).max(f64::EPSILON)).clamp(0.0, 1.0) as f32);
    let y = rect.center().y;
    let bar = |a: f32, b: f32| Rect::from_min_max(pos2(a, y - 2.0), pos2(b, y + 2.0));
    let color = if strong { p.accent } else { p.faint };
    ui.painter().rect_filled(bar(left - 2.0, right + 2.0), CornerRadius::same(2), p.border);
    ui.painter().rect_filled(bar(left - 2.0, x), CornerRadius::same(2), color);
    let hot = resp.hovered() || resp.dragged();
    ui.painter().circle(pos2(x, y), if hot { 8.5 } else { 7.5 }, color, Stroke::new(2.5_f32, p.surface));
    if resp.has_focus() && !resp.dragged() {
        ui.painter().circle_stroke(pos2(x, y), 9.5, Stroke::new(1.5_f32, p.accent_text));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A drop-down list with the app's caret.
pub fn combo<'a>(salt: impl egui::AsIdSalt, text: impl Into<egui::WidgetText>, width: f32) -> egui::ComboBox<'a> {
    egui::ComboBox::from_id_salt(salt).selected_text(text).width(width).icon(|ui, rect, _, _| {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon::CARET_DOWN, regular(12.0), c().muted);
    })
}

/// A title above a group of rows.
pub fn section(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(semibold(15.0)).color(c().text));
}

pub fn note(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(egui::Label::new(RichText::new(text.into()).size(13.0).color(c().muted)).wrap())
}

/// A bordered box.
pub fn card() -> Frame {
    let p = c();
    Frame::new().fill(p.surface).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(CornerRadius::same(14)).inner_margin(Margin::same(16))
}

/// A thin line across, between rows.
pub fn rule(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0_f32, c().border));
}

/// A text box in the app's style.
pub fn field<'t>(text: &'t mut String, hint: &str) -> egui::TextEdit<'t> {
    egui::TextEdit::singleline(text)
        .hint_text(RichText::new(hint).color(c().faint))
        .margin(Margin::symmetric(11, 8))
        .font(regular(14.0))
}

/// Text cut to `width` with an ellipsis, painted at `pos` (left, centre).
pub fn text_cut(painter: &Painter, pos: Pos2, width: f32, text: &str, font: FontId, color: Color32) -> Rect {
    let mut job = LayoutJob::single_section(text.replace('\n', " "), TextFormat { font_id: font, color, ..Default::default() });
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(8.0));
    let g = painter.layout_job(job);
    let r = Rect::from_min_size(pos2(pos.x, pos.y - g.size().y / 2.0), g.size());
    painter.galley(r.min, g, color);
    r
}

/// A column at most `max` wide, centred in what's left of `ui`.
pub fn centered<R>(ui: &mut Ui, max: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let avail = ui.available_rect_before_wrap();
    let w = avail.width().min(max);
    let left = (avail.left() + (avail.width() - w) / 2.0).round();
    let rect = Rect::from_min_size(pos2(left, avail.top()), vec2(w, avail.height()));
    ui.scope_builder(UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)), add).inner
}

// ---- the glass -------------------------------------------------------------------

/// How full a glass is, and what that means.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pour {
    /// Fits on the graphics card (or in memory, on a PC without one).
    Fits,
    /// Spills over: part of it runs from ordinary memory.
    Spills,
    /// Doesn't fit at all.
    TooBig,
    Unknown,
}

fn glass_shape(r: Rect) -> [Pos2; 6] {
    let taper = r.width() * 0.14;
    let round = r.width() * 0.10;
    [
        pos2(r.left(), r.top()),
        pos2(r.left() + taper - round * 0.15, r.bottom() - round),
        pos2(r.left() + taper + round, r.bottom()),
        pos2(r.right() - taper - round, r.bottom()),
        pos2(r.right() - taper + round * 0.15, r.bottom() - round),
        pos2(r.right(), r.top()),
    ]
}

/// A soda glass filled to `level` (0 to 1), with a straw.
/// `fizz` is the time in seconds when bubbles should rise in it.
pub fn paint_glass(painter: &Painter, rect: Rect, level: f32, pour: Pour, line: Color32, fizz: Option<f64>) {
    let p = c();
    let straw = rect.height() * 0.2;
    let g = Rect::from_min_max(pos2(rect.left(), rect.top() + straw), pos2(rect.right() - rect.width() * 0.06, rect.bottom()));
    let stroke = (rect.width() * 0.065).clamp(1.2, 2.4);
    // the straw stands behind the cola
    let foot = pos2(g.center().x - g.width() * 0.06, g.top() + g.height() * 0.62);
    let tip = pos2(rect.right() - rect.width() * 0.02, rect.top());
    let fill = if pour == Pour::Spills { p.amber } else { p.cola };
    let level = level.clamp(0.0, 1.0);
    painter.line_segment([foot, tip], Stroke::new(stroke * 1.25, if pour == Pour::Spills { p.amber } else { p.accent_text }));
    if level > 0.0 && pour != Pour::TooBig {
        let inner = g.shrink2(vec2(stroke * 1.4, stroke * 1.4));
        let h = inner.height() * level;
        let top = inner.bottom() - h;
        let taper = |y: f32| (y - g.top()) / g.height() * g.width() * 0.14;
        let round = g.width() * 0.08;
        let pts = vec![
            pos2(inner.left() + taper(top), top),
            pos2(inner.left() + taper(inner.bottom()), inner.bottom() - round),
            pos2(inner.left() + taper(inner.bottom()) + round, inner.bottom()),
            pos2(inner.right() - taper(inner.bottom()) - round, inner.bottom()),
            pos2(inner.right() - taper(inner.bottom()), inner.bottom() - round),
            pos2(inner.right() - taper(top), top),
        ];
        painter.add(Shape::convex_polygon(pts, fill, Stroke::NONE));
        // foam
        let foam = (g.height() * 0.09).max(1.6).min(h);
        painter.add(Shape::convex_polygon(
            vec![
                pos2(inner.left() + taper(top), top),
                pos2(inner.left() + taper(top + foam), top + foam),
                pos2(inner.right() - taper(top + foam), top + foam),
                pos2(inner.right() - taper(top), top),
            ],
            p.foam,
            Stroke::NONE,
        ));
        if let Some(t) = fizz {
            for k in 0..7 {
                let speed = 0.55 + (k as f64 * 0.37).fract() * 0.5;
                let life = (t * speed + k as f64 * 0.29).fract() as f32;
                let y = inner.bottom() - stroke - (h - foam - stroke) * life;
                let side = ((k as f32 * 0.618).fract() - 0.5) * (inner.width() * 0.62 - taper(y));
                let x = g.center().x + side + (life * 9.0 + k as f32).sin() * g.width() * 0.03;
                let r = g.width() * (0.03 + 0.045 * life) * (1.0 - ((life - 0.92).max(0.0) / 0.08));
                painter.circle_filled(pos2(x, y), r, p.foam.gamma_multiply(0.9));
            }
        }
    }
    let pts = glass_shape(g.shrink(stroke / 2.0));
    let line = if pour == Pour::TooBig { p.faint } else { line };
    painter.add(Shape::line(pts.to_vec(), Stroke::new(stroke, line)));
}

pub fn glass(ui: &mut Ui, size: Vec2, level: f32, pour: Pour) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        let level = ui.ctx().animate_value_with_time(resp.id.with("level"), level, if motion() { 0.6 } else { 0.0 });
        paint_glass(ui.painter(), rect, level, pour, c().muted, None);
    }
    resp
}

/// The waiting indicator: a glass of cola that fizzes.
pub fn fizzing(ui: &mut Ui, size: Vec2) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let t = motion().then(|| ui.input(|i| i.time));
    paint_glass(ui.painter(), rect, 0.82, Pour::Fits, c().muted, t);
    if t.is_some() {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
    resp
}

/// Bubbles that rise through `area` once, `age` seconds after they started.
/// Returns false when the last one has gone.
pub fn bubbles(painter: &Painter, area: Rect, age: f32) -> bool {
    const N: usize = 26;
    let p = c();
    let mut any = false;
    for k in 0..N {
        let a = (k as f32 * 0.618_034).fract();
        let b = (k as f32 * 0.414_214 + 0.13).fract();
        let start = b * 1.5;
        let span = 1.7 + a * 1.4;
        let t = (age - start) / span;
        if t >= 1.0 {
            continue;
        }
        any = true;
        if t <= 0.0 {
            continue;
        }
        let ease = 1.0 - (1.0 - t).powf(1.35);
        let x = area.left() + area.width() * a + (t * 7.0 + k as f32).sin() * 5.0;
        let y = area.bottom() - area.height() * ease * (0.45 + 0.55 * b);
        let r = (1.5 + 5.0 * (k as f32 * 0.271).fract()) * (0.6 + 0.4 * t);
        let alpha = (t * 6.0).min(1.0) * (1.0 - t).min(0.35) / 0.35;
        painter.circle_stroke(pos2(x, y), r, Stroke::new(1.2_f32, p.accent_text.gamma_multiply(0.6 * alpha)));
        painter.circle_filled(pos2(x - r * 0.3, y - r * 0.3), r * 0.22, p.accent_text.gamma_multiply(0.7 * alpha));
    }
    any
}

/// A progress bar, or a moving one when how much is left isn't known.
pub fn progress(ui: &mut Ui, frac: Option<f32>, width: f32, track: Color32, fill: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 6.0), Sense::hover());
    let r = CornerRadius::same(3);
    ui.painter().rect_filled(rect, r, track);
    match frac {
        Some(f) => {
            let f = ui.ctx().animate_value_with_time(ui.scope_id().with("progress"), f.clamp(0.0, 1.0), 0.3);
            ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2((rect.width() * f).max(6.0), 6.0)), r, fill);
        }
        None => {
            let t = ui.input(|i| i.time) as f32;
            let w = rect.width() * 0.28;
            let x = rect.left() + (rect.width() - w) * (0.5 - 0.5 * (t * 1.8).cos());
            ui.painter().rect_filled(Rect::from_min_size(pos2(x, rect.top()), vec2(w, 6.0)), r, fill);
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
    }
}
