//! Stateless tab-strip widgets: icon tabs and the tab context menu.

use super::*;

pub(crate) fn paint_favicon(
    ui: &egui::Ui,
    center: egui::Pos2,
    size: f32,
    texture: &egui::TextureHandle,
) {
    let rect = egui::Rect::from_center_size(center, egui::vec2(size, size));
    egui::Image::new((texture.id(), rect.size()))
        .corner_radius(egui::CornerRadius::same(3))
        .paint_at(ui, rect);
}

/// One 32x32 tab in the icon strip: favicon (or the site's first letter), a ring when active,
/// an accent dot while loading and a moon tint while asleep. Left click switches, middle click
/// closes, right click opens the tab menu; hovering shows the title and URL.
pub(crate) fn render_tab_icon(
    ui: &mut egui::Ui,
    tab: &TabInfo,
    favicon: Option<&egui::TextureHandle>,
    is_active: bool,
    actions: &mut TabActions,
) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::click());
    let painter = ui.painter();
    let bg = if is_active {
        theme::BG_PILL
    } else if resp.hovered() {
        theme::BG_HOVER
    } else {
        theme::BG_SHELL
    };
    painter.circle_filled(rect.center(), 16.0, bg);
    if is_active {
        painter.circle_stroke(
            rect.center(),
            15.5,
            egui::Stroke::new(1.0, theme::BORDER_STRONG),
        );
    }

    match favicon {
        Some(tex) if !tab.is_sleeping => paint_favicon(ui, rect.center(), 16.0, tex),
        _ => {
            let letter = domain_monogram(&tab.url, &tab.title);
            let color = if tab.is_sleeping {
                theme::TEXT_MUTED
            } else if is_active {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_SECONDARY
            };
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                letter,
                egui::FontId::proportional(13.0),
                color,
            );
        }
    }

    let badge = egui::pos2(rect.max.x - 5.0, rect.min.y + 5.0);
    if tab.is_sleeping {
        painter.circle_filled(badge, 3.0, theme::STATUS_WARNING);
    } else if tab.is_loading {
        painter.circle_filled(badge, 3.0, theme::ACCENT);
    } else if tab.pinned {
        painter.circle_filled(badge, 2.5, theme::TEXT_MUTED);
    }

    if resp.clicked() {
        actions.switch = Some(tab.id);
    }
    if resp.middle_clicked() && !tab.pinned {
        actions.close = Some(tab.id);
    }
    resp.context_menu(|ui| render_tab_context_menu(ui, tab, actions));
    let title = if tab.title.is_empty() {
        &tab.url
    } else {
        &tab.title
    };
    let _ = resp.on_hover_text(format!(
        "{}\n{}",
        truncate_text(title, 60),
        truncate_text(&tab.url, 80)
    ));
}

pub(crate) fn render_tab_context_menu(ui: &mut egui::Ui, tab: &TabInfo, actions: &mut TabActions) {
    let pin_label = if tab.pinned { "Unpin Tab" } else { "Pin Tab" };
    if ui.button(pin_label).clicked() {
        actions.pin = Some(tab.id);
        ui.close();
    }
    if tab.is_sleeping {
        if ui.button("Wake Tab").clicked() {
            actions.wake = Some(tab.id);
            ui.close();
        }
    } else if !tab.pinned && ui.button("Sleep Tab").clicked() {
        actions.sleep = Some(tab.id);
        ui.close();
    }
    if ui.button("Duplicate Tab").clicked() {
        actions.duplicate_url = Some(tab.url.clone());
        ui.close();
    }
    if !tab.pinned && ui.button("Close Tab").clicked() {
        actions.close = Some(tab.id);
        ui.close();
    }
}
