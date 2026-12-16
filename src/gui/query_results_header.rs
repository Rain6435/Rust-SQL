//! Result grid header cell: painted sort indicator, hover-revealed pin, type and key hints.

use crate::core::result_ops::SortDirection;
use crate::gui::grid_cell_kind::CellKind;
use crate::gui::icons::{paint_icon, paint_icon_ui, IconKind};
use crate::gui::theme::badge_pill;
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, Rect, RichText, Sense, Stroke, Vec2};

/// Static facts about a column needed to draw its header.
pub(crate) struct HeaderInfo<'a> {
    pub name: &'a str,
    pub data_type: &'a str,
    pub not_null: bool,
    pub is_pk: bool,
    pub kind: CellKind,
    pub pinnable: bool,
}

impl RustSqlGuiApp {
    /// Draws one sticky header cell and applies sort/pin clicks.
    pub(crate) fn render_result_header_cell(&mut self, ui: &mut egui::Ui, info: &HeaderInfo) {
        let theme = self.current_theme();
        let full = ui.max_rect().expand2(Vec2::new(4.0, 2.0));
        ui.painter().rect_filled(full, 0.0, theme.grid_header_bg);
        ui.painter().hline(
            full.x_range(),
            full.bottom(),
            Stroke::new(1.0, theme.border_strong),
        );
        let sort = match &self.result_sort_col {
            Some((c, d)) if c == info.name => Some(*d),
            _ => None,
        };
        let pinned = self.cell_inspector.pinned_columns.contains(info.name);
        let hovered = ui.rect_contains_pointer(ui.max_rect());
        let rtl = info.kind.right_aligned();
        let layout = if rtl {
            egui::Layout::right_to_left(egui::Align::Center)
        } else {
            egui::Layout::left_to_right(egui::Align::Center)
        };
        ui.with_layout(layout, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add_space(4.0);
            let color = if sort.is_some() {
                theme.accent_primary
            } else {
                theme.text_primary
            };
            let font = egui::TextStyle::Body.resolve(ui.style());
            let galley = ui
                .painter()
                .layout_no_wrap(info.name.to_string(), font, color);
            let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::click());
            ui.painter().galley(rect.min, galley, color);
            let resp = resp.on_hover_text(format!(
                "{}{}{} - click to sort",
                info.name,
                if info.data_type.is_empty() {
                    String::new()
                } else {
                    format!(": {}", info.data_type)
                },
                if info.not_null { " (NOT NULL)" } else { "" }
            ));
            if resp.clicked() {
                let next = match sort {
                    Some(SortDirection::Ascending) => SortDirection::Descending,
                    _ => SortDirection::Ascending,
                };
                self.result_sort_col = Some((info.name.to_string(), next));
            }
            if let Some(dir) = sort {
                let kind = if dir == SortDirection::Ascending {
                    IconKind::SortAsc
                } else {
                    IconKind::SortDesc
                };
                paint_icon_ui(ui, kind, 12.0, theme.accent_primary);
            }
            if info.is_pk {
                badge_pill(ui, "PK", theme.semantic_warn);
            }
            if info.pinnable && (pinned || hovered) {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::click());
                let kind = if pinned {
                    IconKind::Pin
                } else {
                    IconKind::PinOff
                };
                let c = if pinned {
                    theme.accent_primary
                } else {
                    theme.text_muted
                };
                paint_icon(
                    ui.painter(),
                    Rect::from_center_size(r.center(), Vec2::splat(12.0)),
                    kind,
                    c,
                );
                if resp
                    .on_hover_text(if pinned {
                        "Unpin column"
                    } else {
                        "Pin column left"
                    })
                    .clicked()
                    && !self.cell_inspector.pinned_columns.remove(info.name)
                {
                    self.cell_inspector
                        .pinned_columns
                        .insert(info.name.to_string());
                }
            }
            if !info.data_type.is_empty() && ui.available_width() > 60.0 {
                ui.label(
                    RichText::new(info.data_type)
                        .size(theme.metrics().text.caption)
                        .monospace()
                        .color(theme.text_muted),
                );
            }
        });
    }
}
