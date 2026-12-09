//! Desktop GUI Schema Diff & Migration Generator modal (Issue #50).

use crate::core::schema_diff::generate_migration_sql;
use crate::gui::icons::{icon_primary_button, IconKind};
use crate::gui::theme::{modal_section, subtle_button};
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

            crate::gui::modal_window::modal_window(ctx, "Schema Diff & Migration Generator")
                .open(&mut open)
                .default_width(600.0)
                .show(ctx, |ui| {
                    modal_section(ui, &theme, IconKind::Diagram, "Compare Schemas", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Source:");
                            db_combo(ui, "diff_src_db", &mut self.schema_tools.diff_source_db, &dbs);
                            ui.label("Target:");
                            db_combo(ui, "diff_tgt_db", &mut self.schema_tools.diff_target_db, &dbs);
                            if icon_primary_button(ui, &theme, IconKind::Play, "Compare").clicked()
                            {
                                run_diff = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    modal_section(ui, &theme, IconKind::List, "Migration SQL", |ui| {
                        if self.schema_tools.diff_sql.is_empty() {
                            ui.label(
                                RichText::new(
                                    "Choose a source and target database, then Compare to generate a migration.",
                                )
                                .small()
                                .color(theme.text_muted),
                            );
                            return;
                        }
                        egui::ScrollArea::vertical()
                            .max_height(220.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut self.schema_tools.diff_sql)
                                        .code_editor()
                                        .desired_width(f32::INFINITY),
                                );
                            });
                        ui.add_space(4.0);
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
                    });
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

/// Database picker used for the source and target of a schema comparison.
fn db_combo(ui: &mut egui::Ui, id: &str, value: &mut String, dbs: &[String]) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(value.as_str())
        .show_ui(ui, |ui| {
            for db in dbs {
                ui.selectable_value(value, db.clone(), db);
            }
        });
}
