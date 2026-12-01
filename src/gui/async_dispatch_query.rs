//! Non-blocking Tokio task dispatchers for SQL query execution, cancellation, and result paging.

use crate::core::paging::{finish_page, page_sql, pageable_select, PageCursor};
use crate::core::params::bind_for_display;
use crate::gui::async_ops::GuiAsyncEvent;
use crate::gui::RustSqlGuiApp;
use crate::state::TabPage;
use std::time::Instant;

impl RustSqlGuiApp {
    /// Spawns non-blocking SQL query execution for the active tab.
    pub(crate) fn spawn_execute_query(&mut self, query_text: &str, is_default_select: bool) {
        let Some(query_id) = self.store.queries.current_query_id else {
            return;
        };
        let Some((db_name, is_executing, session_key, tab_client)) =
            self.store.queries.queries_by_id.get(&query_id).map(|q| {
                (
                    q.database.clone(),
                    q.is_executing,
                    q.server_id.clone(),
                    q.client.clone(),
                )
            })
        else {
            return;
        };
        if is_executing {
            return;
        }

        let safety = self.store.analyze_safety(query_text);
        if safety.is_blocked() {
            let reason = safety
                .blocked_reason()
                .unwrap_or_else(|| "Query blocked by Read-Only mode".to_string());
            if let Some(q) = self.store.queries.queries_by_id.get_mut(&query_id) {
                q.results = None;
                q.is_executing = false;
                q.error = Some(reason);
            }
            return;
        }

        let params = match self.store.params_for_query(query_text) {
            Ok(p) => p,
            Err(reason) => {
                if let Some(q) = self.store.queries.queries_by_id.get_mut(&query_id) {
                    q.results = None;
                    q.error = Some(reason);
                }
                return;
            }
        };

        let client = tab_client
            .or_else(|| {
                self.store
                    .connections
                    .server
                    .as_ref()
                    .map(|s| s.client.clone())
            })
            .unwrap_or_default();
        let policy = self.store.history_policy();
        let display_sql = (!params.is_empty() && policy.store_bound_values)
            .then(|| bind_for_display(query_text, &params, &client));
        let page_size = self.store.result_page_size();
        let read_only = self.store.read_only_mode;
        let can_cancel = !self
            .store
            .connections
            .disabled_features
            .iter()
            .any(|f| f == "cancelQuery");

        if let Some(q) = self.store.queries.queries_by_id.get_mut(&query_id) {
            q.copied = Some(false);
            q.is_executing = true;
            q.is_canceling = false;
            q.is_default_select = is_default_select;
            q.did_invalidate = false;
            q.execution_time = None;
            q.error = None;
            if !policy.excluded {
                q.query_history.push(query_text.to_string());
            }
        }
        self.store.status = "Executing query...".to_string();

        let db_arc = self.async_ops.db.clone();
        let cancels = self.async_ops.cancel_handles.clone();
        let sql_owned = query_text.to_string();
        let rt = self.rt.clone();

        self.async_ops.spawn_event(&rt, async move {
            let start = Instant::now();
            let cursor = PageCursor::first(page_size);
            let adapter_key = {
                let mut db = db_arc.lock().await;
                if let Err(e) = db.set_read_only(read_only).await {
                    let msg = format!("Read-Only mode could not be enforced by the database: {e}");
                    return GuiAsyncEvent::QueryFinished {
                        query_id,
                        db_name,
                        sql: sql_owned,
                        display_sql,
                        policy,
                        elapsed_ms: start.elapsed().as_millis() as u64,
                        result: Err(msg),
                        page: None,
                    };
                }
                db.adapter_key_for_session(session_key.as_deref())
                    .unwrap_or(&client)
                    .to_string()
            };

            let select = pageable_select(&sql_owned, &adapter_key);
            let exec_sql = select
                .as_deref()
                .map(|s| page_sql(s, cursor))
                .unwrap_or_else(|| sql_owned.clone());

            let prepared = {
                let db = db_arc.lock().await;
                db.prepare_cancellable_query_for_session(
                    session_key.as_deref(),
                    &db_name,
                    &exec_sql,
                    &params,
                )
            };

            let exec_res = match prepared {
                Ok(handle) => {
                    if can_cancel {
                        if let Ok(mut map) = cancels.lock() {
                            map.insert(query_id, handle.clone());
                        }
                    }
                    let out = handle.execute().await.map_err(|e| e.to_string());
                    if can_cancel {
                        if let Ok(mut map) = cancels.lock() {
                            map.remove(&query_id);
                        }
                    }
                    out
                }
                Err(e) => Err(e),
            };

            let elapsed_ms = start.elapsed().as_millis() as u64;
            let (result, page) = match (&select, exec_res) {
                (Some(_), Ok(mut results)) => match results.pop() {
                    Some(first) => {
                        let pg = finish_page(first, cursor);
                        let state = TabPage {
                            query: sql_owned.clone(),
                            params,
                            page_size: cursor.page_size,
                            next: pg.next,
                        };
                        (Ok(vec![pg.result]), Some(state))
                    }
                    None => (Ok(results), None),
                },
                (_, other) => (other, None),
            };

            GuiAsyncEvent::QueryFinished {
                query_id,
                db_name,
                sql: sql_owned,
                display_sql,
                policy,
                elapsed_ms,
                result,
                page,
            }
        });
    }

