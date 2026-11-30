//! Live DDL introspection for MySQL/MariaDB and SQL Server (Issue #47).

use crate::adapters::dialect_adapters::live_mssql::LiveMssql;
use crate::adapters::dialect_adapters::live_mysql::LiveMysql;
use crate::adapters::registry::wrap_identifier_for_adapter;
use crate::common::utils::append_semi_colon;
use crate::core::errors::DbCoreError;
use crate::core::params::QueryParams;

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
