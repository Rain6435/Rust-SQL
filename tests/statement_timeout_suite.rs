//! Per-connection statement timeouts: a statement that runs past the connection's timeout is
//! stopped with a `StatementTimeout` error, on SQLite (interrupt watchdog) and on live
//! PostgreSQL (`statement_timeout`). Fast statements and connections without a timeout are
//! unaffected.

mod live_env;

use rust_sql::adapters::create_server;
use rust_sql::core::errors::DbCoreError;
use std::time::{Duration, Instant};

const SQLITE_SLOW: &str = "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c) \
                           SELECT count(*) FROM c";

#[tokio::test]
async fn sqlite_statement_past_the_timeout_fails_with_a_timeout_error() {
    let dir = tempfile::tempdir().unwrap();
    let mut srv = live_env::sqlite_server(&dir);
    srv.statement_timeout_secs = Some(1);
    let mut session = create_server(srv.clone()).unwrap();
    let conn = session.create_connection(srv.database.as_deref());
    conn.connect().await.unwrap();

    let started = Instant::now();
    let err = conn.execute_query(SQLITE_SLOW).await.unwrap_err();
    assert!(matches!(err, DbCoreError::StatementTimeout(_)), "{err}");
    assert!(err.to_string().contains("1s statement timeout"), "{err}");
    assert!(started.elapsed() < Duration::from_secs(15));

    // The cancellable path (used by the GUI) enforces the same timeout.
    let q = conn.query(SQLITE_SLOW).unwrap();
    let err = q.execute().await.unwrap_err();
    assert!(matches!(err, DbCoreError::StatementTimeout(_)), "{err}");

    // The connection is still usable afterwards.
    let rows = conn.execute_query("SELECT 7 AS n").await.unwrap();
    assert_eq!(rows[0].rows[0]["n"], 7);
}

#[tokio::test]
async fn sqlite_without_a_timeout_runs_normally() {
    let dir = tempfile::tempdir().unwrap();
    let srv = live_env::sqlite_server(&dir);
    assert_eq!(srv.statement_timeout(), None);
    assert_eq!(srv.statement_timeout_label(), "Timeout: none");
    let mut session = create_server(srv.clone()).unwrap();
    let conn = session.create_connection(srv.database.as_deref());
    conn.connect().await.unwrap();
    let rows = conn
        .execute_query(
            "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 1000) \
             SELECT count(*) AS n FROM c",
        )
        .await
        .unwrap();
    assert_eq!(rows[0].rows[0]["n"], 1000);
}

#[tokio::test]
async fn postgres_statement_timeout_is_set_on_the_session_and_enforced() {
    let Some(mut srv) = live_env::live_pg_server() else {
        return;
    };
    srv.statement_timeout_secs = Some(1);
    let mut session = create_server(srv.clone()).unwrap();
    let conn = session.create_connection(srv.database.as_deref());
    conn.connect().await.expect("live connect");

    let shown = conn.execute_query("SHOW statement_timeout").await.unwrap();
    assert_eq!(shown[0].rows[0]["statement_timeout"], "1s");

    let err = conn.execute_query("SELECT pg_sleep(5)").await.unwrap_err();
    assert!(matches!(err, DbCoreError::StatementTimeout(_)), "{err}");
    let q = conn.query("SELECT pg_sleep(5)").unwrap();
    let err = q.execute().await.unwrap_err();
    assert!(matches!(err, DbCoreError::StatementTimeout(_)), "{err}");

    let ok = conn.execute_query("SELECT 1 AS one").await.unwrap();
    assert_eq!(ok[0].rows[0]["one"], "1");
}

#[tokio::test]
async fn mysql_statement_timeout_enforces_non_select_statements_too() {
    // `SET SESSION MAX_EXECUTION_TIME` (what this connection also sets) only bounds a
    // top-level `SELECT`; a non-`SELECT` statement like `DO ...` is completely unbounded by
    // it, so only this crate's own `tokio::time::timeout`-based enforcement can stop it. (Using
    // `SELECT SLEEP(n)` here instead would be misleading: `SELECT` IS bounded by
    // `MAX_EXECUTION_TIME`, and on real MySQL an interrupted `SLEEP()` returns `1` and lets the
    // `SELECT` complete successfully rather than erroring, which races against and can mask
    // this crate's own enforcement.)
    let Some(mut srv) = live_env::live_server_from_env("mysql", "MYSQL", 3306) else {
        return;
    };
    srv.statement_timeout_secs = Some(1);
    let mut session = create_server(srv.clone()).unwrap();
    let conn = session.create_connection(srv.database.as_deref());
    conn.connect().await.expect("live connect");

    let started = Instant::now();
    let err = conn
        .execute_query("DO SLEEP(5)")
        .await
        .expect_err("a 5s SLEEP must not complete under a 1s statement timeout");
    assert!(matches!(err, DbCoreError::StatementTimeout(_)), "{err}");
    assert!(started.elapsed() < Duration::from_secs(4));

    let ok = conn.execute_query("SELECT 1 AS one").await.unwrap();
    assert_eq!(ok[0].rows[0]["one"], "1");
}