    /// Spawns an immediate non-blocking cancel for an in-flight query without waiting on the DB mutex.
    pub(crate) fn spawn_cancel_query(&mut self, query_id: u64) {
        if let Some(q) = self.store.queries.queries_by_id.get_mut(&query_id) {
            q.is_canceling = true;
        }
        self.store.status = "Canceling query...".to_string();
        let handle = self
            .async_ops
            .cancel_handles
            .lock()
            .ok()
            .and_then(|mut map| map.remove(&query_id));
        let rt = self.rt.clone();
        self.async_ops.spawn_event(&rt, async move {
            let result = match handle {
                Some(h) => h.cancel().await.map_err(|e| e.to_string()),
                None => Ok(()),
            };
            GuiAsyncEvent::QueryCanceled { query_id, result }
        });
    }

    /// Spawns non-blocking next-page fetching ("Load more") for the active query tab.
    pub(crate) fn spawn_fetch_more_rows(&mut self) {
        let Some(tab) = self.store.current_query() else {
            return;
        };
        let (db_name, query_id, session_key) =
            (tab.database.clone(), tab.id, tab.server_id.clone());
        let Some(page) = tab.page.clone() else {
            return;
        };
        let Some(cursor) = page.next else {
            return;
        };
        let db_arc = self.async_ops.db.clone();
        let rt = self.rt.clone();
        self.store.status = "Loading more rows...".to_string();
        self.async_ops.spawn_event(&rt, async move {
            let db = db_arc.lock().await;
            let adapter_key = db
                .adapter_key_for_session(session_key.as_deref())
                .unwrap_or_default()
                .to_string();
            let result = match pageable_select(&page.query, &adapter_key) {
                Some(select) => {
                    let sql = page_sql(&select, cursor);
                    match db
                        .execute_query_for_session(
                            session_key.as_deref(),
                            &db_name,
                            &sql,
                            &page.params,
                        )
                        .await
                    {
                        Ok(mut results) => match results.pop() {
                            Some(first) => {
                                let fetched = finish_page(first, cursor);
                                Ok((fetched.result.rows, fetched.next))
                            }
                            None => Err("No rows returned".to_string()),
                        },
                        Err(e) => Err(e),
                    }
                }
                None => Err("This result cannot be paged".to_string()),
            };
            GuiAsyncEvent::MoreRowsLoaded { query_id, result }
        });
    }
}
