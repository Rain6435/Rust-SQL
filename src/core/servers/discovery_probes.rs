//! Wire-protocol probes for verifying running local database services.

use super::{DiscoveredDatabase, DiscoveryEngine, DiscoveryTarget};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

fn format_local_name(engine_label: &str, port: u32, default_port: u32) -> String {
    if port == default_port {
        format!("Local {engine_label}")
    } else {
        format!("Local {engine_label} ({port})")
    }
}

pub(super) async fn probe_target(
    target: &DiscoveryTarget,
    timeout: Duration,
) -> Option<DiscoveredDatabase> {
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
