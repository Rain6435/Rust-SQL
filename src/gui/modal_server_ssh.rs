//! SSH Tunnel and Object Filter sections for the Server Configuration modal.

use crate::gui::icons::IconKind;
use crate::gui::theme::modal_section;
use crate::gui::RustSqlGuiApp;
use eframe::egui;
use std::collections::HashSet;

impl RustSqlGuiApp {
    pub(crate) fn render_server_ssh_and_filters(
        &mut self,
        ui: &mut egui::Ui,
        disabled: &HashSet<String>,
    ) {
        let theme = self.current_theme();
        if !disabled.contains("server:ssh") {
            ui.add_space(6.0);
            modal_section(ui, &theme, IconKind::Lock, "SSH Tunnel", |ui| {
                ui.checkbox(&mut self.server_draft.ssh_enabled, "Enable SSH Tunnel");
                if self.server_draft.ssh_enabled {
                    ui.horizontal(|ui| {
                        ui.label("SSH Host:");
                        ui.text_edit_singleline(&mut self.server_draft.ssh_host);
                        ui.label("Port:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.server_draft.ssh_port)
                                .desired_width(60.0),
                        );
                        ui.checkbox(&mut self.server_draft.ssh_use_agent, "Use ssh-agent");
                    });
                    ui.horizontal(|ui| {
                        ui.label("SSH User:");
                        ui.text_edit_singleline(&mut self.server_draft.ssh_user);
                        ui.label("Password:");
                        ui.add_enabled(
                            !self.server_draft.ssh_use_agent
                                && self.server_draft.ssh_private_key.trim().is_empty(),
                            egui::TextEdit::singleline(&mut self.server_draft.ssh_password)
                                .password(true),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Private Key:");
                        let key_enabled = !self.server_draft.ssh_use_agent
                            && self.server_draft.ssh_password.trim().is_empty();
                        ui.add_enabled(
                            key_enabled,
                            egui::TextEdit::singleline(&mut self.server_draft.ssh_private_key),
                        );
                        if ui
                            .add_enabled(
                                key_enabled,
                                crate::gui::theme::subtle_button(&theme, "Browse..."),
                            )
                            .clicked()
                        {
                            if let Some(p) = crate::gui::file_dialog::pick_native_path(
                                &crate::gui::file_dialog::FileDialogKind::SshPrivateKey,
                            ) {
                                self.server_draft.ssh_private_key = p.display().to_string();
                            }
                        }
                        ui.checkbox(
                            &mut self.server_draft.ssh_private_key_with_passphrase,
                            "Passphrase",
                        );
                    });
                }
            });
        }

        ui.add_space(6.0);
        modal_section(ui, &theme, IconKind::Search, "Object Filters", |ui| {
            ui.checkbox(&mut self.server_draft.filter_enabled, "Enable Filters");
            if self.server_draft.filter_enabled {
                for (l1, f1, l2, f2) in [
                    (
                        "Database Only:",
                        &mut self.server_draft.filter_db_only,
                        "Database Ignore:",
                        &mut self.server_draft.filter_db_ignore,
                    ),
                    (
                        "Schema Only:",
                        &mut self.server_draft.filter_schema_only,
                        "Schema Ignore:",
                        &mut self.server_draft.filter_schema_ignore,
                    ),
                ] {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(l1);
                            ui.text_edit_multiline(f1);
                        });
                        ui.vertical(|ui| {
                            ui.label(l2);
                            ui.text_edit_multiline(f2);
                        });
                    });
                }
            }
        });
    }
}
