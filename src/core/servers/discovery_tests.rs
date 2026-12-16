//! Tests for local database discovery and preloading.

use super::*;
use crate::core::config::{set_config_path_override, TEST_CONFIG_LOCK};
use crate::core::keys::InMemoryKeyProvider;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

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
