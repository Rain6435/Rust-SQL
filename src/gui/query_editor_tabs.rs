//! Multi-tab query strip, tab close/rename, and `+ Server` connection picker.

use crate::gui::icons::{icon_only_button, IconKind};
use crate::gui::tab_widget::{query_tab, TabSpec};
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, Key};

impl RustSqlGuiApp {
    /// Requests closing tab `qid`, prompting if it has an open transaction and closing unused sessions.
    pub(crate) fn request_close_tab(&mut self, qid: u64) {
        if self
            .store
            .queries
            .queries_by_id
            .get(&qid)
            .is_some_and(|q| q.in_transaction)
        {
            self.pending_close_tx_tab = Some(qid);
            return;
        }
        self.close_tab_now(qid);
    }

    /// Closes tab `qid` immediately and tears down its named server session if no other tab uses it.
    pub(crate) fn close_tab_now(&mut self, qid: u64) {
        let closed_server_id = self
            .store
            .queries
            .queries_by_id
            .get(&qid)
            .and_then(|q| q.server_id.clone());
        self.store.remove_query(qid);
        if let Some(sid) = closed_server_id {
            let primary_sid = self
                .store
                .connections
                .server
                .as_ref()
                .map(|s| s.id.as_str());
            let still_used = self
                .store
                .queries
                .queries_by_id
                .values()
                .any(|q| q.server_id.as_deref() == Some(sid.as_str()));
            if !still_used && primary_sid != Some(sid.as_str()) {
                self.spawn_disconnect_session(sid);
            }
        }
    }

    /// Renders the horizontal tab bar for open [`crate::state::QueryTab`] instances.
    pub(crate) fn render_query_tabs_bar(&mut self, ui: &mut egui::Ui) {
        let theme = self.current_theme();
        let query_ids = self.store.queries.query_ids.clone();
        let current_id = self.store.queries.current_query_id;
        let saved_servers = self.store.servers.items.clone();

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 4.0);
            for qid in query_ids {
                let Some((q_name, q_client, q_srv_name, q_in_tx)) =
                    self.store.queries.queries_by_id.get(&qid).map(|q| {
                        (
                            q.name.clone(),
                            q.client.clone(),
                            q.server_name.clone(),
                            q.in_transaction,
                        )
                    })
                else {
                    continue;
                };
                let is_active = Some(qid) == current_id;

                if self.renaming_tab_id == Some(qid) {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.rename_tab_buffer)
                            .desired_width(140.0),
                    );
                    if resp.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)) {
                        self.store.select_query(qid);
                        let new_name = self.rename_tab_buffer.clone();
                        self.store.rename_query(&new_name);
                        self.renaming_tab_id = None;
                    }
                } else {
                    let multi_server = self
                        .store
                        .queries
                        .queries_by_id
                        .values()
                        .filter_map(|q| q.server_name.as_deref())
                        .collect::<std::collections::HashSet<_>>()
                        .len()
                        > 1;
                    let ev = query_tab(
                        ui,
                        &theme,
                        &TabSpec {
                            id: qid,
                            label: &q_name,
                            client: q_client.as_deref(),
                            server: q_srv_name.as_deref().filter(|_| multi_server),
                            in_tx: q_in_tx,
                            active: is_active,
                        },
                    );
                    if ev.select {
                        self.store.select_query(qid);
                    }
                    if ev.rename {
                        self.renaming_tab_id = Some(qid);
                        self.rename_tab_buffer = q_name;
                    }
                    if ev.close {
                        self.request_close_tab(qid);
                    }
                }
            }

            if icon_only_button(ui, &theme, IconKind::Plus, "New Query Tab (Ctrl+T)").clicked() {
                if let Some(db) = self.store.current_database() {
                    self.store.new_query(&db);
                }
            }
            if !saved_servers.is_empty() {
                ui.menu_button("+ Server", |ui| {
                    for srv in &saved_servers {
                        let label = format!("[{}] {}", srv.client.to_uppercase(), srv.name);
                        if ui.button(label).clicked() {
                            self.spawn_connect_tab(&srv.id, srv.database.as_deref());
                            ui.close();
                        }
                    }
                });
            }
        });
    }
}
