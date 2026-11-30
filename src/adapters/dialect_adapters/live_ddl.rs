//! Live DDL introspection and reconstruction (`CREATE TABLE`, `CREATE OR REPLACE VIEW`,
//! triggers, indexes, functions, and procedures) for PostgreSQL, MySQL/MariaDB, and SQL Server
//! (Issue #47).

use crate::adapters::dialect_adapters::live_mssql::LiveMssql;
use crate::adapters::dialect_adapters::live_mysql::LiveMysql;
use crate::adapters::registry::wrap_identifier_for_adapter;
use crate::common::utils::append_semi_colon;
use crate::core::errors::DbCoreError;
use crate::core::params::QueryParams;

/// Introspected column definition for DDL reconstruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdlColumnDef {
    /// Column name.
    pub name: String,
    /// Formatted SQL type (`integer`, `character varying(255)`, `numeric(10,2)`, etc.).
    pub data_type: String,
    /// Whether the column is `NOT NULL`.
    pub not_null: bool,
    /// Optional default expression (`nextval(...)`, `now()`, `'active'`, etc.).
    pub default_expr: Option<String>,
}

/// Introspected constraint definition (`PRIMARY KEY`, `FOREIGN KEY`, `UNIQUE`, `CHECK`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdlConstraintDef {
    /// Constraint name.
    pub name: String,
    /// Constraint definition returned by `pg_get_constraintdef`.
    pub definition: String,
}

/// Complete metadata bundle used to reconstruct a `CREATE TABLE` DDL script.
#[derive(Debug, Clone, Default)]
pub struct PgTableDdlInput {
    /// Schema name (e.g. `"public"`).
    pub schema: String,
    /// Table name.
    pub table: String,
    /// Ordered table columns.
    pub columns: Vec<DdlColumnDef>,
    /// Table constraints (PK, UNIQUE, FK, CHECK).
    pub constraints: Vec<DdlConstraintDef>,
    /// Standalone `CREATE INDEX` statements from `pg_indexes`.
    pub indexes: Vec<String>,
    /// Trigger `CREATE TRIGGER` statements from `pg_get_triggerdef`.
    pub triggers: Vec<String>,
}

/// Reconstructs a full PostgreSQL `CREATE TABLE` script including columns, defaults,
/// `NOT NULL`, constraints, indexes, and triggers.
pub fn reconstruct_pg_create_table_ddl(input: &PgTableDdlInput) -> String {
    let qschema = wrap_identifier_for_adapter("postgresql", &input.schema);
    let qtable = wrap_identifier_for_adapter("postgresql", &input.table);

    let mut body_lines: Vec<String> = Vec::new();
    for col in &input.columns {
        let mut line = format!(
            "  {} {}",
            wrap_identifier_for_adapter("postgresql", &col.name),
            col.data_type
        );
        if let Some(ref def) = col.default_expr {
            if !def.trim().is_empty() {
                line.push_str(&format!(" DEFAULT {}", def.trim()));
            }
        }
        if col.not_null {
            line.push_str(" NOT NULL");
        }
        body_lines.push(line);
    }

    for con in &input.constraints {
        body_lines.push(format!(
            "  CONSTRAINT {} {}",
            wrap_identifier_for_adapter("postgresql", &con.name),
            con.definition.trim()
        ));
    }

    let mut out = format!(
        "CREATE TABLE {qschema}.{qtable} (\n{}\n);",
        body_lines.join(",\n")
    );
    for idx in &input.indexes {
        if !idx.trim().is_empty() {
            out.push_str("\n\n");
            out.push_str(&append_semi_colon(idx.trim()));
        }
    }
    for trig in &input.triggers {
        if !trig.trim().is_empty() {
            out.push_str("\n\n");
            out.push_str(&append_semi_colon(trig.trim()));
        }
    }
    out
}

/// Formats a `CREATE OR REPLACE VIEW` statement from a `pg_get_viewdef` body.
pub fn format_pg_create_view_ddl(schema: &str, view: &str, view_def: &str) -> String {
    let qschema = wrap_identifier_for_adapter("postgresql", schema);
    let qview = wrap_identifier_for_adapter("postgresql", view);
    let body = view_def.trim().trim_end_matches(';');
    format!("CREATE OR REPLACE VIEW {qschema}.{qview} AS\n{body};")
}

