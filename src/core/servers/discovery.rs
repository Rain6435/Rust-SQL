//! Local database service discovery and zero-config preloading.
//!
//! Probes loopback ports with lightweight, protocol-verified handshakes to detect
//! already-running database servers (PostgreSQL, MySQL, MariaDB, Microsoft SQL Server,
//! and Cassandra) without storing credentials or duplicating saved profiles.

use crate::common::types::{Server, SslConfig, SslDetails, SslMode};
use crate::core::keys::KeyProvider;
use crate::core::servers;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::time::Duration;
use tokio::task::JoinSet;

#[path = "discovery_probes.rs"]
mod probes;

/// Default per-probe TCP connect + handshake timeout.
pub const DEFAULT_PROBE_TIMEOUT: Duration = Duration::from_millis(250);

/// Protocol probe family used to verify a listening TCP port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiscoveryEngine {
    /// PostgreSQL wire protocol (`SSLRequest` -> `'S'` / `'N'`).
    Postgresql,
    /// MySQL / MariaDB initial server handshake greeting packet.
    MysqlOrMariadb,
    /// Microsoft SQL Server TDS7+ Pre-Login packet.
    SqlServer,
    /// Apache Cassandra CQL v4 `OPTIONS` -> `SUPPORTED` frame.
    Cassandra,
}

/// One candidate `host:port` and protocol family to probe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryTarget {
    /// Target host or IP (typically `"127.0.0.1"`).
    pub host: String,
    /// Target TCP port.
    pub port: u32,
    /// Expected wire protocol family.
    pub engine: DiscoveryEngine,
}

/// A verified running database instance discovered on the local host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredDatabase {
    /// Adapter/client key (`postgresql`, `mysql`, `mariadb`, `sqlserver`, `cassandra`).
    pub client: String,
    /// Host address where the service responded (`127.0.0.1`).
    pub host: String,
    /// Listening TCP port.
    pub port: u32,
    /// Suggested display name (e.g., `"Local PostgreSQL"`).
    pub name: String,
    /// Server version banner extracted from the handshake, if available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Whether TLS/SSL negotiation was reported as supported during probing.
    #[serde(default)]
    pub ssl_supported: bool,
    /// Suggested default database name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_database: Option<String>,
    /// Suggested default username.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_user: Option<String>,
}

impl DiscoveredDatabase {
    /// Converts this discovered endpoint into a ready-to-save [`Server`] profile.
    pub fn to_server(&self) -> Server {
        let ssl = if self.client == "postgresql" && self.ssl_supported {
            Some(SslConfig::Details(SslDetails {
                mode: Some(SslMode::Prefer),
                ..Default::default()
            }))
        } else {
            Some(SslConfig::Bool(false))
        };
        Server {
            name: self.name.clone(),
            client: self.client.clone(),
            host: Some(self.host.clone()),
            port: Some(self.port),
            user: self.default_user.clone(),
            database: self.default_database.clone(),
            ssl,
            ..Default::default()
        }
    }

    /// Returns `true` if `srv` already targets the same endpoint and compatible engine.
    pub fn matches_server(&self, srv: &Server) -> bool {
        let Some(srv_host) = srv.host.as_deref() else {
            return false;
        };
        if !(is_loopback_host(srv_host) && is_loopback_host(&self.host))
            && !srv_host.eq_ignore_ascii_case(&self.host)
        {
            return false;
        }
        let srv_port = srv.port.or_else(|| default_port_for_client(&srv.client));
        if srv_port != Some(self.port) {
            return false;
        }
        compatible_clients(&srv.client, &self.client)
    }
}

