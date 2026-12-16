//! `SERVERS_TEST`: admin-only connection check that never uses the caller's own connection.

mod support;

use rust_sql::common::event::*;
use rust_sql::common::types::{Server, SslConfig};
use rust_sql::core::servers;
use rust_sql::web::WebIpcState;
use serde_json::json;
use support::TestApp;

fn save(t: &TestApp, name: &str, client: &str, host: Option<&str>, port: Option<u32>) -> String {
    let srv = Server {
        name: name.into(),
        client: client.into(),
        host: host.map(str::to_string),
        port,
        database: Some(":memory:".into()),
        ssl: Some(SslConfig::Bool(false)),
        ..Default::default()
    };
    servers::add_sync(&srv, &*t.keys).unwrap().data.unwrap().id
}

#[tokio::test]
async fn admins_can_test_connections_and_failures_are_reported_and_audited() {
    let _g = support::lock().await;
    let t = TestApp::new();
    let admin = t.user("root", true);
    let bob = t.user("bob", false);
    let good = save(&t, "mem", "sqlite", None, None);
    // Nothing listens on port 9 of the loopback interface.
    let bad = save(&t, "down", "postgresql", Some("127.0.0.1"), Some(9));
    let s = WebIpcState::new(4);

    let ok = t.ipc_as(&admin, &s, SERVERS_TEST, vec![json!(good)]).await;
    assert_eq!(ok["data"]["ok"], true, "{ok}");
    // The test used a throwaway connection, not the session's.
    assert!(s.connected_server().is_none());

    let down = t.ipc_as(&admin, &s, SERVERS_TEST, vec![json!(bad)]).await;
    assert_eq!(down["ok"], false, "{down}");
    assert!(
        down["error"]
            .as_str()
            .unwrap()
            .contains("Could not connect"),
        "{down}"
    );

    let missing = t
        .ipc_as(&admin, &s, SERVERS_TEST, vec![json!("nope")])
        .await;
    assert!(
        missing["error"].as_str().unwrap().contains("not found"),
        "{missing}"
    );
    let denied = t.ipc_as(&bob, &s, SERVERS_TEST, vec![json!(good)]).await;
    assert!(
        denied["error"].as_str().unwrap().contains("Access denied"),
        "{denied}"
    );

    let audit = t.app.db.list_audit(50).unwrap();
    let tests: Vec<_> = audit
        .iter()
        .filter(|a| a.event_type == "connection_tested")
        .collect();
    assert_eq!(tests.len(), 2);
    assert!(tests
        .iter()
        .any(|a| a.outcome == "success" && a.connection_id.as_deref() == Some(good.as_str())));
    assert!(tests
        .iter()
        .any(|a| a.outcome == "failure" && a.connection_id.as_deref() == Some(bad.as_str())));
}
