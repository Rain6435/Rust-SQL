//! Applies completed [`GuiAsyncEvent`] messages from background Tokio tasks onto [`RustSqlGuiApp`].

use crate::common::types::{ConnectionMode, EMULATED_BANNER};
use crate::gui::async_ops::GuiAsyncEvent;
use crate::gui::{ActiveRoute, RustSqlGuiApp};
use crate::state::{ConnectionState, QueryState};
use eframe::egui;
use std::sync::Arc;
use std::time::Duration;

impl RustSqlGuiApp {
    /// Drains all ready [`GuiAsyncEvent`]s without blocking and schedules repaints while work is active.
    pub(crate) fn poll_async_events(&mut self, ctx: &egui::Context) {
        self.async_ops.ctx = Some(ctx.clone());
        self.drain_async_events_for_test();
        let any_executing = self
            .store
            .queries
            .queries_by_id
            .values()
            .any(|q| q.is_executing);
        if self.async_ops.in_flight > 0 || any_executing {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    /// Drains all currently queued async events without requiring an `egui::Context`.
    pub fn drain_async_events_for_test(&mut self) {
        while let Ok(ev) = self.async_ops.rx.try_recv() {
            self.async_ops.in_flight = self.async_ops.in_flight.saturating_sub(1);
            self.apply_async_event(ev);
        }
    }

    /// Dispatches SQL execution asynchronously (used by headless integration tests).
    pub fn execute_sql_confirmed_for_test(&mut self, sql: &str) {
        self.spawn_execute_query(sql, false);
    }

    /// Dispatches query cancellation asynchronously (used by headless integration tests).
    pub fn cancel_query_for_test(&mut self, query_id: u64) {
        self.spawn_cancel_query(query_id);
    }

    fn apply_async_event(&mut self, ev: GuiAsyncEvent) {
        match ev {
            GuiAsyncEvent::Connected {
                server_id,
                target_db,
                reconnecting,
                explicit_db,
                was_already_connected,
                server,
                result,
            } => {
                self.store.connections.server = Some(server);
                match result {
                    Ok(mode) => {
                        self.store.connections.connected = true;
                        self.store.connections.mode = mode;
                        self.store.connections.connecting = false;
                        self.store.connections.waiting_private_key_passphrase = false;
                        self.store.connections.error = None;
                        if !self.store.connections.databases.contains(&target_db) {
                            self.store.connections.databases.push(target_db.clone());
                        }
                        self.store.status = match mode {
                            Some(ConnectionMode::Emulated) => EMULATED_BANNER.to_string(),
                            _ => "Connection to database established".to_string(),
                        };
                        if let Some(ref cfg) = self.store.config.data {
                            self.store.queries.enabled_auto_complete = cfg.enabled_auto_complete;
                            self.store.queries.enabled_live_auto_complete =
                                cfg.enabled_live_auto_complete;
                        }
                        let skip_new_tab = reconnecting || (was_already_connected && !explicit_db);
                        if !skip_new_tab {
                            self.store.add_new_query(&target_db, None);
                        }
                        self.route = ActiveRoute::QueryBrowser(server_id);
                        self.expanded_databases.insert(target_db.clone());
                        if !explicit_db || self.store.databases.items.is_empty() {
                            self.spawn_fetch_databases();
                        }
                        self.spawn_fetch_database_objects(&target_db);
                    }
                    Err(err) => {
                        let msg = self.store.record_host_key_challenge(&err, Some(&server_id));
                        self.store.connections.connected = false;
                        self.store.connections.connecting = false;
                        self.store.connections.waiting_private_key_passphrase = false;
                        self.store.connections.error = Some(msg);
                        self.store.connections.mode = None;
                        self.store.status.clear();
                    }
                }
            }
            GuiAsyncEvent::Disconnected { return_to_servers } => {
                self.store.connections = ConnectionState::default();
                self.store.queries = QueryState::default();
                self.store.status.clear();
                if return_to_servers {
                    self.route = ActiveRoute::ServerManagement;
                }
            }
            GuiAsyncEvent::TabConnected {
                server_id,
                server_name,
                client,
                target_db,
                result,
            } => match result {
                Ok(()) => {
                    self.store.add_new_query_for_server(
                        &server_id,
                        &server_name,
                        &client,
                        &target_db,
                        None,
                    );
                    self.store.status = format!("Opened tab on {server_name} / {target_db}");
                }
                Err(err) => {
                    let msg = self.store.record_host_key_challenge(&err, Some(&server_id));
                    self.store.status = format!("Connection failed: {msg}");
                }
            },
            GuiAsyncEvent::SessionDisconnected { server_id } => {
                self.store.status = format!("Closed session {server_id}");
            }
            GuiAsyncEvent::TestConnectionFinished { result } => {
                self.store.connections.test_connecting = false;
                match result {
                    Ok(()) => {
                        self.store.connections.test_connected = true;
                        self.store.connections.test_error = None;
                    }
                    Err(Ok(core_err)) => {
                        let msg = self.store.record_host_key_challenge(&core_err, None);
                        self.store.connections.test_connected = false;
                        self.store.connections.test_error = Some(msg);
                    }
                    Err(Err(msg)) => {
                        self.store.connections.test_connected = false;
                        self.store.connections.test_error = Some(msg);
                    }
                }
            }
            GuiAsyncEvent::QueryFinished {
                query_id,
                db_name,
                sql,
                display_sql,
                policy,
                elapsed_ms,
                result,
                page,
            } => {
                self.store.status.clear();
                match result {
                    Ok(results) => {
                        let total_rows: usize = results.iter().map(|r| r.rows.len()).sum();
                        self.store.record_execution(
                            policy,
                            &db_name,
                            &sql,
                            display_sql,
                            elapsed_ms,
                            Ok(total_rows),
                        );
                        let mut refresh_dbs = false;
                        let mut refresh_objs = false;
                        for r in &results {
                            match r.command.as_str() {
                                "CREATE_DATABASE" | "DROP_DATABASE" => {
                                    self.store.databases.did_invalidate = true;
                                    refresh_dbs = true;
                                }
                                "CREATE_SCHEMA" | "DROP_SCHEMA" => {
                                    self.store.schemas.did_invalidate = true;
                                    refresh_objs = true;
                                }
                                "CREATE_TABLE" | "DROP_TABLE" => {
                                    self.store.tables.did_invalidate = true;
                                    refresh_objs = true;
                                }
                                _ => {}
                            }
                        }
                        if let Some(q) = self.store.queries.queries_by_id.get_mut(&query_id) {
                            crate::gui::modal_tx::update_tx_state_from_sql(
                                &sql,
                                &mut q.in_transaction,
                                &mut q.tx_aborted,
                                false,
                                "",
                            );
                            q.error = None;
                            q.is_executing = false;
                            q.is_canceling = false;
                            q.results = Some(Arc::new(results));
                            q.execution_time = Some(elapsed_ms);
                            q.page = page;
                        }
                        if refresh_dbs {
                            self.spawn_fetch_databases();
                        }
                        if refresh_objs {
                            self.spawn_fetch_database_objects(&db_name);
                        }
                    }
                    Err(err) => {
                        self.store.record_execution(
                            policy,
                            &db_name,
                            &sql,
                            display_sql,
                            elapsed_ms,
                            Err(err.clone()),
                        );
                        if let Some(q) = self.store.queries.queries_by_id.get_mut(&query_id) {
                            crate::gui::modal_tx::update_tx_state_from_sql(
                                &sql,
                                &mut q.in_transaction,
                                &mut q.tx_aborted,
                                true,
                                &err,
                            );
                            q.results = None;
                            q.is_executing = false;
                            q.is_canceling = false;
                            q.error = Some(err);
                            q.page = None;
                        }
                    }
                }
            }
            GuiAsyncEvent::QueryCanceled { query_id, result } => {
                self.store.status.clear();
                if let Some(q) = self.store.queries.queries_by_id.get_mut(&query_id) {
                    q.is_canceling = false;
                    if let Err(e) = result {
                        q.is_executing = false;
                        q.results = None;
                        q.error = Some(e);
                    }
                }
            }
            GuiAsyncEvent::MoreRowsLoaded { query_id, result } => {
                self.store.status.clear();
                match result {
                    Ok((rows, next)) => {
                        if let Some(q) = self.store.queries.queries_by_id.get_mut(&query_id) {
                            if let Some(first) = q
                                .results
                                .as_mut()
                                .and_then(|r| Arc::make_mut(r).first_mut())
                            {
                                first.rows.extend(rows);
                                first.row_count = Some(first.rows.len());
                            }
                            if let Some(p) = q.page.as_mut() {
                                p.next = next;
                            }
                        }
                    }
                    Err(e) => self.store.status = e,
                }
            }
            other => self.apply_meta_and_tool_event(other),
        }
    }
}
