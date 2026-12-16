//! Web IPC tests for `SERVERS_DISCOVER` and `SERVERS_PRELOAD`:
//! non-admins receive 403, admins can preload discovered local databases without duplicates,
//! and preloaded connections are recorded in the audit log.

mod support;

use axum::http::StatusCode;
use rust_sql::common::event::{SERVERS_DISCOVER, SERVERS_GET_ALL, SERVERS_PRELOAD};
use rust_sql::web::WebIpcState;
use serde_json::json;
use support::TestApp;

#[tokio::test]
async fn discovery_and_preload_require_admin_and_audit_added_connections() {
    let _g = support::lock().await;
    let t = TestApp::new();
    let admin = t.user("root", true);
    let bob = t.user("bob", false);
    let router = t.router();

    let (bob_cookie, bob_csrf) = support::session(&router, "bob").await;
    for ev in [SERVERS_DISCOVER, SERVERS_PRELOAD] {
        let resp = support::ipc_http(&router, Some(&bob_cookie), Some(&bob_csrf), ev, vec![]).await;
        assert_eq!(resp.status, StatusCode::FORBIDDEN, "{ev}: {}", resp.body);
    }

    let admin_sess = WebIpcState::new(4);
    let disc = t
        .ipc_as(&admin, &admin_sess, SERVERS_DISCOVER, vec![])
        .await;
    assert_eq!(disc["ok"], true, "{disc}");
    assert!(disc["data"]["discovered"].is_array());

    let candidate = json!([{
        "client": "postgresql",
        "host": "127.0.0.1",
        "port": 5432,
        "name": "Local PostgreSQL",
        "sslSupported": true,
        "defaultDatabase": "postgres",
        "defaultUser": "postgres"
    }]);

    let preloaded = t
        .ipc_as(
            &admin,
            &admin_sess,
            SERVERS_PRELOAD,
            vec![candidate.clone()],
        )
        .await;
    assert_eq!(preloaded["ok"], true, "{preloaded}");
    assert_eq!(preloaded["data"]["added"].as_array().unwrap().len(), 1);
    assert_eq!(preloaded["data"]["servers"].as_array().unwrap().len(), 1);

    // Repeating preload with the same endpoint must not create a duplicate.
    let second = t
        .ipc_as(&admin, &admin_sess, SERVERS_PRELOAD, vec![candidate])
        .await;
    assert_eq!(second["ok"], true, "{second}");
    assert_eq!(second["data"]["added"].as_array().unwrap().len(), 0);
    assert_eq!(second["data"]["servers"].as_array().unwrap().len(), 1);

    // Bob still sees nothing without an explicit grant.
    let bob_sess = WebIpcState::new(4);
    let bob_list = t.ipc_as(&bob, &bob_sess, SERVERS_GET_ALL, vec![]).await;
    assert_eq!(bob_list["data"], json!([]));

    let events = t.app.db.list_audit(10).unwrap();
    assert!(
        events.iter().any(|e| e.event_type == "connection_created"),
        "expected connection_created audit event: {events:?}"
    );
}
