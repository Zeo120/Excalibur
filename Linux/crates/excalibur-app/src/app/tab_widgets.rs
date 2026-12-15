//! Stateless tab-strip widgets: tab rows and the tab context menu.

use super::*;

pub(crate) fn paint_favicon(
    ui: &egui::Ui,
    center: egui::Pos2,
    size: f32,
    texture: &egui::TextureHandle,
    tint: egui::Color32,
) {
    let rect = egui::Rect::from_center_size(center, egui::vec2(size, size));
    egui::Image::new((texture.id(), rect.size()))
        .corner_radius(egui::CornerRadius::same(3))
        .tint(tint)
        .paint_at(ui, rect);
}

/// One 32 pt tall tab row (icon only or icon + title): accent bar when active, a moon/loading
/// badge, left click switches, middle click closes, right click opens the tab menu when the
/// strip is wide enough. Returns the status-line hint while hovered.
pub(crate) fn render_tab_row(
    ui: &mut egui::Ui,
    tab: &TabInfo,
    favicon: Option<&egui::TextureHandle>,
    is_active: bool,
    width: f32,
    with_label: bool,
    actions: &mut TabActions,
) -> Option<String> {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(width, theme::TAB_ROW_H), egui::Sense::click());
    let hovered = resp.hovered();

    {
        let painter = ui.painter();
        if with_label {
            if is_active || hovered {
                let bg = if is_active {
                    theme::BG_PILL
                } else {
                    theme::BG_HOVER
                };
                painter.rect_filled(rect, egui::CornerRadius::same(6), bg);
            }
            if is_active {
                let bar = egui::Rect::from_min_size(
                    rect.left_top(),
                    egui::vec2(theme::ACCENT_BAR_W, rect.height()),
                );
                painter.rect_filled(bar, egui::CornerRadius::same(2), theme::ACCENT);
            }
        } else {
            let fill = if is_active {
                Some(theme::BG_HOVER)
            } else if hovered {
                Some(theme::BG_PILL)
            } else {
                None
            };
            if let Some(fill) = fill {
                painter.circle_filled(rect.center(), rect.width().min(rect.height()) / 2.0, fill);
            }
        }

        let icon_center = if with_label {
            egui::pos2(rect.left() + theme::ACCENT_BAR_W + 10.0, rect.center().y)
        } else {
            rect.center()
        };
        match favicon {
            Some(tex) => paint_favicon(
                ui,
                icon_center,
                16.0,
                tex,
                if tab.is_sleeping {
                    egui::Color32::from_white_alpha(102)
                } else {
                    egui::Color32::WHITE
                },
            ),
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
                    icon_center,
                    egui::Align2::CENTER_CENTER,
                    letter,
                    egui::FontId::proportional(13.0),
                    color,
                );
            }
        }

        let badge = egui::pos2(icon_center.x + 6.0, icon_center.y - 7.0);
        if tab.is_loading && !tab.is_sleeping {
            painter.circle_filled(badge, 3.0, theme::TEXT_PRIMARY);
        } else if tab.pinned && !tab.is_sleeping {
            painter.circle_filled(badge, 2.5, theme::TEXT_MUTED);
        }
    }

    if with_label {
        let text_x = rect.left() + theme::ACCENT_BAR_W + 26.0;
        let label_w = (rect.right() - 6.0 - text_x).max(1.0);
        let title = if tab.title.is_empty() {
            tab.url.clone()
        } else {
            tab.title.clone()
        };
        let color = if tab.is_sleeping {
            theme::TEXT_MUTED
        } else if is_active {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_SECONDARY
        };
        let galley = egui::WidgetText::from(egui::RichText::new(title).color(color).size(12.0))
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                label_w,
                egui::FontSelection::Default,
            );
        let pos = egui::pos2(text_x, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(pos, galley, color);
    }

    if resp.clicked() {
        actions.switch = Some(tab.id);
    }
    if resp.middle_clicked() && !tab.pinned {
        actions.close = Some(tab.id);
    }
    if with_label {
        // The native page window clips anything drawn over it, so only open the menu when its
        // 190 pt width fits inside the strip; otherwise the hover hint above serves as the hint.
        let menu_fits = resp
            .interact_pointer_pos()
            .is_some_and(|pos| pos.x + 190.0 <= ui.max_rect().right());
        if resp.context_menu_opened() || menu_fits {
            resp.context_menu(|ui| render_tab_context_menu(ui, tab, actions));
        }
    } else if resp.secondary_clicked() {
        // No room for a popup inside the 48 pt icon strip; use the status line instead.
        return Some("Switch to Labels (Ctrl+\\) for the tab menu".to_owned());
    }

    if hovered {
        let title = if tab.title.is_empty() {
            &tab.url
        } else {
            &tab.title
        };
        return Some(format!(
            "{} — {}",
            truncate_text(title, 60),
            truncate_text(&tab.url, 80)
        ));
    }
    None
}

pub(crate) fn render_tab_context_menu(ui: &mut egui::Ui, tab: &TabInfo, actions: &mut TabActions) {
    ui.set_max_width(190.0);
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
