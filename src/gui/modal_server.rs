//! Server Add/Edit modal and Server Delete confirmation modal rendering.

use crate::adapters::CLIENTS;
use crate::gui::icons::{icon_primary_button, icon_subtle_button, paint_icon_ui, IconKind};
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};
use std::collections::HashSet;

impl RustSqlGuiApp {
    /// Renders the Server Add/Edit configuration modal when `self.store.servers.is_editing` is true.
    pub(crate) fn render_server_modal(&mut self, ctx: &egui::Context) {
        if !self.store.servers.is_editing {
            return;
        }
        let theme = self.current_theme();
        crate::gui::modal_window::modal_window(ctx, "Server Configuration")
            .collapsible(false)
            .resizable(true)
            .default_width(640.0)
            .show(ctx, |ui| {
                if self.store.connections.test_connected {
                    egui::Frame::new()
                        .fill(theme.semantic_ok.gamma_multiply(0.14))
                        .stroke(Stroke::new(1.0, theme.semantic_ok.gamma_multiply(0.65)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                paint_icon_ui(ui, IconKind::Check, 13.0, theme.semantic_ok);
                                ui.label(
                                    RichText::new("Successfully connected")
                                        .strong()
                                        .color(theme.semantic_ok),
                                );
                            });
                        });
                    ui.add_space(6.0);
                } else if let Some(ref err) = self.store.connections.test_error {
                    egui::Frame::new()
                        .fill(theme.semantic_err.gamma_multiply(0.14))
                        .stroke(Stroke::new(1.0, theme.semantic_err.gamma_multiply(0.65)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                paint_icon_ui(ui, IconKind::Warning, 13.0, theme.semantic_err);
                                ui.label(
                                    RichText::new(format!("Connection Error: {err}"))
                                        .color(theme.semantic_err),
                                );
                            });
                        });
                    ui.add_space(6.0);
                }
                if let Some(ref v_errs) = self.store.servers.error {
                    egui::Frame::new()
                        .fill(theme.semantic_err.gamma_multiply(0.12))
                        .stroke(Stroke::new(1.0, theme.semantic_err.gamma_multiply(0.6)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            for (field, msg) in v_errs {
                                ui.label(
                                    RichText::new(format!("• {field}: {msg}"))
                                        .small()
                                        .color(theme.semantic_err),
                                );
                            }
                        });
                    ui.add_space(6.0);
                }

                let disabled: HashSet<String> = CLIENTS
                    .iter()
                    .find(|c| c.key == self.server_draft.client)
                    .map(|c| c.disabled_features.iter().cloned().collect())
                    .unwrap_or_default();

                egui::ScrollArea::vertical()
                    .max_height(460.0)
                    .show(ui, |ui| {
                        self.render_server_modal_fields(ui, &disabled);
                    });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if icon_subtle_button(ui, &theme, IconKind::Play, "Test").clicked() {
                        let srv = self.server_draft.to_server();
                        self.spawn_test_connection(srv);
                    }
                    let is_new = self.server_draft.id.trim().is_empty();
                    if !is_new
                        && icon_subtle_button(ui, &theme, IconKind::Copy, "Duplicate").clicked()
                    {
                        let srv = self.server_draft.to_server();
                        let _ = self.store.duplicate_server(srv);
                    }
                    if !is_new
                        && icon_subtle_button(ui, &theme, IconKind::Trash, "Remove").clicked()
                    {
                        self.confirm_delete_server = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_primary_button(ui, &theme, IconKind::Save, "Save").clicked() {
                            let srv = self.server_draft.to_server();
                            let id = (!self.server_draft.id.trim().is_empty())
                                .then(|| self.server_draft.id.clone());
                            let _ = self.store.save_server(srv, id.as_deref());
                        }
                        if ui
                            .add(crate::gui::theme::subtle_button(&theme, "Cancel"))
                            .clicked()
                        {
                            self.store.finish_editing_server();
                        }
                    });
                });
            });
    }
}
