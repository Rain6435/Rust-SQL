//! Destructive Query Warning modal and Software Update modal.

use crate::core::updater::UpdateCheckResult;
use crate::gui::icons::{icon_primary_button, paint_icon_ui, IconKind};
use crate::gui::theme::{danger_button, modal_section, subtle_button};
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};

impl RustSqlGuiApp {
    pub(crate) fn render_safety_and_update_modals(&mut self, ctx: &egui::Context) {
        let theme = self.current_theme();
        if let Some((sql, report)) = self.pending_safety_confirm.clone() {
            crate::gui::modal_window::modal_window(ctx, "Destructive Query Warning")
                .collapsible(false)
                .resizable(false)
                .default_width(440.0)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(theme.semantic_err.gamma_multiply(0.12))
                        .stroke(Stroke::new(1.0, theme.semantic_err.gamma_multiply(0.65)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                paint_icon_ui(ui, IconKind::Warning, 15.0, theme.semantic_err);
                                ui.label(
                                    RichText::new(
                                        "This query contains potentially destructive operations:",
                                    )
                                    .strong()
                                    .color(theme.semantic_err),
                                );
                            });
                            ui.add_space(4.0);
                            for f in &report.findings {
                                ui.label(format!("• {}", f.reason));
                            }
                        });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(danger_button(&theme, "Execute Anyway")).clicked() {
                                self.pending_safety_confirm = None;
                                self.execute_sql_confirmed(&sql);
                            }
                            if ui.add(subtle_button(&theme, "Cancel")).clicked() {
                                self.pending_safety_confirm = None;
                            }
                        });
                    });
                });
        }

        if let Some(state) = self.update_modal_state.clone() {
            crate::gui::modal_window::modal_window(ctx, "Software Update")
                .collapsible(false)
                .resizable(false)
                .default_width(400.0)
                .show(ctx, |ui| {
                    modal_section(
                        ui,
                        &theme,
                        IconKind::Refresh,
                        "Version Check",
                        |ui| match &state {
                            Ok(UpdateCheckResult::UpToDate { current }) => {
                                ui.horizontal(|ui| {
                                    paint_icon_ui(ui, IconKind::Check, 14.0, theme.semantic_ok);
                                    ui.colored_label(
                                        theme.semantic_ok,
                                        format!("Rust-SQL v{current} is already up to date."),
                                    );
                                });
                            }
                            Ok(UpdateCheckResult::UpdateAvailable(info)) => {
                                ui.label(
                                    RichText::new(format!(
                                        "New version available: {}",
                                        info.tag_name
                                    ))
                                    .strong(),
                                );
                                ui.hyperlink_to("Release Notes", &info.html_url);
                                ui.add_space(4.0);
                                if let Some(ref msg) = self.update_apply_message {
                                    match msg {
                                        Ok(ok) => ui.colored_label(theme.semantic_ok, ok),
                                        Err(err) => ui.colored_label(theme.semantic_err, err),
                                    };
                                } else if icon_primary_button(
                                    ui,
                                    &theme,
                                    IconKind::Download,
                                    "Download & Install Update",
                                )
                                .clicked()
                                {
                                    self.spawn_self_update(info.clone());
                                }
                            }
                            Err(err) => {
                                ui.colored_label(
                                    theme.semantic_err,
                                    format!("Update check failed: {err}"),
                                );
                            }
                        },
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(subtle_button(&theme, "Close")).clicked() {
                                self.update_modal_state = None;
                                self.update_apply_message = None;
                            }
                        });
                    });
                });
        }
    }
}
