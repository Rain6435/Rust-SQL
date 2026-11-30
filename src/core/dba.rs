//! DBA utilities: live server activity/locks/storage diagnostics and native Dump/Restore
//! command builders & runners (Issue #39).

use crate::common::types::Server;
use serde::{Deserialize, Serialize};
use tokio::process::Command;

/// Output archive format for `pg_dump` / `pg_restore`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DumpFormat {
    /// Plain-text SQL script (`-F p`).
    #[default]
    Plain,
    /// PostgreSQL custom compressed archive (`-F c`).
    Custom,
    /// Tar archive (`-F t`).
    Tar,
    /// Directory archive (`-F d`).
    Directory,
}

impl DumpFormat {
    /// Short flag value passed to `pg_dump -F`.
    pub fn pg_flag(self) -> &'static str {
        match self {
            Self::Plain => "p",
            Self::Custom => "c",
            Self::Tar => "t",
            Self::Directory => "d",
        }
    }

    /// Human-readable label for UI dropdowns.
    pub fn label(self) -> &'static str {
        match self {
            Self::Plain => "Plain SQL (.sql)",
            Self::Custom => "Custom Archive (.dump)",
            Self::Tar => "Tar Archive (.tar)",
            Self::Directory => "Directory",
        }
    }
}

/// Options for dumping/backing up a database.
#[derive(Debug, Clone, Default)]
pub struct DumpOptions {
    /// Output file or directory path.
    pub output_path: String,
    /// Dump only schema definitions (`--schema-only`).
    pub schema_only: bool,
    /// Dump only table data (`--data-only`).
    pub data_only: bool,
    /// Archive format (PostgreSQL).
    pub format: DumpFormat,
}

/// Options for restoring a database from a dump file.
#[derive(Debug, Clone, Default)]
pub struct RestoreOptions {
    /// Input dump file or directory path.
    pub input_path: String,
    /// Restore only schema (`--schema-only`).
    pub schema_only: bool,
    /// Restore only data (`--data-only`).
    pub data_only: bool,
    /// Drop objects before recreating (`--clean --if-exists`).
    pub clean: bool,
    /// Archive format.
    pub format: DumpFormat,
}

/// Diagnostic SQL query listing active sessions/queries for `client`.
pub fn activity_query(client: &str) -> &'static str {
    match client {
        "postgresql" | "redshift" => {
            "SELECT pid, usename AS user_name, datname AS database, state, \
             wait_event_type, wait_event, now() - query_start AS duration, \
             LEFT(query, 200) AS query \
             FROM pg_stat_activity ORDER BY query_start DESC NULLS LAST LIMIT 100"
        }
        "mysql" | "mariadb" => {
            "SELECT id AS pid, user AS user_name, db AS database, command AS state, \
             time AS duration_secs, LEFT(info, 200) AS query \
             FROM information_schema.processlist ORDER BY time DESC LIMIT 100"
        }
        "sqlserver" => {
            "SELECT TOP 100 r.session_id AS pid, s.login_name AS user_name, \
             DB_NAME(r.database_id) AS [database], r.status AS state, \
             r.total_elapsed_time AS duration_ms, r.wait_type \
             FROM sys.dm_exec_requests r JOIN sys.dm_exec_sessions s ON r.session_id = s.session_id"
        }
        _ => "SELECT name, type, tbl_name FROM sqlite_master ORDER BY type, name",
    }
}

/// Diagnostic SQL query listing blocked or locking sessions for `client`.
pub fn locks_query(client: &str) -> &'static str {
    match client {
        "postgresql" | "redshift" => {
            "SELECT a.pid, a.usename, a.state, pg_blocking_pids(a.pid) AS blocked_by, \
             l.locktype, l.mode, l.granted, LEFT(a.query, 160) AS query \
             FROM pg_stat_activity a JOIN pg_locks l ON a.pid = l.pid \
             WHERE NOT l.granted OR cardinality(pg_blocking_pids(a.pid)) > 0 LIMIT 100"
        }
        "mysql" | "mariadb" => {
            "SELECT trx_id, trx_state, trx_mysql_thread_id AS pid, trx_query \
             FROM information_schema.innodb_trx LIMIT 100"
        }
        "sqlserver" => {
            "SELECT TOP 100 request_session_id AS pid, resource_type, request_mode, request_status \
             FROM sys.dm_tran_locks"
        }
        _ => "PRAGMA database_list",
    }
}

