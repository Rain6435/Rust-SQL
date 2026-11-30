//! Visual Table Designer SQL generator (`CREATE TABLE` and `ALTER TABLE` with columns,
//! types, defaults, nullability, primary keys, foreign keys, and indexes) (Issue #50).

use crate::adapters::registry::wrap_identifier_for_adapter as quote_ident;

/// Column definition inside the visual Table Designer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DesignerColumn {
    /// Column name.
    pub name: String,
    /// SQL type (e.g. `BIGINT`, `TEXT`, `VARCHAR(255)`, `TIMESTAMPTZ`).
    pub data_type: String,
    /// Whether `NULL` is allowed.
    pub nullable: bool,
    /// Part of the table's `PRIMARY KEY`.
    pub primary_key: bool,
    /// Has a `UNIQUE` constraint.
    pub unique: bool,
    /// Optional default expression (`now()`, `0`, `'active'`).
    pub default_expr: Option<String>,
    /// Optional foreign key reference `(ref_table, ref_column)`.
    pub fk_target: Option<(String, String)>,
}

/// Secondary index definition inside the visual Table Designer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DesignerIndex {
    /// Index name.
    pub name: String,
    /// Indexed column names.
    pub columns: Vec<String>,
    /// Whether the index is `UNIQUE`.
    pub unique: bool,
}

/// Complete table design specification.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableDesign {
    /// Optional schema name.
    pub schema: Option<String>,
    /// Table name.
    pub table: String,
    /// SQL dialect key (`postgresql`, `sqlite`, `mysql`, etc.).
    pub dialect: String,
    /// Ordered columns.
    pub columns: Vec<DesignerColumn>,
    /// Secondary indexes.
    pub indexes: Vec<DesignerIndex>,
}

pub(crate) fn qualified_table(dialect: &str, schema: Option<&str>, table: &str) -> String {
    match schema.map(str::trim).filter(|s| !s.is_empty()) {
        Some(sc) => format!(
            "{}.{}",
            quote_ident(dialect, sc),
            quote_ident(dialect, table)
        ),
        None => quote_ident(dialect, table),
    }
}

/// Generates a `CREATE TABLE` script (plus `CREATE INDEX` statements) from `design`.
pub fn generate_create_table_sql(design: &TableDesign) -> Result<String, String> {
    if design.table.trim().is_empty() {
        return Err("Table name is required".to_string());
    }
    if design.columns.is_empty() {
        return Err("At least one column is required".to_string());
    }
    let d = if design.dialect.is_empty() {
        "postgresql"
    } else {
        design.dialect.as_str()
    };
    let qtable = qualified_table(d, design.schema.as_deref(), &design.table);

    let mut defs: Vec<String> = Vec::new();
    let mut pk_cols: Vec<String> = Vec::new();
    let mut fks: Vec<String> = Vec::new();

    for col in &design.columns {
        if col.name.trim().is_empty() {
            continue;
        }
        let qcol = quote_ident(d, col.name.trim());
        let ty = if col.data_type.trim().is_empty() {
            "TEXT"
        } else {
            col.data_type.trim()
        };
        let mut line = format!("  {qcol} {ty}");
        if !col.nullable || col.primary_key {
            line.push_str(" NOT NULL");
        }
        if col.unique && !col.primary_key {
            line.push_str(" UNIQUE");
        }
        if let Some(ref def) = col.default_expr {
            if !def.trim().is_empty() {
                line.push_str(&format!(" DEFAULT {}", def.trim()));
            }
        }
        defs.push(line);
        if col.primary_key {
            pk_cols.push(qcol.clone());
        }
        if let Some((ref rt, ref rc)) = col.fk_target {
            if !rt.trim().is_empty() && !rc.trim().is_empty() {
                fks.push(format!(
                    "  FOREIGN KEY ({qcol}) REFERENCES {} ({})",
                    quote_ident(d, rt.trim()),
                    quote_ident(d, rc.trim())
                ));
            }
        }
    }

    if !pk_cols.is_empty() {
        defs.push(format!("  PRIMARY KEY ({})", pk_cols.join(", ")));
    }
    defs.extend(fks);

    let mut out = format!(
        "CREATE TABLE IF NOT EXISTS {qtable} (\n{}\n);",
        defs.join(",\n")
    );

    for idx in &design.indexes {
        if idx.name.trim().is_empty() || idx.columns.is_empty() {
            continue;
        }
        let uniq = if idx.unique { "UNIQUE " } else { "" };
        let cols: Vec<String> = idx
            .columns
            .iter()
            .filter(|c| !c.trim().is_empty())
            .map(|c| quote_ident(d, c.trim()))
            .collect();
        if !cols.is_empty() {
            out.push_str(&format!(
                "\n\nCREATE {uniq}INDEX IF NOT EXISTS {} ON {qtable} ({});",
                quote_ident(d, idx.name.trim()),
                cols.join(", ")
            ));
        }
    }
    Ok(out)
}

/// Generates `ALTER TABLE` statements transforming `before` into `after`.
pub fn generate_alter_table_sql(
    before: &TableDesign,
    after: &TableDesign,
) -> Result<String, String> {
    if after.table.trim().is_empty() {
        return Err("Table name is required".to_string());
    }
    let d = if after.dialect.is_empty() {
        "postgresql"
    } else {
        after.dialect.as_str()
    };
    let qtable = qualified_table(d, after.schema.as_deref(), &after.table);
    let mut stmts: Vec<String> = Vec::new();

    for col in &after.columns {
        if col.name.trim().is_empty() {
            continue;
        }
        match before.columns.iter().find(|c| c.name == col.name) {
            None => {
                let mut stmt = format!(
                    "ALTER TABLE {qtable} ADD COLUMN {} {}",
                    quote_ident(d, &col.name),
                    col.data_type.trim()
                );
                if !col.nullable {
                    stmt.push_str(" NOT NULL");
                }
                if let Some(ref def) = col.default_expr {
                    if !def.trim().is_empty() {
                        stmt.push_str(&format!(" DEFAULT {}", def.trim()));
                    }
                }
                stmt.push(';');
                stmts.push(stmt);
            }
            Some(prev) => {
                if prev.data_type.trim() != col.data_type.trim() {
                    stmts.push(format!(
                        "ALTER TABLE {qtable} ALTER COLUMN {} TYPE {};",
                        quote_ident(d, &col.name),
                        col.data_type.trim()
                    ));
                }
                if prev.nullable != col.nullable {
                    let action = if col.nullable {
                        "DROP NOT NULL"
                    } else {
                        "SET NOT NULL"
                    };
                    stmts.push(format!(
                        "ALTER TABLE {qtable} ALTER COLUMN {} {action};",
                        quote_ident(d, &col.name)
                    ));
                }
            }
        }
    }

    for prev in &before.columns {
        if !after.columns.iter().any(|c| c.name == prev.name) {
            stmts.push(format!(
                "ALTER TABLE {qtable} DROP COLUMN {};",
                quote_ident(d, &prev.name)
            ));
        }
    }

    for idx in &after.indexes {
        if !before.indexes.iter().any(|i| i.name == idx.name)
            && !idx.name.trim().is_empty()
            && !idx.columns.is_empty()
        {
            let uniq = if idx.unique { "UNIQUE " } else { "" };
            let cols: Vec<String> = idx.columns.iter().map(|c| quote_ident(d, c)).collect();
            stmts.push(format!(
                "CREATE {uniq}INDEX IF NOT EXISTS {} ON {qtable} ({});",
                quote_ident(d, &idx.name),
                cols.join(", ")
            ));
        }
    }

    Ok(stmts.join("\n"))
}
