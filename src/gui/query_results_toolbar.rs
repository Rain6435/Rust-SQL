//! Query result summary toolbar (row counts, paging, filter, stats, export, clipboard copy).

use crate::common::types::QueryRowResult;
use crate::core::result_ops::compute_column_stats;
use crate::gui::icons::{icon_only_button, icon_subtle_button, paint_icon_ui, IconKind};
use crate::gui::result_flash::{badge_pill_flash, flash_strength};
use crate::gui::theme::subtle_button;
use crate::gui::theme_tokens::Radius;
use crate::gui::RustSqlGuiApp;
use crate::state::QueryTab;
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};

/// Result formats offered by the Export and Copy menus.
const EXPORT_FORMATS: [&str; 5] = ["CSV", "JSON", "MARKDOWN", "SQL", "JSONL"];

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
            .corner_radius(CornerRadius::same(Radius::LG))
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let flash = flash_strength(
                        ui.ctx(),
                        &theme,
                        query_tab.id ^ ((idx as u64) << 56),
                        res as *const QueryRowResult as usize,
                    );
                    badge_pill_flash(ui, &count_badge, theme.accent_secondary, flash);
                    ui.label(
                        RichText::new(format!("{secs:.3}s"))
                            .monospace()
                            .size(theme.metrics().text.label)
                            .color(theme.text_muted),
                    );
                    if let Some(page) = query_tab.page.as_ref().filter(|_| idx == 0) {
                        if page.next.is_some() {
                            if ui.add(subtle_button(&theme, "Load more")).clicked() {
                                self.spawn_fetch_more_rows();
                            }
                        } else {
                            ui.label(
                                RichText::new(format!("all loaded (page {})", page.page_size))
                                    .size(theme.metrics().text.label)
                                    .color(theme.text_muted),
                            );
                        }
                    }
                    if row_count == 0 {
                        return;
                    }
                    ui.separator();
                    paint_icon_ui(ui, IconKind::Search, 12.0, theme.text_muted);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.result_filter_text)
                            .hint_text("Filter rows...")
                            .desired_width(150.0),
                    );
                    if is_filtered
                        && icon_only_button(ui, &theme, IconKind::Close, "Clear filter").clicked()
                    {
                        self.result_filter_text.clear();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let insp = if self.cell_inspector.open {
                            "Hide inspector"
                        } else {
                            "Inspector"
                        };
                        if icon_subtle_button(ui, &theme, IconKind::PanelLeft, insp).clicked() {
                            self.cell_inspector.open = !self.cell_inspector.open;
                        }
                        let copy = icon_subtle_button(ui, &theme, IconKind::Copy, "Copy");
                        egui::Popup::menu(&copy).show(|ui| {
                            for fmt in EXPORT_FORMATS {
                                if ui.button(fmt).clicked() {
                                    let _ = self.store.db.export_query_result_to_clipboard(
                                        &res.rows,
                                        fmt,
                                        Some(csv_delim),
                                    );
                                    self.store.status = format!("Copied result as {fmt}");
                                    ui.close();
                                }
                            }
                        });
                        let save = icon_subtle_button(ui, &theme, IconKind::Download, "Export");
                        egui::Popup::menu(&save).show(|ui| {
                            for fmt in EXPORT_FORMATS {
                                if ui.button(fmt).clicked() {
                                    self.show_export_file_modal = Some((idx, fmt.to_string()));
                                    ui.close();
                                }
                            }
                        });
                        if icon_subtle_button(ui, &theme, IconKind::Chart, "Stats").clicked() {
                            let col_names: Vec<String> =
                                res.fields.iter().map(|f| f.name.clone()).collect();
                            self.stats_modal_data =
                                Some(compute_column_stats(&res.rows, &col_names));
                        }
                    });
                });
            });
    }
}
