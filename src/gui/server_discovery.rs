//! Detected local database discovery banner in the GUI server dashboard.

use crate::gui::icons::{icon_primary_button, icon_subtle_button, paint_icon_ui, IconKind};
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};

impl RustSqlGuiApp {
    /// Renders the banner of detected running local databases with one-click preload actions.
    pub(crate) fn render_discovered_banner(
        &mut self,
        ui: &mut egui::Ui,
        theme: &crate::gui::theme::AppTheme,
    ) {
        let discovered = self.store.servers.discovered.clone();
        egui::Frame::new()
            .fill(theme.accent_primary.gamma_multiply(0.08))
            .stroke(Stroke::new(1.0, theme.accent_primary.gamma_multiply(0.45)))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    paint_icon_ui(ui, IconKind::Database, 14.0, theme.accent_primary);
                    ui.label(
                        RichText::new(format!(
                            "{} running local database{} detected",
                            discovered.len(),
                            if discovered.len() == 1 { "" } else { "s" }
                        ))
                        .strong()
                        .color(theme.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Dismiss").clicked() {
                            self.discovery_banner_dismissed = true;
                        }
                        if discovered.len() > 1
                            && icon_primary_button(ui, theme, IconKind::Plus, "Preload All")
                                .clicked()
                        {
                            match self.store.preload_discovered_servers(&discovered) {
                                Ok(added) => {
                                    self.store.status =
                                        format!("Preloaded {} local database(s)", added.len());
                                }
                                Err(e) => self.store.connections.error = Some(e),
                            }
                        }
                    });
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                    for item in &discovered {
                        let version_suffix = item
                            .version
                            .as_deref()
                            .map(|v| format!(" ({v})"))
                            .unwrap_or_default();
                        let label = format!(
                            "{}  {}:{}{}",
                            item.name, item.host, item.port, version_suffix
                        );
                        egui::Frame::new()
                            .fill(theme.bg_surface)
                            .stroke(Stroke::new(1.0, theme.border_hairline))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    crate::gui::icons::engine_logo_ui(
                                        ui,
                                        &item.client,
                                        14.0,
                                        theme,
                                    );
                                    ui.label(
                                        RichText::new(&label).small().color(theme.text_primary),
                                    );
                                    if icon_subtle_button(ui, theme, IconKind::Plus, "Add")
                                        .clicked()
                                    {
                                        match self
                                            .store
                                            .preload_discovered_servers(std::slice::from_ref(item))
                                        {
                                            Ok(_) => {
                                                self.store.status = format!("Added {}", item.name);
                                            }
                                            Err(e) => self.store.connections.error = Some(e),
                                        }
                                    }
                                });
                            });
                    }
                });
            });
    }
}
