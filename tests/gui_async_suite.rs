//! Non-blocking Desktop GUI async dispatcher tests (Issue #34):
//! verifies that queries, metadata fetches, and query cancellation run on the Tokio
//! runtime and stream events back to [`RustSqlGuiApp`] without blocking the UI thread.

use rust_sql::common::types::Server;
use rust_sql::gui::RustSqlGuiApp;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn temp_sqlite_server(name: &str) -> (tempfile::TempDir, Server) {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("gui_async.sqlite");
    let srv = Server {
        id: format!("srv-{name}"),
        name: name.to_string(),
        client: "sqlite".to_string(),
        database: Some(db_path.to_string_lossy().to_string()),
        ..Default::default()
    };
    (dir, srv)
}

#[test]
fn gui_async_bridge_executes_query_and_streams_events_without_blocking() {
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime"),
    );
    let (_dir, srv) = temp_sqlite_server("query");
    let db_name = srv.database.clone().unwrap();

    let mut app = RustSqlGuiApp::new(rt.clone());
    // Connect directly on the async facade so the test does not depend on config files.
    rt.block_on(async {
        let mut db = app.async_ops.db.lock().await;
        db.connect(srv.clone(), Some(&db_name))
            .await
            .expect("connect sqlite");
    });
    app.store.connections.server = Some(srv);
    app.store.connections.connected = true;
    app.store.add_new_query(&db_name, None);

    let tab_id = app.store.queries.current_query_id.expect("tab id");
    // Dispatching the query must return immediately without blocking.
    let start = Instant::now();
    app.store
        .update_query_if_needed("SELECT 42 AS answer;", None, None);
    let sql = app.store.current_query().unwrap().query.clone();
    app.execute_sql_confirmed_for_test(&sql);
    assert!(
        start.elapsed() < Duration::from_millis(200),
        "dispatching query must not block the UI thread"
    );
    assert!(
        app.store.queries.queries_by_id[&tab_id].is_executing,
        "tab should immediately enter is_executing state"
    );

    // Wait for the background event to arrive and apply it.
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.store.queries.queries_by_id[&tab_id].is_executing && Instant::now() < deadline {
        app.drain_async_events_for_test();
        std::thread::sleep(Duration::from_millis(10));
    }

    let tab = &app.store.queries.queries_by_id[&tab_id];
    assert!(!tab.is_executing, "query should finish");
    assert!(tab.error.is_none(), "unexpected error: {:?}", tab.error);
    let results = tab.results.as_ref().expect("results");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].rows[0]["answer"], serde_json::json!(42));
}

#[test]
fn gui_async_bridge_cancels_in_flight_query_without_blocking() {
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime"),
    );
    let (_dir, srv) = temp_sqlite_server("cancel");
    let db_name = srv.database.clone().unwrap();

    let mut app = RustSqlGuiApp::new(rt.clone());
    rt.block_on(async {
        let mut db = app.async_ops.db.lock().await;
        db.connect(srv.clone(), Some(&db_name))
            .await
            .expect("connect sqlite");
    });
    app.store.connections.server = Some(srv);
    app.store.connections.connected = true;
    app.store.add_new_query(&db_name, None);
    let tab_id = app.store.queries.current_query_id.expect("tab id");

    // Heavy recursive CTE that takes long enough to cancel mid-flight.
    let slow_sql = "WITH RECURSIVE cnt(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM cnt WHERE x < 50000000) SELECT sum(x) FROM cnt;";
    app.execute_sql_confirmed_for_test(slow_sql);
    assert!(app.store.queries.queries_by_id[&tab_id].is_executing);

    // Give the background task a brief moment to register its cancel handle, then cancel.
    std::thread::sleep(Duration::from_millis(30));
    let cancel_start = Instant::now();
    app.cancel_query_for_test(tab_id);
    assert!(
        cancel_start.elapsed() < Duration::from_millis(200),
        "cancel must not block the UI thread"
    );

    let deadline = Instant::now() + Duration::from_secs(5);
    while app.store.queries.queries_by_id[&tab_id].is_executing && Instant::now() < deadline {
        app.drain_async_events_for_test();
        std::thread::sleep(Duration::from_millis(10));
    }

    let tab = &app.store.queries.queries_by_id[&tab_id];
    assert!(!tab.is_executing, "canceled query must terminate promptly");
}