/// Introspects a live PostgreSQL table's `CREATE TABLE`, index, and trigger DDL via `pg_catalog`.
pub async fn pg_create_table_script(
    client: &tokio_postgres::Client,
    schema: &str,
    table: &str,
) -> Result<Vec<String>, DbCoreError> {
    let col_rows = client
        .query(
            "SELECT a.attname::text, \
                    pg_catalog.format_type(a.atttypid, a.atttypmod)::text, \
                    a.attnotnull, \
                    pg_catalog.pg_get_expr(d.adbin, d.adrelid)::text \
             FROM pg_catalog.pg_attribute a \
             JOIN pg_catalog.pg_class c ON c.oid = a.attrelid \
             JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
             LEFT JOIN pg_catalog.pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
             WHERE n.nspname = $1 AND c.relname = $2 AND a.attnum > 0 AND NOT a.attisdropped \
             ORDER BY a.attnum",
            &[&schema, &table],
        )
        .await
        .map_err(|e| DbCoreError::Message(e.to_string()))?;

    let columns: Vec<DdlColumnDef> = col_rows
        .iter()
        .map(|r| DdlColumnDef {
            name: r.get::<_, String>(0),
            data_type: r.get::<_, String>(1),
            not_null: r.get::<_, bool>(2),
            default_expr: r.get::<_, Option<String>>(3),
        })
        .collect();

    if columns.is_empty() {
        return Ok(Vec::new());
    }

    let con_rows = client
        .query(
            "SELECT con.conname::text, pg_catalog.pg_get_constraintdef(con.oid, true)::text \
             FROM pg_catalog.pg_constraint con \
             JOIN pg_catalog.pg_class c ON c.oid = con.conrelid \
             JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname = $1 AND c.relname = $2 \
             ORDER BY con.contype, con.conname",
            &[&schema, &table],
        )
        .await
        .map_err(|e| DbCoreError::Message(e.to_string()))?;

    let constraints: Vec<DdlConstraintDef> = con_rows
        .iter()
        .map(|r| DdlConstraintDef {
            name: r.get::<_, String>(0),
            definition: r.get::<_, String>(1),
        })
        .collect();

    let idx_rows = client
        .query(
            "SELECT i.indexdef::text \
             FROM pg_catalog.pg_indexes i \
             WHERE i.schemaname = $1 AND i.tablename = $2 \
               AND NOT EXISTS ( \
                 SELECT 1 FROM pg_catalog.pg_constraint con \
                 JOIN pg_catalog.pg_class c ON c.oid = con.conrelid \
                 JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
                 WHERE n.nspname = $1 AND c.relname = $2 AND con.conname = i.indexname \
               ) \
             ORDER BY i.indexname",
            &[&schema, &table],
        )
        .await
        .map_err(|e| DbCoreError::Message(e.to_string()))?;
    let indexes: Vec<String> = idx_rows.iter().map(|r| r.get::<_, String>(0)).collect();

    let trig_rows = client
        .query(
            "SELECT pg_catalog.pg_get_triggerdef(t.oid, true)::text \
             FROM pg_catalog.pg_trigger t \
             JOIN pg_catalog.pg_class c ON c.oid = t.tgrelid \
             JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname = $1 AND c.relname = $2 AND NOT t.tgisinternal \
             ORDER BY t.tgname",
            &[&schema, &table],
        )
        .await
        .map_err(|e| DbCoreError::Message(e.to_string()))?;
    let triggers: Vec<String> = trig_rows.iter().map(|r| r.get::<_, String>(0)).collect();

    Ok(vec![reconstruct_pg_create_table_ddl(&PgTableDdlInput {
        schema: schema.to_string(),
        table: table.to_string(),
        columns,
        constraints,
        indexes,
        triggers,
    })])
}

/// Introspects a live PostgreSQL view's `CREATE OR REPLACE VIEW` DDL via `pg_get_viewdef`.
pub async fn pg_create_view_script(
    client: &tokio_postgres::Client,
    schema: &str,
    view: &str,
) -> Result<Vec<String>, DbCoreError> {
    let rows = client
        .query(
            "SELECT pg_catalog.pg_get_viewdef(c.oid, true)::text \
             FROM pg_catalog.pg_class c \
             JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('v', 'm')",
            &[&schema, &view],
        )
        .await
        .map_err(|e| DbCoreError::Message(e.to_string()))?;
    Ok(rows
        .iter()
        .map(|r| format_pg_create_view_ddl(schema, view, &r.get::<_, String>(0)))
        .collect())
}

/// Introspects a live PostgreSQL function/procedure definition via `pg_get_functiondef`.
pub async fn pg_create_routine_script(
    client: &tokio_postgres::Client,
    schema: &str,
    routine: &str,
) -> Result<Vec<String>, DbCoreError> {
    let rows = client
        .query(
            "SELECT pg_catalog.pg_get_functiondef(p.oid)::text \
             FROM pg_catalog.pg_proc p \
             JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace \
             WHERE n.nspname = $1 AND p.proname = $2",
            &[&schema, &routine],
        )
        .await
        .map_err(|e| DbCoreError::Message(e.to_string()))?;
    Ok(rows
        .iter()
        .map(|r| append_semi_colon(r.get::<_, String>(0).trim()))
        .collect())
}

/// Introspects MySQL/MariaDB `SHOW CREATE TABLE/VIEW/PROCEDURE` DDL.
pub async fn mysql_create_script(
    live: &LiveMysql,
    kind: &str,
    name: &str,
) -> Result<Vec<String>, DbCoreError> {
    let qname = wrap_identifier_for_adapter("mysql", name);
    let sql = format!("SHOW CREATE {kind} {qname}");
    let results = live.execute_query(&sql, &QueryParams::new()).await?;
    let mut out = Vec::new();
    if let Some(first) = results.first() {
        for row in &first.rows {
            if let Some(ddl) = row
                .values()
                .filter_map(|v| v.as_str())
                .find(|s| s.to_uppercase().contains("CREATE "))
            {
                out.push(append_semi_colon(ddl.trim()));
            }
        }
    }
    Ok(out)
}

/// Introspects SQL Server view/routine definition via `OBJECT_DEFINITION(OBJECT_ID(...))`.
pub async fn mssql_create_script(
    live: &LiveMssql,
    schema: &str,
    name: &str,
) -> Result<Vec<String>, DbCoreError> {
    let escaped = format!("{schema}.{name}").replace('\'', "''");
    let sql = format!("SELECT OBJECT_DEFINITION(OBJECT_ID(N'{escaped}')) AS ddl");
    let results = live.execute_query(&sql, &QueryParams::new()).await?;
    let mut out = Vec::new();
    if let Some(first) = results.first() {
        for row in &first.rows {
            if let Some(ddl) = row.get("ddl").and_then(|v| v.as_str()) {
                out.push(append_semi_colon(ddl.trim()));
            }
        }
    }
    Ok(out)
}
