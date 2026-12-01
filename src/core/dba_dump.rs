//! Native database dump and restore CLI command builders and runner (secrets via env vars only).

use crate::common::types::Server;
use crate::core::dba::{DumpFormat, DumpOptions, RestoreOptions};
use tokio::process::Command;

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
