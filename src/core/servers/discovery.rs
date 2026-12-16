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
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::task::JoinSet;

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
        join_set.spawn(async move { probe_target(&t, timeout).await });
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

fn format_local_name(engine_label: &str, port: u32, default_port: u32) -> String {
    if port == default_port {
        format!("Local {engine_label}")
    } else {
        format!("Local {engine_label} ({port})")
    }
}

async fn probe_target(target: &DiscoveryTarget, timeout: Duration) -> Option<DiscoveredDatabase> {
    let addr = format!("{}:{}", target.host, target.port);
    let mut stream = tokio::time::timeout(timeout, TcpStream::connect(&addr))
        .await
        .ok()?
        .ok()?;
    let probe_fut = async {
        match target.engine {
            DiscoveryEngine::Postgresql => probe_postgres(&mut stream, target).await,
            DiscoveryEngine::MysqlOrMariadb => probe_mysql(&mut stream, target).await,
            DiscoveryEngine::SqlServer => probe_sqlserver(&mut stream, target).await,
            DiscoveryEngine::Cassandra => probe_cassandra(&mut stream, target).await,
        }
    };
    tokio::time::timeout(timeout, probe_fut)
        .await
        .ok()
        .flatten()
}

async fn probe_postgres(
    stream: &mut TcpStream,
    target: &DiscoveryTarget,
) -> Option<DiscoveredDatabase> {
    // PostgreSQL SSLRequest: Int32(8), Int32(80877103)
    const SSL_REQUEST: [u8; 8] = [0x00, 0x00, 0x00, 0x08, 0x04, 0xd2, 0x16, 0x2f];
    stream.write_all(&SSL_REQUEST).await.ok()?;
    let mut resp = [0u8; 1];
    stream.read_exact(&mut resp).await.ok()?;
    let ssl_supported = match resp[0] {
        b'S' => true,
        b'N' => false,
        _ => return None,
    };
    let default_user = std::env::var("PGUSER")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| Some("postgres".to_string()));
    Some(DiscoveredDatabase {
        client: "postgresql".to_string(),
        host: target.host.clone(),
        port: target.port,
        name: format_local_name("PostgreSQL", target.port, 5432),
        version: None,
        ssl_supported,
        default_database: Some("postgres".to_string()),
        default_user,
    })
}

async fn probe_mysql(
    stream: &mut TcpStream,
    target: &DiscoveryTarget,
) -> Option<DiscoveredDatabase> {
    let mut buf = [0u8; 256];
    let n = stream.read(&mut buf).await.ok()?;
    if n < 7 {
        return None;
    }
    let payload_len = (buf[0] as usize) | ((buf[1] as usize) << 8) | ((buf[2] as usize) << 16);
    let seq = buf[3];
    let proto = buf[4];
    // MySQL initial handshake uses sequence 0 and protocol version 10 (0x0a).
    if seq != 0 || proto != 0x0a || payload_len < 4 {
        return None;
    }
    let version_bytes = &buf[5..n];
    let nul_pos = version_bytes.iter().position(|&b| b == 0)?;
    if nul_pos == 0 {
        return None;
    }
    let version = std::str::from_utf8(&version_bytes[..nul_pos]).ok()?;
    if !version.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {
        return None;
    }
    let is_mariadb = version.to_ascii_lowercase().contains("mariadb");
    let (client, label) = if is_mariadb {
        ("mariadb", "MariaDB")
    } else {
        ("mysql", "MySQL")
    };
    Some(DiscoveredDatabase {
        client: client.to_string(),
        host: target.host.clone(),
        port: target.port,
        name: format_local_name(label, target.port, 3306),
        version: Some(version.to_string()),
        ssl_supported: false,
        default_database: None,
        default_user: Some("root".to_string()),
    })
}

