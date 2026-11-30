//! Emulation is opt-in only: without it, dialects that have no live driver refuse to connect;
//! with it, every connection reports `ConnectionMode::Emulated` and the EMULATED banner.
//!
//! The opt-in is process-wide, so the whole sequence runs in one test to avoid races.

use rust_sql::adapters::{create_server, emulation_enabled, set_emulation_enabled};
use rust_sql::common::event::{DB_CONNECT, DB_GET_CONNECTION_MODE};
use rust_sql::common::types::{ConnectionMode, Server, SslConfig, EMULATED_BANNER};
use rust_sql::core::servers;
use rust_sql::web::WebIpcState;
use serde_json::json;
use std::path::Path;

mod support;

fn server(client: &str) -> Server {
    Server {
        name: client.into(),
        client: client.into(),
        host: Some("db.example.test".into()),
        port: Some(3306),
        database: Some("rust_sql".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn emulation_requires_explicit_opt_in_and_is_always_labeled() {
    assert!(!emulation_enabled(), "emulation must be off by default");

    for client in ["mysql", "mariadb", "sqlserver", "cassandra"] {
        let mut session = create_server(Server {
            host: Some("127.0.0.1".into()),
            port: Some(1),
            ..server(client)
        })
        .expect("create_server");
        let db_conn = session.create_connection(Some("rust_sql"));
        let err = db_conn
            .connect()
            .await
            .expect_err("must not silently emulate");
        let msg = err.to_string();
        assert!(!msg.is_empty(), "{client}: expected connection error");
        assert!(db_conn.execute_query("SELECT * FROM users").await.is_err());
    }

    let _guard = support::lock().await;
    let t = support::TestApp::new();
    let admin = t.user("admin", true);
    let save = |srv: Server| {
        let srv = Server {
            ssl: Some(SslConfig::Bool(false)),
            ..srv
        };
        let res = servers::add_sync(&srv, &*t.keys).expect("save");
        res.data
            .unwrap_or_else(|| panic!("{:?}", res.validation_errors))
            .id
    };
    let mysql_id = save(Server {
        host: Some("127.0.0.1".into()),
        port: Some(1),
        ..server("mysql")
    });
    let state = WebIpcState::new(4);
    let resp = t
        .ipc_as(
            &admin,
            &state,
            DB_CONNECT,
            vec![json!(mysql_id), json!("rust_sql")],
        )
        .await;
    assert_eq!(resp["ok"], false, "{resp}");

    set_emulation_enabled(true);

    for client in ["mysql", "mariadb", "sqlserver", "cassandra"] {
        let mut session = create_server(server(client)).expect("create_server");
        let db_conn = session.create_connection(Some("rust_sql"));
        db_conn.connect().await.expect("emulated connect");
        assert_eq!(
            db_conn.connection_mode().expect("mode"),
            ConnectionMode::Emulated
        );
    }

    let resp = t
        .ipc_as(
            &admin,
            &state,
            DB_CONNECT,
            vec![json!(mysql_id), json!("rust_sql")],
        )
        .await;
    assert_eq!(resp["ok"], true, "{resp}");
    assert_eq!(resp["data"]["mode"], "emulated");
    assert_eq!(resp["data"]["banner"], EMULATED_BANNER);
    let resp = t
        .ipc_as(
            &admin,
            &state,
            DB_GET_CONNECTION_MODE,
            vec![json!("rust_sql")],
        )
        .await;
    assert_eq!(resp["data"]["mode"], "emulated");

    let sqlite = Server {
        name: "sqlite".into(),
        client: "sqlite".into(),
        database: Some(":memory:".into()),
        ..Default::default()
    };
    let sqlite_id = save(sqlite);
    let live_state = WebIpcState::new(4);
    let resp = t
        .ipc_as(
            &admin,
            &live_state,
            DB_CONNECT,
            vec![json!(sqlite_id), json!(":memory:")],
        )
        .await;
    assert_eq!(resp["data"]["mode"], "live", "{resp}");
    assert!(resp["data"]["banner"].is_null());

    set_emulation_enabled(false);
}

#[test]
fn banner_text_matches_the_specification() {
    assert_eq!(
        EMULATED_BANNER,
        "EMULATED \u{2014} results are not from your server."
    );
}

fn assert_no_hostname_hook(dir: &Path) {
    for entry in std::fs::read_dir(dir).expect("read_dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            assert_no_hostname_hook(&path);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let src = std::fs::read_to_string(&path).expect("read");
            for needle in [
                "starts_with(\"invalid.\")",
                "\"255.255.255.255\"",
                "pg_sleep\")",
            ] {
                assert!(
                    !src.contains(needle),
                    "{} contains {needle}",
                    path.display()
                );
            }
        }
    }
}

/// The old hostname-based failure hook and the latency heuristic must not exist in `src/`.
#[test]
fn production_code_has_no_test_hooks() {
    assert_no_hostname_hook(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
}
