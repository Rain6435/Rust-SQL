//! Desktop GUI modals for DBA utilities: Server Activity Monitor and Dump/Restore (Issue #39).

use crate::common::types::QueryRowResult;
use crate::core::dba::{
    activity_query, cancel_backend_sql, locks_query, sizes_query, terminate_backend_sql,
    DumpOptions, RestoreOptions,
};
use crate::core::params::QueryParams;
use crate::gui::icons::{icon_subtle_button, IconKind};
use crate::gui::theme::badge_pill;
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, RichText};
use std::sync::mpsc;

/// Active sub-tab inside the Server Activity Monitor modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActivityTab {
    /// Active sessions and running queries.
    #[default]
    Queries,
    /// Locks and blocking sessions.
    Locks,
    /// Database, table, and index sizes.
    Sizes,
}

/// UI state for the Server Activity Monitor and Dump/Restore modals.
pub struct DbaUiState {
    /// Whether the Server Activity Monitor modal is open.
    pub show_activity: bool,
    /// Selected activity sub-tab.
    pub activity_tab: ActivityTab,
    /// Latest fetched diagnostic rows.
    pub activity_result: Option<Result<QueryRowResult, String>>,
    /// Channel receiving background activity results.
    pub activity_tx: mpsc::Sender<Result<QueryRowResult, String>>,
    /// Receiver polled each frame.
    pub activity_rx: mpsc::Receiver<Result<QueryRowResult, String>>,
    /// Whether the Dump & Restore modal is open.
    pub show_dump_restore: bool,
    /// `true` for Dump mode, `false` for Restore mode.
    pub is_dump_mode: bool,
    /// Dump configuration options.
    pub dump_opts: DumpOptions,
    /// Restore configuration options.
    pub restore_opts: RestoreOptions,
    /// Running indicator for Dump/Restore CLI process.
    pub dump_running: bool,
    /// Captured stdout/stderr output from Dump/Restore.
    pub dump_output: Option<Result<String, String>>,
    /// Channel for Dump/Restore CLI completion.
    pub dump_tx: mpsc::Sender<Result<String, String>>,
    /// Receiver polled each frame.
    pub dump_rx: mpsc::Receiver<Result<String, String>>,
}

impl Default for DbaUiState {
    fn default() -> Self {
        let (activity_tx, activity_rx) = mpsc::channel();
        let (dump_tx, dump_rx) = mpsc::channel();
        Self {
            show_activity: false,
            activity_tab: ActivityTab::Queries,
            activity_result: None,
            activity_tx,
            activity_rx,
            show_dump_restore: false,
            is_dump_mode: true,
            dump_opts: DumpOptions::default(),
            restore_opts: RestoreOptions::default(),
            dump_running: false,
            dump_output: None,
            dump_tx,
            dump_rx,
        }
    }
}

