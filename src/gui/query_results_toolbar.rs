//! Query result summary toolbar (row counts, paging, filter, stats, export, clipboard copy).

use crate::common::types::QueryRowResult;
use crate::core::result_ops::compute_column_stats;
use crate::gui::icons::{paint_icon_ui, IconKind};
use crate::gui::theme::{badge_pill, subtle_button};
use crate::gui::RustSqlGuiApp;
use crate::state::QueryTab;
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};

impl RustSqlGuiApp {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_result_toolbar(
        &mut self,
        ui: &mut egui::Ui,
        idx: usize,
        res: &QueryRowResult,
        query_tab: &QueryTab,
        secs: f64,
        display_len: usize,
        row_count: usize,
        is_filtered: bool,
        csv_delim: &str,
    ) {
        let theme = self.current_theme();
        let count_badge = if is_filtered {
            format!("{}/{} rows", display_len, row_count)
        } else {
            format!("{row_count} rows")
        };

        egui::Frame::new()
            .fill(theme.bg_surface)
            .stroke(Stroke::new(1.0, theme.border_hairline))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    badge_pill(ui, &count_badge, theme.accent_secondary);
                    if let Some(page) = query_tab.page.as_ref().filter(|_| idx == 0) {
                        ui.label(
                            RichText::new(format!("page {}", page.page_size))
                                .small()
                                .color(theme.text_muted),
                        );
                        if page.next.is_some() {
                            if ui.add(subtle_button(&theme, "Load more")).clicked() {
                                self.spawn_fetch_more_rows();
                            }
                        } else {
                            ui.label(RichText::new("all loaded").small().color(theme.text_muted));
                        }
                    }
                    ui.separator();
                    ui.label(
                        RichText::new(format!("{:.3}s", secs))
                            .monospace()
                            .small()
                            .color(theme.accent_primary),
                    );
                    if row_count > 0 {
                        ui.separator();
                        paint_icon_ui(ui, IconKind::Search, 12.0, theme.text_muted);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.result_filter_text)
                                .hint_text("Filter rows...")
                                .desired_width(130.0),
                        );
                        if is_filtered
                            && ui.small_button("×").on_hover_text("Clear filter").clicked()
                        {
                            self.result_filter_text.clear();
                        }
                        if ui
                            .horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                paint_icon_ui(ui, IconKind::Chart, 12.0, theme.accent_secondary);
                                ui.small_button("Stats")
                            })
                            .inner
                            .clicked()
                        {
                            let col_names: Vec<String> =
                                res.fields.iter().map(|f| f.name.clone()).collect();
                            self.stats_modal_data =
                                Some(compute_column_stats(&res.rows, &col_names));
                        }
                        ui.separator();
                        paint_icon_ui(ui, IconKind::Download, 12.0, theme.text_muted);
                        ui.label(RichText::new("Save:").small().color(theme.text_muted));
                        for fmt in ["CSV", "JSON", "MARKDOWN", "SQL", "JSONL"] {
                            if ui.small_button(fmt).clicked() {
                                self.show_export_file_modal = Some((idx, fmt.to_string()));
                            }
                        }
                        ui.separator();
                        paint_icon_ui(ui, IconKind::Copy, 12.0, theme.text_muted);
                        ui.label(RichText::new("Copy:").small().color(theme.text_muted));
                        for fmt in ["CSV", "JSON", "MARKDOWN", "SQL", "JSONL"] {
                            if ui.small_button(fmt).clicked() {
                                let _ = self.store.db.export_query_result_to_clipboard(
                                    &res.rows,
                                    fmt,
                                    Some(csv_delim),
                                );
                            }
                        }
                    }
                });
            });
    }
}
