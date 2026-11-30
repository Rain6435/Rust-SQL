//! Connection profile importers for `~/.pgpass`, `pg_service.conf`, DBeaver JSON, and
//! TablePlus JSON exports (Issue #48).

use crate::common::types::{Password, Server, SslConfig, SslDetails, SslMode};
use serde_json::Value;

fn unescape_pgpass_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn split_pgpass_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            cur.push('\\');
            cur.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == ':' {
            fields.push(unescape_pgpass_field(&cur));
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    fields.push(unescape_pgpass_field(&cur));
    fields
}

/// Parses PostgreSQL `~/.pgpass` lines (`hostname:port:database:username:password`).
pub fn import_pgpass(content: &str) -> Vec<Server> {
    let mut out = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parts = split_pgpass_line(trimmed);
        if parts.len() < 5 {
            continue;
        }
        let host = (parts[0] != "*").then(|| parts[0].clone());
        let port = (parts[1] != "*")
            .then(|| parts[1].parse::<u32>().ok())
            .flatten()
            .or(Some(5432));
        let database = (parts[2] != "*").then(|| parts[2].clone());
        let user = (parts[3] != "*").then(|| parts[3].clone());
        let password = (!parts[4].is_empty()).then(|| Password::plain(parts[4].clone()));
        let name = format!("pgpass: {}", host.as_deref().unwrap_or("localhost"));
        out.push(Server {
            name,
            client: "postgresql".to_string(),
            host,
            port,
            database,
            user,
            password,
            ..Default::default()
        });
    }
    out
}

/// Parses PostgreSQL `pg_service.conf` INI sections (`[service_name]`).
pub fn import_pg_service_conf(content: &str) -> Vec<Server> {
    let mut out = Vec::new();
    let mut current: Option<Server> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if let Some(srv) = current.take() {
                out.push(srv);
            }
            let name = line[1..line.len() - 1].trim().to_string();
            current = Some(Server {
                name,
                client: "postgresql".to_string(),
                port: Some(5432),
                ..Default::default()
            });
            continue;
        }
        if let (Some(srv), Some((k, v))) = (current.as_mut(), line.split_once('=')) {
            let key = k.trim().to_lowercase();
            let val = v.trim().to_string();
            match key.as_str() {
                "host" => srv.host = Some(val),
                "port" => srv.port = val.parse::<u32>().ok(),
                "dbname" | "database" => srv.database = Some(val),
                "user" => srv.user = Some(val),
                "password" => srv.password = Some(Password::plain(val)),
                "sslmode" => {
                    let mode = match val.to_lowercase().as_str() {
                        "disable" => SslMode::Disable,
                        "prefer" => SslMode::Prefer,
                        "require" => SslMode::Require,
                        "verify-ca" => SslMode::VerifyCa,
                        _ => SslMode::VerifyFull,
                    };
                    srv.ssl = Some(SslConfig::Details(SslDetails {
                        mode: Some(mode),
                        ..Default::default()
                    }));
                }
                _ => {}
            }
        }
    }
    if let Some(srv) = current {
        out.push(srv);
    }
    out
}

fn map_external_driver(driver: &str) -> &'static str {
    let d = driver.to_lowercase();
    if d.contains("postgres") || d.contains("pgsql") {
        "postgresql"
    } else if d.contains("mariadb") {
        "mariadb"
    } else if d.contains("mysql") {
        "mysql"
    } else if d.contains("sqlite") {
        "sqlite"
    } else if d.contains("mssql") || d.contains("sqlserver") {
        "sqlserver"
    } else if d.contains("cassandra") {
        "cassandra"
    } else {
        "postgresql"
    }
}

/// Imports connections from a DBeaver `data-sources.json` document.
pub fn import_dbeaver_json(content: &str) -> Result<Vec<Server>, String> {
    let root: Value = serde_json::from_str(content).map_err(|e| format!("invalid JSON: {e}"))?;
    let Some(conns) = root.get("connections").and_then(|v| v.as_object()) else {
        return Err("expected top-level \"connections\" object in DBeaver JSON".to_string());
    };
    let mut out = Vec::new();
    for (id, entry) in conns {
        let name = entry
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(id)
            .to_string();
        let driver = entry
            .get("provider")
            .or_else(|| entry.get("driver"))
            .and_then(|v| v.as_str())
            .unwrap_or("postgresql");
        let cfg = entry.get("configuration").unwrap_or(entry);
        let host = cfg.get("host").and_then(|v| v.as_str()).map(str::to_string);
        let port = cfg
            .get("port")
            .and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            })
            .map(|p| p as u32);
        let database = cfg
            .get("database")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let user = cfg.get("user").and_then(|v| v.as_str()).map(str::to_string);
        out.push(Server {
            name,
            client: map_external_driver(driver).to_string(),
            host,
            port,
            database,
            user,
            ..Default::default()
        });
    }
    Ok(out)
}

/// Imports connections from a TablePlus JSON export array.
pub fn import_tableplus_json(content: &str) -> Result<Vec<Server>, String> {
    let arr: Vec<Value> =
        serde_json::from_str(content).map_err(|e| format!("invalid JSON array: {e}"))?;
    let mut out = Vec::new();
    for item in arr {
        let name = item
            .get("ConnectionName")
            .or_else(|| item.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("Imported Server")
            .to_string();
        let driver = item
            .get("Driver")
            .or_else(|| item.get("driver"))
            .and_then(|v| v.as_str())
            .unwrap_or("postgresql");
        let host = item
            .get("DatabaseHost")
            .or_else(|| item.get("host"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let port = item
            .get("DatabasePort")
            .or_else(|| item.get("port"))
            .and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            })
            .map(|p| p as u32);
        let database = item
            .get("DatabaseName")
            .or_else(|| item.get("database"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let user = item
            .get("DatabaseUser")
            .or_else(|| item.get("user"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        out.push(Server {
            name,
            client: map_external_driver(driver).to_string(),
            host,
            port,
            database,
            user,
            ..Default::default()
        });
    }
    Ok(out)
}
