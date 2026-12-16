//! Desktop GUI top header: brand, inline menus, connection breadcrumb and session actions.

use crate::gui::icons::{engine_logo_ui, icon_subtle_button, paint_icon_ui, IconKind};
use crate::gui::theme::badge_pill;
use crate::gui::{ActiveRoute, RustSqlGuiApp};
use eframe::egui::{self, RichText};

impl RustSqlGuiApp {
    /// Renders the single-row application header.
    pub(crate) fn render_header(&mut self, ui: &mut egui::Ui) {
        let theme = self.current_theme();
        ui.horizontal_centered(|ui| {
            crate::gui::logo::render_header_logo(ui, &mut self.logo_texture);
            ui.label(
                RichText::new("Rust-SQL")
                    .size(theme.metrics().text.title)
                    .strong()
                    .color(theme.text_primary),
            );
            ui.add_space(4.0);
            let slot = egui::vec2(270.0, theme.metrics().control_height);
            ui.allocate_ui_with_layout(
                slot,
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| self.render_header_menus(ui),
            );
            ui.separator();

            match self.route.clone() {
                ActiveRoute::ServerManagement => {
                    badge_pill(ui, "Connections", theme.accent_secondary);
                }
                ActiveRoute::QueryBrowser(ref server_id) => {
                    let (srv_name, client_key) = self
                        .store
                        .connections
                        .server
                        .as_ref()
                        .map(|s| (s.name.clone(), s.client.clone()))
                        .unwrap_or_else(|| (server_id.clone(), String::new()));
                    let db_name = self.store.current_database().unwrap_or_default();

                    if !client_key.is_empty() {
                        engine_logo_ui(ui, &client_key, 18.0, &theme);
                    }
                    ui.label(RichText::new(srv_name).strong().color(theme.text_primary));
                    paint_icon_ui(ui, IconKind::ChevronRight, 12.0, theme.text_muted);
                    paint_icon_ui(ui, IconKind::Database, 13.0, theme.accent_secondary);
                    ui.label(RichText::new(db_name).color(theme.accent_secondary));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_subtle_button(ui, &theme, IconKind::Disconnect, "Disconnect")
                            .clicked()
                        {
                            let any_tx = self
                                .store
                                .queries
                                .queries_by_id
                                .values()
                                .any(|q| q.in_transaction);
                            if any_tx {
                                self.pending_disconnect_tx = true;
                            } else {
                                self.spawn_disconnect(true);
                            }
                        }
                        if icon_subtle_button(ui, &theme, IconKind::Refresh, "Reconnect").clicked()
                        {
                            let sid = server_id.clone();
                            let db = self.store.current_database().unwrap_or_default();
                            self.spawn_connect(&sid, Some(&db), true, None);
                        }
                    });
                }
            }
        });
    }
}
