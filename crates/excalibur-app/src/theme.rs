use egui::{Color32, CornerRadius, Stroke};

pub const BG_SHELL: Color32 = Color32::from_rgb(0, 0, 0);
pub const BG_SURFACE: Color32 = Color32::from_rgb(12, 12, 14);
pub const BG_PILL: Color32 = Color32::from_rgb(28, 27, 34);
pub const BG_HOVER: Color32 = Color32::from_rgb(30, 30, 35);
pub const BG_FIELD: Color32 = Color32::from_rgb(0, 0, 0);

pub const BORDER_HAIRLINE: Color32 = Color32::from_rgb(28, 28, 32);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(242, 242, 245);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(161, 161, 174);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(138, 138, 152);

pub const ACCENT: Color32 = Color32::from_rgb(235, 123, 84);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(56, 33, 25);
pub const STATUS_SUCCESS: Color32 = Color32::from_rgb(74, 212, 146);
pub const STATUS_WARNING: Color32 = Color32::from_rgb(235, 179, 71);
pub const STATUS_DANGER: Color32 = Color32::from_rgb(239, 95, 95);

pub const TOOLBAR_H: f32 = 40.0;
pub const URL_BAR_MAX_W: f32 = 680.0;
pub const STRIP_ICONS_W: f32 = 48.0;
pub const STRIP_LABELS_W: f32 = 220.0;
pub const STRIP_LABELS_MIN_WINDOW: f32 = 900.0;
pub const TAB_ROW_H: f32 = 32.0;
pub const ACCENT_BAR_W: f32 = 3.0;
pub const PROGRESS_LINE_H: f32 = 2.0;
pub const MEMORY_DOT: f32 = 8.0;

pub fn apply_theme(ctx: &egui::Context) {
    crate::platform::install_system_fonts(ctx);

    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 5.0);
    style.visuals = egui::Visuals::dark();

    let v = &mut style.visuals;
    v.panel_fill = BG_SHELL;
    v.window_fill = BG_SURFACE;
    v.extreme_bg_color = BG_FIELD;
    v.faint_bg_color = BG_SURFACE;
    v.override_text_color = Some(TEXT_PRIMARY);
    v.selection.bg_fill = ACCENT_SOFT;
    v.selection.stroke = Stroke::new(1.0, ACCENT);

    let radius = CornerRadius::same(7);
    v.widgets.noninteractive.bg_fill = BG_SURFACE;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_HAIRLINE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_SECONDARY);
    v.widgets.noninteractive.corner_radius = radius;

    v.widgets.inactive.bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    v.widgets.inactive.corner_radius = radius;

    v.widgets.hovered.bg_fill = BG_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    v.widgets.hovered.corner_radius = radius;

    v.widgets.active.bg_fill = BG_HOVER;
    v.widgets.active.bg_stroke = Stroke::new(1.0, BORDER_HAIRLINE);
    v.widgets.active.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    v.widgets.active.corner_radius = radius;

    ctx.set_global_style(style);
}
