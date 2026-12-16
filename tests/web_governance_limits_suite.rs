//! Query governance limits and administration: row caps, policy editing, and session Read-Only.

mod support;

use rust_sql::common::event::*;
use rust_sql::web::WebIpcState;
use serde_json::{json, Value};
use support::governance::{set_policy, setup};

#[tokio::test]
async fn row_cap_applies_to_plain_and_paged_queries() {
    let _g = support::lock().await;
    let (t, admin, bob, id, s) = setup().await;
    t.ipc_as(
        &bob,
        &s,
        DB_EXECUTE_QUERY,
        vec![
            json!(":memory:"),
            json!("CREATE TABLE t (a INT); INSERT INTO t VALUES (1),(2),(3),(4),(5),(6),(7),(8)"),
        ],
    )
    .await;
    set_policy(&t, &admin, json!({ "connectionId": id, "maxRows": 5 })).await;

    let plain = t
        .ipc_as(
            &bob,
            &s,
            DB_EXECUTE_QUERY,
            vec![json!(":memory:"), json!("SELECT * FROM t")],
        )
        .await;
    assert_eq!(
        plain["data"][0]["rows"].as_array().unwrap().len(),
        5,
        "{plain}"
    );
    assert_eq!(plain["data"][0]["truncatedTo"], 5);

    let page = |offset: u64| {
        t.ipc_as(
            &bob,
            &s,
            DB_EXECUTE_PAGED,
            vec![
                json!(":memory:"),
                json!("SELECT * FROM t ORDER BY a"),
                Value::Null,
                json!({ "offset": offset, "pageSize": 3 }),
            ],
        )
    };
    let p1 = page(0).await;
    assert_eq!(
        p1["data"]["results"][0]["rows"].as_array().unwrap().len(),
        3,
        "{p1}"
    );
    let next = p1["data"]["page"]["next"]["offset"]
        .as_u64()
        .expect("a second page");
    let p2 = page(next).await;
    assert_eq!(
        p2["data"]["results"][0]["rows"].as_array().unwrap().len(),
        2,
        "{p2}"
    );
    assert!(
        p2["data"]["page"]["next"].is_null(),
        "paging must stop at the cap: {p2}"
    );
    let p3 = page(5).await;
    assert!(
        p3["error"]
            .as_str()
            .unwrap_or("")
            .contains("Row limit reached"),
        "{p3}"
    );
}

#[tokio::test]
async fn only_admins_edit_policies_and_changes_are_validated_audited_and_visible() {
    let _g = support::lock().await;
    let (t, admin, bob, id, s) = setup().await;
    let denied = t
        .ipc_as(
            &bob,
            &s,
            POLICY_SET,
            vec![json!({ "connectionId": id, "readOnly": true })],
        )
        .await;
    assert!(
        denied["error"].as_str().unwrap().contains("Access denied"),
        "{denied}"
    );
    let list_denied = t.ipc_as(&bob, &s, POLICY_LIST, vec![]).await;
    assert!(list_denied["error"]
        .as_str()
        .unwrap()
        .contains("Access denied"));

    for bad in [
        json!({ "connectionId": "nope", "readOnly": true }),
        json!({ "connectionId": id, "maxRows": 0 }),
        json!({ "connectionId": id, "blockedStatements": ["DROP TABLE;"] }),
        json!({ "connectionId": id, "readOnly": "yes" }),
    ] {
        let r = set_policy(&t, &admin, bad.clone()).await;
        assert_eq!(r["ok"], false, "{bad} => {r}");
    }

    assert_eq!(
        set_policy(
            &t,
            &admin,
            json!({ "connectionId": id, "readOnly": true, "maxRows": 100 })
        )
        .await["ok"],
        true
    );
    let current = t.ipc_as(&bob, &s, POLICY_CURRENT, vec![]).await;
    assert_eq!(
        current["data"]["summary"], "read-only; max 100 rows",
        "{current}"
    );
    let listed = t
        .ipc_as(&admin, &WebIpcState::new(4), POLICY_LIST, vec![])
        .await;
    assert_eq!(listed["data"]["policies"].as_array().unwrap().len(), 1);
    assert!(listed["data"]["statementTypes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|k| k == "DROP_TABLE"));

    assert_eq!(
        set_policy(&t, &admin, json!({ "connectionId": id })).await["ok"],
        true
    );
    let cleared = t.ipc_as(&bob, &s, POLICY_CURRENT, vec![]).await;
    assert!(cleared["data"]["policy"].is_null(), "{cleared}");
    let audit = t.app.db.list_audit(50).unwrap();
    let changes: Vec<_> = audit
        .iter()
        .filter(|a| a.event_type == "policy_updated")
        .collect();
    assert_eq!(changes.len(), 2);
    assert!(changes
        .iter()
        .any(|a| a.detail.as_deref() == Some("read-only; max 100 rows")));
}

#[tokio::test]
async fn session_read_only_mode_also_guards_paged_queries() {
    let _g = support::lock().await;
    let (t, _admin, bob, _id, s) = setup().await;
    t.ipc_as(
        &bob,
        &s,
        DB_EXECUTE_QUERY,
        vec![json!(":memory:"), json!("CREATE TABLE t (a INT)")],
    )
    .await;
    assert_eq!(
        t.ipc_as(&bob, &s, "WEB_SET_READ_ONLY", vec![json!(true)])
            .await["ok"],
        true
    );
    let r = t
        .ipc_as(
            &bob,
            &s,
            DB_EXECUTE_PAGED,
            vec![
                json!(":memory:"),
                json!("INSERT INTO t VALUES (1)"),
                Value::Null,
                Value::Null,
            ],
        )
        .await;
    assert!(
        r["error"].as_str().unwrap_or("").contains("Read-Only mode"),
        "{r}"
    );
}
