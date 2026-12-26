//! The look: colours, type, icons and egui's base style.
//!
//! Two palettes, "cola" (dark) and "cream soda" (light). The sidebar stays
//! cherry-cola red in both, so the window is recognisable at a glance.
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Theme, Vec2, Visuals};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

egui_phosphor::subset! {
    /// The only Phosphor icons built into the app.
    pub mod phosphor {
        use regular::{
            ARROW_CLOCKWISE, ARROW_COUNTER_CLOCKWISE, ARROW_DOWN, ARROW_SQUARE_OUT, ARROW_UP, BRAIN, CARET_DOWN, CARET_RIGHT, CARET_UP,
            CHECK, CODE, COPY, CUBE, DOTS_THREE, DOWNLOAD_SIMPLE, EJECT, EXPORT, FILE, FILE_CODE, FILE_PDF, FILE_TEXT, FILM_STRIP,
            FOLDER, FOLDER_OPEN, GEAR, GLOBE, IMAGE, LIGHTBULB, LIGHTNING, MAGNIFYING_GLASS, MINUS, MUSIC_NOTE, NOTE_PENCIL,
            PAPERCLIP, PENCIL_SIMPLE, PLUS, PUSH_PIN, SIDEBAR_SIMPLE, SLIDERS_HORIZONTAL, STAR, THERMOMETER, TRASH, WARNING, X,
        };
        use fill::{PUSH_PIN, STAR, STOP, WARNING_CIRCLE};
    }
}
pub use phosphor::regular as icon;

/// Every colour the app paints with.
pub struct Palette {
    pub bg: Color32,
    pub surface: Color32,
    pub surface2: Color32,
    pub hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    /// The accent as text on `bg`.
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub green: Color32,
    pub amber: Color32,
    pub code_bg: Color32,
    /// What fills a glass: cola, with foam on top.
    pub cola: Color32,
    pub foam: Color32,
    // the sidebar, dark in both themes
    pub side: Color32,
    pub side_hover: Color32,
    pub side_active: Color32,
    pub side_text: Color32,
    pub side_muted: Color32,
    pub side_faint: Color32,
    // code
    pub code_text: Color32,
    pub code_keyword: Color32,
    pub code_string: Color32,
    pub code_number: Color32,
    pub code_comment: Color32,
    pub code_name: Color32,
}

pub const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

static COLA: Palette = Palette {
    bg: rgb(0x170F11),
    surface: rgb(0x221719),
    surface2: rgb(0x2E2023),
    hover: rgb(0x38282B),
    border: rgb(0x3D2B2F),
    text: rgb(0xF8EDE7),
    muted: rgb(0xB9A3A1),
    faint: rgb(0x958080),
    accent: rgb(0xDB2E4C),
    accent_hover: rgb(0xE84561),
    accent_text: rgb(0xFF7288),
    accent_soft: rgb(0x43161F),
    green: rgb(0x86CF97),
    amber: rgb(0xF0B35C),
    code_bg: rgb(0x100A0B),
    cola: rgb(0xC22744),
    foam: rgb(0xFFD9DC),
    side: rgb(0x2B0A15),
    side_hover: rgb(0x3B1220),
    side_active: rgb(0x4F182B),
    side_text: rgb(0xFBEAE6),
    side_muted: rgb(0xCDA1AA),
    side_faint: rgb(0xAA7683),
    code_text: rgb(0xEADFD9),
    code_keyword: rgb(0xFF7F95),
    code_string: rgb(0x9AD6A4),
    code_number: rgb(0xF2BD74),
    code_comment: rgb(0x8F7A79),
    code_name: rgb(0xF3CFA9),
};

static CREAM: Palette = Palette {
    bg: rgb(0xFFFBF9),
    surface: rgb(0xF9F0ED),
    surface2: rgb(0xF1E4E0),
    hover: rgb(0xE9D9D4),
    border: rgb(0xE4D3CD),
    text: rgb(0x2C1218),
    muted: rgb(0x75575B),
    faint: rgb(0x85696C),
    accent: rgb(0xC81E3F),
    accent_hover: rgb(0xB01737),
    accent_text: rgb(0xB01737),
    accent_soft: rgb(0xFCE3E6),
    green: rgb(0x28703F),
    amber: rgb(0x8E5200),
    code_bg: rgb(0xF7EEEA),
    cola: rgb(0xB8203F),
    foam: rgb(0xF5B9C2),
    side: rgb(0x5C0C24),
    side_hover: rgb(0x6F1530),
    side_active: rgb(0x86203F),
    side_text: rgb(0xFFF1EC),
    side_muted: rgb(0xE5B3BD),
    side_faint: rgb(0xCD8B9A),
    code_text: rgb(0x3A1B22),
    code_keyword: rgb(0xA8143A),
    code_string: rgb(0x23683A),
    code_number: rgb(0x8A4B00),
    code_comment: rgb(0x86696C),
    code_name: rgb(0x6A3A12),
};

static LIGHT: AtomicBool = AtomicBool::new(false);