async fn probe_sqlserver(
    stream: &mut TcpStream,
    target: &DiscoveryTarget,
) -> Option<DiscoveredDatabase> {
    // Minimal TDS7+ Pre-Login packet (26 bytes) requesting VERSION + ENCRYPTION.
    const TDS_PRELOGIN: [u8; 26] = [
        0x12, 0x01, 0x00, 0x1a, 0x00, 0x00, 0x00, 0x00, // TDS header: Pre-Login, EOM, len=26
        0x00, 0x00, 0x0b, 0x00, 0x06, // VERSION option
        0x01, 0x00, 0x11, 0x00, 0x01, // ENCRYPTION option
        0xff, // Terminator
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // VERSION data
        0x02, // ENCRYPTION = NOT_SUP
    ];
    stream.write_all(&TDS_PRELOGIN).await.ok()?;
    let mut header = [0u8; 8];
    stream.read_exact(&mut header).await.ok()?;
    // TDS Pre-Login response has packet type 0x04 (Tabular Result) and length >= 8.
    let pkt_len = u16::from_be_bytes([header[2], header[3]]);
    if header[0] != 0x04 || pkt_len < 8 {
        return None;
    }
    Some(DiscoveredDatabase {
        client: "sqlserver".to_string(),
        host: target.host.clone(),
        port: target.port,
        name: format_local_name("SQL Server", target.port, 1433),
        version: None,
        ssl_supported: false,
        default_database: None,
        default_user: Some("sa".to_string()),
    })
}

