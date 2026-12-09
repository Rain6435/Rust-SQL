//! Schema-grouped sidebar tree rendering with system-schema filtering, extended catalog
//! nodes (Materialized Views, Sequences, Enums/Types, Partitions, Extensions, Roles),
//! and per-schema refresh (Issue #51).

use crate::core::catalog::group_objects_by_schema;
use crate::gui::icons::{icon_ghost_button, paint_icon_ui, IconKind};
use crate::gui::tree_row::{chevron_button, tree_label};
use crate::gui::RustSqlGuiApp;
use crate::state::{DbObjectType, ScriptActionType};
use eframe::egui::{self, RichText};

impl RustSqlGuiApp {
    /// Renders a database's objects grouped under expandable Schema nodes, plus database-level
    /// Extensions and Roles.
    pub(crate) fn render_database_by_schema(
        &mut self,
        ui: &mut egui::Ui,
        db_name: &str,
        filter_val: &str,
        disabled_features: &[String],
    ) {
        let theme = self.current_theme();
        let tables = self
            .store
            .tables
            .items_by_database
            .get(db_name)
            .cloned()
            .unwrap_or_default();
        let views = self
            .store
            .views
            .views_by_database
            .get(db_name)
            .cloned()
            .unwrap_or_default();
        let mut routines: Vec<crate::common::types::ListRoutineResult> = self
            .store
            .routines
            .functions_by_database
            .get(db_name)
            .map(|v| {
                v.iter()
                    .map(|r| crate::common::types::ListRoutineResult {
                        schema: r.schema.clone(),
                        routine_name: r.name.clone(),
                        routine_type: "FUNCTION".to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(procs) = self.store.routines.procedures_by_database.get(db_name) {
            for r in procs {
                routines.push(crate::common::types::ListRoutineResult {
                    schema: r.schema.clone(),
                    routine_name: r.name.clone(),
                    routine_type: "PROCEDURE".to_string(),
                });
            }
        }
        let catalog = self.catalog_by_db.get(db_name).cloned().unwrap_or_default();

        let (schemas, extensions, roles) = group_objects_by_schema(
            &tables,
            &views,
            &routines,
            &catalog,
            self.hide_system_schemas,
        );

        for (schema_name, group) in schemas {
            let schema_id = format!("schema_{db_name}_{schema_name}");
            let total_objs = group.tables.len()
                + group.views.len()
                + group.routines.len()
                + group.materialized_views.len()
                + group.sequences.len()
                + group.enum_types.len()
                + group.partitions.len();
            egui::CollapsingHeader::new(
                RichText::new(format!("{schema_name} ({total_objs})")).strong(),
            )
            .id_salt(&schema_id)
            .default_open(schema_name == "public" || schema_name == "main")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if icon_ghost_button(ui, &theme, IconKind::Refresh, "Refresh Schema")
                        .on_hover_text(format!("Refresh objects in schema {schema_name}"))
                        .clicked()
                    {
                        self.store.refresh_database(db_name);
                        self.spawn_fetch_database_objects(db_name);
                    }
                });

                if !group.tables.is_empty() {
                    ui.collapsing(format!("Tables ({})", group.tables.len()), |ui| {
                        for tbl in &group.tables {
                            if !filter_val.is_empty()
                                && !tbl.name.to_lowercase().contains(filter_val)
                            {
                                continue;
                            }
                            let key = (db_name.to_string(), tbl.name.clone());
                            let expanded = self.expanded_tables.contains(&key);
                            ui.horizontal(|ui| {
                                if chevron_button(ui, &theme, expanded).clicked() {
                                    if expanded {
                                        self.expanded_tables.remove(&key);
                                    } else {
                                        self.expanded_tables.insert(key.clone());
                                        self.spawn_fetch_table_details(
                                            db_name,
                                            &tbl.name,
                                            tbl.schema.as_deref(),
                                        );
                                    }
                                }
                                paint_icon_ui(ui, IconKind::Table, 13.0, theme.text_muted);
                                let resp = tree_label(ui, &theme, &tbl.name, false);
                                if resp.clicked() {
                                    self.spawn_default_select(
                                        db_name,
                                        &tbl.name,
                                        tbl.schema.as_deref(),
                                    );
                                }
                                resp.context_menu(|ui| {
                                    if !disabled_features.iter().any(|f| f == "scriptCreateTable")
                                        && ui.button("Create Statement").clicked()
                                    {
                                        self.spawn_sql_script(
                                            db_name,
                                            &tbl.name,
                                            ScriptActionType::Create,
                                            DbObjectType::Table,
                                            tbl.schema.as_deref(),
                                        );
                                        ui.close();
                                    }
                                    if ui.button("Select Statement").clicked() {
                                        self.spawn_sql_script(
                                            db_name,
                                            &tbl.name,
                                            ScriptActionType::Select,
                                            DbObjectType::Table,
                                            tbl.schema.as_deref(),
                                        );
                                        ui.close();
                                    }
                                });
                            });
                            if expanded {
                                self.render_table_children(ui, db_name, &tbl.name);
                            }
                        }
                    });
                }

                if !group.views.is_empty() {
                    ui.collapsing(format!("Views ({})", group.views.len()), |ui| {
                        for v in &group.views {
                            if !filter_val.is_empty() && !v.name.to_lowercase().contains(filter_val)
                            {
                                continue;
                            }
                            if ui.link(&v.name).clicked() {
                                self.spawn_default_select(db_name, &v.name, v.schema.as_deref());
                            }
                        }
                    });
                }

                if !group.materialized_views.is_empty() {
                    ui.collapsing(
                        format!("Materialized Views ({})", group.materialized_views.len()),
                        |ui| {
                            for mv in &group.materialized_views {
                                if ui.link(&mv.name).clicked() {
                                    self.spawn_default_select(
                                        db_name,
                                        &mv.name,
                                        mv.schema.as_deref(),
                                    );
                                }
                            }
                        },
                    );
                }

                if !group.sequences.is_empty() {
                    ui.collapsing(format!("Sequences ({})", group.sequences.len()), |ui| {
                        for seq in &group.sequences {
                            ui.label(RichText::new(&seq.name).small().color(theme.text_primary));
                        }
                    });
                }

                if !group.enum_types.is_empty() {
                    ui.collapsing(
                        format!("Enums & Types ({})", group.enum_types.len()),
                        |ui| {
                            for ty in &group.enum_types {
                                ui.label(RichText::new(&ty.name).small().color(theme.text_primary));
                            }
                        },
                    );
                }

                if !group.partitions.is_empty() {
                    ui.collapsing(format!("Partitions ({})", group.partitions.len()), |ui| {
                        for part in &group.partitions {
                            let label = match &part.detail {
                                Some(parent) => format!("{} (of {parent})", part.name),
                                None => part.name.clone(),
                            };
                            ui.label(RichText::new(label).small().color(theme.text_muted));
                        }
                    });
                }

                if !group.routines.is_empty() {
                    ui.collapsing(format!("Routines ({})", group.routines.len()), |ui| {
                        for r in &group.routines {
                            if !filter_val.is_empty()
                                && !r.routine_name.to_lowercase().contains(filter_val)
                            {
                                continue;
                            }
                            ui.label(
                                RichText::new(format!("{} ({})", r.routine_name, r.routine_type))
                                    .small()
                                    .color(theme.text_primary),
                            );
                        }
                    });
                }
            });
        }

        if !extensions.is_empty() {
            ui.collapsing(format!("Extensions ({})", extensions.len()), |ui| {
                for ext in &extensions {
                    let ver = ext.detail.as_deref().unwrap_or("");
                    ui.label(
                        RichText::new(format!("{} {ver}", ext.name))
                            .small()
                            .color(theme.text_muted),
                    );
                }
            });
        }

        if !roles.is_empty() {
            ui.collapsing(format!("Roles ({})", roles.len()), |ui| {
                for role in &roles {
                    let attr = role.detail.as_deref().unwrap_or("");
                    ui.label(
                        RichText::new(format!("{} ({attr})", role.name))
                            .small()
                            .color(theme.text_muted),
                    );
                }
            });
        }
    }
}