/// The palette of the theme that's showing.
pub fn c() -> &'static Palette {
    if LIGHT.load(Ordering::Relaxed) {
        &CREAM
    } else {
        &COLA
    }
}

pub fn is_light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

/// Call once a frame: the theme can follow Windows and change at any time.
pub fn sync(ctx: &egui::Context) {
    LIGHT.store(ctx.theme() == Theme::Light, Ordering::Relaxed);
}

// ---- type ------------------------------------------------------------------------

/// Page titles, the greeting and the name of the app.
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        ("onest", &include_bytes!("../assets/fonts/Onest-Regular.ttf")[..]),
        ("onest-semibold", &include_bytes!("../assets/fonts/Onest-SemiBold.ttf")[..]),
        ("shrikhand", &include_bytes!("../assets/fonts/Shrikhand-Regular.ttf")[..]),
        ("jetbrains-mono", &include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf")[..]),
    ] {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let with = |first: &str| std::iter::once(first.to_string()).chain(fallback.iter().cloned()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Proportional, with("onest"));
    let mono_fallback = fonts.families[&FontFamily::Monospace].clone();
    fonts.families.insert(FontFamily::Monospace, std::iter::once("jetbrains-mono".to_string()).chain(mono_fallback).collect());
    // Icons sit right after the text font, so labels can mix both.
    phosphor::regular::add_to_fonts(&mut fonts);
    phosphor::fill::add_as_family(&mut fonts);
    let icons = fonts.families[&FontFamily::Proportional][1].clone();
    for (family, font) in [("semibold", "onest-semibold"), ("display", "shrikhand")] {
        let mut keys = with(font);
        keys.insert(1, icons.clone());
        fonts.families.insert(FontFamily::Name(family.into()), keys);
    }
    ctx.set_fonts(fonts);
}

// ---- egui's own widgets ------------------------------------------------------------

fn visuals(p: &Palette, light: bool) -> Visuals {
    let mut v = if light { Visuals::light() } else { Visuals::dark() };
    v.override_text_color = None;
    v.weak_text_color = Some(p.faint);
    v.panel_fill = p.bg;
    v.window_fill = if light { p.bg } else { p.surface };
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(12);
    let shade = if light { Color32::from_rgba_unmultiplied(0x5C, 0x0C, 0x24, 38) } else { Color32::from_black_alpha(130) };
    v.popup_shadow = Shadow { offset: [0, 8], blur: 28, spread: 0, color: shade };
    v.window_shadow = Shadow { offset: [0, 14], blur: 44, spread: 0, color: shade };
    v.extreme_bg_color = if light { Color32::WHITE } else { p.code_bg };
    v.text_edit_bg_color = Some(if light { Color32::WHITE } else { p.code_bg });
    v.faint_bg_color = p.surface;
    v.selection.bg_fill = if light { rgb(0xF9C3CC) } else { rgb(0x7A2036) };
    v.selection.stroke = Stroke::new(1.0_f32, p.text);
    v.hyperlink_color = p.accent_text;
    v.warn_fg_color = p.amber;
    v.error_fg_color = p.accent_text;
    v.text_cursor.stroke = Stroke::new(2.0_f32, p.accent);
    v.indent_has_left_vline = false;
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.surface;
    w.noninteractive.weak_bg_fill = p.surface;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.inactive.bg_fill = p.surface2;
    w.inactive.weak_bg_fill = p.surface2;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.hovered.bg_fill = p.hover;
    w.hovered.weak_bg_fill = p.hover;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, p.faint);
    w.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.active.bg_fill = p.hover;
    w.active.weak_bg_fill = p.hover;
    w.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    w.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.open.bg_fill = p.surface2;
    w.open.weak_bg_fill = p.surface2;
    w.open.bg_stroke = Stroke::new(1.0_f32, p.faint);
    w.open.fg_stroke = Stroke::new(1.0_f32, p.text);
    for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        s.corner_radius = CornerRadius::same(9);
        s.expansion = 0.0;
    }
    v
}

pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_visuals_of(Theme::Dark, visuals(&COLA, false));
    ctx.set_visuals_of(Theme::Light, visuals(&CREAM, true));
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 8.0);
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.spacing.interact_size = Vec2::new(32.0, 30.0);
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.combo_width = 160.0;
        s.spacing.combo_height = 340.0;
        s.spacing.tooltip_width = 360.0;
        s.spacing.icon_width = 18.0;
        s.spacing.slider_rail_height = 4.0;
        s.spacing.scroll = egui::style::ScrollStyle { active_handle_opacity: 0.3, interact_handle_opacity: 0.55, ..egui::style::ScrollStyle::floating() };
        s.interaction.tooltip_delay = 0.35;
        s.interaction.selectable_labels = true;
        s.text_styles.insert(TextStyle::Body, regular(14.0));
        s.text_styles.insert(TextStyle::Button, regular(14.0));
        s.text_styles.insert(TextStyle::Small, regular(12.0));
        s.text_styles.insert(TextStyle::Heading, display(30.0));
        s.text_styles.insert(TextStyle::Monospace, mono(13.0));
    });
    sync(ctx);
}
