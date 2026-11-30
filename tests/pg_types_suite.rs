//! Tests for extended PostgreSQL binary type decoding and FieldInfo metadata (Issue #40).

use rust_sql::adapters::dialect_adapters::live_pg_types::{
    PgFallbackRaw, PgGeom, PgInet, PgInterval, PgMacAddr,
};
use rust_sql::adapters::execute_sqlite_statement;
use rust_sql::common::types::FieldInfo;
use tokio_postgres::types::{FromSql, Type};

#[test]
fn decodes_inet_cidr_interval_macaddr_geom_and_fallback() {
    // IPv4 host inet: 10.0.0.1/32 -> "10.0.0.1"
    let ipv4 = [2u8, 32, 0, 4, 10, 0, 0, 1];
    assert_eq!(PgInet::from_sql(&Type::INET, &ipv4).unwrap().0, "10.0.0.1");
    // IPv4 CIDR: 192.168.1.0/24 -> "192.168.1.0/24"
    let cidr = [2u8, 24, 1, 4, 192, 168, 1, 0];
    assert_eq!(
        PgInet::from_sql(&Type::CIDR, &cidr).unwrap().0,
        "192.168.1.0/24"
    );

    // Interval: 1 year 2 mons 3 days 04:05:06
    let mut iv = Vec::new();
    let micros: i64 = (4 * 3600 + 5 * 60 + 6) * 1_000_000;
    iv.extend_from_slice(&micros.to_be_bytes());
    iv.extend_from_slice(&3i32.to_be_bytes());
    iv.extend_from_slice(&14i32.to_be_bytes());
    assert_eq!(
        PgInterval::from_sql(&Type::INTERVAL, &iv).unwrap().0,
        "1 year 2 mons 3 days 04:05:06"
    );

    // MAC address
    let mac = [0x08u8, 0x00, 0x2b, 0x01, 0x02, 0x03];
    assert_eq!(
        PgMacAddr::from_sql(&Type::MACADDR, &mac).unwrap().0,
        "08:00:2b:01:02:03"
    );

    // Point (1.5, -2.25)
    let mut pt = Vec::new();
    pt.extend_from_slice(&1.5f64.to_be_bytes());
    pt.extend_from_slice(&(-2.25f64).to_be_bytes());
    assert_eq!(
        PgGeom::from_sql(&Type::POINT, &pt).unwrap().0,
        "(1.5,-2.25)"
    );

    // Fallback: printable UTF-8 vs raw binary hex
    assert_eq!(
        PgFallbackRaw::from_sql(&Type::UNKNOWN, b"custom_enum_val")
            .unwrap()
            .0,
        "custom_enum_val"
    );
    assert_eq!(
        PgFallbackRaw::from_sql(&Type::UNKNOWN, &[0x00, 0xde, 0xad, 0xbe])
            .unwrap()
            .0,
        "\\x00deadbe"
    );
}

#[test]
fn field_info_preserves_data_type_on_sqlite_queries() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE items(id INTEGER PRIMARY KEY, label TEXT, price REAL); INSERT INTO items VALUES (1, 'a', 9.5);")
        .unwrap();
    let res = execute_sqlite_statement(
        &conn,
        "SELECT id, label, price FROM items;",
        rust_sql::core::sql_identifier::StatementKind::Select,
        rust_sql::core::sql_identifier::ExecutionType::Listing,
    )
    .expect("select");
    assert_eq!(res.fields.len(), 3);
    assert_eq!(res.fields[0], FieldInfo::with_type("id", "INTEGER"));
    assert_eq!(res.fields[1], FieldInfo::with_type("label", "TEXT"));
    assert_eq!(res.fields[2], FieldInfo::with_type("price", "REAL"));
}
