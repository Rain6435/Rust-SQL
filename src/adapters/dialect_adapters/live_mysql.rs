//! Live MySQL and MariaDB driver via `mysql_async`.
//!
//! Supports connection pooling, TLS/SSL, parameterized prepared statements (`?`),
//! metadata introspection, `KILL QUERY` cancellation, statement timeouts, and
//! `SET SESSION TRANSACTION READ ONLY` enforcement.

use crate::adapters::dialect_adapters::live_pg::{redact, CONNECT_TIMEOUT};
use crate::adapters::dialect_adapters::seed::dialect_display_name;
use crate::adapters::CancellableQuery;
use crate::common::types::{
    AdapterVersion, DatabaseFilter, FieldInfo, ListRoutineResult, ListTableColumnsResult,
    ListTableResult, ListViewResult, QueryRowResult, SchemaFilter, Server, TableKeysResult,
};
use crate::core::errors::{CanceledByUserError, DbCoreError};
use crate::core::filters::{filter_database_name, filter_schema_name};
use crate::core::params::{prepare_statement, ParamValue, PlaceholderStyle, QueryParams};
use crate::core::sql_identifier::identify;
use async_trait::async_trait;
use mysql_async::prelude::*;
use mysql_async::{OptsBuilder, Pool, Row, SslOpts, Value as MyVal};
use serde_json::{Map, Value as JsonVal};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

/// Live MySQL / MariaDB connection pool and metadata state.
#[derive(Clone)]
pub struct LiveMysql {
    /// Underlying `mysql_async` pool.
    pub pool: Pool,
    /// Active database/schema name.
    pub database: String,
    /// Server version reported by `SELECT VERSION()`.
    pub version: AdapterVersion,
    /// Optional statement timeout in milliseconds.
    pub timeout_ms: Option<u64>,
    /// Connection ID of the currently executing query (for `KILL QUERY`).
    pub active_conn_id: Arc<AtomicU64>,
}

fn my_val_to_json(val: MyVal) -> JsonVal {
    match val {
        MyVal::NULL => JsonVal::Null,
        MyVal::Int(i) => JsonVal::Number(i.into()),
        MyVal::UInt(u) => JsonVal::Number(u.into()),
        MyVal::Float(f) => serde_json::Number::from_f64(f64::from(f))
            .map(JsonVal::Number)
            .unwrap_or(JsonVal::Null),
        MyVal::Double(d) => serde_json::Number::from_f64(d)
            .map(JsonVal::Number)
            .unwrap_or(JsonVal::Null),
        MyVal::Bytes(b) => match String::from_utf8(b) {
            Ok(s) => JsonVal::String(s),
            Err(e) => {
                let hex: String = e.into_bytes().iter().map(|x| format!("{x:02x}")).collect();
                JsonVal::String(format!("0x{hex}"))
            }
        },
        MyVal::Date(y, m, d, hh, mm, ss, us) => {
            if hh == 0 && mm == 0 && ss == 0 && us == 0 {
                JsonVal::String(format!("{y:04}-{m:02}-{d:02}"))
            } else if us == 0 {
                JsonVal::String(format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}"))
            } else {
                JsonVal::String(format!(
                    "{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}.{us:06}"
                ))
            }
        }
        MyVal::Time(neg, days, h, m, s, us) => {
            let sign = if neg { "-" } else { "" };
            let total_h = days * 24 + u32::from(h);
            if us == 0 {
                JsonVal::String(format!("{sign}{total_h:02}:{m:02}:{s:02}"))
            } else {
                JsonVal::String(format!("{sign}{total_h:02}:{m:02}:{s:02}.{us:06}"))
            }
        }
    }
}

fn param_to_my(v: &ParamValue) -> MyVal {
    match v {
        ParamValue::Null => MyVal::NULL,
        ParamValue::Bool(b) => MyVal::Int(i64::from(*b)),
        ParamValue::Int(i) => MyVal::Int(*i),
        ParamValue::Float(f) => MyVal::Double(*f),
        ParamValue::Text(s) => MyVal::Bytes(s.as_bytes().to_vec()),
    }
}

fn row_to_map(row: &mut Row) -> (Vec<FieldInfo>, Map<String, JsonVal>) {
    let cols = row.columns_ref();
    let fields: Vec<FieldInfo> = cols
        .iter()
        .map(|c| FieldInfo::with_type(c.name_str().to_string(), format!("{:?}", c.column_type())))
        .collect();
    let mut map = Map::new();
    for (idx, field) in fields.iter().enumerate() {
        let val = row.take::<MyVal, _>(idx).unwrap_or(MyVal::NULL);
        map.insert(field.name.clone(), my_val_to_json(val));
    }
    (fields, map)
}

