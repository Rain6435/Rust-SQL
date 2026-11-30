//! Identity, address, TLS, and credential fields for the Server Configuration modal.

use crate::adapters::CLIENTS;
use crate::core::connection_string::{build_connection_uri, parse_connection_uri};
use crate::gui::icons::IconKind;
use crate::gui::theme::modal_section;
use crate::gui::{RustSqlGuiApp, ServerFormDraft};
use eframe::egui;
use std::collections::HashSet;

impl RustSqlGuiApp {
    pub(crate) fn render_server_modal_fields(
        &mut self,
        ui: &mut egui::Ui,
        disabled: &HashSet<String>,
    ) {
        let theme = self.current_theme();

        modal_section(ui, &theme, IconKind::Server, "Identity", |ui| {
            ui.horizontal(|ui| {
                ui.label("Name:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.server_draft.name)
                        .hint_text("e.g. Production Postgres")
                        .desired_width(210.0),
                );
                ui.label("Engine:");
                let prev_client = self.server_draft.client.clone();
                crate::gui::icons::engine_logo_ui(ui, &self.server_draft.client, 16.0, &theme);
                let selected_name = CLIENTS
                    .iter()
                    .find(|c| c.key == self.server_draft.client)
                    .map(|c| c.name.as_str())
                    .unwrap_or(&self.server_draft.client);
                egui::ComboBox::from_id_salt("server_client_combo")
                    .selected_text(selected_name)
                    .show_ui(ui, |ui| {
                        for c in CLIENTS.iter() {
                            ui.horizontal(|ui| {
                                crate::gui::icons::engine_logo_ui(ui, &c.key, 16.0, &theme);
                                ui.selectable_value(
                                    &mut self.server_draft.client,
                                    c.key.clone(),
                                    &c.name,
                                );
                            });
                        }
                    });
                if self.server_draft.client != prev_client {
                    if let Some(dp) = CLIENTS
                        .iter()
                        .find(|c| c.key == self.server_draft.client)
                        .and_then(|c| c.default_port)
                    {
                        self.server_draft.port = dp.to_string();
                    }
                }
                ui.add_enabled(
                    !disabled.contains("server:ssl"),
                    egui::Checkbox::new(&mut self.server_draft.ssl, "SSL"),
                );
            });
            if self.server_draft.ssl && !disabled.contains("server:ssl") {
                for (label, target) in [
                    ("CA Cert:", &mut self.server_draft.ssl_ca),
                    ("Client Cert:", &mut self.server_draft.ssl_cert),
                    ("Client Key:", &mut self.server_draft.ssl_key),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(label);
                        ui.add(
                            egui::TextEdit::singleline(target)
                                .hint_text("/path/to/file.pem (optional)")
                                .desired_width(300.0),
                        );
                        if ui
                            .add(crate::gui::theme::subtle_button(&theme, "Browse..."))
                            .clicked()
                        {
                            if let Some(p) = crate::gui::file_dialog::pick_native_path(
                                &crate::gui::file_dialog::FileDialogKind::TlsCertificate,
                            ) {
                                *target = p.display().to_string();
                            }
                        }
                    });
                }
            }
        });

        ui.add_space(6.0);

        modal_section(ui, &theme, IconKind::Database, "Server Address", |ui| {
            let no_sock = self.server_draft.socket_path.trim().is_empty();
            ui.horizontal(|ui| {
                ui.label("Host:");
                ui.add_enabled(
                    !disabled.contains("server:host") && no_sock,
                    egui::TextEdit::singleline(&mut self.server_draft.host)
                        .hint_text("localhost")
                        .desired_width(190.0),
                );
                ui.label("Port:");
                ui.add_enabled(
                    !disabled.contains("server:port") && no_sock,
                    egui::TextEdit::singleline(&mut self.server_draft.port).desired_width(68.0),
                );
                ui.label("Domain:");
                ui.add_enabled(
                    !disabled.contains("server:domain"),
                    egui::TextEdit::singleline(&mut self.server_draft.domain).desired_width(110.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Unix Socket:");
                ui.add_enabled(
                    !disabled.contains("server:socketPath")
                        && self.server_draft.host.trim().is_empty(),
                    egui::TextEdit::singleline(&mut self.server_draft.socket_path)
                        .desired_width(340.0),
                );
            });
        });

        ui.add_space(6.0);

        modal_section(ui, &theme, IconKind::Lock, "Credentials & Database", |ui| {
            ui.horizontal(|ui| {
                ui.label("User:");
                ui.add_enabled(
                    !disabled.contains("server:user"),
                    egui::TextEdit::singleline(&mut self.server_draft.user).desired_width(150.0),
                );
                ui.label("Password:");
                ui.add_enabled(
                    !disabled.contains("server:password"),
                    egui::TextEdit::singleline(&mut self.server_draft.password)
                        .password(!self.server_draft.show_plain_password)
                        .desired_width(150.0),
                );
                let eye_label = if self.server_draft.show_plain_password {
                    "Hide"
                } else {
                    "Show"
                };
                if ui
                    .add(crate::gui::theme::subtle_button(&theme, eye_label))
                    .clicked()
                {
                    self.server_draft.show_plain_password = !self.server_draft.show_plain_password;
                    self.server_draft.conn_uri = build_connection_uri(
                        &self.server_draft.to_server(),
                        self.server_draft.show_plain_password,
                    );
                }
            });

            ui.horizontal(|ui| {
                ui.label("Database / Keyspace:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.server_draft.database)
                        .desired_width(150.0),
                );
                ui.label("Schema:");
                ui.add_enabled(
                    !disabled.contains("server:schema"),
                    egui::TextEdit::singleline(&mut self.server_draft.schema).desired_width(120.0),
                );
            });

            ui.horizontal(|ui| {
                ui.label("Statement timeout (s):")
                    .on_hover_text("Empty or 0 = no timeout");
                ui.add(
                    egui::TextEdit::singleline(&mut self.server_draft.statement_timeout_secs)
                        .desired_width(60.0),
                );
                ui.checkbox(
                    &mut self.server_draft.exclude_from_history,
                    "Exclude from query history",
                );
            });

            ui.horizontal(|ui| {
                ui.label("Connection URI:");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.server_draft.conn_uri)
                        .hint_text("postgres://user:pass@host:5432/db?sslmode=verify-full")
                        .desired_width(300.0),
                );
                if resp.changed() {
                    if let Some(parsed) = parse_connection_uri(
                        &self.server_draft.conn_uri,
                        Some(&self.server_draft.to_server()),
                    ) {
                        let show_pw = self.server_draft.show_plain_password;
                        self.server_draft = ServerFormDraft::from_server(Some(&parsed));
                        self.server_draft.show_plain_password = show_pw;
                    }
                }
                if ui
                    .add(crate::gui::theme::subtle_button(
                        &theme,
                        "Import Profile...",
                    ))
                    .on_hover_text(
                        "Import from ~/.pgpass, pg_service.conf, DBeaver, or TablePlus JSON",
                    )
                    .clicked()
                {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("Import Connection Profile")
                        .pick_file()
                    {
                        if let Ok(text) = std::fs::read_to_string(&path) {
                            let fname = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("")
                                .to_lowercase();
                            let imported = if fname.ends_with(".json") {
                                crate::core::profile_import::import_dbeaver_json(&text)
                                    .or_else(|_| {
                                        crate::core::profile_import::import_tableplus_json(&text)
                                    })
                                    .unwrap_or_default()
                            } else if fname.contains("pg_service") || text.contains('[') {
                                crate::core::profile_import::import_pg_service_conf(&text)
                            } else {
                                crate::core::profile_import::import_pgpass(&text)
                            };
                            if let Some(first) = imported.first() {
                                self.server_draft = ServerFormDraft::from_server(Some(first));
                                self.store.status = format!(
                                    "Imported {} profile(s) from {}",
                                    imported.len(),
                                    path.display()
                                );
                            }
                        }
                    }
                }
            });
        });

        self.render_server_ssh_and_filters(ui, disabled);
    }
}
