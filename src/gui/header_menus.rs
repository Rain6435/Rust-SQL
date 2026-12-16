//! Application menu bar (File, Query, Edit, View, Find, Tools, Help).

use crate::gui::RustSqlGuiApp;
use eframe::egui;

impl RustSqlGuiApp {
    /// Renders the menu bar inline in the header row.
    pub(crate) fn render_header_menus(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New Tab (Ctrl+T)").clicked() {
                    if let Some(db) = self.store.current_database() {
                        self.store.new_query(&db);
                    }
                    ui.close();
                }
                if ui.button("Close Tab (Ctrl+W)").clicked() {
                    if let Some(id) = self.store.queries.current_query_id {
                        self.store.remove_query(id);
                    }
                    ui.close();
                }
                ui.separator();
                if ui.button("Save Query (Ctrl+S)").clicked() {
                    self.show_save_query_modal = true;
                    ui.close();
                }
                if ui.button("Open Query (Ctrl+O)").clicked() {
                    self.show_open_query_modal = true;
                    ui.close();
                }
                ui.separator();
                if ui.button("Quit (Ctrl+Q)").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Query", |ui| {
                if ui
                    .button("Execute Selection / Script (Ctrl+Enter / Ctrl+R)")
                    .clicked()
                {
                    self.trigger_execute_current_query();
                    ui.close();
                }
                if ui
                    .button("Execute Statement at Cursor (Shift+Ctrl+Enter)")
                    .clicked()
                {
                    self.trigger_execute_statement_at_cursor();
                    ui.close();
                }
                if ui.button("Execute Full Script").clicked() {
                    self.trigger_execute_full_script();
                    ui.close();
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui.button("Beautify Query (Ctrl+I)").clicked() {
                    self.format_current_query();
                    ui.close();
                }
            });
            ui.menu_button("View", |ui| {
                for (label, delta) in [
                    ("Zoom In (Ctrl+=)", Some(0.2)),
                    ("Zoom Out (Ctrl+-)", Some(-0.2)),
                    ("Reset Zoom (Ctrl+0)", None),
                ] {
                    if ui.button(label).clicked() {
                        self.settings_draft.zoom_factor = match delta {
                            Some(d) => (self.settings_draft.zoom_factor + d).clamp(0.4, 3.0),
                            None => 1.0,
                        };
                        let base = self.settings_draft.to_base_config();
                        let _ = self.store.save_config(&base);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Find", |ui| {
                if ui.button("Search databases (Shift+Ctrl+9)").clicked() {
                    self.sidebar_collapsed = false;
                    ui.close();
                }
            });
            ui.menu_button("Tools", |ui| {
                if ui.button("Server Activity & Diagnostics").clicked() {
                    self.dba.show_activity = true;
                    self.spawn_refresh_activity();
                    ui.close();
                }
                if ui.button("Dump & Restore Database").clicked() {
                    self.dba.show_dump_restore = true;
                    ui.close();
                }
                ui.separator();
                if ui.button("Visual Table Designer").clicked() {
                    self.schema_tools.show_table_designer = true;
                    ui.close();
                }
                if ui.button("Schema Diff & Migration").clicked() {
                    self.schema_tools.show_schema_diff = true;
                    ui.close();
                }
                ui.separator();
                if ui.button("AI SQL Assistant (Optional)").clicked() {
                    self.ai_panel.open = true;
                    ui.close();
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("Check for Updates").clicked() {
                    self.spawn_check_updates();
                    ui.close();
                }
                if ui.button("Keyboard Shortcuts").clicked() {
                    self.show_shortcuts_modal = true;
                    ui.close();
                }
                ui.hyperlink_to(
                    "Report Issue",
                    "https://github.com/Rain6435/Rust-SQL/issues",
                );
                ui.hyperlink_to("About Rust-SQL", "https://github.com/Rain6435/Rust-SQL");
            });
        });
    }
}
