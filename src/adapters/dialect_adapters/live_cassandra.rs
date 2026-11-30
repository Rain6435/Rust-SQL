//! Live Apache Cassandra / ScyllaDB driver via `scylla`.

use crate::adapters::dialect_adapters::live_pg::{redact, CONNECT_TIMEOUT};
use crate::adapters::dialect_adapters::seed::dialect_display_name;
use crate::common::types::{
    AdapterVersion, DatabaseFilter, FieldInfo, ListTableColumnsResult, ListTableResult,
    QueryRowResult, Server,
};
use crate::core::errors::DbCoreError;
use crate::core::filters::filter_database_name;
use crate::core::params::{prepare_statement, ParamValue, PlaceholderStyle, QueryParams};
use crate::core::sql_identifier::identify;
use scylla::client::session::Session;
use scylla::client::session_builder::SessionBuilder;
use scylla::value::{CqlValue, Row as CqlRow};
use serde_json::{Map, Value as JsonVal};
use std::sync::Arc;

/// Live Apache Cassandra / ScyllaDB session backed by `scylla`.
#[derive(Clone)]
pub struct LiveCassandra {
    /// Connected CQL session.
    pub session: Arc<Session>,
    /// Active keyspace name.
    pub keyspace: String,
    /// Cluster version metadata.
    pub version: AdapterVersion,
}

fn cql_to_json(val: &CqlValue) -> JsonVal {
    match val {
        CqlValue::Empty => JsonVal::Null,
        CqlValue::Boolean(b) => JsonVal::Bool(*b),
        CqlValue::TinyInt(i) => JsonVal::Number((*i).into()),
        CqlValue::SmallInt(i) => JsonVal::Number((*i).into()),
        CqlValue::Int(i) => JsonVal::Number((*i).into()),
        CqlValue::BigInt(i) => JsonVal::Number((*i).into()),
        CqlValue::Float(f) => serde_json::Number::from_f64(f64::from(*f))
            .map(JsonVal::Number)
            .unwrap_or(JsonVal::Null),
        CqlValue::Double(d) => serde_json::Number::from_f64(*d)
            .map(JsonVal::Number)
            .unwrap_or(JsonVal::Null),
        CqlValue::Text(s) | CqlValue::Ascii(s) => JsonVal::String(s.clone()),
        CqlValue::Uuid(u) => JsonVal::String(u.to_string()),
        CqlValue::Inet(ip) => JsonVal::String(ip.to_string()),
        CqlValue::Blob(b) => {
            let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
            JsonVal::String(format!("0x{hex}"))
        }
        other => JsonVal::String(format!("{other:?}")),
    }
}

fn param_to_cql(v: &ParamValue) -> Option<CqlValue> {
    match v {
        ParamValue::Null => None,
        ParamValue::Bool(b) => Some(CqlValue::Boolean(*b)),
        ParamValue::Int(i) => Some(CqlValue::BigInt(*i)),
        ParamValue::Float(f) => Some(CqlValue::Double(*f)),
        ParamValue::Text(s) => Some(CqlValue::Text(s.clone())),
    }
}

/// Connects to a live Apache Cassandra / ScyllaDB cluster.
pub async fn connect_live_cassandra(
    server: &Server,
    keyspace: &str,
) -> Result<LiveCassandra, DbCoreError> {
    let host = server
        .local_host
        .as_deref()
        .or(server.host.as_deref())
        .filter(|h| !h.is_empty())
        .unwrap_or("localhost")
        .to_string();
    let port = server
        .local_port
        .map(u32::from)
        .or(server.port)
        .unwrap_or(9042);
    let password = server.password.as_ref().and_then(|p| p.as_plain());
    let fail = |reason: &str| DbCoreError::ConnectionFailed {
        dialect: dialect_display_name("cassandra"),
        host: host.clone(),
        port,
        database: keyspace.to_string(),
        reason: redact(reason, password),
    };

    if server
        .password
        .as_ref()
        .is_some_and(|p| p.as_plain().is_none())
    {
        return Err(fail("the saved password could not be decrypted"));
    }

    let mut builder = SessionBuilder::new()
        .known_node(format!("{host}:{port}"))
        .connection_timeout(CONNECT_TIMEOUT);
    if let Some(user) = server.user.as_deref().filter(|u| !u.is_empty()) {
        builder = builder.user(user, password.unwrap_or(""));
    }
    if !keyspace.is_empty() {
        builder = builder.use_keyspace(keyspace, false);
    }

    let session = tokio::time::timeout(CONNECT_TIMEOUT, builder.build())
        .await
        .map_err(|_| fail("connection timed out"))?
        .map_err(|e| fail(&e.to_string()))?;

    let ver_str = session
        .query_unpaged("SELECT release_version FROM system.local", &[])
        .await
        .ok()
        .and_then(|r| r.into_rows_result().ok())
        .and_then(|r| r.first_row::<(String,)>().ok())
        .map(|(v,)| v)
        .unwrap_or_else(|| "4.1".to_string());

    let version = AdapterVersion {
        name: "Cassandra".to_string(),
        version: ver_str.clone(),
        string: format!("Cassandra {ver_str}"),
    };

    Ok(LiveCassandra {
        session: Arc::new(session),
        keyspace: keyspace.to_string(),
        version,
    })
}

