//! Visual Table Designer and Schema Diff modals (respecting Read-Only mode) (Issue #50).

use crate::core::schema_designer::{
    generate_alter_table_sql, generate_create_table_sql, DesignerColumn, DesignerIndex, TableDesign,
};
use crate::core::schema_diff::SchemaSnapshot;
use crate::gui::icons::{icon_primary_button, IconKind};
use crate::gui::theme::{modal_section, subtle_button};
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, RichText};

/// UI state for the Visual Table Designer and Schema Diff modals.
#[derive(Debug, Clone, Default)]
pub struct SchemaToolsUiState {
    /// Whether the Visual Table Designer modal is open.
    pub show_table_designer: bool,
    /// Whether the Schema Diff modal is open.
    pub show_schema_diff: bool,
    /// Active table design draft.
    pub design: TableDesign,
    /// Optional original table design (when editing an existing table to emit `ALTER TABLE`).
    pub original_design: Option<TableDesign>,
    /// Source database name for Schema Diff.
    pub diff_source_db: String,
    /// Target database name for Schema Diff.
    pub diff_target_db: String,
    /// Generated migration SQL preview.
    pub diff_sql: String,
}

impl RustSqlGuiApp {
    pub(crate) fn snapshot_for_db(&self, db: &str) -> SchemaSnapshot {
        let dialect = self
            .store
            .connections
            .server
            .as_ref()
            .map(|s| s.client.clone())
            .unwrap_or_else(|| "postgresql".to_string());
        let tables_meta = self
            .store
            .tables
            .items_by_database
            .get(db)
            .cloned()
            .unwrap_or_default();
        let cols_map = self
            .store
            .columns
            .columns_by_table
            .get(db)
            .cloned()
            .unwrap_or_default();
        let tables = tables_meta
            .into_iter()
            .map(|t| {
                let columns = cols_map
                    .get(&t.name)
                    .map(|cs| {
                        cs.iter()
                            .map(|c| DesignerColumn {
                                name: c.name.clone(),
                                data_type: c.data_type.clone(),
                                nullable: true,
                                ..Default::default()
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                TableDesign {
                    schema: t.schema,
                    table: t.name,
                    dialect: dialect.clone(),
                    columns,
                    indexes: Vec::new(),
                }
            })
            .collect();
        SchemaSnapshot { dialect, tables }
    }

    /// Renders the Visual Table Designer and Schema Diff modals.
    pub(crate) fn render_schema_tools_modals(&mut self, ctx: &egui::Context) {
        let theme = self.current_theme();
        let read_only = self.store.read_only_mode;

        if self.schema_tools.show_table_designer {
            let mut open = self.schema_tools.show_table_designer;
            let mut execute_sql: Option<String> = None;
            let mut copy_sql: Option<String> = None;

            self.schema_tools.design.dialect = self
                .store
                .connections
                .server
                .as_ref()
                .map(|s| s.client.clone())
                .unwrap_or_else(|| "postgresql".to_string());

            crate::gui::modal_window::modal_window(ctx, "Visual Table Designer")
                .open(&mut open)
                .default_width(680.0)
                .show(ctx, |ui| {
                    modal_section(ui, &theme, IconKind::Table, "Table", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Name:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.schema_tools.design.table)
                                    .hint_text("new_table")
                                    .desired_width(180.0),
                            );
                            if ui.add(subtle_button(&theme, "+ Column")).clicked() {
                                self.schema_tools.design.columns.push(DesignerColumn {
                                    name: format!(
                                        "col_{}",
                                        self.schema_tools.design.columns.len() + 1
                                    ),
                                    data_type: "TEXT".into(),
                                    nullable: true,
                                    ..Default::default()
                                });
                            }
                            if ui.add(subtle_button(&theme, "+ Index")).clicked() {
                                self.schema_tools.design.indexes.push(DesignerIndex {
                                    name: format!(
                                        "idx_{}",
                                        self.schema_tools.design.indexes.len() + 1
                                    ),
                                    columns: vec!["id".into()],
                                    unique: false,
                                });
                            }
                        });
                    });
                    ui.add_space(6.0);

                    let mut remove_idx: Option<usize> = None;
                    let mut move_up: Option<usize> = None;
                    modal_section(ui, &theme, IconKind::List, "Columns", |ui| {
                        if self.schema_tools.design.columns.is_empty() {
                            ui.label(
                                RichText::new("No columns yet. Use + Column to add one.")
                                    .small()
                                    .color(theme.text_muted),
                            );
                        }
                        egui::ScrollArea::vertical()
                            .id_salt("designer_columns")
                            .max_height(180.0)
                            .show(ui, |ui| {
                                for (i, col) in
                                    self.schema_tools.design.columns.iter_mut().enumerate()
                                {
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut col.name)
                                                .hint_text("column")
                                                .desired_width(120.0),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut col.data_type)
                                                .hint_text("TYPE")
                                                .desired_width(110.0),
                                        );
                                        ui.checkbox(&mut col.primary_key, "PK");
                                        ui.checkbox(&mut col.nullable, "NULL");
                                        ui.checkbox(&mut col.unique, "UNIQ");
                                        let mut def_str =
                                            col.default_expr.clone().unwrap_or_default();
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut def_str)
                                                    .hint_text("DEFAULT")
                                                    .desired_width(90.0),
                                            )
                                            .changed()
                                        {
                                            col.default_expr =
                                                (!def_str.trim().is_empty()).then_some(def_str);
                                        }
                                        if i > 0 && ui.small_button("↑").clicked() {
                                            move_up = Some(i);
                                        }
                                        if ui.small_button("×").clicked() {
                                            remove_idx = Some(i);
                                        }
                                    });
                                }
                            });
                    });
                    if let Some(i) = move_up {
                        self.schema_tools.design.columns.swap(i - 1, i);
                    }
                    if let Some(i) = remove_idx {
                        self.schema_tools.design.columns.remove(i);
                    }

                    ui.add_space(6.0);
                    modal_section(ui, &theme, IconKind::Table, "Live SQL Preview", |ui| {
                        let preview = match &self.schema_tools.original_design {
                            Some(orig) => generate_alter_table_sql(orig, &self.schema_tools.design),
                            None => generate_create_table_sql(&self.schema_tools.design),
                        };
                        match &preview {
                            Ok(sql) => {
                                let mut buf = sql.clone();
                                egui::ScrollArea::vertical()
                                    .id_salt("designer_preview")
                                    .max_height(140.0)
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::TextEdit::multiline(&mut buf)
                                                .code_editor()
                                                .desired_width(f32::INFINITY),
                                        );
                                    });
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(subtle_button(&theme, "Insert into Editor"))
                                        .clicked()
                                    {
                                        copy_sql = Some(sql.clone());
                                    }
                                    ui.add_enabled_ui(!read_only, |ui| {
                                        if icon_primary_button(
                                            ui,
                                            &theme,
                                            IconKind::Play,
                                            "Execute DDL",
                                        )
                                        .clicked()
                                        {
                                            execute_sql = Some(sql.clone());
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
                            Err(e) => {
                                ui.label(RichText::new(e).small().color(theme.text_muted));
                            }
                        }
                    });
                });

            self.schema_tools.show_table_designer = open;
            if let Some(sql) = copy_sql {
                if let Some(q) = self.store.current_query_mut() {
                    q.query = sql;
                }
            }
            if let Some(sql) = execute_sql {
                self.schema_tools.show_table_designer = false;
                self.spawn_execute_query(&sql, false);
            }
        }

        self.render_schema_diff_modal(ctx);
    }
}
