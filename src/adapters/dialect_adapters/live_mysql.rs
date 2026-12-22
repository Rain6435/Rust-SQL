//! Live MySQL and MariaDB driver via `mysql_async`.
//!
//! Supports connection pooling, TLS/SSL, parameterized prepared statements (`?`),
//! metadata introspection, `KILL QUERY` cancellation, statement timeouts, and
//! `SET SESSION TRANSACTION READ ONLY` enforcement.

use crate::adapters::dialect_adapters::live_pg::{redact, CONNECT_TIMEOUT};
use crate::adapters::dialect_adapters::seed::dialect_display_name;
use crate::adapters::CancellableQuery;
use crate::common::types::{AdapterVersion, QueryRowResult, Server};
use crate::core::errors::{CanceledByUserError, DbCoreError};
use crate::core::params::{prepare_statement, PlaceholderStyle, QueryParams};
use crate::core::sql_identifier::identify;
use async_trait::async_trait;
use mysql_async::prelude::*;
use mysql_async::{OptsBuilder, Pool, Row, SslOpts, Value as MyVal};
use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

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

use super::live_mysql_decode::{param_to_my, row_to_map};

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

        // `SET SESSION MAX_EXECUTION_TIME` only bounds a top-level `SELECT`; `SLEEP()` and
        // non-`SELECT` statements ignore it. The `tokio::time::timeout` below is the real
        // enforcement: it covers every statement, and on expiry cancels the query server-side
        // with `KILL QUERY` the same way a user-initiated cancel does.
        let raw_rows = if params.is_empty() {
            self.with_statement_timeout(conn.query(query_text)).await
        } else {
            let prep = prepare_statement(query_text, params, PlaceholderStyle::BareQuestion)?;
            let my_params: Vec<MyVal> = prep.values.iter().map(param_to_my).collect();
            self.with_statement_timeout(conn.exec(prep.sql, my_params))
                .await
        };
        self.active_conn_id.store(0, Ordering::SeqCst);
        let raw_rows: Vec<Row> = raw_rows?;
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

    /// Runs `fut` under the connection's configured statement timeout, if any. On expiry, the
    /// query is canceled server-side with `KILL QUERY` (the same path as [`Self::cancel_active`])
    /// and the error is [`DbCoreError::StatementTimeout`]. Unlike
    /// `SET SESSION MAX_EXECUTION_TIME`, this bounds every statement, not only `SELECT`.
    async fn with_statement_timeout<T>(
        &self,
        fut: impl Future<Output = Result<T, mysql_async::Error>>,
    ) -> Result<T, DbCoreError> {
        match self.timeout_ms {
            Some(ms) => match tokio::time::timeout(Duration::from_millis(ms), fut).await {
                Ok(res) => res.map_err(|e| DbCoreError::Message(e.to_string())),
                Err(_elapsed) => {
                    let _ = self.cancel_active().await;
                    Err(DbCoreError::StatementTimeout(format!(
                        "it ran longer than the {ms}ms statement timeout set for this connection"
                    )))
                }
            },
            None => fut.await.map_err(|e| DbCoreError::Message(e.to_string())),
        }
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
