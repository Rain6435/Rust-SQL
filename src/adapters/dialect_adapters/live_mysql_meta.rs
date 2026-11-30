//! Live MySQL/MariaDB metadata introspection helpers (databases, tables, views, routines, columns, keys).

use super::live_mysql::LiveMysql;
use crate::common::types::SchemaFilter;
use crate::common::types::{
    DatabaseFilter, ListRoutineResult, ListTableColumnsResult, ListTableResult, ListViewResult,
    TableKeysResult,
};
use crate::core::errors::DbCoreError;
use crate::core::filters::{filter_database_name, filter_schema_name};
use mysql_async::prelude::*;

impl LiveMysql {
    /// Lists databases visible to the connected MySQL/MariaDB user.
    pub async fn list_databases(
        &self,
        filter: Option<&DatabaseFilter>,
    ) -> Result<Vec<String>, DbCoreError> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        let dbs: Vec<String> = conn
            .query("SHOW DATABASES")
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        Ok(dbs
            .into_iter()
            .filter(|d| filter_database_name(d, filter))
            .collect())
    }

    /// Lists tables in the active database.
    pub async fn list_tables(
        &self,
        filter: Option<&SchemaFilter>,
    ) -> Result<Vec<ListTableResult>, DbCoreError> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        let rows: Vec<(String, String)> = conn
            .exec(
                "SELECT table_schema, table_name FROM information_schema.tables \
                 WHERE table_schema = ? AND table_type = 'BASE TABLE' ORDER BY table_name",
                (&self.database,),
            )
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        Ok(rows
            .into_iter()
            .filter(|(s, _)| filter_schema_name(Some(s), filter))
            .map(|(s, n)| ListTableResult {
                schema: Some(s),
                name: n,
            })
            .collect())
    }

    /// Lists views in the active database.
    pub async fn list_views(
        &self,
        filter: Option<&SchemaFilter>,
    ) -> Result<Vec<ListViewResult>, DbCoreError> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        let rows: Vec<(String, String)> = conn
            .exec(
                "SELECT table_schema, table_name FROM information_schema.views \
                 WHERE table_schema = ? ORDER BY table_name",
                (&self.database,),
            )
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        Ok(rows
            .into_iter()
            .filter(|(s, _)| filter_schema_name(Some(s), filter))
            .map(|(s, n)| ListViewResult {
                schema: Some(s),
                name: n,
            })
            .collect())
    }

    /// Lists routines in the active database.
    pub async fn list_routines(
        &self,
        filter: Option<&SchemaFilter>,
    ) -> Result<Vec<ListRoutineResult>, DbCoreError> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        let rows: Vec<(String, String, String)> = conn
            .exec(
                "SELECT routine_schema, routine_name, routine_type FROM information_schema.routines \
                 WHERE routine_schema = ? ORDER BY routine_name",
                (&self.database,),
            )
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        Ok(rows
            .into_iter()
            .filter(|(s, _, _)| filter_schema_name(Some(s), filter))
            .map(|(s, n, t)| ListRoutineResult {
                schema: Some(s),
                routine_name: n,
                routine_type: t,
            })
            .collect())
    }

    /// Lists columns for `table`.
    pub async fn list_columns(
        &self,
        table: &str,
    ) -> Result<Vec<ListTableColumnsResult>, DbCoreError> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        let rows: Vec<(String, String)> = conn
            .exec(
                "SELECT column_name, data_type FROM information_schema.columns \
                 WHERE table_schema = ? AND table_name = ? ORDER BY ordinal_position",
                (&self.database, table),
            )
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(c, d)| ListTableColumnsResult {
                column_name: c,
                data_type: d,
            })
            .collect())
    }

    /// Lists primary/foreign keys for `table`.
    pub async fn table_keys(&self, table: &str) -> Result<Vec<TableKeysResult>, DbCoreError> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        let rows: Vec<(String, String, Option<String>)> = conn
            .exec(
                "SELECT constraint_name, column_name, referenced_table_name \
                 FROM information_schema.key_column_usage WHERE table_schema = ? AND table_name = ?",
                (&self.database, table),
            )
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|(cname, col, ref_tbl)| TableKeysResult {
                constraint_name: Some(cname.clone()),
                column_name: col,
                referenced_table: ref_tbl.clone(),
                key_type: if ref_tbl.is_some() {
                    "FOREIGN KEY".to_string()
                } else if cname == "PRIMARY" {
                    "PRIMARY KEY".to_string()
                } else {
                    "UNIQUE".to_string()
                },
            })
            .collect())
    }
}
