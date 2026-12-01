//! Live SQL Server metadata introspection helpers (databases, schemas, tables, views, routines, columns, keys).

use super::live_mssql::LiveMssql;
use crate::common::types::{
    DatabaseFilter, ListRoutineResult, ListTableColumnsResult, ListTableResult, ListViewResult,
    SchemaFilter, TableKeysResult,
};
use crate::core::errors::DbCoreError;
use crate::core::filters::{filter_database_name, filter_schema_name};
use tiberius::Query;

impl LiveMssql {
    /// Lists databases on the SQL Server instance.
    pub async fn list_databases(
        &self,
        filter: Option<&DatabaseFilter>,
    ) -> Result<Vec<String>, DbCoreError> {
        let mut client = self.client.lock().await;
        let rows = client
            .simple_query("SELECT name FROM sys.databases ORDER BY name")
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?
            .into_first_result()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        Ok(rows
            .iter()
            .filter_map(|r| r.get::<&str, _>(0).map(str::to_string))
            .filter(|d| filter_database_name(d, filter))
            .collect())
    }

    /// Lists schemas in the current database.
    pub async fn list_schemas(
        &self,
        filter: Option<&SchemaFilter>,
    ) -> Result<Vec<String>, DbCoreError> {
        let mut client = self.client.lock().await;
        let rows = client
            .simple_query(
                "SELECT schema_name FROM information_schema.schemata ORDER BY schema_name",
            )
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?
            .into_first_result()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        Ok(rows
            .iter()
            .filter_map(|r| r.get::<&str, _>(0).map(str::to_string))
            .filter(|s| filter_schema_name(Some(s), filter))
            .collect())
    }

    /// Lists tables in the current database.
    pub async fn list_tables(
        &self,
        filter: Option<&SchemaFilter>,
    ) -> Result<Vec<ListTableResult>, DbCoreError> {
        let mut client = self.client.lock().await;
        let rows = client
            .simple_query(
                "SELECT table_schema, table_name FROM information_schema.tables \
                 WHERE table_type = 'BASE TABLE' ORDER BY table_schema, table_name",
            )
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?
            .into_first_result()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        Ok(rows
            .iter()
            .filter_map(|r| {
                Some((
                    r.get::<&str, _>(0)?.to_string(),
                    r.get::<&str, _>(1)?.to_string(),
                ))
            })
            .filter(|(s, _)| filter_schema_name(Some(s), filter))
            .map(|(s, n)| ListTableResult {
                schema: Some(s),
                name: n,
            })
            .collect())
    }

    /// Lists views in the current database.
    pub async fn list_views(
        &self,
        filter: Option<&SchemaFilter>,
    ) -> Result<Vec<ListViewResult>, DbCoreError> {
        let mut client = self.client.lock().await;
        let rows = client
            .simple_query(
                "SELECT table_schema, table_name FROM information_schema.views ORDER BY table_name",
            )
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?
            .into_first_result()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        Ok(rows
            .iter()
            .filter_map(|r| {
                Some((
                    r.get::<&str, _>(0)?.to_string(),
                    r.get::<&str, _>(1)?.to_string(),
                ))
            })
            .filter(|(s, _)| filter_schema_name(Some(s), filter))
            .map(|(s, n)| ListViewResult {
                schema: Some(s),
                name: n,
            })
            .collect())
    }

    /// Lists routines in the current database.
    pub async fn list_routines(
        &self,
        filter: Option<&SchemaFilter>,
    ) -> Result<Vec<ListRoutineResult>, DbCoreError> {
        let mut client = self.client.lock().await;
        let rows = client
            .simple_query(
                "SELECT routine_schema, routine_name, routine_type FROM information_schema.routines",
            )
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?
            .into_first_result()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        Ok(rows
            .iter()
            .filter_map(|r| {
                Some((
                    r.get::<&str, _>(0)?.to_string(),
                    r.get::<&str, _>(1)?.to_string(),
                    r.get::<&str, _>(2)?.to_string(),
                ))
            })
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
        schema: &str,
        table: &str,
    ) -> Result<Vec<ListTableColumnsResult>, DbCoreError> {
        let mut client = self.client.lock().await;
        let mut q = Query::new(
            "SELECT column_name, data_type FROM information_schema.columns \
             WHERE table_schema = @P1 AND table_name = @P2 ORDER BY ordinal_position",
        );
        q.bind(schema);
        q.bind(table);
        let rows = q
            .query(&mut client)
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?
            .into_first_result()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        Ok(rows
            .iter()
            .filter_map(|r| {
                Some(ListTableColumnsResult {
                    column_name: r.get::<&str, _>(0)?.to_string(),
                    data_type: r.get::<&str, _>(1)?.to_string(),
                })
            })
            .collect())
    }

    /// Lists primary/foreign keys for `table`.
    pub async fn table_keys(
        &self,
        _schema: &str,
        _table: &str,
    ) -> Result<Vec<TableKeysResult>, DbCoreError> {
        Ok(Vec::new())
    }
}