impl LiveCassandra {
    /// Executes a CQL query with optional `?` prepared parameters.
    pub async fn execute_query(
        &self,
        query_text: &str,
        params: &QueryParams,
    ) -> Result<Vec<QueryRowResult>, DbCoreError> {
        if query_text.trim().is_empty() {
            return Ok(Vec::new());
        }
        let label = identify(query_text, false)
            .ok()
            .and_then(|v| v.into_iter().next())
            .map(|s| s.statement_type.to_string())
            .unwrap_or_else(|| "SELECT".to_string());

        let result = if params.is_empty() {
            self.session
                .query_unpaged(query_text, &[])
                .await
                .map_err(|e| DbCoreError::Message(e.to_string()))?
        } else {
            let prep = prepare_statement(query_text, params, PlaceholderStyle::BareQuestion)?;
            let cql_vals: Vec<Option<CqlValue>> = prep.values.iter().map(param_to_cql).collect();
            self.session
                .query_unpaged(prep.sql, cql_vals)
                .await
                .map_err(|e| DbCoreError::Message(e.to_string()))?
        };

        let Ok(rows_res) = result.into_rows_result() else {
            return Ok(vec![QueryRowResult {
                command: label,
                rows: Vec::new(),
                fields: Vec::new(),
                row_count: None,
                affected_rows: Some(0),
            }]);
        };

        let fields: Vec<FieldInfo> = rows_res
            .column_specs()
            .iter()
            .map(|c| FieldInfo {
                name: c.name().to_string(),
            })
            .collect();
        let mut rows = Vec::new();
        if let Ok(iter) = rows_res.rows::<CqlRow>() {
            for row_res in iter {
                if let Ok(row) = row_res {
                    let mut map = Map::new();
                    for (idx, field) in fields.iter().enumerate() {
                        let val = row
                            .columns
                            .get(idx)
                            .and_then(|o| o.as_ref())
                            .map(cql_to_json)
                            .unwrap_or(JsonVal::Null);
                        map.insert(field.name.clone(), val);
                    }
                    rows.push(map);
                }
            }
        }
        Ok(vec![QueryRowResult {
            command: label,
            row_count: Some(rows.len()),
            rows,
            fields,
            affected_rows: None,
        }])
    }

    /// Lists all keyspaces in the cluster.
    pub async fn list_keyspaces(
        &self,
        filter: Option<&DatabaseFilter>,
    ) -> Result<Vec<String>, DbCoreError> {
        let res = self
            .session
            .query_unpaged("SELECT keyspace_name FROM system_schema.keyspaces", &[])
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        let mut out = Vec::new();
        if let Ok(rows) = res.into_rows_result() {
            if let Ok(iter) = rows.rows::<(String,)>() {
                for (ks,) in iter.flatten() {
                    if filter_database_name(&ks, filter) {
                        out.push(ks);
                    }
                }
            }
        }
        out.sort();
        Ok(out)
    }

    /// Lists tables in the active keyspace.
    pub async fn list_tables(&self) -> Result<Vec<ListTableResult>, DbCoreError> {
        let res = self
            .session
            .query_unpaged(
                "SELECT table_name FROM system_schema.tables WHERE keyspace_name = ?",
                (&self.keyspace,),
            )
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        let mut out = Vec::new();
        if let Ok(rows) = res.into_rows_result() {
            if let Ok(iter) = rows.rows::<(String,)>() {
                for (name,) in iter.flatten() {
                    out.push(ListTableResult {
                        schema: Some(self.keyspace.clone()),
                        name,
                    });
                }
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// Lists columns for `table` in the active keyspace.
    pub async fn list_columns(
        &self,
        table: &str,
    ) -> Result<Vec<ListTableColumnsResult>, DbCoreError> {
        let res = self
            .session
            .query_unpaged(
                "SELECT column_name, type FROM system_schema.columns \
                 WHERE keyspace_name = ? AND table_name = ?",
                (&self.keyspace, table),
            )
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        let mut out = Vec::new();
        if let Ok(rows) = res.into_rows_result() {
            if let Ok(iter) = rows.rows::<(String, String)>() {
                for (col, dtype) in iter.flatten() {
                    out.push(ListTableColumnsResult {
                        column_name: col,
                        data_type: dtype,
                    });
                }
            }
        }
        Ok(out)
    }
}
