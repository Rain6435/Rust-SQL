//! Individual server card and list-row rendering in the GUI server dashboard.

use crate::common::types::Server;
use crate::gui::icons::{icon_only_button, icon_subtle_button, IconKind};
use crate::gui::theme::{badge_pill, card_frame};
use crate::gui::{RustSqlGuiApp, ServerFormDraft};
use eframe::egui::{self, RichText};

impl RustSqlGuiApp {
    /// Renders a single saved connection either as a list row or a grid card.
    pub(crate) fn render_server_card_or_row(
        &mut self,
        ui: &mut egui::Ui,
        srv: &Server,
        is_row: bool,
    ) {
        let theme = self.current_theme();
        let dialect_color = theme.dialect_color(&srv.client);
        let addr = if let Some(ref h) = srv.host {
            format!("{}:{}", h, srv.port.unwrap_or(0))
        } else {
            srv.socket_path
                .clone()
                .or_else(|| srv.database.clone())
                .unwrap_or_else(|| "local".to_string())
        };
        let meta = if let Some(ref ssh) = srv.ssh {
            format!("{addr}  via {}", ssh.host)
        } else {
            addr
        };

        card_frame(&theme).show(ui, |ui| {
            if is_row {
                ui.horizontal(|ui| {
                    crate::gui::icons::engine_logo_ui(ui, &srv.client, 16.0, &theme);
                    badge_pill(ui, &srv.client.to_uppercase(), dialect_color);
                    ui.label(
                        RichText::new(&srv.name)
                            .strong()
                            .size(15.0)
                            .color(theme.text_primary),
                    );
                    ui.label(
                        RichText::new(&meta)
                            .monospace()
                            .small()
                            .color(theme.text_muted),
                    );
                    if srv.ssh.is_some() {
                        badge_pill(ui, "SSH", theme.accent_secondary);
                    }
                    if srv.ssl.as_ref().is_some_and(|s| s.is_enabled()) {
                        badge_pill(ui, "SSL", theme.semantic_ok);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.connect_button(ui, &theme, &srv.id, None);
                        if icon_subtle_button(ui, &theme, IconKind::Edit, "Edit").clicked() {
                            let _ = self.store.start_editing_server(Some(&srv.id));
                            let editing = self.store.servers.editing_server.clone();
                            self.server_draft = ServerFormDraft::from_server(editing.as_ref());
                        }
                    });
                });
            } else {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        crate::gui::icons::engine_logo_ui(ui, &srv.client, 16.0, &theme);
                        badge_pill(ui, &srv.client.to_uppercase(), dialect_color);
                        if srv.ssh.is_some() {
                            badge_pill(ui, "SSH", theme.accent_secondary);
                        }
                        if srv.ssl.as_ref().is_some_and(|s| s.is_enabled()) {
                            badge_pill(ui, "SSL", theme.semantic_ok);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_only_button(
                                ui,
                                &theme,
                                IconKind::Edit,
                                "Edit server configuration",
                            )
                            .clicked()
                            {
                                let _ = self.store.start_editing_server(Some(&srv.id));
                                let editing = self.store.servers.editing_server.clone();
                                self.server_draft = ServerFormDraft::from_server(editing.as_ref());
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(&srv.name)
                            .strong()
                            .size(16.0)
                            .color(theme.text_primary),
                    );
                    ui.label(
                        RichText::new(&meta)
                            .monospace()
                            .small()
                            .color(theme.text_muted),
                    );
                    ui.add_space(10.0);
                    let width = ui.available_width();
                    self.connect_button(ui, &theme, &srv.id, Some(width));
                });
            }
        });
    }
}
