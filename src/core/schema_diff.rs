//! Schema Diff engine comparing two [`SchemaSnapshot`]s and generating idempotent
//! migration SQL scripts (Issue #50).

use crate::adapters::registry::wrap_identifier_for_adapter as quote_ident;
use crate::core::schema_designer::{generate_create_table_sql, qualified_table, TableDesign};

/// Snapshot of tables/columns for one database or schema.
#[derive(Debug, Clone, Default)]
pub struct SchemaSnapshot {
    /// SQL dialect key.
    pub dialect: String,
    /// Tables in this schema.
    pub tables: Vec<TableDesign>,
}

/// Structural difference between a source (desired) and target (current) schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaDiffItem {
    /// Table exists in source but not in target.
    CreateTable(String),
    /// Table exists in target but not in source.
    DropTable(String),
    /// Column exists in source table but not in target table.
    AddColumn {
        /// Table name.
        table: String,
        /// Column name.
        column: String,
        /// Column data type.
        data_type: String,
    },
    /// Column exists in target table but not in source table.
    DropColumn {
        /// Table name.
        table: String,
        /// Column name.
        column: String,
    },
    /// Column type differs between source and target.
    AlterColumnType {
        /// Table name.
        table: String,
        /// Column name.
        column: String,
        /// Existing type in target.
        from_type: String,
        /// Desired type from source.
        to_type: String,
    },
}

/// Computes structural differences needed to migrate `target` to match `source`.
pub fn diff_schemas(source: &SchemaSnapshot, target: &SchemaSnapshot) -> Vec<SchemaDiffItem> {
    let mut items = Vec::new();
    for src_t in &source.tables {
        match target.tables.iter().find(|t| t.table == src_t.table) {
            None => items.push(SchemaDiffItem::CreateTable(src_t.table.clone())),
            Some(tgt_t) => {
                for sc in &src_t.columns {
                    match tgt_t.columns.iter().find(|c| c.name == sc.name) {
                        None => items.push(SchemaDiffItem::AddColumn {
                            table: src_t.table.clone(),
                            column: sc.name.clone(),
                            data_type: sc.data_type.clone(),
                        }),
                        Some(tc) if tc.data_type.to_lowercase() != sc.data_type.to_lowercase() => {
                            items.push(SchemaDiffItem::AlterColumnType {
                                table: src_t.table.clone(),
                                column: sc.name.clone(),
                                from_type: tc.data_type.clone(),
                                to_type: sc.data_type.clone(),
                            });
                        }
                        _ => {}
                    }
                }
                for tc in &tgt_t.columns {
                    if !src_t.columns.iter().any(|c| c.name == tc.name) {
                        items.push(SchemaDiffItem::DropColumn {
                            table: src_t.table.clone(),
                            column: tc.name.clone(),
                        });
                    }
                }
            }
        }
    }
    for tgt_t in &target.tables {
        if !source.tables.iter().any(|t| t.table == tgt_t.table) {
            items.push(SchemaDiffItem::DropTable(tgt_t.table.clone()));
        }
    }
    items
}

/// Generates an idempotent SQL migration script to align `target` with `source`.
pub fn generate_migration_sql(source: &SchemaSnapshot, target: &SchemaSnapshot) -> String {
    let d = if source.dialect.is_empty() {
        "postgresql"
    } else {
        source.dialect.as_str()
    };
    let diffs = diff_schemas(source, target);
    if diffs.is_empty() {
        return "-- Schemas are identical; no migration needed.\n".to_string();
    }
    let mut lines = vec!["-- Generated idempotent schema migration".to_string()];
    for item in diffs {
        match item {
            SchemaDiffItem::CreateTable(name) => {
                if let Some(tbl) = source.tables.iter().find(|t| t.table == name) {
                    if let Ok(sql) = generate_create_table_sql(tbl) {
                        lines.push(sql);
                    }
                }
            }
            SchemaDiffItem::AddColumn {
                table,
                column,
                data_type,
            } => {
                let qtable = qualified_table(d, None, &table);
                let if_ne = if d == "postgresql" {
                    "IF NOT EXISTS "
                } else {
                    ""
                };
                lines.push(format!(
                    "ALTER TABLE {qtable} ADD COLUMN {if_ne}{} {data_type};",
                    quote_ident(d, &column)
                ));
            }
            SchemaDiffItem::AlterColumnType {
                table,
                column,
                from_type,
                to_type,
            } => {
                let qtable = qualified_table(d, None, &table);
                lines.push(format!(
                    "-- Column {table}.{column}: {from_type} -> {to_type}\n\
                     ALTER TABLE {qtable} ALTER COLUMN {} TYPE {to_type};",
                    quote_ident(d, &column)
                ));
            }
            SchemaDiffItem::DropColumn { table, column } => {
                let qtable = qualified_table(d, None, &table);
                lines.push(format!(
                    "-- Destructive change (review before uncommenting):\n\
                     -- ALTER TABLE {qtable} DROP COLUMN IF EXISTS {};",
                    quote_ident(d, &column)
                ));
            }
            SchemaDiffItem::DropTable(table) => {
                let qtable = qualified_table(d, None, &table);
                lines.push(format!(
                    "-- Destructive change (review before uncommenting):\n\
                     -- DROP TABLE IF EXISTS {qtable};"
                ));
            }
        }
    }
    lines.join("\n\n")
}
