//! Tests for persisting open query tabs, SQL bookmarks, and opt-in execution history (Issue #43).

use rust_sql::core::bookmarks::BookmarkManager;
use rust_sql::core::history::{ExecutionRecord, HistoryPolicy};
use rust_sql::core::workspace::{
    apply_snapshot, build_snapshot, load_workspace_from, save_workspace_to,
};
use rust_sql::state::AppStore;

#[test]
fn workspace_persists_bookmarks_and_tabs_and_respects_history_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rust-sql.workspace.json");

    let mut store = AppStore::new();
    store.bookmark_manager.add_bookmark(
        "Active Users",
        "SELECT * FROM users WHERE active = 1;",
        vec!["ops".into()],
        Some("postgresql".into()),
    );
    let tab1 = store.add_new_query_for_server("s1", "Prod", "postgresql", "appdb", None);
    store.update_query_if_needed("SELECT 1;", None, None);
    let tab2 = store.add_new_query_for_server("s2", "Local", "sqlite", "local.db", None);
    store.update_query_if_needed("SELECT 2;", None, None);
    store.select_query(tab1);

    // Record one normal query and one excluded-from-history query.
    let allowed = HistoryPolicy {
        excluded: false,
        store_bound_values: false,
    };
    let excluded = HistoryPolicy {
        excluded: true,
        store_bound_values: true,
    };
    store.bookmark_manager.record_execution(
        allowed,
        ExecutionRecord {
            database: "appdb",
            sql: "SELECT * FROM users WHERE id = :id",
            display_sql: None,
            duration_ms: 12,
            row_count: 1,
            error: None,
        },
    );
    store.bookmark_manager.record_execution(
        excluded,
        ExecutionRecord {
            database: "secret_db",
            sql: "SELECT secret FROM vault",
            display_sql: None,
            duration_ms: 5,
            row_count: 1,
            error: None,
        },
    );

    // 1. Default (persist_history = false): saves bookmarks and tabs, strips history.
    let snap_no_hist = build_snapshot(&store.bookmark_manager, &store.queries, false);
    save_workspace_to(&path, &snap_no_hist, false).unwrap();

    let loaded = load_workspace_from(&path).unwrap();
    assert_eq!(loaded.bookmarks.len(), 1);
    assert_eq!(loaded.bookmarks[0].title, "Active Users");
    assert_eq!(loaded.tabs.len(), 2);
    assert_eq!(loaded.tabs[0].query, "SELECT 1;");
    assert_eq!(loaded.tabs[1].query, "SELECT 2;");
    assert_eq!(loaded.active_tab_index, Some(0));
    assert!(
        loaded.history.is_empty(),
        "history must not be persisted unless opted in"
    );

    // 2. Opt-in (persist_history = true): persists allowed history while excluding secret_db.
    let snap_with_hist = build_snapshot(&store.bookmark_manager, &store.queries, true);
    save_workspace_to(&path, &snap_with_hist, true).unwrap();
    let loaded2 = load_workspace_from(&path).unwrap();
    assert_eq!(loaded2.history.len(), 1);
    assert_eq!(loaded2.history[0].database, "appdb");
    assert!(loaded2.history[0].display_sql.is_none());

    // Restore into a fresh AppStore
    let mut fresh_bm = BookmarkManager::new();
    let mut fresh_store = AppStore::new();
    apply_snapshot(loaded2, &mut fresh_bm, &mut fresh_store.queries, true);
    assert_eq!(fresh_bm.bookmarks.len(), 1);
    assert_eq!(fresh_bm.history.len(), 1);
    assert_eq!(fresh_store.queries.query_ids.len(), 2);
    assert_eq!(fresh_store.current_query().unwrap().query, "SELECT 1;");
    let _ = tab2;
}
