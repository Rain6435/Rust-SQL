//! Integration tests for concurrent multi-server/multi-database connections across tabs (Issue #36).

use rust_sql::adapters::DatabaseFacade;
use rust_sql::common::types::Server;
use rust_sql::core::params::QueryParams;
use rust_sql::gui::RustSqlGuiApp;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn sqlite_server(id: &str, name: &str, path: &std::path::Path) -> Server {
    Server {
        id: id.to_string(),
        name: name.to_string(),
        client: "sqlite".to_string(),
        database: Some(path.to_string_lossy().to_string()),
        ..Default::default()
    }
}

#[tokio::test]
async fn database_facade_supports_concurrent_named_sessions_and_clean_disconnect() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_a_path = dir.path().join("staging.sqlite");
    let db_b_path = dir.path().join("prod.sqlite");
    let db_a = db_a_path.to_string_lossy().to_string();
    let db_b = db_b_path.to_string_lossy().to_string();

    let mut facade = DatabaseFacade::new();
    facade
        .connect_named(
            "srv-staging",
            sqlite_server("srv-staging", "Staging", &db_a_path),
            Some(&db_a),
        )
        .await
        .expect("connect staging");
    facade
        .connect_named(
            "srv-prod",
            sqlite_server("srv-prod", "Prod", &db_b_path),
            Some(&db_b),
        )
        .await
        .expect("connect prod");
    assert_eq!(facade.active_named_session_count(), 2);

    // Create distinct data in each concurrent session.
    facade
        .execute_query_for_session(
            Some("srv-staging"),
            &db_a,
            "CREATE TABLE env(name TEXT); INSERT INTO env VALUES ('staging');",
            &QueryParams::new(),
        )
        .await
        .expect("seed staging");
    facade
        .execute_query_for_session(
            Some("srv-prod"),
            &db_b,
            "CREATE TABLE env(name TEXT); INSERT INTO env VALUES ('prod');",
            &QueryParams::new(),
        )
        .await
        .expect("seed prod");

    // Query both sessions concurrently and verify complete isolation.
    let res_a = facade
        .execute_query_for_session(
            Some("srv-staging"),
            &db_a,
            "SELECT name FROM env;",
            &QueryParams::new(),
        )
        .await
        .expect("query staging");
    let res_b = facade
        .execute_query_for_session(
            Some("srv-prod"),
            &db_b,
            "SELECT name FROM env;",
            &QueryParams::new(),
        )
        .await
        .expect("query prod");
    assert_eq!(res_a[0].rows[0]["name"], serde_json::json!("staging"));
    assert_eq!(res_b[0].rows[0]["name"], serde_json::json!("prod"));

    // Closing one session leaves the other active and usable.
    facade.disconnect_named("srv-staging").await;
    assert_eq!(facade.active_named_session_count(), 1);
    let res_b2 = facade
        .execute_query_for_session(
            Some("srv-prod"),
            &db_b,
            "SELECT name FROM env;",
            &QueryParams::new(),
        )
        .await
        .expect("prod still works");
    assert_eq!(res_b2[0].rows[0]["name"], serde_json::json!("prod"));
}

#[test]
fn gui_tabs_execute_against_separate_concurrent_sessions() {
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("rt"),
    );
    let dir = tempfile::tempdir().expect("tempdir");
    let db_a_path = dir.path().join("a.sqlite");
    let db_b_path = dir.path().join("b.sqlite");
    let db_a = db_a_path.to_string_lossy().to_string();
    let db_b = db_b_path.to_string_lossy().to_string();

    let mut app = RustSqlGuiApp::new(rt.clone());
    rt.block_on(async {
        let mut db = app.async_ops.db.lock().await;
        db.connect_named(
            "srv-a",
            sqlite_server("srv-a", "Alpha", &db_a_path),
            Some(&db_a),
        )
        .await
        .unwrap();
        db.connect_named(
            "srv-b",
            sqlite_server("srv-b", "Beta", &db_b_path),
            Some(&db_b),
        )
        .await
        .unwrap();
    });

    let tab_a = app
        .store
        .add_new_query_for_server("srv-a", "Alpha", "sqlite", &db_a, None);
    let tab_b = app
        .store
        .add_new_query_for_server("srv-b", "Beta", "sqlite", &db_b, None);

    app.store.select_query(tab_a);
    app.execute_sql_confirmed_for_test("SELECT 'from_alpha' AS origin;");
    app.store.select_query(tab_b);
    app.execute_sql_confirmed_for_test("SELECT 'from_beta' AS origin;");

    let deadline = Instant::now() + Duration::from_secs(5);
    while (app.store.queries.queries_by_id[&tab_a].is_executing
        || app.store.queries.queries_by_id[&tab_b].is_executing)
        && Instant::now() < deadline
    {
        app.drain_async_events_for_test();
        std::thread::sleep(Duration::from_millis(10));
    }

    assert_eq!(
        app.store.queries.queries_by_id[&tab_a]
            .results
            .as_ref()
            .unwrap()[0]
            .rows[0]["origin"],
        serde_json::json!("from_alpha")
    );
    assert_eq!(
        app.store.queries.queries_by_id[&tab_b]
            .results
            .as_ref()
            .unwrap()[0]
            .rows[0]["origin"],
        serde_json::json!("from_beta")
    );
}
