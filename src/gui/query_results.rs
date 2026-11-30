//! Query result table rendering, sorting, filtering, column statistics trigger, and export buttons.

use crate::common::types::{ConnectionMode, EMULATED_BANNER};
use crate::core::result_ops::{filter_result_refs, sort_result_refs};
use crate::gui::icons::{icon_subtle_button, IconKind};
use crate::gui::theme::{badge_pill, card_frame, AppTheme};
use crate::gui::RustSqlGuiApp;
use crate::state::QueryTab;
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};

/// Draws the red "EMULATED" warning shown above every result set of an emulated session.
pub(crate) fn render_emulated_banner(ui: &mut egui::Ui) {
    egui::Frame::new()
        .fill(Color32::from_rgb(185, 28, 28))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(
                RichText::new(EMULATED_BANNER)
                    .small()
                    .strong()
                    .color(Color32::WHITE),
            );
        });
}

impl RustSqlGuiApp {
    /// Renders execution status, errors, or result sets for `query_tab`.
    pub(crate) fn render_query_results(&mut self, ui: &mut egui::Ui, query_tab: &QueryTab) {
        let theme: AppTheme = self.current_theme();

        if self.store.connections.mode == Some(ConnectionMode::Emulated) {
            render_emulated_banner(ui);
            ui.add_space(4.0);
        }
        if query_tab.is_executing {
            ui.centered_and_justified(|ui| {
                let timeout = self.store.statement_timeout_label().unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new(format!("Executing query... {timeout}"))
                            .size(15.0)
                            .color(theme.accent_primary),
                    );
                });
            });
            return;
        }

        if let Some(ref err) = query_tab.error {
            egui::Frame::new()
                .fill(theme.semantic_err.gamma_multiply(0.14))
                .stroke(Stroke::new(1.0, theme.semantic_err.gamma_multiply(0.75)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Query Error")
                            .strong()
                            .color(theme.semantic_err),
                    );
                    ui.add_space(4.0);
                    ui.monospace(RichText::new(err).color(theme.text_primary));
                });
            return;
        }

        let Some(ref results) = query_tab.results else {
            ui.add_space(16.0);
            ui.centered_and_justified(|ui| {
                card_frame(&theme).show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Ready to Query")
                                .strong()
                                .size(15.0)
                                .color(theme.text_primary),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Press Ctrl+Enter to run  ·  Ctrl+Space for autocomplete  ·  Click a table in the explorer to preview rows",
                            )
                            .small()
                            .color(theme.text_muted),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if icon_subtle_button(ui, &theme, IconKind::Bookmark, "Open Bookmarks")
                                .clicked()
                            {
                                self.show_bookmarks_modal = true;
                            }
                            if icon_subtle_button(
                                ui,
                                &theme,
                                IconKind::FolderOpen,
                                "Open .sql File",
                            )
                            .clicked()
                            {
                                self.show_open_query_modal = true;
                            }
                        });
                    });
                });
            });
            return;
        };

        let csv_delim = self
            .store
            .config
            .data
            .as_ref()
            .map(|c| c.csv_delimiter.clone())
            .unwrap_or_else(|| ",".to_string());

        egui::ScrollArea::vertical().show(ui, |ui| {
            for (idx, res) in results.iter().enumerate() {
                if results.len() > 1 {
                    ui.label(
                        RichText::new(format!("Result {}", idx + 1))
                            .strong()
                            .size(14.5)
                            .color(theme.text_primary),
                    );
                }

                let secs = query_tab.execution_time.unwrap_or(0) as f64 / 1000.0;
                let is_select_or_explain = matches!(
                    res.command.as_str(),
                    "SELECT" | "EXPLAIN" | "PRAGMA" | "SHOW" | "UNKNOWN"
                );

                if !is_select_or_explain {
                    egui::Frame::new()
                        .fill(theme.semantic_ok.gamma_multiply(0.12))
                        .stroke(Stroke::new(1.0, theme.semantic_ok.gamma_multiply(0.55)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                badge_pill(ui, "OK", theme.semantic_ok);
                                ui.label(
                                    RichText::new(format!(
                                        "Query executed successfully. Affected rows: {}. Took {:.3}s.",
                                        res.affected_rows.unwrap_or(0),
                                        secs
                                    ))
                                    .color(theme.text_primary),
                                );
                            });
                        });
                    continue;
                }

                if res.command == "EXPLAIN" {
                    crate::gui::explain_view::render_visual_explain(ui, &theme, res);
                    continue;
                }

                if res.fields.is_empty() && res.rows.is_empty() {
                    ui.label(
                        RichText::new(format!("Query executed successfully. Took {:.3}s.", secs))
                            .color(theme.semantic_ok),
                    );
                    continue;
                }

                let mut display_rows =
                    filter_result_refs(&res.rows, &self.result_filter_text, None);
                if let Some((ref s_col, dir)) = self.result_sort_col {
                    display_rows = sort_result_refs(display_rows, s_col, dir);
                }

                let row_count = res.row_count.unwrap_or(res.rows.len());
                let is_filtered = !self.result_filter_text.trim().is_empty();
                self.render_result_toolbar(ui, idx, res, query_tab, secs, display_rows.len(), row_count, is_filtered, &csv_delim);
                ui.add_space(4.0);
                if idx == 0 {
                    self.render_grid_edit_bar(ui, res);
                    self.render_server_browse_bar(ui, res);
                    ui.add_space(4.0);
                }

                if display_rows.is_empty() {
                    ui.label(RichText::new("No matching rows").italics().color(theme.text_muted));
                    continue;
                }

                self.render_result_table(ui, idx, res, &display_rows);
            }
        });
    }
}