/// Connects to a live MySQL or MariaDB server.
pub async fn connect_live_mysql(
    adapter_key: &str,
    server: &Server,
    database: &str,
) -> Result<LiveMysql, DbCoreError> {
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
        .unwrap_or(3306);
    let password = server.password.as_ref().and_then(|p| p.as_plain());
    let fail = |reason: &str| DbCoreError::ConnectionFailed {
        dialect: dialect_display_name(adapter_key),
        host: host.clone(),
        port,
        database: database.to_string(),
        reason: redact(reason, password),
    };

    if server
        .password
        .as_ref()
        .is_some_and(|p| p.as_plain().is_none())
    {
        return Err(fail("the saved password could not be decrypted"));
    }
    let port_u16 = u16::try_from(port).map_err(|_| fail("port is out of range"))?;

    let mut opts = OptsBuilder::default()
        .ip_or_hostname(host.clone())
        .tcp_port(port_u16)
        .user(server.user.clone().or_else(|| Some("root".to_string())))
        .pass(password.map(str::to_string))
        .db_name((!database.is_empty()).then(|| database.to_string()));
    if server.ssl.as_ref().is_some_and(|s| s.is_enabled()) {
        opts = opts.ssl_opts(Some(SslOpts::default()));
    }

    let pool = Pool::new(opts);
    let mut conn = tokio::time::timeout(CONNECT_TIMEOUT, pool.get_conn())
        .await
        .map_err(|_| fail("connection timed out"))?
        .map_err(|e| fail(&e.to_string()))?;

    let ver_str: String = conn
        .query_first("SELECT VERSION()")
        .await
        .map_err(|e| fail(&e.to_string()))?
        .unwrap_or_else(|| "MySQL".to_string());
    let name = if adapter_key == "mariadb" || ver_str.to_lowercase().contains("mariadb") {
        "MariaDB"
    } else {
        "MySQL"
    };
    let version = AdapterVersion {
        name: name.to_string(),
        version: ver_str.split('-').next().unwrap_or("").to_string(),
        string: ver_str,
    };
    let timeout_ms = server.statement_timeout().map(|d| d.as_millis() as u64);
    Ok(LiveMysql {
        pool,
        database: database.to_string(),
        version,
        timeout_ms,
        active_conn_id: Arc::new(AtomicU64::new(0)),
    })
}

impl LiveMysql {
    /// Sets session read-only mode on a connection.
    pub async fn set_read_only(&self, read_only: bool) -> Result<(), DbCoreError> {
        let mut conn = self
            .pool
            .get_conn()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        let sql = if read_only {
            "SET SESSION TRANSACTION READ ONLY"
        } else {
            "SET SESSION TRANSACTION READ WRITE"
        };
        conn.query_drop(sql)
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))
    }

    /// Executes `query_text` with optional prepared-statement parameters.
    pub async fn execute_query(
        &self,
        query_text: &str,
        params: &QueryParams,
    ) -> Result<Vec<QueryRowResult>, DbCoreError> {
        if query_text.trim().is_empty() {
            return Ok(Vec::new());
        }
        let mut conn = self
            .pool
            .get_conn()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        let cid = conn.id();
        self.active_conn_id.store(u64::from(cid), Ordering::SeqCst);
        if let Some(ms) = self.timeout_ms {
            let _ = conn
                .query_drop(format!("SET SESSION MAX_EXECUTION_TIME = {ms}"))
                .await;
        }
        let label = identify(query_text, false)
            .ok()
            .and_then(|v| v.into_iter().next())
            .map(|s| s.statement_type.to_string())
            .unwrap_or_else(|| "SELECT".to_string());

        let rows_res: Result<Vec<Row>, mysql_async::Error> = if params.is_empty() {
            conn.query(query_text).await
        } else {
            let prep = prepare_statement(query_text, params, PlaceholderStyle::BareQuestion)?;
            let my_params: Vec<MyVal> = prep.values.iter().map(param_to_my).collect();
            conn.exec(prep.sql, my_params).await
        };
        self.active_conn_id.store(0, Ordering::SeqCst);

        let raw_rows = rows_res.map_err(|e| DbCoreError::Message(e.to_string()))?;
        let mut fields = Vec::new();
        let mut rows = Vec::with_capacity(raw_rows.len());
        for mut r in raw_rows {
            let (f, map) = row_to_map(&mut r);
            if fields.is_empty() {
                fields = f;
            }
            rows.push(map);
        }
        Ok(vec![QueryRowResult {
            command: label,
            row_count: Some(rows.len()),
            rows,
            fields,
            affected_rows: Some(conn.affected_rows() as usize),
        }])
    }

    /// Cancels the currently running query via `KILL QUERY <conn_id>`.
    pub async fn cancel_active(&self) -> Result<(), DbCoreError> {
        let cid = self.active_conn_id.load(Ordering::SeqCst);
        if cid == 0 {
            return Ok(());
        }
        let mut conn = self
            .pool
            .get_conn()
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))?;
        conn.query_drop(format!("KILL QUERY {cid}"))
            .await
            .map_err(|e| DbCoreError::Message(e.to_string()))
    }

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

/// Cancellable query handle for a live MySQL / MariaDB connection.
pub struct MysqlCancellableQuery {
    /// Connected live MySQL pool.
    pub mysql: LiveMysql,
    /// SQL text.
    pub query_text: String,
    /// Bound parameters.
    pub params: QueryParams,
    /// Cancellation flag.
    pub canceled: Arc<AtomicBool>,
}

#[async_trait]
impl CancellableQuery for MysqlCancellableQuery {
    async fn execute(&self) -> Result<Vec<QueryRowResult>, DbCoreError> {
        if self.canceled.load(Ordering::SeqCst) {
            return Err(DbCoreError::CanceledByUser(CanceledByUserError::new()));
        }
        let res = self
            .mysql
            .execute_query(&self.query_text, &self.params)
            .await;
        if res.is_err() && self.canceled.load(Ordering::SeqCst) {
            return Err(DbCoreError::CanceledByUser(CanceledByUserError::new()));
        }
        res
    }

    async fn cancel(&self) -> Result<(), DbCoreError> {
        self.canceled.store(true, Ordering::SeqCst);
        self.mysql.cancel_active().await
    }
}
