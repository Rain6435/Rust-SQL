//! Desktop GUI inline data grid editing toolbar, cell editor modal (`Set NULL` vs empty string),
//! and Preview SQL Diff modal (`Commit` / `Discard`, Issue #44).

use crate::common::types::QueryRowResult;
use crate::core::grid_edit::{CellEditValue, GridEditSession};
use crate::gui::icons::{icon_primary_button, IconKind};
use crate::gui::theme::{badge_pill, danger_button, subtle_button};
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, RichText};

/// UI state for inline data grid editing and SQL diff preview.
#[derive(Debug, Clone, Default)]
pub struct GridEditUiState {
    /// Active staged edit session for the current result grid.
    pub session: GridEditSession,
    /// Currently open inline cell edit dialog `(row_idx, col_name, buffer, is_null)`.
    pub editing_cell: Option<(usize, String, String, bool)>,
    /// Whether the Preview SQL Diff modal is open.
    pub show_sql_preview: bool,
    /// Generated SQL diff text shown in the Preview modal.
    pub preview_sql: String,
    /// Error message from generating SQL diff, if any.
    pub preview_error: Option<String>,
}

impl RustSqlGuiApp {
    /// Renders the inline grid editing bar (`+ Row`, `Preview SQL`, `Commit`, `Discard`) above results.
    pub(crate) fn render_grid_edit_bar(&mut self, ui: &mut egui::Ui, res: &QueryRowResult) {
        if self.store.read_only_mode {
            return;
        }
        let theme = self.current_theme();
        let staged = self.grid_edit.session.staged_count();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Edit Table:").small().color(theme.text_muted));
            ui.add(
                egui::TextEdit::singleline(&mut self.grid_edit.session.table)
                    .hint_text("table_name")
                    .desired_width(110.0),
            );
            ui.label(RichText::new("PK:").small().color(theme.text_muted));
            ui.add(
                egui::TextEdit::singleline(&mut self.grid_edit.session.pk_column)
                    .hint_text("id")
                    .desired_width(70.0),
            );
            if ui.add(subtle_button(&theme, "+ Row")).clicked() {
                let mut new_row = serde_json::Map::new();
                for f in &res.fields {
                    new_row.insert(f.name.clone(), serde_json::Value::Null);
                }
                self.grid_edit.session.inserted_rows.push(new_row);
            }
            if staged > 0 {
                badge_pill(ui, &format!("{staged} staged"), theme.semantic_warn);
                if ui.add(subtle_button(&theme, "Preview SQL")).clicked() {
                    self.grid_edit.session.dialect = self
                        .store
                        .connections
                        .server
                        .as_ref()
                        .map(|s| s.client.clone())
                        .unwrap_or_else(|| "sqlite".to_string());
                    match self.grid_edit.session.generate_sql_script(&res.rows) {
                        Ok(sql) => {
                            self.grid_edit.preview_sql = sql;
                            self.grid_edit.preview_error = None;
                            self.grid_edit.show_sql_preview = true;
                        }
                        Err(e) => {
                            self.grid_edit.preview_error = Some(e);
                            self.grid_edit.show_sql_preview = true;
                        }
                    }
                }
                if ui.add(subtle_button(&theme, "Discard")).clicked() {
                    self.grid_edit.session.discard();
                }
            }
        });
    }

    /// Renders the inline cell editor modal and the staged SQL diff preview modal.
    pub(crate) fn render_grid_edit_modals(&mut self, ctx: &egui::Context) {
        let theme = self.current_theme();
        if let Some((row_idx, col_name, mut buf, mut is_null)) = self.grid_edit.editing_cell.clone()
        {
            let mut close = false;
            let mut apply = false;
            egui::Window::new(format!("Edit Cell: row {} · {}", row_idx + 1, col_name))
                .collapsible(false)
                .default_width(380.0)
                .show(ctx, |ui| {
                    ui.checkbox(&mut is_null, "Set NULL (unchecked = literal/empty string)");
                    ui.add_enabled_ui(!is_null, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut buf)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY),
                        );
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_primary_button(ui, &theme, IconKind::Check, "Stage Edit")
                                .clicked()
                            {
                                apply = true;
                                close = true;
                            }
                            if ui.add(subtle_button(&theme, "Cancel")).clicked() {
                                close = true;
                            }
                        });
                    });
                });
            if apply {
                let val = if is_null {
                    CellEditValue::Null
                } else {
                    CellEditValue::Value(buf.clone())
                };
                self.grid_edit.session.stage_cell(row_idx, &col_name, val);
            }
            if close {
                self.grid_edit.editing_cell = None;
            } else {
                self.grid_edit.editing_cell = Some((row_idx, col_name, buf, is_null));
            }
        }

        if self.grid_edit.show_sql_preview {
            let mut open = true;
            let mut do_commit = false;
            let mut do_discard = false;
            egui::Window::new("Staged Grid Edits — SQL Preview")
                .open(&mut open)
                .default_width(540.0)
                .show(ctx, |ui| {
                    if let Some(ref err) = self.grid_edit.preview_error {
                        ui.colored_label(theme.semantic_err, err);
                    } else {
                        egui::ScrollArea::vertical()
                            .max_height(260.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut self.grid_edit.preview_sql)
                                        .code_editor()
                                        .desired_width(f32::INFINITY),
                                );
                            });
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.grid_edit.preview_error.is_none()
                                && icon_primary_button(ui, &theme, IconKind::Play, "Commit")
                                    .clicked()
                            {
                                do_commit = true;
                            }
                            if ui.add(danger_button(&theme, "Discard All")).clicked() {
                                do_discard = true;
                            }
                        });
                    });
                });
            self.grid_edit.show_sql_preview = open;
            if do_commit {
                let sql = self.grid_edit.preview_sql.clone();
                self.grid_edit.show_sql_preview = false;
                self.grid_edit.session.discard();
                self.spawn_execute_query(&sql, false);
            } else if do_discard {
                self.grid_edit.show_sql_preview = false;
                self.grid_edit.session.discard();
            }
        }
    }
}
