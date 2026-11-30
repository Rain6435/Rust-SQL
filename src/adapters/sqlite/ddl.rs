//! Live SQLite DDL introspection (`sqlite_master` tables, indexes, triggers, and views).

use super::SqliteAdapter;
use crate::common::utils::append_semi_colon;
use crate::core::errors::DbCoreError;

impl SqliteAdapter {
    pub(crate) fn table_ddl_scripts(&self, table: &str) -> Result<Vec<String>, DbCoreError> {
        let escaped = table.replace('\'', "''");
        let sql = format!(
            "SELECT sql FROM sqlite_master \
             WHERE ((type = 'table' AND name = '{escaped}') \
                OR (type IN ('index', 'trigger') AND tbl_name = '{escaped}')) \
               AND sql IS NOT NULL \
             ORDER BY CASE type WHEN 'table' THEN 0 WHEN 'index' THEN 1 ELSE 2 END, name;"
        );
        let stmts: Vec<String> = self
            .query_strings(&sql, 0)?
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .map(|s| append_semi_colon(s.trim()))
            .collect();
        Ok(if stmts.is_empty() {
            Vec::new()
        } else {
            vec![stmts.join("\n\n")]
        })
    }

    pub(crate) fn view_ddl_scripts(&self, view: &str) -> Result<Vec<String>, DbCoreError> {
        let escaped = view.replace('\'', "''");
        let sql = format!(
            "SELECT sql FROM sqlite_master WHERE type = 'view' AND name = '{escaped}' AND sql IS NOT NULL;"
        );
        Ok(self
            .query_strings(&sql, 0)?
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .map(|s| append_semi_colon(s.trim()))
            .collect())
    }
}
