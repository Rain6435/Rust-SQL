//! `DB_EXECUTE_PAGED`: runs a query and returns one page of rows when it is a single `SELECT`.
//!
//! Arguments: `database`, `sql`, optional parameters object, optional `{ offset, pageSize }`
//! cursor (from the previous response's `page.next`). The response is
//! `{ results, page: { cursor, next } | null }`; `page` is `null` for scripts that cannot be
//! paged, which run in full. Each call is audited like `DB_EXECUTE_QUERY`, without the text.

use crate::adapters::DEFAULT_LIMIT;
use crate::core::paging::PageCursor;
use crate::web::query_audit::audit_query_results;
use crate::web::{params_arg, str_arg, IpcCtx, IpcResponse};
use serde_json::Value;

/// Largest page a client may ask for.
pub const MAX_PAGE_SIZE: u32 = 10_000;

fn cursor_arg(v: Option<&Value>) -> PageCursor {
    let offset = v.and_then(|c| c["offset"].as_u64()).unwrap_or(0);
    let size = v
        .and_then(|c| c["pageSize"].as_u64())
        .map(|n| n.clamp(1, u64::from(MAX_PAGE_SIZE)) as u32)
        .unwrap_or(DEFAULT_LIMIT);
    PageCursor {
        offset,
        page_size: size,
    }
}

/// Handles `DB_EXECUTE_PAGED` (the grant was checked by the query handler's policy list).
pub async fn execute_paged(ctx: &IpcCtx<'_>, args: &[Value]) -> IpcResponse {
    let conn_id = match ctx.require_connected() {
        Ok(id) => id,
        Err(r) => return r,
    };
    let database = str_arg(args, 0).unwrap_or_default();
    let query_text = str_arg(args, 1).unwrap_or_default();
    let params = match params_arg(args, 2) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let mut cursor = cursor_arg(args.get(3));
    if let Some(r) = crate::web::governance::guard(ctx, &conn_id, &query_text).await {
        return r;
    }
    // A row cap shrinks the last page and ends paging at the cap.
    let cap = crate::web::governance::active_policy(ctx, &conn_id)
        .and_then(|p| p.max_rows)
        .map(u64::from);
    if let Some(cap) = cap {
        let room = cap.saturating_sub(cursor.offset);
        if room == 0 {
            return IpcResponse::err(format!(
                "Row limit reached: this connection returns at most {cap} rows per query"
            ));
        }
        cursor.page_size = cursor.page_size.min(room.min(u64::from(u32::MAX)) as u32);
    }
    let db = ctx.session.db.lock().await;
    let mut limited = false;
    let res = db
        .execute_paged(&database, &query_text, &params, cursor)
        .await
        .map(|mut paged| {
            if let Some(cap) = cap {
                match paged.page.as_mut() {
                    Some(page) if page.next.is_some_and(|n| n.offset >= cap) => {
                        page.next = None;
                        limited = true;
                    }
                    Some(_) => {}
                    // Scripts that cannot be paged run in full, so cut their rows instead.
                    None => paged
                        .results
                        .iter_mut()
                        .for_each(|r| r.rows.truncate(cap as usize)),
                }
            }
            paged
        });
    audit_query_results(
        ctx,
        &conn_id,
        &res.as_ref()
            .map(|r| r.results.clone())
            .map_err(Clone::clone),
    );
    match res {
        Ok(page) => {
            let mut value = serde_json::to_value(page).unwrap_or(Value::Null);
            if let (true, Some(cap)) = (limited, cap) {
                value["truncatedTo"] = serde_json::json!(cap);
            }
            IpcResponse::success(value)
        }
        Err(e) => IpcResponse::err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cursor_defaults_and_caps_the_page_size() {
        assert_eq!(
            cursor_arg(None),
            PageCursor {
                offset: 0,
                page_size: DEFAULT_LIMIT
            }
        );
        let c = cursor_arg(Some(&json!({"offset": 50, "pageSize": 999_999})));
        assert_eq!(
            c,
            PageCursor {
                offset: 50,
                page_size: MAX_PAGE_SIZE
            }
        );
    }
}
