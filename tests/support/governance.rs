//! Helpers for the governance suites: a granted user connected to an in-memory SQLite server.

use super::TestApp;
use rust_sql::common::event::*;
use rust_sql::common::types::{Server, SslConfig};
use rust_sql::core::servers;
use rust_sql::web::WebIpcState;
use serde_json::{json, Value};

pub fn save_sqlite(t: &TestApp) -> String {
    let srv = Server {
        name: "prod".into(),
        client: "sqlite".into(),
        database: Some(":memory:".into()),
        ssl: Some(SslConfig::Bool(false)),
        ..Default::default()
    };
    servers::add_sync(&srv, &*t.keys).unwrap().data.unwrap().id
}

pub async fn setup() -> (
    TestApp,
    rust_sql::core::appdb::User,
    rust_sql::core::appdb::User,
    String,
    WebIpcState,
) {
    let t = TestApp::new();
    let admin = t.user("root", true);
    let bob = t.user("bob", false);
    let id = save_sqlite(&t);
    let a = WebIpcState::new(4);
    t.ipc_as(&admin, &a, GRANTS_ADD, vec![json!(bob.id), json!(id)])
        .await;
    let s = WebIpcState::new(4);
    let conn = t
        .ipc_as(&bob, &s, DB_CONNECT, vec![json!(id), json!(":memory:")])
        .await;
    assert_eq!(conn["ok"], true, "{conn}");
    (t, admin, bob, id, s)
}

pub async fn set_policy(t: &TestApp, admin: &rust_sql::core::appdb::User, policy: Value) -> Value {
    let a = WebIpcState::new(4);
    t.ipc_as(admin, &a, POLICY_SET, vec![policy]).await
}

pub fn refused(resp: &Value, needle: &str) {
    let msg = resp["error"].as_str().unwrap_or("");
    assert!(
        msg.contains("Blocked by connection policy") && msg.contains(needle),
        "{resp}"
    );
}