async fn probe_cassandra(
    stream: &mut TcpStream,
    target: &DiscoveryTarget,
) -> Option<DiscoveredDatabase> {
    // CQL v4 OPTIONS frame: version=0x04, flags=0x00, stream=0, opcode=0x05 (OPTIONS), len=0
    const CQL_OPTIONS: [u8; 9] = [0x04, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x00];
    stream.write_all(&CQL_OPTIONS).await.ok()?;
    let mut header = [0u8; 9];
    stream.read_exact(&mut header).await.ok()?;
    // Response frame: version=0x84 (v4 response), opcode=0x06 (SUPPORTED)
    if header[0] != 0x84 || header[4] != 0x06 {
        return None;
    }
    Some(DiscoveredDatabase {
        client: "cassandra".to_string(),
        host: target.host.clone(),
        port: target.port,
        name: format_local_name("Cassandra", target.port, 9042),
        version: None,
        ssl_supported: false,
        default_database: None,
        default_user: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::{set_config_path_override, TEST_CONFIG_LOCK};
    use crate::core::keys::InMemoryKeyProvider;
    use tokio::net::TcpListener;

    async fn spawn_mock<F, Fut>(handler: F) -> u32
    where
        F: FnOnce(TcpStream) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = ()> + Send,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port() as u32;
        tokio::spawn(async move {
            if let Ok((sock, _)) = listener.accept().await {
                handler(sock).await;
            }
        });
        port
    }

    #[tokio::test]
    async fn discovers_all_supported_protocols_and_rejects_noise() {
        let pg_ssl = spawn_mock(|mut s| async move {
            let mut req = [0u8; 8];
            if s.read_exact(&mut req).await.is_ok() {
                let _ = s.write_all(b"S").await;
            }
        })
        .await;

        let pg_plain = spawn_mock(|mut s| async move {
            let mut req = [0u8; 8];
            if s.read_exact(&mut req).await.is_ok() {
                let _ = s.write_all(b"N").await;
            }
        })
        .await;

        let mysql = spawn_mock(|mut s| async move {
            let mut pkt = vec![0x20, 0x00, 0x00, 0x00, 0x0a];
            pkt.extend_from_slice(b"8.0.40\0");
            pkt.extend_from_slice(&[0u8; 16]);
            let _ = s.write_all(&pkt).await;
        })
        .await;

        let mariadb = spawn_mock(|mut s| async move {
            let mut pkt = vec![0x24, 0x00, 0x00, 0x00, 0x0a];
            pkt.extend_from_slice(b"10.11.10-MariaDB\0");
            pkt.extend_from_slice(&[0u8; 16]);
            let _ = s.write_all(&pkt).await;
        })
        .await;

        let mssql = spawn_mock(|mut s| async move {
            let mut hdr = [0u8; 26];
            let _ = s.read_exact(&mut hdr).await;
            let _ = s
                .write_all(&[0x04, 0x01, 0x00, 0x08, 0x00, 0x00, 0x01, 0x00])
                .await;
        })
        .await;

        let cassandra = spawn_mock(|mut s| async move {
            let mut req = [0u8; 9];
            if s.read_exact(&mut req).await.is_ok() {
                let _ = s
                    .write_all(&[0x84, 0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00])
                    .await;
            }
        })
        .await;

        let http_noise = spawn_mock(|mut s| async move {
            let mut buf = [0u8; 16];
            let _ = s.read(&mut buf).await;
            let _ = s.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
        })
        .await;

        let closed_port = {
            let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
            l.local_addr().unwrap().port() as u32
        };

        let targets = vec![
            DiscoveryTarget {
                host: "127.0.0.1".into(),
                port: pg_ssl,
                engine: DiscoveryEngine::Postgresql,
            },
            DiscoveryTarget {
                host: "127.0.0.1".into(),
                port: pg_plain,
                engine: DiscoveryEngine::Postgresql,
            },
            DiscoveryTarget {
                host: "127.0.0.1".into(),
                port: mysql,
                engine: DiscoveryEngine::MysqlOrMariadb,
            },
            DiscoveryTarget {
                host: "127.0.0.1".into(),
                port: mariadb,
                engine: DiscoveryEngine::MysqlOrMariadb,
            },
            DiscoveryTarget {
                host: "127.0.0.1".into(),
                port: mssql,
                engine: DiscoveryEngine::SqlServer,
            },
            DiscoveryTarget {
                host: "127.0.0.1".into(),
                port: cassandra,
                engine: DiscoveryEngine::Cassandra,
            },
            DiscoveryTarget {
                host: "127.0.0.1".into(),
                port: http_noise,
                engine: DiscoveryEngine::MysqlOrMariadb,
            },
            DiscoveryTarget {
                host: "127.0.0.1".into(),
                port: closed_port,
                engine: DiscoveryEngine::Postgresql,
            },
        ];

        let found = discover_at(&targets, Duration::from_millis(500)).await;
        assert_eq!(found.len(), 6, "unexpected discovered list: {found:?}");

        let pg_s = found.iter().find(|d| d.port == pg_ssl).unwrap();
        assert_eq!(pg_s.client, "postgresql");
        assert!(pg_s.ssl_supported);
        assert!(matches!(
            pg_s.to_server().ssl,
            Some(SslConfig::Details(SslDetails {
                mode: Some(SslMode::Prefer),
                ..
            }))
        ));

        let pg_n = found.iter().find(|d| d.port == pg_plain).unwrap();
        assert!(!pg_n.ssl_supported);
        assert_eq!(pg_n.to_server().ssl, Some(SslConfig::Bool(false)));

        let my = found.iter().find(|d| d.port == mysql).unwrap();
        assert_eq!(my.client, "mysql");
        assert_eq!(my.version.as_deref(), Some("8.0.40"));

        let ma = found.iter().find(|d| d.port == mariadb).unwrap();
        assert_eq!(ma.client, "mariadb");
        assert_eq!(ma.version.as_deref(), Some("10.11.10-MariaDB"));

        let ms = found.iter().find(|d| d.port == mssql).unwrap();
        assert_eq!(ms.client, "sqlserver");

        let cs = found.iter().find(|d| d.port == cassandra).unwrap();
        assert_eq!(cs.client, "cassandra");
    }

    #[test]
    fn matches_loopback_and_deduplicates_on_preload() {
        let _guard = TEST_CONFIG_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        set_config_path_override(Some(dir.path().join("rust-sql.json")));

        let pg = DiscoveredDatabase {
            client: "postgresql".into(),
            host: "127.0.0.1".into(),
            port: 5432,
            name: "Local PostgreSQL".into(),
            version: None,
            ssl_supported: false,
            default_database: Some("postgres".into()),
            default_user: Some("postgres".into()),
        };
        let ma = DiscoveredDatabase {
            client: "mariadb".into(),
            host: "127.0.0.1".into(),
            port: 3306,
            name: "Local MariaDB".into(),
            version: Some("10.11.10-MariaDB".into()),
            ssl_supported: false,
            default_database: None,
            default_user: Some("root".into()),
        };

        let existing = vec![Server {
            name: "Existing PG".into(),
            client: "postgresql".into(),
            host: Some("localhost".into()),
            port: None, // defaults to 5432
            ssl: Some(SslConfig::Bool(false)),
            ..Default::default()
        }];
        assert!(pg.matches_server(&existing[0]));
        assert!(!ma.matches_server(&existing[0]));

        let unconfigured = filter_unconfigured(vec![pg.clone(), ma.clone()], &existing);
        assert_eq!(unconfigured, vec![ma.clone()]);

        let keys = InMemoryKeyProvider::new_for_tests();
        let first = preload_servers(&[pg.clone(), ma.clone()], &keys).unwrap();
        assert_eq!(first.len(), 2);
        let second = preload_servers(&[pg, ma], &keys).unwrap();
        assert!(second.is_empty(), "repeat preload must not duplicate");

        let saved = servers::get_all_sync().unwrap();
        assert_eq!(saved.len(), 2);

        set_config_path_override(None);
    }
}
