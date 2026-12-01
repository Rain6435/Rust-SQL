//! Persistent workspace storage for saved SQL bookmarks, open query tabs, and opt-in
//! execution history (`rust-sql.workspace.json` next to `rust-sql.json`, Issue #43).

use crate::core::bookmarks::{BookmarkManager, QueryHistoryEntry, SqlBookmark};
use crate::core::config::path as config_path;
use crate::state::{QueryState, QueryTab};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Serializable subset of an open [`QueryTab`] persisted across restarts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedTab {
    /// Tab display title.
    pub name: String,
    /// Target database name.
    pub database: String,
    /// Optional saved server ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_id: Option<String>,
    /// Optional server display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_name: Option<String>,
    /// Optional adapter/dialect key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    /// Optional backed `.sql` filename.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    /// SQL editor buffer text.
    pub query: String,
}

/// On-disk workspace snapshot stored alongside `rust-sql.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSnapshot {
    /// Schema version (currently `1`).
    #[serde(default = "default_version")]
    pub version: u32,
    /// Saved SQL bookmarks.
    #[serde(default)]
    pub bookmarks: Vec<SqlBookmark>,
    /// Open SQL editor tabs and buffers.
    #[serde(default)]
    pub tabs: Vec<PersistedTab>,
    /// Index of the active tab in `tabs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_tab_index: Option<usize>,
    /// Persisted execution history (only populated when `persistQueryHistory` is opted in).
    #[serde(default)]
    pub history: Vec<QueryHistoryEntry>,
}

fn default_version() -> u32 {
    1
}

/// Resolves the default workspace file path next to `rust-sql.json`.
pub fn workspace_path() -> PathBuf {
    PathBuf::from(config_path()).with_file_name("rust-sql.workspace.json")
}

/// Builds a [`WorkspaceSnapshot`] from the current [`BookmarkManager`] and [`QueryState`].
pub fn build_snapshot(
    bookmarks: &BookmarkManager,
    queries: &QueryState,
    persist_history: bool,
) -> WorkspaceSnapshot {
    let mut tabs = Vec::new();
    let mut active_tab_index = None;
    for (idx, qid) in queries.query_ids.iter().enumerate() {
        if let Some(tab) = queries.queries_by_id.get(qid) {
            if queries.current_query_id == Some(*qid) {
                active_tab_index = Some(idx);
            }
            tabs.push(PersistedTab {
                name: tab.name.clone(),
                database: tab.database.clone(),
                server_id: tab.server_id.clone(),
                server_name: tab.server_name.clone(),
                client: tab.client.clone(),
                filename: tab.filename.clone(),
                query: tab.query.clone(),
            });
        }
    }
    WorkspaceSnapshot {
        version: 1,
        bookmarks: bookmarks.bookmarks.clone(),
        tabs,
        active_tab_index,
        history: if persist_history {
            bookmarks.history.clone()
        } else {
            Vec::new()
        },
    }
}

/// Restores bookmarks, history (when `persist_history` is enabled), and open tabs from `snap`.
pub fn apply_snapshot(
    snap: WorkspaceSnapshot,
    bookmarks: &mut BookmarkManager,
    queries: &mut QueryState,
    persist_history: bool,
) {
    bookmarks.bookmarks = snap.bookmarks;
    if persist_history {
        bookmarks.history = snap.history;
    } else {
        bookmarks.history.clear();
    }
    if snap.tabs.is_empty() {
        return;
    }
    queries.query_ids.clear();
    queries.queries_by_id.clear();
    queries.last_created_id = 0;
    for pt in snap.tabs {
        queries.last_created_id += 1;
        let id = queries.last_created_id;
        queries.query_ids.push(id);
        queries.queries_by_id.insert(
            id,
            QueryTab {
                id,
                database: pt.database,
                name: pt.name,
                filename: pt.filename,
                is_executing: false,
                is_default_select: false,
                did_invalidate: true,
                query: pt.query,
                selected_query: String::new(),
                query_history: Vec::new(),
                results: None,
                error: None,
                copied: None,
                saved: None,
                is_canceling: false,
                result_items_per_page: queries.result_items_per_page,
                execution_time: None,
                page: None,
                server_id: pt.server_id,
                server_name: pt.server_name,
                client: pt.client,
                in_transaction: false,
                tx_aborted: false,
                auto_commit: true,
            },
        );
    }
    let active_idx = snap.active_tab_index.unwrap_or(0);
    queries.current_query_id = queries
        .query_ids
        .get(active_idx)
        .or_else(|| queries.query_ids.first())
        .copied();
}

/// Atomically writes `snapshot` to `path` (mode `0600` on Unix), stripping history unless opted in.
pub fn save_workspace_to(
    path: &Path,
    snapshot: &WorkspaceSnapshot,
    persist_history: bool,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Could not create workspace dir: {e}"))?;
    }
    let mut sanitized = snapshot.clone();
    if !persist_history {
        sanitized.history.clear();
    }
    let json = serde_json::to_string_pretty(&sanitized)
        .map_err(|e| format!("Could not serialize workspace: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, &json).map_err(|e| format!("Could not write workspace temp file: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, path).map_err(|e| format!("Could not commit workspace file: {e}"))?;
    Ok(())
}

/// Loads a [`WorkspaceSnapshot`] from `path`, returning an empty snapshot if the file does not exist.
pub fn load_workspace_from(path: &Path) -> Result<WorkspaceSnapshot, String> {
    if !path.exists() {
        return Ok(WorkspaceSnapshot::default());
    }
    let text = fs::read_to_string(path).map_err(|e| format!("Could not read workspace: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("Could not parse workspace JSON: {e}"))
}
