//! Query governance for the web server: per-connection policies, enforced on every path that
//! runs SQL, plus the admin events that edit them.
//!
//! Policies apply to every account, administrators included, so a production database stays
//! read-only for everyone until an administrator changes the policy (which is audited).
//! A refused statement is audited as `access_denied` and answered with 403.

use crate::common::event::*;
use crate::core::appdb::{AuditEvent, AuditKind, ConnectionPolicy};
use crate::core::governance::{check, BLOCKABLE_STATEMENTS};
use crate::core::safety::SqlDialect;
use crate::core::servers;
use crate::web::{IpcCtx, IpcResponse};
use serde_json::{json, Value};

/// The policy for the session's connected server, if it restricts anything.
pub fn active_policy(ctx: &IpcCtx<'_>, conn_id: &str) -> Option<ConnectionPolicy> {
    ctx.app
        .db
        .get_policy(conn_id)
        .ok()
        .flatten()
        .filter(|p| !p.is_unrestricted())
}

/// The checks every statement runner shares: the session's Read-Only switch, then the policy.
pub async fn guard(ctx: &IpcCtx<'_>, conn_id: &str, sql: &str) -> Option<IpcResponse> {
    if let Some(r) = crate::web::ipc_db_readonly::check_web_read_only(ctx.session, sql) {
        return Some(r);
    }
    enforce(ctx, conn_id, sql).await
}

/// Refuses `sql` (403, audited) when the connection's policy forbids it.
///
/// Locks the session's database handle, so callers that already hold it use [`enforce_with_key`].
pub async fn enforce(ctx: &IpcCtx<'_>, conn_id: &str, sql: &str) -> Option<IpcResponse> {
    active_policy(ctx, conn_id)?;
    let key = ctx
        .session
        .db
        .lock()
        .await
        .adapter_key()
        .unwrap_or_default()
        .to_string();
    enforce_with_key(ctx, conn_id, sql, &key)
}

/// Like [`enforce`], with the adapter key (`postgresql`, `mysql`, ...) supplied by the caller.
pub fn enforce_with_key(
    ctx: &IpcCtx<'_>,
    conn_id: &str,
    sql: &str,
    adapter_key: &str,
) -> Option<IpcResponse> {
    let policy = active_policy(ctx, conn_id)?;
    match check(&policy, sql, SqlDialect::from_adapter_key(adapter_key)) {
        Ok(()) => None,
        Err(reason) => Some(ctx.deny(&reason, Some(conn_id))),
    }
}

/// Truncates every result's rows to the policy's row cap and flags the response.
pub fn cap_rows(policy: Option<&ConnectionPolicy>, value: &mut Value) {
    let Some(cap) = policy.and_then(|p| p.max_rows).map(|n| n as usize) else {
        return;
    };
    let Some(results) = value.as_array_mut() else {
        return;
    };
    for r in results {
        if let Some(rows) = r.get_mut("rows").and_then(Value::as_array_mut) {
            if rows.len() > cap {
                rows.truncate(cap);
                r["truncatedTo"] = json!(cap);
            }
        }
    }
}

/// Applies the connection policy's row cap to serializable statement results.
pub fn capped<T: serde::Serialize>(ctx: &IpcCtx<'_>, conn_id: &str, results: T) -> Value {
    let mut value = serde_json::to_value(results).unwrap_or(Value::Null);
    cap_rows(active_policy(ctx, conn_id).as_ref(), &mut value);
    value
}

fn require_known_connection(id: &str) -> Result<(), IpcResponse> {
    let all = servers::get_all_sync().map_err(IpcResponse::err)?;
    if all.iter().any(|s| s.id == id) {
        Ok(())
    } else {
        Err(IpcResponse::not_found("Saved connection not found"))
    }
}

/// Handles `POLICY_LIST`, `POLICY_SET`, and `POLICY_CURRENT`, returning `None` for other events.
pub async fn handle_policy_ipc(
    ctx: &IpcCtx<'_>,
    event: &str,
    args: &[Value],
) -> Option<IpcResponse> {
    match event {
        POLICY_CURRENT => {
            let id = match ctx.require_connected() {
                Ok(id) => id,
                Err(r) => return Some(r),
            };
            let policy = active_policy(ctx, &id);
            Some(IpcResponse::success(json!({
                "policy": policy,
                "summary": policy.as_ref().map(ConnectionPolicy::summary),
            })))
        }
        POLICY_LIST => {
            if let Err(r) = ctx.require_admin(event) {
                return Some(r);
            }
            Some(match ctx.app.db.list_policies() {
                Ok(policies) => IpcResponse::success(json!({
                    "policies": policies,
                    "statementTypes": BLOCKABLE_STATEMENTS.iter().map(|k| k.as_str()).collect::<Vec<_>>(),
                })),
                Err(e) => IpcResponse::err(e.to_string()),
            })
        }
        POLICY_SET => Some(set_policy(ctx, args)),
        _ => None,
    }
}

fn set_policy(ctx: &IpcCtx<'_>, args: &[Value]) -> IpcResponse {
    if let Err(r) = ctx.require_admin(POLICY_SET) {
        return r;
    }
    let incoming: ConnectionPolicy = match args.first().cloned().map(serde_json::from_value) {
        Some(Ok(p)) => p,
        Some(Err(e)) => return IpcResponse::err(format!("Invalid policy: {e}")),
        None => return IpcResponse::err("Missing policy"),
    };
    if let Err(r) = require_known_connection(incoming.connection_id.trim()) {
        return r;
    }
    match ctx.app.db.set_policy(&incoming, Some(ctx.user.id)) {
        Ok(saved) => {
            ctx.app.audit(
                AuditEvent::new(AuditKind::PolicyUpdated, &ctx.actor())
                    .connection(saved.connection_id.clone())
                    .detail(saved.summary()),
            );
            IpcResponse::success(saved)
        }
        Err(e) => IpcResponse::err(e.to_string()),
    }
}
