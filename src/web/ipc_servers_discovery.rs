//! Web IPC handlers for local database discovery (`SERVERS_DISCOVER`, `SERVERS_PRELOAD`).

use crate::common::event::{SERVERS_DISCOVER, SERVERS_PRELOAD};
use crate::core::appdb::{AuditEvent, AuditKind};
use crate::core::servers::{self, DiscoveredDatabase};
use crate::web::ipc_config_servers::{reject_extra_args, visible_servers};
use crate::web::public_server::PublicServer;
use crate::web::{IpcCtx, IpcResponse};
use serde_json::{json, Value};

async fn discover_servers(ctx: &IpcCtx<'_>, args: &[Value]) -> IpcResponse {
    if let Err(r) =
        ctx.require_admin(SERVERS_DISCOVER)
            .and(reject_extra_args(SERVERS_DISCOVER, args, 0))
    {
        return r;
    }
    let existing = match servers::get_all_sync() {
        Ok(all) => all,
        Err(e) => return IpcResponse::err(e),
    };
    let discovered =
        servers::filter_unconfigured(servers::discover_local_databases().await, &existing);
    IpcResponse::success(json!({ "discovered": discovered }))
}

async fn preload_discovered_servers(ctx: &IpcCtx<'_>, args: &[Value]) -> IpcResponse {
    if let Err(r) =
        ctx.require_admin(SERVERS_PRELOAD)
            .and(reject_extra_args(SERVERS_PRELOAD, args, 1))
    {
        return r;
    }
    let candidates: Vec<DiscoveredDatabase> = match args.first() {
        None | Some(Value::Null) => servers::discover_local_databases().await,
        Some(v) => match serde_json::from_value(v.clone()) {
            Ok(list) => list,
            Err(e) => return IpcResponse::err(format!("Invalid discovered server list: {e}")),
        },
    };
    let added = match servers::preload_servers(&candidates, &*ctx.app.keys) {
        Ok(list) => list,
        Err(e) => return IpcResponse::err(e),
    };
    for srv in &added {
        ctx.app.audit(
            AuditEvent::new(AuditKind::ConnectionCreated, &ctx.actor())
                .connection(srv.id.clone())
                .detail(format!("preloaded {} ({})", srv.name, srv.client)),
        );
    }
    let all = match servers::get_all_sync() {
        Ok(a) => a,
        Err(e) => return IpcResponse::err(e),
    };
    let visible = match visible_servers(ctx, &all) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let masked_added: Vec<PublicServer> = added.iter().map(PublicServer::from).collect();
    IpcResponse::success(json!({
        "added": masked_added,
        "servers": visible,
    }))
}

/// Handles `SERVERS_DISCOVER` and `SERVERS_PRELOAD`, returning `None` for other events.
pub async fn handle_servers_discovery(
    ctx: &IpcCtx<'_>,
    event: &str,
    args: &[Value],
) -> Option<IpcResponse> {
    match event {
        SERVERS_DISCOVER => Some(discover_servers(ctx, args).await),
        SERVERS_PRELOAD => Some(preload_discovered_servers(ctx, args).await),
        _ => None,
    }
}
