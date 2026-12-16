//! `SERVERS_TEST`: checks that a saved connection works, without touching the caller's session.
//!
//! Admin only. Opens a throwaway connection with the saved (decrypted) profile, confirms it is a
//! live driver rather than an emulated one, and closes it. Success and failure are audited.
//! An unknown or changed SSH host key is returned as a challenge, like `DB_CONNECT`.

use crate::adapters::DatabaseFacade;
use crate::common::event::SERVERS_TEST;
use crate::common::types::ConnectionMode;
use crate::core::appdb::{AuditEvent, AuditKind};
use crate::core::servers;
use crate::web::{str_arg, IpcCtx, IpcResponse};
use serde_json::{json, Value};

/// Handles `SERVERS_TEST`, returning `None` for other events.
pub async fn handle_servers_test(
    ctx: &IpcCtx<'_>,
    event: &str,
    args: &[Value],
) -> Option<IpcResponse> {
    if event != SERVERS_TEST {
        return None;
    }
    if let Err(r) = ctx.require_admin(event) {
        return Some(r);
    }
    let id = str_arg(args, 0).unwrap_or_default();
    let saved = match servers::get_all_sync() {
        Ok(all) => all.into_iter().find(|s| s.id == id),
        Err(e) => return Some(IpcResponse::err(e)),
    };
    let Some(saved) = saved else {
        return Some(IpcResponse::not_found("Saved connection not found"));
    };
    let srv = match servers::decrypt_secrets(&saved, &*ctx.app.keys) {
        Ok(s) => s,
        Err(e) => return Some(IpcResponse::err(e)),
    };
    let database = srv.database.clone();
    let mut facade = DatabaseFacade::new();
    facade.keys = crate::core::keys::SharedKeyProvider(ctx.app.keys.clone());
    let started = std::time::Instant::now();
    let outcome = match facade.connect_checked(srv, database.as_deref()).await {
        Ok(()) => {
            let mode = facade.connection_mode(database.as_deref().unwrap_or("undefined"));
            let _ = facade.disconnect_server().await;
            match mode {
                Ok(ConnectionMode::Live) => Ok(()),
                _ => Err(IpcResponse::err(
                    "Nothing was tested: this engine has no live driver, so the connection would be emulated",
                )),
            }
        }
        Err(e) => Err(crate::web::ipc_ssh_host_keys::connect_error_response(ctx.session, e).await),
    };
    let ok = outcome.is_ok();
    ctx.app.audit(
        AuditEvent::new(AuditKind::ConnectionTested, &ctx.actor())
            .outcome(if ok { "success" } else { "failure" })
            .connection(id),
    );
    Some(match outcome {
        Ok(()) => {
            IpcResponse::success(json!({ "ok": true, "ms": started.elapsed().as_millis() as u64 }))
        }
        Err(r) => r,
    })
}