/// Diagnostic SQL query listing database, table, and index sizes for `client`.
pub fn sizes_query(client: &str) -> &'static str {
    match client {
        "postgresql" | "redshift" => {
            "SELECT n.nspname AS schema_name, c.relname AS relation, \
             pg_size_pretty(pg_total_relation_size(c.oid)) AS total_size, \
             pg_size_pretty(pg_relation_size(c.oid)) AS table_size, \
             pg_size_pretty(pg_indexes_size(c.oid)) AS index_size \
             FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE c.relkind IN ('r','m','p') AND n.nspname NOT IN ('pg_catalog','information_schema') \
             ORDER BY pg_total_relation_size(c.oid) DESC LIMIT 100"
        }
        "mysql" | "mariadb" => {
            "SELECT table_schema AS schema_name, table_name AS relation, \
             ROUND((data_length + index_length) / 1024 / 1024, 2) AS total_mb, \
             ROUND(data_length / 1024 / 1024, 2) AS table_mb, \
             ROUND(index_length / 1024 / 1024, 2) AS index_mb \
             FROM information_schema.tables ORDER BY (data_length + index_length) DESC LIMIT 100"
        }
        _ => "SELECT name, type FROM sqlite_master WHERE type IN ('table','index') ORDER BY name",
    }
}

/// SQL statement to cancel a running backend query by `pid`.
pub fn cancel_backend_sql(client: &str, pid: i64) -> Option<String> {
    match client {
        "postgresql" | "redshift" => Some(format!("SELECT pg_cancel_backend({pid})")),
        "mysql" | "mariadb" => Some(format!("KILL QUERY {pid}")),
        "sqlserver" => Some(format!("KILL {pid}")),
        _ => None,
    }
}

/// SQL statement to terminate a backend session by `pid`.
pub fn terminate_backend_sql(client: &str, pid: i64) -> Option<String> {
    match client {
        "postgresql" | "redshift" => Some(format!("SELECT pg_terminate_backend({pid})")),
        "mysql" | "mariadb" | "sqlserver" => Some(format!("KILL {pid}")),
        _ => None,
    }
}

/// Built native CLI invocation `(program, args, env_vars)` with secrets kept in env vars.
pub struct CliCommandSpec {
    /// Executable name (e.g. `pg_dump`, `pg_restore`, `sqlite3`, `mysqldump`).
    pub program: String,
    /// Positional and flag arguments (never contains passwords).
    pub args: Vec<String>,
    /// Environment variables (e.g. `PGPASSWORD`, `MYSQL_PWD`).
    pub envs: Vec<(String, String)>,
}

/// Builds a native database dump command for `server` and `database`.
pub fn build_dump_command(
    server: &Server,
    database: &str,
    opts: &DumpOptions,
) -> Result<CliCommandSpec, String> {
    if opts.output_path.trim().is_empty() {
        return Err("Output path is required".to_string());
    }
    if opts.schema_only && opts.data_only {
        return Err("Cannot enable both Schema Only and Data Only".to_string());
    }
    let host = server
        .local_host
        .as_deref()
        .or(server.host.as_deref())
        .unwrap_or("localhost");
    let pw = server.password.as_ref().and_then(|p| p.as_plain());
    let mut envs = Vec::new();

    match server.client.as_str() {
        "postgresql" | "redshift" => {
            let port = server
                .local_port
                .map(u32::from)
                .or(server.port)
                .unwrap_or(5432);
            let mut args = vec![
                "-h".into(),
                host.into(),
                "-p".into(),
                port.to_string(),
                "-U".into(),
                server.user.clone().unwrap_or_else(|| "postgres".into()),
                "-F".into(),
                opts.format.pg_flag().into(),
                "-f".into(),
                opts.output_path.trim().into(),
            ];
            if opts.schema_only {
                args.push("--schema-only".into());
            } else if opts.data_only {
                args.push("--data-only".into());
            }
            args.push(database.into());
            if let Some(p) = pw {
                envs.push(("PGPASSWORD".into(), p.into()));
            }
            Ok(CliCommandSpec {
                program: "pg_dump".into(),
                args,
                envs,
            })
        }
        "sqlite" => {
            let cmd = if opts.schema_only { ".schema" } else { ".dump" };
            Ok(CliCommandSpec {
                program: "sqlite3".into(),
                args: vec![database.into(), cmd.into()],
                envs,
            })
        }
        "mysql" | "mariadb" => {
            let port = server
                .local_port
                .map(u32::from)
                .or(server.port)
                .unwrap_or(3306);
            let mut args = vec![
                "-h".into(),
                host.into(),
                "-P".into(),
                port.to_string(),
                "-u".into(),
                server.user.clone().unwrap_or_else(|| "root".into()),
                format!("--result-file={}", opts.output_path.trim()),
            ];
            if opts.schema_only {
                args.push("--no-data".into());
            } else if opts.data_only {
                args.push("--no-create-info".into());
            }
            args.push(database.into());
            if let Some(p) = pw {
                envs.push(("MYSQL_PWD".into(), p.into()));
            }
            Ok(CliCommandSpec {
                program: "mysqldump".into(),
                args,
                envs,
            })
        }
        other => Err(format!(
            "Native dump is not configured for dialect '{other}'"
        )),
    }
}

