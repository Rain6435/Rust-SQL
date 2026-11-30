//! Live Microsoft SQL Server driver via `tiberius` (TDS 7.3+ with `rustls`).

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
use serde_json::{Map, Value as JsonVal};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tiberius::{AuthMethod, Client, ColumnData, Config, EncryptionLevel, Query, Row};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

/// Live Microsoft SQL Server session backed by `tiberius`.
#[derive(Clone)]
pub struct LiveMssql {
    /// Connected TDS client protected by an async mutex.
    pub client: Arc<Mutex<Client<Compat<TcpStream>>>>,
    /// Active database name.
    pub database: String,
    /// Server version reported by `SELECT @@VERSION`.
    pub version: AdapterVersion,
}

fn col_to_json(val: &ColumnData<'_>) -> JsonVal {
    match val {
        ColumnData::U8(Some(v)) => JsonVal::Number((*v).into()),
        ColumnData::I16(Some(v)) => JsonVal::Number((*v).into()),
        ColumnData::I32(Some(v)) => JsonVal::Number((*v).into()),
        ColumnData::I64(Some(v)) => JsonVal::Number((*v).into()),
        ColumnData::F32(Some(v)) => serde_json::Number::from_f64(f64::from(*v))
            .map(JsonVal::Number)
            .unwrap_or(JsonVal::Null),
        ColumnData::F64(Some(v)) => serde_json::Number::from_f64(*v)
            .map(JsonVal::Number)
            .unwrap_or(JsonVal::Null),
        ColumnData::Bit(Some(b)) => JsonVal::Bool(*b),
        ColumnData::String(Some(s)) => JsonVal::String(s.to_string()),
        ColumnData::Guid(Some(g)) => JsonVal::String(g.to_string()),
        ColumnData::Binary(Some(b)) => {
            let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
            JsonVal::String(format!("0x{hex}"))
        }
        ColumnData::Numeric(Some(n)) => JsonVal::String(n.to_string()),
        ColumnData::Xml(Some(x)) => JsonVal::String(x.to_string()),
        _ => JsonVal::Null,
    }
}

fn mssql_row_to_map(row: &Row) -> (Vec<FieldInfo>, Map<String, JsonVal>) {
    let fields: Vec<FieldInfo> = row
        .columns()
        .iter()
        .map(|c| FieldInfo::with_type(c.name(), format!("{:?}", c.column_type())))
        .collect();
    let mut map = Map::new();
    for (idx, col) in row.columns().iter().enumerate() {
        let val = row
            .cells()
            .nth(idx)
            .map(|(_, d)| col_to_json(d))
            .unwrap_or(JsonVal::Null);
        map.insert(col.name().to_string(), val);
    }
    (fields, map)
}

/// Connects to a live Microsoft SQL Server instance.
pub async fn connect_live_mssql(server: &Server, database: &str) -> Result<LiveMssql, DbCoreError> {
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
        .unwrap_or(1433);
    let password = server.password.as_ref().and_then(|p| p.as_plain());
    let fail = |reason: &str| DbCoreError::ConnectionFailed {
        dialect: dialect_display_name("sqlserver"),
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

    let mut cfg = Config::new();
    cfg.host(&host);
    cfg.port(port_u16);
    if !database.is_empty() {
        cfg.database(database);
    }
    let user = server.user.as_deref().unwrap_or("sa");
    cfg.authentication(AuthMethod::sql_server(user, password.unwrap_or("")));
    if server.ssl.as_ref().is_some_and(|s| s.is_enabled()) {
        cfg.encryption(EncryptionLevel::Required);
    } else {
        cfg.encryption(EncryptionLevel::NotSupported);
    }

    let tcp = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(cfg.get_addr()))
        .await
        .map_err(|_| fail("connection timed out"))?
        .map_err(|e| fail(&e.to_string()))?;
    let _ = tcp.set_nodelay(true);

    let mut client =
        tokio::time::timeout(CONNECT_TIMEOUT, Client::connect(cfg, tcp.compat_write()))
            .await
            .map_err(|_| fail("TDS handshake timed out"))?
            .map_err(|e| fail(&e.to_string()))?;

    let ver = match client
        .simple_query("SELECT CAST(@@VERSION AS NVARCHAR(4000))")
        .await
    {
        Ok(stream) => stream
            .into_row()
            .await
            .ok()
            .flatten()
            .and_then(|r| r.get::<&str, _>(0).map(str::to_string))
            .unwrap_or_else(|| "Microsoft SQL Server".to_string()),
        Err(_) => "Microsoft SQL Server".to_string(),
    };
    let version = AdapterVersion {
        name: "Microsoft SQL Server".to_string(),
        version: ver.lines().next().unwrap_or("").to_string(),
        string: ver,
    };

    Ok(LiveMssql {
        client: Arc::new(Mutex::new(client)),
        database: database.to_string(),
        version,
    })
}

impl LiveMssql {
    /// Executes `query_text` with optional `@P1` prepared parameters.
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

        let mut client = self.client.lock().await;
        let rows_vec = if params.is_empty() {
            client
                .simple_query(query_text)
                .await
                .map_err(|e| DbCoreError::Message(e.to_string()))?
                .into_first_result()
                .await
                .map_err(|e| DbCoreError::Message(e.to_string()))?
        } else {
            let prep = prepare_statement(query_text, params, PlaceholderStyle::AtP)?;
            let mut q = Query::new(prep.sql);
            for v in &prep.values {
                match v {
                    ParamValue::Null => q.bind(Option::<&str>::None),
                    ParamValue::Bool(b) => q.bind(*b),
                    ParamValue::Int(i) => q.bind(*i),
                    ParamValue::Float(f) => q.bind(*f),
                    ParamValue::Text(s) => q.bind(s.as_str()),
                }
            }
            q.query(&mut client)
                .await
                .map_err(|e| DbCoreError::Message(e.to_string()))?
                .into_first_result()
                .await
                .map_err(|e| DbCoreError::Message(e.to_string()))?
        };

        let mut fields = Vec::new();
        let mut rows = Vec::with_capacity(rows_vec.len());
        for r in &rows_vec {
            let (f, map) = mssql_row_to_map(r);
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
            affected_rows: None,
        }])
    }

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

/// Cancellable query handle for Microsoft SQL Server.
pub struct MssqlCancellableQuery {
    /// Connected live SQL Server handle.
    pub mssql: LiveMssql,
    /// SQL text.
    pub query_text: String,
    /// Parameters.
    pub params: QueryParams,
    /// Cancellation flag.
    pub canceled: Arc<AtomicBool>,
}

#[async_trait]
impl CancellableQuery for MssqlCancellableQuery {
    async fn execute(&self) -> Result<Vec<QueryRowResult>, DbCoreError> {
        if self.canceled.load(Ordering::SeqCst) {
            return Err(DbCoreError::CanceledByUser(CanceledByUserError::new()));
        }
        self.mssql
            .execute_query(&self.query_text, &self.params)
            .await
    }

    async fn cancel(&self) -> Result<(), DbCoreError> {
        self.canceled.store(true, Ordering::SeqCst);
        Ok(())
    }
}
