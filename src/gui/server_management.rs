//! Server management dashboard rendering (`ActiveRoute::ServerManagement`).

use crate::common::types::Server;
use crate::gui::icons::{
    icon_only_button, icon_primary_button, icon_subtle_button, paint_icon_ui, IconKind,
};
use crate::gui::theme::{badge_pill, card_frame};
use crate::gui::{RustSqlGuiApp, ServerFormDraft, SettingsFormDraft};
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};

impl RustSqlGuiApp {
    /// Renders the server search bar, connection error banner, and server cards/list grid.
    pub(crate) fn render_server_management(&mut self, ui: &mut egui::Ui) {
        let theme = self.current_theme();

        if !self.startup_discovery_done {
            self.startup_discovery_done = true;
            let auto_discover = self
                .store
                .config
                .data
                .as_ref()
                .map(|c| c.auto_discover_databases)
                .unwrap_or(true);
            if auto_discover {
                let auto_preload = self.store.servers.items.is_empty();
                self.spawn_discover_databases(auto_preload);
            }
        }

        let as_list = self
            .store
            .config
            .data
            .as_ref()
            .map(|c| c.connections_as_list)
            .unwrap_or(false);

        let mut filter_enter_pressed = false;

        egui::Frame::new()
            .fill(theme.bg_surface)
            .stroke(Stroke::new(1.0, theme.border_hairline))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    paint_icon_ui(ui, IconKind::Server, 15.0, theme.accent_primary);
                    ui.label(
                        RichText::new("Connections")
                            .strong()
                            .size(15.0)
                            .color(theme.text_primary),
                    );
                    ui.separator();
                    paint_icon_ui(ui, IconKind::Search, 13.0, theme.text_muted);
                    let search_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.server_filter)
                            .hint_text("Filter servers by name... (Enter to connect)")
                            .desired_width(240.0),
                    );
                    if search_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        filter_enter_pressed = true;
                    }
                    if !self.server_filter.is_empty()
                        && ui.small_button("×").on_hover_text("Clear filter").clicked()
                    {
                        self.server_filter.clear();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_primary_button(ui, &theme, IconKind::Plus, "Add Server").clicked() {
                            let _ = self.store.start_editing_server(None);
                            self.server_draft = ServerFormDraft::from_server(None);
                        }
                        let scan_label = if self.store.servers.is_discovering {
                            "Scanning..."
                        } else {
                            "Discover"
                        };
                        if ui
                            .add_enabled_ui(!self.store.servers.is_discovering, |ui| {
                                icon_subtle_button(ui, &theme, IconKind::Refresh, scan_label)
                                    .on_hover_text("Scan localhost for already-running databases")
                            })
                            .inner
                            .clicked()
                        {
                            self.spawn_discover_databases(false);
                        }
                        if icon_subtle_button(ui, &theme, IconKind::Settings, "Settings").clicked()
                        {
                            self.store.start_editing_config();
                            self.settings_draft = SettingsFormDraft::from_store(&self.store);
                        }
                        let (view_icon, view_label) = if as_list {
                            (IconKind::Grid, "Grid")
                        } else {
                            (IconKind::List, "List")
                        };
                        if icon_subtle_button(ui, &theme, view_icon, view_label)
                            .on_hover_text("Toggle between Grid and List view")
                            .clicked()
                        {
                            self.settings_draft.connections_as_list = !as_list;
                            let base = self.settings_draft.to_base_config();
                            let _ = self.store.save_config(&base);
                        }
                    });
                });
            });

        ui.add_space(10.0);

        if let Some(ref err) = self.store.connections.error.clone() {
            egui::Frame::new()
                .fill(theme.semantic_err.gamma_multiply(0.14))
                .stroke(Stroke::new(1.0, theme.semantic_err.gamma_multiply(0.7)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        paint_icon_ui(ui, IconKind::Warning, 14.0, theme.semantic_err);
                        ui.label(
                            RichText::new(format!("Connection Error: {err}"))
                                .color(theme.semantic_err)
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Dismiss").clicked() {
                                self.store.connections.error = None;
                            }
                        });
                    });
                });
            ui.add_space(10.0);
        }

        if !self.discovery_banner_dismissed && !self.store.servers.discovered.is_empty() {
            self.render_discovered_banner(ui, &theme);
            ui.add_space(10.0);
        }

        // Escaped-pattern case-insensitive match is a plain substring test; lowercase the needle once.
        let needle = self.server_filter.trim().to_lowercase();
        let filtered_servers: Vec<Server> = self
            .store
            .servers
            .items
            .iter()
            .filter(|srv| needle.is_empty() || srv.name.to_lowercase().contains(&needle))
            .cloned()
            .collect();

        if filter_enter_pressed && filtered_servers.len() == 1 {
            let sid = filtered_servers[0].id.clone();
            self.connect_to_server(&sid, None, None);
            return;
        }

        if filtered_servers.is_empty() {
            ui.centered_and_justified(|ui| {
                let msg = if self.store.servers.is_discovering
                    && self.store.servers.items.is_empty()
                {
                    "Scanning localhost for running databases..."
                } else if self.store.servers.items.is_empty() {
                    "No saved connections yet. Click '+ Add Server' or 'Discover' to get started."
                } else {
                    "No matching servers found."
                };
                ui.label(RichText::new(msg).size(15.0).color(theme.text_muted));
            });
            return;
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            if as_list {
                for srv in filtered_servers {
                    self.render_server_card_or_row(ui, &srv, true);
                    ui.add_space(6.0);
                }
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(12.0, 12.0);
                    for srv in filtered_servers {
                        ui.allocate_ui(egui::vec2(280.0, 146.0), |ui| {
                            self.render_server_card_or_row(ui, &srv, false);
                        });
                    }
                });
            }
        });
    }

    fn render_server_card_or_row(&mut self, ui: &mut egui::Ui, srv: &Server, is_row: bool) {
        let theme = self.current_theme();

        if !self.startup_discovery_done {
            self.startup_discovery_done = true;
            let auto_discover = self
                .store
                .config
                .data
                .as_ref()
                .map(|c| c.auto_discover_databases)
                .unwrap_or(true);
            if auto_discover {
                let auto_preload = self.store.servers.items.is_empty();
                self.spawn_discover_databases(auto_preload);
            }
        }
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

    fn render_discovered_banner(&mut self, ui: &mut egui::Ui, theme: &crate::gui::theme::AppTheme) {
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
