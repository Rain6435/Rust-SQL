//! Desktop GUI Schema Diff & Migration Generator modal (Issue #50).

use crate::core::schema_diff::generate_migration_sql;
use crate::gui::icons::{icon_primary_button, IconKind};
use crate::gui::theme::subtle_button;
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, RichText};

impl RustSqlGuiApp {
    pub(crate) fn render_schema_diff_modal(&mut self, ctx: &egui::Context) {
        let theme = self.current_theme();
        let read_only = self.store.read_only_mode;
        if self.schema_tools.show_schema_diff {
            let mut open = self.schema_tools.show_schema_diff;
            let mut run_diff = false;
            let mut exec_migration: Option<String> = None;
            let mut copy_migration = false;
            let dbs: Vec<String> = self
                .store
                .databases
                .items
                .iter()
                .map(|d| d.name.clone())
                .collect();

            egui::Window::new("Schema Diff & Migration Generator")
                .open(&mut open)
                .default_width(600.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Source DB:");
                        egui::ComboBox::from_id_salt("diff_src_db")
                            .selected_text(&self.schema_tools.diff_source_db)
                            .show_ui(ui, |ui| {
                                for db in &dbs {
                                    ui.selectable_value(
                                        &mut self.schema_tools.diff_source_db,
                                        db.clone(),
                                        db,
                                    );
                                }
                            });
                        ui.label("Target DB:");
                        egui::ComboBox::from_id_salt("diff_tgt_db")
                            .selected_text(&self.schema_tools.diff_target_db)
                            .show_ui(ui, |ui| {
                                for db in &dbs {
                                    ui.selectable_value(
                                        &mut self.schema_tools.diff_target_db,
                                        db.clone(),
                                        db,
                                    );
                                }
                            });
                        if ui.add(subtle_button(&theme, "Compare")).clicked() {
                            run_diff = true;
                        }
                    });
                    if !self.schema_tools.diff_sql.is_empty() {
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .max_height(220.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut self.schema_tools.diff_sql)
                                        .code_editor()
                                        .desired_width(f32::INFINITY),
                                );
                            });
                        ui.horizontal(|ui| {
                            if ui
                                .add(subtle_button(&theme, "Insert into Editor"))
                                .clicked()
                            {
                                copy_migration = true;
                            }
                            ui.add_enabled_ui(!read_only, |ui| {
                                if icon_primary_button(
                                    ui,
                                    &theme,
                                    IconKind::Play,
                                    "Execute Migration",
                                )
                                .clicked()
                                {
                                    exec_migration = Some(self.schema_tools.diff_sql.clone());
                                }
                            });
                            if read_only {
                                ui.label(
                                    RichText::new("Disabled in Read-Only mode")
                                        .small()
                                        .color(theme.semantic_warn),
                                );
                            }
                        });
                    }
                });

            self.schema_tools.show_schema_diff = open;
            if run_diff {
                let src = self.snapshot_for_db(&self.schema_tools.diff_source_db);
                let tgt = self.snapshot_for_db(&self.schema_tools.diff_target_db);
                self.schema_tools.diff_sql = generate_migration_sql(&src, &tgt);
            }
            if copy_migration {
                if let Some(q) = self.store.current_query_mut() {
                    q.query = self.schema_tools.diff_sql.clone();
                }
            }
            if let Some(sql) = exec_migration {
                self.schema_tools.show_schema_diff = false;
                self.spawn_execute_query(&sql, false);
            }
        }
    }
}
