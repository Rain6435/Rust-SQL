//! Query result data table header (sorting, pinning, type/PK/NN badges) and virtualized body.

use crate::common::types::QueryRowResult;
use crate::common::utils::value_to_string;
use crate::gui::grid_cell_kind::CellKind;
use crate::gui::query_results_header::HeaderInfo;
use crate::gui::theme_tokens::Radius;
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, CornerRadius, Margin, Stroke};
use egui_extras::{Column, TableBuilder};
use serde_json::{Map, Value};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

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
        let kinds: Vec<CellKind> = cols
            .iter()
            .map(|c| {
                let ty = res
                    .fields
                    .iter()
                    .find(|f| &f.name == c)
                    .and_then(|f| f.data_type.as_deref());
                CellKind::classify(
                    ty,
                    res.rows
                        .iter()
                        .find_map(|r| r.get(c))
                        .filter(|v| !v.is_null()),
                )
            })
            .collect();
        let widths: Vec<f32> = cols
            .iter()
            .zip(&kinds)
            .map(|(c, k)| {
                let longest = res
                    .rows
                    .iter()
                    .take(60)
                    .filter_map(|r| r.get(c))
                    .map(|v| value_to_string(v).chars().count().min(60))
                    .max()
                    .unwrap_or(0);
                k.default_width(longest.max(c.chars().count() + 6))
            })
            .collect();
        let m = theme.metrics();
        let mut salt = DefaultHasher::new();
        (idx, &cols).hash(&mut salt);
        let table_id = egui::Id::NULL.with(("result_grid", salt.finish()));
        let hover_id = table_id.with("hovered_row");
        let prev_hover: Option<usize> = ui.ctx().data(|d| d.get_temp(hover_id));
        let mut new_hover: Option<usize> = None;
        let ncols = cols.len();
        egui::Frame::new()
            .fill(theme.bg_surface)
            .stroke(Stroke::new(1.0, theme.border_hairline))
            .corner_radius(CornerRadius::same(Radius::LG))
            .inner_margin(Margin::same(1))
            .show(ui, |ui| {
                let mut builder = TableBuilder::new(ui)
                    .id_salt(table_id)
                    .striped(true)
                    .resizable(true)
                    .sense(egui::Sense::hover())
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::exact(46.0));
                for w in &widths {
                    builder = builder.column(Column::initial(*w).at_least(48.0).clip(true));
                }
                builder
                    .header(m.control_height + 2.0, |mut header| {
                        header.col(|ui| {
                            ui.painter().rect_filled(
                                ui.max_rect().expand(2.0),
                                0.0,
                                theme.grid_header_bg,
                            );
                            ui.painter().hline(
                                ui.max_rect().x_range(),
                                ui.max_rect().bottom() + 2.0,
                                Stroke::new(1.0, theme.border_strong),
                            );
                        });
                        for (ci, col_name) in cols.iter().enumerate() {
                            let meta = res.fields.iter().find(|f| &f.name == col_name);
                            let info = HeaderInfo {
                                name: col_name,
                                data_type: meta.and_then(|f| f.data_type.as_deref()).unwrap_or(""),
                                not_null: meta.and_then(|f| f.nullable) == Some(false),
                                is_pk: !pk_col.is_empty() && col_name == &pk_col,
                                kind: kinds[ci],
                                pinnable: idx == 0,
                            };
                            header.col(|ui| self.render_result_header_cell(ui, &info));
                        }
                    })
                    .body(|body| {
                        let read_only = self.store.read_only_mode;
                        body.rows(m.row_height, display_rows.len(), |mut row| {
                            let row_idx = row.index();
                            let row_data = display_rows[row_idx];
                            let is_deleted =
                                idx == 0 && self.grid_edit.session.deleted_rows.contains(&row_idx);
                            row.set_hovered(prev_hover == Some(row_idx));
                            row.col(|ui| {
                                let (rect, resp) = ui.allocate_exact_size(
                                    ui.available_size_before_wrap(),
                                    egui::Sense::click(),
                                );
                                let font = egui::FontId::monospace(m.text.caption);
                                let g = ui.painter().layout_no_wrap(
                                    (row_idx + 1).to_string(),
                                    font,
                                    theme.text_muted,
                                );
                                let pos = egui::pos2(
                                    rect.right() - 8.0 - g.size().x,
                                    rect.center().y - g.size().y / 2.0,
                                );
                                ui.painter().galley(pos, g, theme.text_muted);
                                if idx == 0
                                    && resp.on_hover_text("Select row").clicked()
                                    && ncols > 0
                                {
                                    self.grid_edit.session.select_rect(
                                        row_idx,
                                        0,
                                        row_idx,
                                        ncols - 1,
                                    );
                                    self.cell_inspector.selected_row = Some(row_data.clone());
                                }
                            });
                            for (col_idx, col_name) in cols.iter().enumerate() {
                                row.col(|ui| {
                                    self.render_result_cell(
                                        ui,
                                        idx,
                                        row_idx,
                                        col_idx,
                                        col_name,
                                        kinds[col_idx],
                                        row_data,
                                        res,
                                        is_deleted,
                                        read_only,
                                    );
                                });
                            }
                            if row.response().hovered() {
                                new_hover = Some(row_idx);
                            }
                        });
                    });
            });
        ui.ctx().data_mut(|d| match new_hover {
            Some(h) => {
                d.insert_temp(hover_id, h);
            }
            None => d.remove::<usize>(hover_id),
        });
    }
}