impl RustSqlGuiApp {
    /// Spawns a non-blocking refresh of the selected Server Activity tab.
    pub(crate) fn spawn_refresh_activity(&mut self) {
        let Some(db_name) = self.store.current_database() else {
            return;
        };
        let client = self
            .store
            .connections
            .server
            .as_ref()
            .map(|s| s.client.clone())
            .unwrap_or_default();
        let sql = match self.dba.activity_tab {
            ActivityTab::Queries => activity_query(&client),
            ActivityTab::Locks => locks_query(&client),
            ActivityTab::Sizes => sizes_query(&client),
        };
        let db_arc = self.async_ops.db.clone();
        let tx = self.dba.activity_tx.clone();
        let ctx = self.async_ops.ctx.clone();
        self.rt.spawn(async move {
            let db = db_arc.lock().await;
            let res = db
                .execute_query_with_params(&db_name, sql, &QueryParams::new())
                .await
                .map(|mut v| v.pop().unwrap_or_default());
            let _ = tx.send(res);
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    fn spawn_backend_action(&mut self, pid: i64, terminate: bool) {
        if self.store.read_only_mode {
            return;
        }
        let Some(db_name) = self.store.current_database() else {
            return;
        };
        let client = self
            .store
            .connections
            .server
            .as_ref()
            .map(|s| s.client.clone())
            .unwrap_or_default();
        let Some(sql) = (if terminate {
            terminate_backend_sql(&client, pid)
        } else {
            cancel_backend_sql(&client, pid)
        }) else {
            return;
        };
        let db_arc = self.async_ops.db.clone();
        self.rt.spawn(async move {
            let db = db_arc.lock().await;
            let _ = db
                .execute_query_with_params(&db_name, &sql, &QueryParams::new())
                .await;
        });
        self.spawn_refresh_activity();
    }

    /// Renders the Server Activity Monitor and Dump/Restore modals when open.
    pub(crate) fn render_dba_modals(&mut self, ctx: &egui::Context) {
        while let Ok(res) = self.dba.activity_rx.try_recv() {
            self.dba.activity_result = Some(res);
        }
        while let Ok(res) = self.dba.dump_rx.try_recv() {
            self.dba.dump_running = false;
            self.dba.dump_output = Some(res);
        }
        self.render_activity_modal(ctx);
        self.render_dump_restore_modal(ctx);
    }

    fn render_activity_modal(&mut self, ctx: &egui::Context) {
        if !self.dba.show_activity {
            return;
        }
        let theme = self.current_theme();
        let mut open = self.dba.show_activity;
        let mut trigger_refresh = false;
        let mut cancel_pid: Option<(i64, bool)> = None;

        crate::gui::modal_window::modal_window(ctx, "Server Activity & Diagnostics")
            .open(&mut open)
            .default_width(720.0)
            .default_height(440.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (tab, label) in [
                        (ActivityTab::Queries, "Active Queries"),
                        (ActivityTab::Locks, "Locks & Blocking"),
                        (ActivityTab::Sizes, "Storage Sizes"),
                    ] {
                        if ui
                            .selectable_label(self.dba.activity_tab == tab, label)
                            .clicked()
                        {
                            self.dba.activity_tab = tab;
                            trigger_refresh = true;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_subtle_button(ui, &theme, IconKind::Refresh, "Refresh").clicked() {
                            trigger_refresh = true;
                        }
                    });
                });
                ui.separator();
                match &self.dba.activity_result {
                    None => {
                        ui.label(
                            RichText::new("Click Refresh to load server diagnostics.")
                                .color(theme.text_muted),
                        );
                    }
                    Some(Err(e)) => {
                        ui.colored_label(theme.semantic_err, e);
                    }
                    Some(Ok(res)) => {
                        badge_pill(
                            ui,
                            &format!("{} rows", res.rows.len()),
                            theme.accent_secondary,
                        );
                        egui::ScrollArea::both().max_height(340.0).show(ui, |ui| {
                            egui::Grid::new("dba_activity_grid")
                                .striped(true)
                                .show(ui, |ui| {
                                    for f in &res.fields {
                                        ui.strong(&f.name);
                                    }
                                    if self.dba.activity_tab == ActivityTab::Queries
                                        && !self.store.read_only_mode
                                    {
                                        ui.strong("Actions");
                                    }
                                    ui.end_row();
                                    for row in &res.rows {
                                        for f in &res.fields {
                                            let txt = row
                                                .get(&f.name)
                                                .map(|v| {
                                                    v.to_string().trim_matches('"').to_string()
                                                })
                                                .unwrap_or_default();
                                            ui.label(RichText::new(txt).monospace().small());
                                        }
                                        if self.dba.activity_tab == ActivityTab::Queries
                                            && !self.store.read_only_mode
                                        {
                                            if let Some(pid) = row.get("pid").and_then(|v| {
                                                v.as_i64().or_else(|| {
                                                    v.as_str().and_then(|s| s.parse().ok())
                                                })
                                            }) {
                                                ui.horizontal(|ui| {
                                                    if ui.small_button("Cancel").clicked() {
                                                        cancel_pid = Some((pid, false));
                                                    }
                                                    if ui.small_button("Terminate").clicked() {
                                                        cancel_pid = Some((pid, true));
                                                    }
                                                });
                                            }
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                    }
                }
            });
        self.dba.show_activity = open;
        if trigger_refresh {
            self.spawn_refresh_activity();
        }
        if let Some((pid, term)) = cancel_pid {
            self.spawn_backend_action(pid, term);
        }
    }
}
