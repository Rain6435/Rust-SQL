//! Admin audit log: server-side filters, paging, and argument validation.

mod support;

use rust_sql::common::event::*;
use rust_sql::web::WebIpcState;
use serde_json::json;
use support::TestApp;

#[tokio::test]
async fn admins_can_filter_and_page_the_audit_log() {
    let _g = support::lock().await;
    let t = TestApp::new();
    let admin = t.user("root", true);
    let bob = t.user("bob", false);
    let s = WebIpcState::new(4);
    // Two refused requests by bob, then an admin-only listing of just those.
    for _ in 0..2 {
        t.ipc_as(&bob, &s, USERS_LIST, vec![]).await;
    }
    let filter = json!({ "eventType": "access_denied", "username": "bob" });
    let rows = t
        .ipc_as(&admin, &s, AUDIT_LIST, vec![json!(50), filter])
        .await;
    let rows = rows["data"].as_array().expect("rows");
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows.iter().all(|r| r["username"] == "bob"));
    // Paging: ask only for rows older than the newest match.
    let newest = rows[0]["id"].as_i64().unwrap();
    let older = json!({ "eventType": "access_denied", "beforeId": newest });
    let page = t
        .ipc_as(&admin, &s, AUDIT_LIST, vec![json!(50), older])
        .await;
    assert_eq!(page["data"].as_array().unwrap().len(), 1);
    // Bad filters are rejected rather than ignored.
    let bad = t
        .ipc_as(
            &admin,
            &s,
            AUDIT_LIST,
            vec![json!(5), json!({ "beforeId": "x" })],
        )
        .await;
    assert!(
        bad["error"]
            .as_str()
            .unwrap_or("")
            .contains("Invalid audit filter"),
        "{bad}"
    );
    let kinds = t.ipc_as(&admin, &s, AUDIT_KINDS, vec![]).await;
    assert!(kinds["data"]["eventTypes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|k| k == "query_executed"));
}
