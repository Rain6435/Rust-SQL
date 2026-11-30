//! Integration tests for live MySQL, MariaDB, SQL Server, and Cassandra drivers (Issue #38).

use rust_sql::adapters::{create_server, has_live_driver};
use rust_sql::common::types::{Password, Server};
use rust_sql::core::params::{prepare_statement, ParamValue, PlaceholderStyle, QueryParams};
use std::net::TcpListener;

#[test]
fn all_core_engines_report_live_driver_support() {
    for key in [
        "postgresql",
        "redshift",
        "sqlite",
        "mysql",
        "mariadb",
        "sqlserver",
        "cassandra",
    ] {
        assert!(has_live_driver(key), "{key} should have a live driver");
    }
}

#[test]
fn prepare_statement_supports_mysql_bare_question_and_mssql_at_p() {
    let mut params = QueryParams::new();
    params.insert("id".into(), ParamValue::Int(7));
    params.insert("name".into(), ParamValue::Text("alice".into()));

    let mysql = prepare_statement(
        "SELECT * FROM users WHERE id = :id OR owner_id = :id AND name = :name",
        &params,
        PlaceholderStyle::BareQuestion,
    )
    .expect("mysql prep");
    assert_eq!(
        mysql.sql,
        "SELECT * FROM users WHERE id = ? OR owner_id = ? AND name = ?"
    );
    assert_eq!(mysql.values.len(), 3);

    let mssql = prepare_statement(
        "SELECT * FROM users WHERE id = :id OR owner_id = :id AND name = :name",
        &params,
        PlaceholderStyle::AtP,
    )
    .expect("mssql prep");
    assert_eq!(
        mssql.sql,
        "SELECT * FROM users WHERE id = @P1 OR owner_id = @P1 AND name = @P2"
    );
    assert_eq!(mssql.values.len(), 2);
}

#[tokio::test]
async fn live_mysql_mariadb_mssql_cassandra_fail_honestly_on_unreachable_port_without_leaking_secret(
) {
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.local_addr().unwrap().port()
    };
    let secret = "driver-secret-pw-999";

    for client in ["mysql", "mariadb", "sqlserver", "cassandra"] {
        let srv = Server {
            id: format!("live-{client}"),
            name: client.to_string(),
            client: client.to_string(),
            host: Some("127.0.0.1".into()),
            port: Some(port as u32),
            user: Some("admin".into()),
            password: Some(Password::plain(secret)),
            database: Some("appdb".into()),
            ..Default::default()
        };
        let mut session = create_server(srv).expect("create_server");
        let conn = session.create_connection(Some("appdb"));
        let err = conn
            .connect()
            .await
            .expect_err("unreachable port must fail live connect")
            .to_string();
        assert!(
            err.starts_with("Could not connect to "),
            "{client}: expected ConnectionFailed, got: {err}"
        );
        assert!(
            err.contains(&format!("127.0.0.1:{port}")),
            "{client}: {err}"
        );
        assert!(!err.contains(secret), "{client}: password leaked in {err}");
    }
}
