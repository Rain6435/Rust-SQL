//! Global keyboard shortcuts and query execution/formatting triggers for the Desktop GUI.

use crate::core::sql_formatter::format_sql;
use crate::gui::{ActiveRoute, RustSqlGuiApp};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};

impl RustSqlGuiApp {
    /// Processes global keyboard shortcuts (`Ctrl+Q`, `Ctrl+T`, `Ctrl+W`, `Ctrl+Enter`/`Ctrl+R`, `Ctrl+I`, `Ctrl+S`, `Ctrl+O`, Zoom, `Esc`).
    pub(crate) fn handle_global_shortcuts(&mut self, ctx: &egui::Context) {
        let ctrl_q = KeyboardShortcut::new(Modifiers::COMMAND, Key::Q);
        let ctrl_t = KeyboardShortcut::new(Modifiers::COMMAND, Key::T);
        let ctrl_w = KeyboardShortcut::new(Modifiers::COMMAND, Key::W);
        let ctrl_enter = KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);
        let shift_ctrl_enter =
            KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Enter);
        let ctrl_r = KeyboardShortcut::new(Modifiers::COMMAND, Key::R);
        let ctrl_i = KeyboardShortcut::new(Modifiers::COMMAND, Key::I);
        let ctrl_f = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);
        let ctrl_h = KeyboardShortcut::new(Modifiers::COMMAND, Key::H);
        let ctrl_s = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
        let ctrl_o = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
        let ctrl_plus = KeyboardShortcut::new(Modifiers::COMMAND, Key::Equals);
        let ctrl_minus = KeyboardShortcut::new(Modifiers::COMMAND, Key::Minus);
        let ctrl_zero = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num0);

        let mut zoom_delta: Option<Option<f64>> = None;

        ctx.input_mut(|i| {
            if i.consume_shortcut(&ctrl_q) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if i.consume_shortcut(&ctrl_plus) {
                zoom_delta = Some(Some(0.2));
            } else if i.consume_shortcut(&ctrl_minus) {
                zoom_delta = Some(Some(-0.2));
            } else if i.consume_shortcut(&ctrl_zero) {
                zoom_delta = Some(None);
            }

            if i.key_pressed(Key::Escape) {
                if self.find_replace.open {
                    self.find_replace.open = false;
                } else if self.preview_cell_value.is_some() {
                    self.preview_cell_value = None;
                } else if self.pending_safety_confirm.is_some() {
                    self.pending_safety_confirm = None;
                } else if self.show_save_query_modal {
                    self.show_save_query_modal = false;
                } else if self.show_open_query_modal {
                    self.show_open_query_modal = false;
                } else if self.show_export_file_modal.is_some() {
                    self.show_export_file_modal = None;
                } else if self.show_bookmarks_modal {
                    self.show_bookmarks_modal = false;
                } else if self.stats_modal_data.is_some() {
                    self.stats_modal_data = None;
                } else if self.erd_modal_diagram.is_some() {
                    self.erd_modal_diagram = None;
                } else if self.show_shortcuts_modal {
                    self.show_shortcuts_modal = false;
                } else if self.show_client_info_modal {
                    self.show_client_info_modal = false;
                } else if self.show_host_keys_modal {
                    self.show_host_keys_modal = false;
                } else if self.update_modal_state.is_some() {
                    self.update_modal_state = None;
                    self.update_apply_message = None;
                } else if self.close_tool_modal_on_escape() {
                }
            }

            if matches!(self.route, ActiveRoute::QueryBrowser(_)) {
                if i.consume_shortcut(&ctrl_t) {
                    if let Some(db) = self.store.current_database() {
                        self.store.new_query(&db);
                    }
                }
                if i.consume_shortcut(&ctrl_w) {
                    if let Some(id) = self.store.queries.current_query_id {
                        self.request_close_tab(id);
                    }
                }
                if i.consume_shortcut(&shift_ctrl_enter) {
                    self.trigger_execute_statement_at_cursor();
                } else if i.consume_shortcut(&ctrl_enter) || i.consume_shortcut(&ctrl_r) {
                    self.trigger_execute_current_query();
                }
                if i.consume_shortcut(&ctrl_i) {
                    self.format_current_query();
                }
                if i.consume_shortcut(&ctrl_f) {
                    self.find_replace.open = true;
                    self.find_replace.show_replace = false;
                }
                if i.consume_shortcut(&ctrl_h) {
                    self.find_replace.open = true;
                    self.find_replace.show_replace = true;
                }
                if i.consume_shortcut(&ctrl_s) {
                    self.show_save_query_modal = true;
                }
                if i.consume_shortcut(&ctrl_o) {
                    self.show_open_query_modal = true;
                }
            }
        });

        if let Some(delta) = zoom_delta {
            self.settings_draft.zoom_factor = match delta {
                Some(d) => (self.settings_draft.zoom_factor + d).clamp(0.4, 3.0),
                None => 1.0,
            };
            let base = self.settings_draft.to_base_config();
            let _ = self.store.save_config(&base);
        }
    }

    /// Runs safety analysis on `sql` and either prompts for confirmation or executes it.
    fn run_with_safety_check(&mut self, sql: String) {
        if sql.trim().is_empty() {
            return;
        }
        let safety = self.store.check_query_safety(&sql);
        if !self.store.read_only_mode && safety.requires_confirmation {
            self.pending_safety_confirm = Some((sql, safety));
            return;
        }
        self.execute_sql_confirmed(&sql);
    }

    /// Runs safety analysis on the active selection (or full script) and executes it.
    pub(crate) fn trigger_execute_current_query(&mut self) {
        let Some(q) = self.store.current_query() else {
            return;
        };
        let sql = if !q.selected_query.trim().is_empty() {
            q.selected_query.clone()
        } else {
            q.query.clone()
        };
        self.run_with_safety_check(sql);
    }

    /// Executes the semicolon-delimited SQL statement around the active editor cursor.
    pub(crate) fn trigger_execute_statement_at_cursor(&mut self) {
        let Some(q) = self.store.current_query() else {
            return;
        };
        let cursor = self.editor_cursor_char.unwrap_or(0);
        let sql = crate::core::sql_identifier::statement_at_cursor(&q.query, cursor)
            .map(str::to_string)
            .unwrap_or_else(|| q.query.clone());
        self.run_with_safety_check(sql);
    }

    /// Executes the entire SQL buffer of the active tab regardless of text selection.
    pub(crate) fn trigger_execute_full_script(&mut self) {
        let Some(q) = self.store.current_query() else {
            return;
        };
        self.run_with_safety_check(q.query.clone());
    }

    /// Executes `sql` in the active query tab asynchronously without blocking the UI thread.
    pub(crate) fn execute_sql_confirmed(&mut self, sql: &str) {
        self.spawn_execute_query(sql, false);
    }

    /// Formats the SQL query in the currently active editor tab.
    pub(crate) fn format_current_query(&mut self) {
        let client = self
            .store
            .connections
            .server
            .as_ref()
            .map(|s| s.client.clone());
        if let Some(q) = self.store.current_query_mut() {
            q.query = format_sql(&q.query, client.as_deref());
        }
    }

    /// Connects to `server_id` (and optional `db_name`) asynchronously and transitions to [`ActiveRoute::QueryBrowser`].
    pub(crate) fn connect_to_server(
        &mut self,
        server_id: &str,
        db_name: Option<&str>,
        passphrase: Option<String>,
    ) {
        self.spawn_connect(server_id, db_name, false, passphrase);
    }
}
