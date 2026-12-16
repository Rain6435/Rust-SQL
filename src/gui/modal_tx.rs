//! Explicit transaction toolbar controls (`Auto-Commit`, `BEGIN`, `COMMIT`, `ROLLBACK`)
//! and confirmation dialogs for closing tabs or disconnecting with uncommitted changes (Issue #42).

use crate::gui::theme::{badge_pill, danger_button, subtle_button};
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, RichText};

/// Classifies a SQL statement's effect on manual transaction state.
pub fn update_tx_state_from_sql(
    sql: &str,
    in_tx: &mut bool,
    tx_aborted: &mut bool,
    is_err: bool,
    err_msg: &str,
) {
    let trimmed = sql.trim_start().to_ascii_uppercase();
    if is_err {
        if *in_tx
            && (err_msg.contains("25P02")
                || err_msg
                    .to_ascii_lowercase()
                    .contains("transaction is aborted"))
        {
            *tx_aborted = true;
        }
        return;
    }
    if trimmed.starts_with("BEGIN") || trimmed.starts_with("START TRANSACTION") {
        *in_tx = true;
        *tx_aborted = false;
    } else if trimmed.starts_with("COMMIT")
        || trimmed.starts_with("END")
        || (trimmed.starts_with("ROLLBACK") && !trimmed.contains("TO SAVEPOINT"))
    {
        *in_tx = false;
        *tx_aborted = false;
    }
}

impl RustSqlGuiApp {
    /// Renders `Auto-Commit` toggle and `BEGIN` / `COMMIT` / `ROLLBACK` toolbar buttons
    /// (hidden when Read-Only mode is active).
    pub(crate) fn render_tx_toolbar_controls(&mut self, ui: &mut egui::Ui, qid: u64) {
        if self.store.read_only_mode {
            return;
        }
        let Some((mut auto_commit, in_tx, tx_aborted, is_exec)) =
            self.store.queries.queries_by_id.get(&qid).map(|q| {
                (
                    q.auto_commit,
                    q.in_transaction,
                    q.tx_aborted,
                    q.is_executing,
                )
            })
        else {
            return;
        };
        let theme = self.current_theme();
        ui.separator();
        if ui
            .checkbox(&mut auto_commit, "Auto-Commit")
            .on_hover_text("When unchecked, statements run inside explicit manual transactions")
            .changed()
        {
            if let Some(q) = self.store.queries.queries_by_id.get_mut(&qid) {
                q.auto_commit = auto_commit;
            }
        }
        if !auto_commit || in_tx {
            if ui
                .add_enabled_ui(!in_tx && !is_exec, |ui| {
                    ui.add(subtle_button(&theme, "BEGIN"))
                })
                .inner
                .on_hover_text("Start an explicit transaction (BEGIN)")
                .clicked()
            {
                self.spawn_execute_query("BEGIN;", false);
            }
            if ui
                .add_enabled_ui(in_tx && !tx_aborted && !is_exec, |ui| {
                    ui.add(subtle_button(&theme, "COMMIT"))
                })
                .inner
                .on_hover_text("Commit the current transaction")
                .clicked()
            {
                self.spawn_execute_query("COMMIT;", false);
            }
            if ui
                .add_enabled_ui(in_tx && !is_exec, |ui| {
                    ui.add(subtle_button(&theme, "ROLLBACK"))
                })
                .inner
                .on_hover_text("Roll back the current transaction")
                .clicked()
            {
                self.spawn_execute_query("ROLLBACK;", false);
            }
            if tx_aborted {
                badge_pill(ui, "ABORTED TX", theme.semantic_err);
            } else if in_tx {
                badge_pill(ui, "IN TRANSACTION", theme.semantic_warn);
            }
        }
    }

    /// Renders confirmation modals for closing a tab or disconnecting while transactions are open.
    pub(crate) fn render_close_tx_tab_modal(&mut self, ctx: &egui::Context) {
        let theme = self.current_theme();
        if let Some(qid) = self.pending_close_tx_tab {
            let tab_name = self
                .store
                .queries
                .queries_by_id
                .get(&qid)
                .map(|q| q.name.clone())
                .unwrap_or_else(|| format!("Tab #{qid}"));
            crate::gui::modal_window::modal_window(ctx, "Uncommitted Transaction")
                .collapsible(false)
                .resizable(false)
                .default_width(380.0)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "\"{tab_name}\" has an open uncommitted transaction. Closing it will discard uncommitted changes."
                        ))
                        .color(theme.text_primary),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(danger_button(&theme, "Rollback & Close")).clicked() {
                                self.pending_close_tx_tab = None;
                                self.close_tab_now(qid);
                            }
                            if ui.add(subtle_button(&theme, "Cancel")).clicked() {
                                self.pending_close_tx_tab = None;
                            }
                        });
                    });
                });
        }

        if self.pending_disconnect_tx {
            crate::gui::modal_window::modal_window(ctx, "Uncommitted Transactions Active")
                .collapsible(false)
                .resizable(false)
                .default_width(400.0)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(
                            "One or more tabs have an open uncommitted transaction. Disconnecting now will roll back uncommitted changes.",
                        )
                        .color(theme.text_primary),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(danger_button(&theme, "Rollback & Disconnect"))
                                .clicked()
                            {
                                self.pending_disconnect_tx = false;
                                self.spawn_disconnect(true);
                            }
                            if ui.add(subtle_button(&theme, "Cancel")).clicked() {
                                self.pending_disconnect_tx = false;
                            }
                        });
                    });
                });
        }
    }
}
