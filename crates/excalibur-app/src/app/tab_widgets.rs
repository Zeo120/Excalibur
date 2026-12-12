//! Stateless tab-strip widgets: vertical rows, pinned tiles, compact pills, context menu.

use super::*;

pub(crate) fn paint_hairline_rule(ui: &mut egui::Ui, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.min.x, rect.center().y),
            egui::pos2(rect.max.x, rect.center().y),
        ],
        egui::Stroke::new(1.0, theme::BORDER_HAIRLINE),
    );
}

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

pub(crate) fn render_pinned_tile(
    ui: &mut egui::Ui,
    tab: &TabInfo,
    favicon: Option<&egui::TextureHandle>,
    is_active: bool,
    actions: &mut TabActions,
) {
    let size = egui::vec2(68.0, 32.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let bg = if is_active {
        theme::BG_PILL
    } else if resp.hovered() {
        theme::BG_HOVER
    } else {
        theme::BG_SURFACE
    };
    let border = if is_active {
        egui::Stroke::new(1.0, theme::BORDER_STRONG)
    } else {
        egui::Stroke::NONE
    };
    ui.painter().rect(
        rect,
        egui::CornerRadius::same(7),
        bg,
        border,
        egui::StrokeKind::Inside,
    );

    let icon_center = egui::pos2(rect.min.x + 13.0, rect.center().y);
    if !tab.is_sleeping {
        if let Some(tex) = favicon {
            paint_favicon(ui, icon_center, 14.0, tex);
        } else {
            let pin_rect = egui::Rect::from_center_size(icon_center, egui::vec2(10.0, 10.0));
            let badge_color = if is_active {
                theme::ACCENT
            } else {
                theme::TEXT_SECONDARY
            };
            paint_icon(ui.painter(), pin_rect, IconKind::Pin, badge_color);
        }
    } else {
        let pin_rect = egui::Rect::from_center_size(icon_center, egui::vec2(10.0, 10.0));
        paint_icon(ui.painter(), pin_rect, IconKind::Pin, theme::STATUS_WARNING);
    }

    let short = truncate_text(&domain_label(&tab.url, &tab.title), 6);
    let text_color = if is_active {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_SECONDARY
    };
    ui.painter().text(
        egui::pos2(rect.min.x + 23.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        short,
        egui::FontId::proportional(11.5),
        text_color,
    );

    if resp.clicked() {
        actions.switch = Some(tab.id);
    }
    resp.context_menu(|ui| render_tab_context_menu(ui, tab, actions));
    let _ = resp.on_hover_text(&tab.url);
}

pub(crate) fn render_vertical_tab_row(
    ui: &mut egui::Ui,
    tab: &TabInfo,
    favicon: Option<&egui::TextureHandle>,
    is_active: bool,
    actions: &mut TabActions,
) {
    let width = ui.available_width();
    let (row_rect, _) = ui.allocate_exact_size(egui::vec2(width, 30.0), egui::Sense::hover());
    let row_hovered = ui.rect_contains_pointer(row_rect);
    let show_close = (row_hovered || is_active) && !tab.pinned;

    let close_size = 20.0;
    let close_rect = egui::Rect::from_center_size(
        egui::pos2(row_rect.max.x - 14.0, row_rect.center().y),
        egui::vec2(close_size, close_size),
    );
    let main_rect = if show_close {
        egui::Rect::from_min_max(
            row_rect.min,
            egui::pos2(close_rect.min.x - 2.0, row_rect.max.y),
        )
    } else {
        row_rect
    };

    let main_resp = ui.interact(
        main_rect,
        ui.make_persistent_id(("vtab_main", tab.id)),
        egui::Sense::click(),
    );

    let bg = if is_active {
        theme::BG_PILL
    } else if row_hovered {
        theme::BG_HOVER
    } else {
        egui::Color32::TRANSPARENT
    };
    let border = if is_active {
        egui::Stroke::new(1.0, theme::BORDER_STRONG)
    } else {
        egui::Stroke::NONE
    };
    ui.painter().rect(
        row_rect,
        egui::CornerRadius::same(7),
        bg,
        border,
        egui::StrokeKind::Inside,
    );

    // Leading status badge, favicon, or domain monogram
    let icon_center = egui::pos2(row_rect.min.x + 15.0, row_rect.center().y);
    if tab.is_loading {
        ui.painter().circle_filled(icon_center, 3.5, theme::ACCENT);
    } else if tab.is_sleeping {
        paint_icon(
            ui.painter(),
            egui::Rect::from_center_size(icon_center, egui::vec2(12.0, 12.0)),
            IconKind::Sleep,
            theme::STATUS_WARNING,
        );
    } else if let Some(tex) = favicon {
        paint_favicon(ui, icon_center, 16.0, tex);
    } else {
        let chip_rect = egui::Rect::from_center_size(icon_center, egui::vec2(18.0, 18.0));
        let chip_fill = if is_active {
            theme::ACCENT_SOFT
        } else {
            theme::BG_SURFACE
        };
        let chip_text = if is_active {
            theme::ACCENT
        } else {
            theme::TEXT_SECONDARY
        };
        ui.painter()
            .rect_filled(chip_rect, egui::CornerRadius::same(5), chip_fill);
        let ch = domain_monogram(&tab.url, &tab.title);
        ui.painter().text(
            chip_rect.center(),
            egui::Align2::CENTER_CENTER,
            ch,
            egui::FontId::proportional(10.5),
            chip_text,
        );
    }

    // Tab title
    let title_color = if tab.is_sleeping {
        theme::TEXT_MUTED
    } else if is_active {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_SECONDARY
    };
    let title = truncate_text(&tab.title, if show_close { 20 } else { 23 });
    ui.painter().text(
        egui::pos2(row_rect.min.x + 30.0, row_rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(12.5),
        title_color,
    );

    if show_close {
        let close_resp = ui.interact(
            close_rect,
            ui.make_persistent_id(("vtab_close", tab.id)),
            egui::Sense::click(),
        );
        if close_resp.hovered() {
            ui.painter()
                .rect_filled(close_rect, egui::CornerRadius::same(5), theme::BG_SURFACE);
        }
        paint_icon(
            ui.painter(),
            close_rect.shrink(5.0),
            IconKind::Close,
            if close_resp.hovered() {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_MUTED
            },
        );
        if close_resp.clicked() {
            actions.close = Some(tab.id);
        }
        let _ = close_resp.on_hover_text("Close tab (Ctrl+W)");
    }

    if main_resp.clicked() {
        actions.switch = Some(tab.id);
    }
    if main_resp.middle_clicked() && !tab.pinned {
        actions.close = Some(tab.id);
    }
    main_resp.context_menu(|ui| render_tab_context_menu(ui, tab, actions));
    let _ = main_resp.on_hover_text(format!(
        "{}{}",
        tab.url,
        if tab.is_sleeping { " (Sleeping)" } else { "" }
    ));
}

pub(crate) fn render_new_tab_row(ui: &mut egui::Ui) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(7), theme::BG_HOVER);
    }
    let plus_rect = egui::Rect::from_center_size(
        egui::pos2(rect.min.x + 15.0, rect.center().y),
        egui::vec2(11.0, 11.0),
    );
    let color = if resp.hovered() {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_MUTED
    };
    paint_icon(ui.painter(), plus_rect, IconKind::Plus, color);
    ui.painter().text(
        egui::pos2(rect.min.x + 30.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        "New Tab",
        egui::FontId::proportional(12.5),
        color,
    );
    let clicked = resp.clicked();
    let _ = resp.on_hover_text("New tab (Ctrl+T)");
    clicked
}

pub(crate) fn render_compact_tab_pill(
    ui: &mut egui::Ui,
    tab: &TabInfo,
    favicon: Option<&egui::TextureHandle>,
    is_active: bool,
    actions: &mut TabActions,
) {
    let label = truncate_text(&tab.title, if tab.pinned { 10 } else { 18 });
    let pill_w = if tab.pinned { 96.0 } else { 150.0 };
    let (pill_rect, _) = ui.allocate_exact_size(egui::vec2(pill_w, 26.0), egui::Sense::hover());
    let hovered = ui.rect_contains_pointer(pill_rect);
    let show_close = (hovered || is_active) && !tab.pinned;

    let close_rect = egui::Rect::from_center_size(
        egui::pos2(pill_rect.max.x - 13.0, pill_rect.center().y),
        egui::vec2(18.0, 18.0),
    );
    let main_rect = if show_close {
        egui::Rect::from_min_max(
            pill_rect.min,
            egui::pos2(close_rect.min.x - 2.0, pill_rect.max.y),
        )
    } else {
        pill_rect
    };

    let main_resp = ui.interact(
        main_rect,
        ui.make_persistent_id(("ctab_main", tab.id)),
        egui::Sense::click(),
    );

    let bg = if is_active {
        theme::BG_PILL
    } else if hovered {
        theme::BG_HOVER
    } else {
        egui::Color32::TRANSPARENT
    };
    let border = if is_active {
        egui::Stroke::new(1.0, theme::BORDER_STRONG)
    } else {
        egui::Stroke::NONE
    };
    ui.painter().rect(
        pill_rect,
        egui::CornerRadius::same(7),
        bg,
        border,
        egui::StrokeKind::Inside,
    );

    let icon_center = egui::pos2(pill_rect.min.x + 12.0, pill_rect.center().y);
    if tab.is_loading {
        ui.painter().circle_filled(icon_center, 3.0, theme::ACCENT);
    } else if tab.is_sleeping {
        paint_icon(
            ui.painter(),
            egui::Rect::from_center_size(icon_center, egui::vec2(10.0, 10.0)),
            IconKind::Sleep,
            theme::STATUS_WARNING,
        );
    } else if let Some(tex) = favicon {
        paint_favicon(ui, icon_center, 14.0, tex);
    } else if tab.pinned {
        paint_icon(
            ui.painter(),
            egui::Rect::from_center_size(icon_center, egui::vec2(9.0, 9.0)),
            IconKind::Pin,
            if is_active {
                theme::ACCENT
            } else {
                theme::TEXT_SECONDARY
            },
        );
    } else {
        ui.painter().text(
            icon_center,
            egui::Align2::CENTER_CENTER,
            domain_monogram(&tab.url, &tab.title),
            egui::FontId::proportional(10.5),
            if is_active {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            },
        );
    }

    let text_color = if tab.is_sleeping {
        theme::TEXT_MUTED
    } else if is_active {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_SECONDARY
    };
    ui.painter().text(
        egui::pos2(pill_rect.min.x + 22.0, pill_rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.0),
        text_color,
    );

    if show_close {
        let close_resp = ui.interact(
            close_rect,
            ui.make_persistent_id(("ctab_close", tab.id)),
            egui::Sense::click(),
        );
        if close_resp.hovered() {
            ui.painter()
                .rect_filled(close_rect, egui::CornerRadius::same(4), theme::BG_SURFACE);
        }
        paint_icon(
            ui.painter(),
            close_rect.shrink(4.5),
            IconKind::Close,
            if close_resp.hovered() {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_MUTED
            },
        );
        if close_resp.clicked() {
            actions.close = Some(tab.id);
        }
    }

    if main_resp.clicked() {
        actions.switch = Some(tab.id);
    }
    if main_resp.middle_clicked() && !tab.pinned {
        actions.close = Some(tab.id);
    }
    main_resp.context_menu(|ui| render_tab_context_menu(ui, tab, actions));
    let _ = main_resp.on_hover_text(&tab.url);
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
