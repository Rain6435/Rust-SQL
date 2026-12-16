//! Query governance enforcement: read-only and statement rules hold on every path, for admins too.

mod support;

use rust_sql::common::event::*;
use rust_sql::web::WebIpcState;
use serde_json::{json, Value};
use support::governance::{refused, set_policy, setup};

#[tokio::test]
async fn read_only_policy_blocks_writes_on_every_path_and_audits_them() {
    let _g = support::lock().await;
    let (t, admin, bob, id, s) = setup().await;
    let seed = t
        .ipc_as(
            &bob,
            &s,
            DB_EXECUTE_QUERY,
            vec![
                json!(":memory:"),
                json!("CREATE TABLE t (a INT); INSERT INTO t VALUES (1)"),
            ],
        )
        .await;
    assert_eq!(seed["ok"], true, "{seed}");
    let saved = set_policy(&t, &admin, json!({ "connectionId": id, "readOnly": true })).await;
    assert_eq!(saved["ok"], true, "{saved}");

    let ok = t
        .ipc_as(
            &bob,
            &s,
            DB_EXECUTE_QUERY,
            vec![json!(":memory:"), json!("SELECT * FROM t")],
        )
        .await;
    assert_eq!(ok["ok"], true, "{ok}");
    let write = json!("INSERT INTO t VALUES (2)");
    for (event, args) in [
        (DB_EXECUTE_QUERY, vec![json!(":memory:"), write.clone()]),
        (
            DB_EXECUTE_PAGED,
            vec![json!(":memory:"), write.clone(), Value::Null, Value::Null],
        ),
        (
            DB_CREATE_CANCELLABLE_QUERY,
            vec![json!(":memory:"), json!(1), write.clone()],
        ),
        (DB_TRUNCATE_ALL_TABLES, vec![json!(":memory:")]),
    ] {
        let r = t.ipc_as(&bob, &s, event, args).await;
        assert_eq!(r["status"].as_u64().unwrap_or(403), 403);
        refused(&r, "read-only");
    }
    let import = t
        .ipc_as(
            &bob,
            &s,
            DB_IMPORT_RUN,
            vec![
                json!(":memory:"),
                json!("t"),
                Value::Null,
                json!("x.csv"),
                json!("a\n5\n"),
                json!(["a"]),
                json!(true),
            ],
        )
        .await;
    refused(&import, "read-only");
    // Nothing was written.
    let rows = t
        .ipc_as(
            &bob,
            &s,
            DB_EXECUTE_QUERY,
            vec![json!(":memory:"), json!("SELECT COUNT(*) AS n FROM t")],
        )
        .await;
    assert_eq!(rows["data"][0]["rows"][0]["n"], 1, "{rows}");
    let denied = t
        .app
        .db
        .list_audit(50)
        .unwrap()
        .into_iter()
        .filter(|a| {
            a.event_type == "access_denied" && a.connection_id.as_deref() == Some(id.as_str())
        })
        .count();
    assert_eq!(denied, 5);
    // The policy binds administrators as well.
    let a = WebIpcState::new(4);
    t.ipc_as(&admin, &a, DB_CONNECT, vec![json!(id), json!(":memory:")])
        .await;
    let r = t
        .ipc_as(
            &admin,
            &a,
            DB_EXECUTE_QUERY,
            vec![json!(":memory:"), json!("DROP TABLE t")],
        )
        .await;
    refused(&r, "read-only");
}

#[tokio::test]
async fn destructive_and_statement_rules_are_structural() {
    let _g = support::lock().await;
    let (t, admin, bob, id, s) = setup().await;
    t.ipc_as(
        &bob,
        &s,
        DB_EXECUTE_QUERY,
        vec![
            json!(":memory:"),
            json!("CREATE TABLE t (a INT); INSERT INTO t VALUES (1),(2)"),
        ],
    )
    .await;
    set_policy(&t, &admin, json!({ "connectionId": id, "blockDestructive": true, "blockedStatements": ["create_table"] })).await;
    let run = |sql: &'static str| {
        t.ipc_as(
            &bob,
            &s,
            DB_EXECUTE_QUERY,
            vec![json!(":memory:"), json!(sql)],
        )
    };
    assert_eq!(run("UPDATE t SET a = 5 WHERE a = 1").await["ok"], true);
    assert_eq!(
        run("SELECT 'DELETE FROM t'; -- DROP TABLE t").await["ok"],
        true
    );
    refused(&run("DELETE FROM t").await, "destructive");
    refused(&run("/* hidden */ DROP TABLE t").await, "destructive");
    refused(&run("CREATE TABLE u (b INT)").await, "CREATE_TABLE");
    refused(&run("SELECT 1; DELETE FROM t").await, "destructive");
}
