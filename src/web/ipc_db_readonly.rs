//! Web UI Read-Only mode IPC handlers and AST safety guard (Issue #48).

use crate::web::{IpcResponse, WebIpcState};
use serde_json::Value;

/// Handles `WEB_GET_READ_ONLY` and `WEB_SET_READ_ONLY` IPC events.
pub async fn handle_read_only_ipc(
    state: &WebIpcState,
    event: &str,
    args: &[Value],
) -> Option<IpcResponse> {
    if event == "WEB_GET_READ_ONLY" {
        return Some(IpcResponse::success(serde_json::json!({
            "readOnly": state.is_read_only()
        })));
    }
    if event == "WEB_SET_READ_ONLY" {
        let enabled = args.first().and_then(|v| v.as_bool()).unwrap_or(false);
        state.set_read_only(enabled);
        let mut db = state.db.lock().await;
        if let Err(e) = db.set_read_only(enabled).await {
            return Some(IpcResponse::err(e));
        }
        return Some(IpcResponse::success(serde_json::json!({
            "readOnly": enabled
        })));
    }
    None
}

/// Blocks non-read-only queries when Web session Read-Only mode is enabled.
pub fn check_web_read_only(state: &WebIpcState, query_text: &str) -> Option<IpcResponse> {
    if state.is_read_only() {
        let report = crate::core::safety::analyze_query_safety(query_text, true);
        if !report.is_read_only_safe {
            return Some(IpcResponse::err(
                "Query blocked: Read-Only mode is enabled for this Web session.",
            ));
        }
    }
    None
}

/// Extracts `(database, table, schema)` from IPC args.
pub fn db_table_schema(args: &[Value]) -> (String, String, Option<String>) {
    (
        crate::web::str_arg(args, 0).unwrap_or_default(),
        crate::web::str_arg(args, 1).unwrap_or_default(),
        crate::web::str_arg(args, 2),
    )
}