/// Builds a native database restore command for `server` and `database`.
pub fn build_restore_command(
    server: &Server,
    database: &str,
    opts: &RestoreOptions,
) -> Result<CliCommandSpec, String> {
    if opts.input_path.trim().is_empty() {
        return Err("Input dump path is required".to_string());
    }
    let host = server
        .local_host
        .as_deref()
        .or(server.host.as_deref())
        .unwrap_or("localhost");
    let pw = server.password.as_ref().and_then(|p| p.as_plain());
    let mut envs = Vec::new();

    match server.client.as_str() {
        "postgresql" | "redshift" => {
            let port = server
                .local_port
                .map(u32::from)
                .or(server.port)
                .unwrap_or(5432);
            if let Some(p) = pw {
                envs.push(("PGPASSWORD".into(), p.into()));
            }
            if opts.format == DumpFormat::Plain {
                let args = vec![
                    "-h".into(),
                    host.into(),
                    "-p".into(),
                    port.to_string(),
                    "-U".into(),
                    server.user.clone().unwrap_or_else(|| "postgres".into()),
                    "-d".into(),
                    database.into(),
                    "-f".into(),
                    opts.input_path.trim().into(),
                ];
                return Ok(CliCommandSpec {
                    program: "psql".into(),
                    args,
                    envs,
                });
            }
            let mut args = vec![
                "-h".into(),
                host.into(),
                "-p".into(),
                port.to_string(),
                "-U".into(),
                server.user.clone().unwrap_or_else(|| "postgres".into()),
                "-d".into(),
                database.into(),
            ];
            if opts.clean {
                args.push("--clean".into());
                args.push("--if-exists".into());
            }
            if opts.schema_only {
                args.push("--schema-only".into());
            } else if opts.data_only {
                args.push("--data-only".into());
            }
            args.push(opts.input_path.trim().into());
            Ok(CliCommandSpec {
                program: "pg_restore".into(),
                args,
                envs,
            })
        }
        "sqlite" => Ok(CliCommandSpec {
            program: "sqlite3".into(),
            args: vec![database.into(), format!(".read {}", opts.input_path.trim())],
            envs,
        }),
        other => Err(format!(
            "Native restore is not configured for dialect '{other}'"
        )),
    }
}

/// Runs a [`CliCommandSpec`] asynchronously and returns captured output (redacting env secrets).
pub async fn run_cli_command(spec: &CliCommandSpec) -> Result<String, String> {
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args);
    for (k, v) in &spec.envs {
        cmd.env(k, v);
    }
    let output = cmd
        .output()
        .await
        .map_err(|e| format!("Failed to launch '{}': {e}", spec.program))?;
    let mut combined = String::new();
    combined.push_str(&String::from_utf8_lossy(&output.stdout));
    if !output.stderr.is_empty() {
        if !combined.is_empty() {
            combined.push('\n');
        }
        combined.push_str(&String::from_utf8_lossy(&output.stderr));
    }
    for (_, secret) in &spec.envs {
        if !secret.is_empty() {
            combined = combined.replace(secret, "***");
        }
    }
    if output.status.success() {
        Ok(if combined.trim().is_empty() {
            format!("{} completed successfully.", spec.program)
        } else {
            combined
        })
    } else {
        Err(format!(
            "{} exited with {}: {}",
            spec.program,
            output.status,
            combined.trim()
        ))
    }
}