/// Default loopback probe targets covering standard local and container ports.
pub fn default_targets() -> Vec<DiscoveryTarget> {
    vec![
        DiscoveryTarget {
            host: "127.0.0.1".to_string(),
            port: 5432,
            engine: DiscoveryEngine::Postgresql,
        },
        DiscoveryTarget {
            host: "127.0.0.1".to_string(),
            port: 5433,
            engine: DiscoveryEngine::Postgresql,
        },
        DiscoveryTarget {
            host: "127.0.0.1".to_string(),
            port: 3306,
            engine: DiscoveryEngine::MysqlOrMariadb,
        },
        DiscoveryTarget {
            host: "127.0.0.1".to_string(),
            port: 3307,
            engine: DiscoveryEngine::MysqlOrMariadb,
        },
        DiscoveryTarget {
            host: "127.0.0.1".to_string(),
            port: 1433,
            engine: DiscoveryEngine::SqlServer,
        },
        DiscoveryTarget {
            host: "127.0.0.1".to_string(),
            port: 9042,
            engine: DiscoveryEngine::Cassandra,
        },
    ]
}

/// Probes the default local database ports concurrently and returns verified running instances.
pub async fn discover_local_databases() -> Vec<DiscoveredDatabase> {
    discover_at(&default_targets(), DEFAULT_PROBE_TIMEOUT).await
}

/// Probes an explicit list of `targets` concurrently with per-target `timeout`.
pub async fn discover_at(
    targets: &[DiscoveryTarget],
    timeout: Duration,
) -> Vec<DiscoveredDatabase> {
    let mut join_set = JoinSet::new();
    for target in targets {
        let t = target.clone();
        join_set.spawn(async move { probes::probe_target(&t, timeout).await });
    }

    let mut found = Vec::new();
    let mut seen = HashSet::new();
    while let Some(res) = join_set.join_next().await {
        if let Ok(Some(db)) = res {
            if seen.insert((db.host.clone(), db.port, db.client.clone())) {
                found.push(db);
            }
        }
    }
    found.sort_by(|a, b| a.port.cmp(&b.port).then_with(|| a.client.cmp(&b.client)));
    found
}

/// Filters `discovered` to entries not already represented in `existing`.
pub fn filter_unconfigured(
    discovered: Vec<DiscoveredDatabase>,
    existing: &[Server],
) -> Vec<DiscoveredDatabase> {
    discovered
        .into_iter()
        .filter(|d| !existing.iter().any(|s| d.matches_server(s)))
        .collect()
}

/// Persists any `discovered` entries that do not match already-saved servers.
///
/// Returns the newly created [`Server`] records (with assigned UUIDs).
pub fn preload_servers(
    discovered: &[DiscoveredDatabase],
    keys: &dyn KeyProvider,
) -> Result<Vec<Server>, String> {
    let mut existing = servers::get_all_sync()?;
    let mut added = Vec::new();
    for item in discovered {
        if existing.iter().any(|s| item.matches_server(s)) {
            continue;
        }
        let mut srv = item.to_server();
        srv.name = servers::get_unique_name(&srv, &existing);
        let res = servers::add_sync(&srv, keys)?;
        if let Some(saved) = res.data {
            existing.push(saved.clone());
            added.push(saved);
        } else if let Some(errs) = res.validation_errors {
            return Err(format!("Failed to preload '{}': {:?}", srv.name, errs));
        }
    }
    Ok(added)
}

fn is_loopback_host(host: &str) -> bool {
    let h = host.trim().trim_start_matches('[').trim_end_matches(']');
    h.eq_ignore_ascii_case("localhost") || h == "127.0.0.1" || h == "::1"
}

fn default_port_for_client(client: &str) -> Option<u32> {
    match client {
        "postgresql" | "redshift" => Some(5432),
        "mysql" | "mariadb" => Some(3306),
        "sqlserver" => Some(1433),
        "cassandra" => Some(9042),
        _ => None,
    }
}

fn compatible_clients(a: &str, b: &str) -> bool {
    a == b
        || (matches!(a, "mysql" | "mariadb") && matches!(b, "mysql" | "mariadb"))
        || (matches!(a, "postgresql" | "redshift") && matches!(b, "postgresql" | "redshift"))
}

#[cfg(test)]
#[path = "discovery_tests.rs"]
mod tests;
