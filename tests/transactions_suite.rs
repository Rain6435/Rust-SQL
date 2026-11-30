//! Tests for explicit transaction controls and state tracking (Issue #42).

use rust_sql::common::types::Server;
use rust_sql::gui::modal_tx::update_tx_state_from_sql;
use rust_sql::gui::RustSqlGuiApp;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
fn tx_state_transitions_track_begin_commit_rollback_and_aborted() {
    let (mut in_tx, mut aborted) = (false, false);

    update_tx_state_from_sql("BEGIN;", &mut in_tx, &mut aborted, false, "");
    assert!(in_tx && !aborted);

    // Simulated PostgreSQL 25P02 aborted transaction error
    update_tx_state_from_sql(
        "SELECT 1/0;",
        &mut in_tx,
        &mut aborted,
        true,
        "ERROR: current transaction is aborted (SQLSTATE 25P02)",
    );
    assert!(in_tx && aborted);

    // ROLLBACK TO SAVEPOINT keeps transaction open
    update_tx_state_from_sql(
        "ROLLBACK TO SAVEPOINT sp1;",
        &mut in_tx,
        &mut aborted,
        false,
        "",
    );
    assert!(in_tx);

    // Full ROLLBACK clears both flags
    update_tx_state_from_sql("ROLLBACK;", &mut in_tx, &mut aborted, false, "");
    assert!(!in_tx && !aborted);

    update_tx_state_from_sql("START TRANSACTION;", &mut in_tx, &mut aborted, false, "");
    assert!(in_tx);
    update_tx_state_from_sql("COMMIT;", &mut in_tx, &mut aborted, false, "");
    assert!(!in_tx && !aborted);
}

#[test]
fn gui_manual_transaction_begin_insert_rollback_discards_rows() {
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("tx.sqlite");
    let db_name = db_path.to_string_lossy().to_string();
    let srv = Server {
        id: "srv-tx".into(),
        name: "TX SQLite".into(),
        client: "sqlite".into(),
        database: Some(db_name.clone()),
        ..Default::default()
    };

    let mut app = RustSqlGuiApp::new(rt.clone());
    rt.block_on(async {
        let mut db = app.async_ops.db.lock().await;
        db.connect_named("srv-tx", srv.clone(), Some(&db_name))
            .await
            .unwrap();
    });
    let tab_id =
        app.store
            .add_new_query_for_server("srv-tx", "TX SQLite", "sqlite", &db_name, None);

    let run = |app: &mut RustSqlGuiApp, sql: &str| {
        app.execute_sql_confirmed_for_test(sql);
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.store.queries.queries_by_id[&tab_id].is_executing && Instant::now() < deadline {
            app.drain_async_events_for_test();
            std::thread::sleep(Duration::from_millis(10));
        }
    };

    run(&mut app, "CREATE TABLE t(x INT);");
    run(&mut app, "BEGIN;");
    assert!(app.store.queries.queries_by_id[&tab_id].in_transaction);
    run(&mut app, "INSERT INTO t VALUES (100);");
    run(&mut app, "ROLLBACK;");
    assert!(!app.store.queries.queries_by_id[&tab_id].in_transaction);

    run(&mut app, "SELECT COUNT(*) AS cnt FROM t;");
    let rows = &app.store.queries.queries_by_id[&tab_id]
        .results
        .as_ref()
        .unwrap()[0]
        .rows;
    assert_eq!(rows[0]["cnt"], serde_json::json!(0));
}
