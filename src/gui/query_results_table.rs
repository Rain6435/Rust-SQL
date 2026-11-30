//! Query result data table header (sorting, pinning, type/PK/NN badges) and virtualized body.

use crate::common::types::QueryRowResult;
use crate::core::result_ops::SortDirection;
use crate::gui::theme::badge_pill;
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};
use egui_extras::{Column, TableBuilder};
use serde_json::{Map, Value};

impl RustSqlGuiApp {
    pub(crate) fn render_result_table(
        &mut self,
        ui: &mut egui::Ui,
        idx: usize,
        res: &QueryRowResult,
        display_rows: &[&Map<String, Value>],
    ) {
        let theme = self.current_theme();
        let mut cols: Vec<String> = res.fields.iter().map(|f| f.name.clone()).collect();
        if idx == 0 && !self.cell_inspector.pinned_columns.is_empty() {
            let pinned = &self.cell_inspector.pinned_columns;
            cols.sort_by_key(|c| !pinned.contains(c));
        }
        let pk_col = self.grid_edit.session.pk_column.trim().to_string();
        egui::Frame::new()
            .fill(theme.bg_surface)
            .stroke(Stroke::new(1.0, theme.border_hairline))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(6))
            .show(ui, |ui| {
                let mut builder = TableBuilder::new(ui)
                    .striped(true)
                    .resizable(true)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center));

                for _ in &cols {
                    builder = builder.column(Column::initial(140.0).at_least(50.0).clip(true));
                }

                builder
                    .header(32.0, |mut header| {
                        for col_name in &cols {
                            let field_meta = res.fields.iter().find(|f| &f.name == col_name);
                            let data_type = field_meta
                                .and_then(|f| f.data_type.as_deref())
                                .unwrap_or("");
                            let not_null = field_meta.and_then(|f| f.nullable) == Some(false);
                            let is_pk = !pk_col.is_empty() && col_name == &pk_col;
                            let is_pinned = self.cell_inspector.pinned_columns.contains(col_name);
                            header.col(|ui| {
                                let (sort_indicator, is_sorted) = match &self.result_sort_col {
                                    Some((c, SortDirection::Ascending)) if c == col_name => {
                                        (" ▲", true)
                                    }
                                    Some((c, SortDirection::Descending)) if c == col_name => {
                                        (" ▼", true)
                                    }
                                    _ => ("", false),
                                };
                                let col_color = if is_sorted {
                                    theme.accent_primary
                                } else {
                                    theme.text_primary
                                };
                                ui.horizontal(|ui| {
                                    if idx == 0 {
                                        let pin_txt = if is_pinned { "●" } else { "○" };
                                        if ui
                                            .small_button(pin_txt)
                                            .on_hover_text(if is_pinned {
                                                "Unpin column"
                                            } else {
                                                "Pin column left"
                                            })
                                            .clicked()
                                            && !self.cell_inspector.pinned_columns.remove(col_name)
                                        {
                                            self.cell_inspector
                                                .pinned_columns
                                                .insert(col_name.clone());
                                        }
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(format!(
                                                    "{col_name}{sort_indicator}"
                                                ))
                                                .strong()
                                                .color(col_color),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        let next_dir = match &self.result_sort_col {
                                            Some((c, SortDirection::Ascending))
                                                if c == col_name =>
                                            {
                                                SortDirection::Descending
                                            }
                                            _ => SortDirection::Ascending,
                                        };
                                        self.result_sort_col = Some((col_name.clone(), next_dir));
                                    }
                                    if is_pk {
                                        badge_pill(ui, "PK", theme.semantic_warn);
                                    }
                                    if !data_type.is_empty() {
                                        ui.label(
                                            RichText::new(data_type)
                                                .small()
                                                .monospace()
                                                .color(theme.text_muted),
                                        );
                                    }
                                    if not_null {
                                        ui.label(
                                            RichText::new("NN")
                                                .small()
                                                .color(theme.accent_secondary),
                                        );
                                    }
                                });
                            });
                        }
                    })
                    .body(|body| {
                        let read_only = self.store.read_only_mode;
                        body.rows(22.0, display_rows.len(), |mut row| {
                            let row_idx = row.index();
                            let row_data = display_rows[row_idx];
                            let is_deleted =
                                idx == 0 && self.grid_edit.session.deleted_rows.contains(&row_idx);
                            for (col_idx, col_name) in cols.iter().enumerate() {
                                row.col(|ui| {
                                    self.render_result_cell(
                                        ui, idx, row_idx, col_idx, col_name, row_data, res,
                                        is_deleted, read_only,
                                    );
                                });
                            }
                        });
                    });
            });
    }
}
