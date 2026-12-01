//! Individual result grid cell rendering, inline double-click editing, and context menu.

use crate::common::types::QueryRowResult;
use crate::common::utils::value_to_string;
use crate::core::export::write_clipboard_text;
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, RichText};
use serde_json::{Map, Value};

impl RustSqlGuiApp {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_result_cell(
        &mut self,
        ui: &mut egui::Ui,
        idx: usize,
        row_idx: usize,
        col_idx: usize,
        col_name: &str,
        row_data: &Map<String, Value>,
        res: &QueryRowResult,
        is_deleted: bool,
        read_only: bool,
    ) {
        let theme = self.current_theme();
        let staged = if idx == 0 {
            self.grid_edit
                .session
                .modified_cells
                .get(&(row_idx, col_name.to_string()))
                .cloned()
        } else {
            None
        };
        let val = row_data.get(col_name).unwrap_or(&Value::Null);
        let (display_text, is_null) = match &staged {
            Some(crate::core::grid_edit::CellEditValue::Null) => ("NULL".to_string(), true),
            Some(crate::core::grid_edit::CellEditValue::Value(v)) => (v.clone(), false),
            None if val.is_null() => ("NULL".to_string(), true),
            None => (value_to_string(val), false),
        };
        let mut rt = if is_null {
            RichText::new(&display_text)
                .monospace()
                .small()
                .color(theme.text_muted)
                .italics()
        } else {
            RichText::new(&display_text).color(theme.text_primary)
        };
        if staged.is_some() {
            rt = rt.color(theme.semantic_warn).strong();
        }
        if is_deleted {
            rt = rt.strikethrough().color(theme.semantic_err);
        }
        let resp = ui.add(egui::Label::new(rt).sense(egui::Sense::click()));
        if idx == 0 && !read_only && resp.double_clicked() {
            let init = if is_null {
                String::new()
            } else {
                display_text.clone()
            };
            self.grid_edit.editing_cell = Some((row_idx, col_name.to_string(), init, is_null));
        } else if idx == 0 && resp.clicked() {
            self.cell_inspector.selected_row = Some(row_data.clone());
            self.cell_inspector.selected_col = Some(col_name.to_string());
            if ui.input(|i| i.modifiers.shift) {
                if let Some(&(ar, ac)) = self.grid_edit.session.selected_cells.iter().next() {
                    self.grid_edit.session.select_rect(ar, ac, row_idx, col_idx);
                }
            } else {
                self.grid_edit.session.selected_cells.clear();
                self.grid_edit
                    .session
                    .selected_cells
                    .insert((row_idx, col_idx));
            }
        }
        resp.context_menu(|ui| {
            if ui.button("Inspect Row").clicked() {
                self.cell_inspector.selected_row = Some(row_data.clone());
                self.cell_inspector.selected_col = Some(col_name.to_string());
                self.cell_inspector.open = true;
                ui.close();
            }
            if !is_null && ui.button("Copy Cell").clicked() {
                write_clipboard_text(&display_text);
                self.store.status = "Cell value copied to clipboard".to_string();
                ui.close();
            }
            if idx == 0
                && self.grid_edit.session.selected_cells.len() > 1
                && ui.button("Copy Range (TSV)").clicked()
            {
                let tsv = self
                    .grid_edit
                    .session
                    .copy_selection_tsv(&res.rows, &res.fields);
                write_clipboard_text(&tsv);
                self.store.status = "Selected range copied as TSV".to_string();
                ui.close();
            }
            if ui.button("Open Preview").clicked() {
                self.preview_cell_value = Some(val.clone());
                ui.close();
            }
            if idx == 0 && !read_only {
                ui.separator();
                if ui.button("Edit Cell").clicked() {
                    let init = if is_null {
                        String::new()
                    } else {
                        display_text.clone()
                    };
                    self.grid_edit.editing_cell =
                        Some((row_idx, col_name.to_string(), init, is_null));
                    ui.close();
                }
                if ui.button("Duplicate Row").clicked() {
                    self.grid_edit.session.duplicate_row(row_data);
                    ui.close();
                }
                let del_label = if is_deleted {
                    "Undo Delete Row"
                } else {
                    "Delete Row"
                };
                if ui.button(del_label).clicked() {
                    if !self.grid_edit.session.deleted_rows.remove(&row_idx) {
                        self.grid_edit.session.deleted_rows.insert(row_idx);
                    }
                    ui.close();
                }
            }
        });
    }
}
