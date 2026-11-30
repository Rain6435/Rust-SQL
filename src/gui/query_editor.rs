//! Multi-tab SQL query bar, code editor, inline parameter binding inputs, and action toolbar.

use crate::core::params::{extract_query_parameters, ParamKind};
use crate::gui::icons::{
    icon_only_button, icon_primary_button, icon_subtle_button, paint_icon_ui, IconKind,
};
use crate::gui::theme::badge_pill;
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, CornerRadius, FontId, Key, Margin, RichText, Stroke};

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
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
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
                    let tab_fill = if is_active {
                        theme.bg_elevated
                    } else {
                        theme.bg_surface
                    };
                    let tab_stroke = if is_active {
                        Stroke::new(1.2, theme.accent_primary)
                    } else {
                        Stroke::new(1.0, theme.border_hairline)
                    };
                    egui::Frame::new()
                        .fill(tab_fill)
                        .stroke(tab_stroke)
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                if let Some(ref cli) = q_client {
                                    badge_pill(ui, &cli.to_uppercase(), theme.dialect_color(cli));
                                }
                                if let Some(ref sname) = q_srv_name {
                                    ui.label(RichText::new(sname).small().color(theme.text_muted));
                                }
                                if q_in_tx {
                                    badge_pill(ui, "TX", theme.semantic_warn);
                                }
                                let label_color = if is_active {
                                    theme.text_primary
                                } else {
                                    theme.text_muted
                                };
                                let btn = ui.add(
                                    egui::Button::new(RichText::new(&q_name).color(label_color))
                                        .frame(false),
                                );
                                if btn.clicked() {
                                    self.store.select_query(qid);
                                }
                                if btn.double_clicked() {
                                    self.renaming_tab_id = Some(qid);
                                    self.rename_tab_buffer = q_name;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("×").small().color(theme.text_muted),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Close tab (Ctrl+W)")
                                    .clicked()
                                {
                                    self.request_close_tab(qid);
                                }
                            });
                        });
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

    /// Renders the SQL code editor, inline parameter binding bar, action toolbar, and query results.
    pub(crate) fn render_active_query_panel(&mut self, _ctx: &egui::Context, ui: &mut egui::Ui) {
        let theme = self.current_theme();
        let Some(qid) = self.store.queries.current_query_id else {
            return;
        };
        let Some(query_tab) = self.store.queries.queries_by_id.get(&qid).cloned() else {
            return;
        };

        let client_key = self
            .store
            .connections
            .server
            .as_ref()
            .map(|s| s.client.clone())
            .unwrap_or_default();
        let allow_cancel = !self
            .store
            .connections
            .disabled_features
            .iter()
            .any(|f| f == "cancelQuery");

        let mut sql_text = query_tab.query.clone();
        let editor_id = egui::Id::unique(("sql_editor", qid));
        let focused = ui.memory(|m| m.has_focus(editor_id));
        let has_items = self
            .completion
            .as_ref()
            .is_some_and(|c| !c.items.is_empty());
        let accept = has_items
            && focused
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Tab));
        let explicit =
            focused && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Space));
        if has_items && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.completion = None;
        }

        let error_line = query_tab
            .error
            .as_deref()
            .and_then(crate::gui::sql_highlight::extract_error_line);

        if self.find_replace.open {
            egui::Frame::new()
                .fill(theme.bg_surface)
                .stroke(Stroke::new(1.0, theme.border_hairline))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Find:").small().color(theme.text_muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.find_replace.query)
                                .desired_width(160.0),
                        );
                        ui.checkbox(&mut self.find_replace.case_sensitive, "Aa");
                        ui.checkbox(&mut self.find_replace.use_regex, ".*");
                        match self.find_replace.find_matches(&sql_text) {
                            Ok(m) if !self.find_replace.query.is_empty() => {
                                badge_pill(
                                    ui,
                                    &format!("{} matches", m.len()),
                                    theme.accent_secondary,
                                );
                            }
                            Err(e) => {
                                ui.colored_label(theme.semantic_err, e);
                            }
                            _ => {}
                        }
                        if ui.small_button("Replace").clicked() {
                            self.find_replace.show_replace = !self.find_replace.show_replace;
                        }
                        if ui.small_button("×").clicked() {
                            self.find_replace.open = false;
                        }
                    });
                    if self.find_replace.show_replace {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Replace:").small().color(theme.text_muted));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.find_replace.replacement)
                                    .desired_width(160.0),
                            );
                            if ui.small_button("Replace All").clicked() {
                                if let Ok((replaced, count)) =
                                    self.find_replace.replace_all(&sql_text)
                                {
                                    sql_text = replaced;
                                    self.store.status = format!("Replaced {count} occurrence(s)");
                                }
                            }
                        });
                    }
                });
            ui.add_space(4.0);
        }

        let editor_stroke = if focused {
            Stroke::new(1.5, theme.accent_primary)
        } else {
            Stroke::new(1.0, theme.border_hairline)
        };
        let mut cursor = None;
        let mut selection_slice: Option<String> = None;
        let line_count = sql_text.lines().count().max(1);
        let font_size = self.editor_font_size;
        let theme_for_hl = theme.clone();
        egui::Frame::new()
            .fill(theme.bg_surface)
            .stroke(editor_stroke)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    // Synchronized line-number gutter
                    let gutter: String = (1..=line_count)
                        .map(|n| format!("{n:>3}"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    ui.label(
                        RichText::new(gutter)
                            .font(FontId::monospace(font_size))
                            .color(if error_line.is_some() {
                                theme.semantic_warn
                            } else {
                                theme.text_muted
                            }),
                    );
                    ui.separator();

                    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
                        let mut job = crate::gui::sql_highlight::highlight_sql(
                            buf.as_str(),
                            font_size,
                            &theme_for_hl,
                            error_line,
                        );
                        job.wrap.max_width = wrap_width;
                        ui.fonts_mut(|f| f.layout_job(job))
                    };

                    let mut draw_editor = |ui: &mut egui::Ui| {
                        let output = egui::TextEdit::multiline(&mut sql_text)
                            .id(editor_id)
                            .frame(egui::Frame::NONE)
                            .code_editor()
                            .font(FontId::monospace(font_size))
                            .layouter(&mut layouter)
                            .desired_rows(8)
                            .desired_width(if self.wrap_contents {
                                f32::INFINITY
                            } else {
                                ui.available_width().max(560.0)
                            })
                            .hint_text(
                                "Write your SQL query here... (Ctrl+Space: suggestions, Ctrl+F: find)",
                            )
                            .show(ui);
                        if let Some(r) = output.cursor_range {
                            let p = r.primary.index.0;
                            let s = r.secondary.index.0;
                            cursor = Some(p);
                            selection_slice =
                                crate::core::sql_identifier::selected_sql_slice(&sql_text, p, s)
                                    .map(str::to_string);
                        }
                    };
                    if self.wrap_contents {
                        draw_editor(ui);
                    } else {
                        egui::ScrollArea::horizontal()
                            .id_salt(("sql_editor_hscroll", qid))
                            .show(ui, draw_editor);
                    }
                });
            });

        if cursor.is_some() {
            self.editor_cursor_char = cursor;
        }
        let changed = sql_text != query_tab.query;
        let sel_str = selection_slice.as_deref().unwrap_or("");
        let sel_changed = cursor.is_some() && sel_str != query_tab.selected_query;
        if changed || sel_changed {
            self.store
                .update_query_if_needed(&sql_text, Some(sel_str), None);
        }
        if let (Some(cursor), true) = (cursor, changed || explicit) {
            self.refresh_completions(&query_tab.database, &sql_text, cursor, explicit);
        }
        let picked = self.render_completion_strip(ui, accept);
        if let Some(label) = picked {
            self.apply_completion(ui.ctx(), editor_id, &sql_text, &label);
        }

        let detected_params = extract_query_parameters(&query_tab.query);
        if !detected_params.is_empty() {
            egui::Frame::new()
                .fill(theme.bg_surface)
                .stroke(Stroke::new(1.0, theme.border_hairline))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        badge_pill(ui, "PARAMS", theme.accent_secondary);
                        for p_name in detected_params {
                            ui.label(RichText::new(format!("{p_name} =")).monospace());
                            let entry = self.store.query_params.entry(p_name.clone()).or_default();
                            egui::ComboBox::from_id_salt(("param_kind", &p_name))
                                .width(80.0)
                                .selected_text(entry.kind.label())
                                .show_ui(ui, |ui| {
                                    for kind in ParamKind::ALL {
                                        ui.selectable_value(&mut entry.kind, kind, kind.label());
                                    }
                                });
                            match entry.kind {
                                ParamKind::Null => {}
                                ParamKind::Boolean => {
                                    let mut on = entry.text.eq_ignore_ascii_case("true");
                                    ui.checkbox(&mut on, "");
                                    entry.text = on.to_string();
                                }
                                ParamKind::Text | ParamKind::Number => {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut entry.text)
                                            .desired_width(100.0),
                                    );
                                }
                            }
                        }
                    });
                });
        }

        ui.add_space(4.0);
        egui::Frame::new()
            .fill(theme.bg_surface)
            .stroke(Stroke::new(1.0, theme.border_hairline))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.wrap_contents, "Wrap")
                        .on_hover_text("Wrap long SQL lines in editor");
                    if ui
                        .small_button("A-")
                        .on_hover_text("Decrease editor font size")
                        .clicked()
                    {
                        self.editor_font_size = (self.editor_font_size - 1.0).max(10.0);
                    }
                    if ui
                        .small_button("A+")
                        .on_hover_text("Increase editor font size")
                        .clicked()
                    {
                        self.editor_font_size = (self.editor_font_size + 1.0).min(24.0);
                    }
                    paint_icon_ui(
                        ui,
                        IconKind::Lock,
                        12.0,
                        if self.store.read_only_mode {
                            theme.semantic_warn
                        } else {
                            theme.text_muted
                        },
                    );
                    ui.checkbox(&mut self.store.read_only_mode, "Read-Only")
                        .on_hover_text("Block INSERT/UPDATE/DELETE/DDL statements");
                    if self.store.read_only_mode {
                        badge_pill(ui, "RO", theme.semantic_warn);
                    }
                    self.render_tx_toolbar_controls(ui, qid);
                    ui.separator();
                    if matches!(client_key.as_str(), "mysql" | "sqlserver")
                        && icon_subtle_button(ui, &theme, IconKind::Warning, "Notes").clicked()
                    {
                        self.show_client_info_modal = true;
                    }
                    if icon_subtle_button(ui, &theme, IconKind::Format, "Format")
                        .on_hover_text("Format SQL (Ctrl+I)")
                        .clicked()
                    {
                        self.format_current_query();
                    }
                    if icon_subtle_button(ui, &theme, IconKind::Bookmark, "Bookmarks").clicked() {
                        self.show_bookmarks_modal = true;
                    }
                    if icon_subtle_button(ui, &theme, IconKind::Diagram, "ERD").clicked() {
                        if let Some(db) = self.store.current_database() {
                            self.spawn_generate_erd(&db);
                        }
                    }
                    if icon_subtle_button(ui, &theme, IconKind::Import, "Import")
                        .on_hover_text("Import CSV or JSON rows into a table")
                        .clicked()
                    {
                        self.import_modal = Some(Default::default());
                    }
                    if icon_subtle_button(ui, &theme, IconKind::FolderOpen, "Open")
                        .on_hover_text("Open .sql file (Ctrl+O)")
                        .clicked()
                    {
                        self.show_open_query_modal = true;
                    }
                    if icon_subtle_button(ui, &theme, IconKind::Save, "Save")
                        .on_hover_text("Save .sql file (Ctrl+S)")
                        .clicked()
                    {
                        self.show_save_query_modal = true;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if query_tab.is_executing && allow_cancel {
                            if ui
                                .add_enabled_ui(!query_tab.is_canceling, |ui| {
                                    icon_subtle_button(ui, &theme, IconKind::Stop, "Cancel")
                                })
                                .inner
                                .clicked()
                            {
                                self.spawn_cancel_query(qid);
                            }
                        } else if icon_subtle_button(ui, &theme, IconKind::Trash, "Clear").clicked()
                        {
                            self.store.update_query_if_needed("", Some(""), None);
                        }

                        let has_selection = !query_tab.selected_query.trim().is_empty();
                        let (exec_label, exec_tip) = if has_selection {
                            (
                                "Execute Selection",
                                "Execute highlighted SQL selection (Ctrl+Enter / Ctrl+R)",
                            )
                        } else {
                            ("Execute", "Execute full SQL script (Ctrl+Enter / Ctrl+R)")
                        };
                        if ui
                            .add_enabled_ui(!query_tab.is_executing, |ui| {
                                icon_primary_button(ui, &theme, IconKind::Play, exec_label)
                            })
                            .inner
                            .on_hover_text(exec_tip)
                            .clicked()
                        {
                            self.trigger_execute_current_query();
                        }
                        if ui
                            .add_enabled_ui(!query_tab.is_executing, |ui| {
                                icon_subtle_button(ui, &theme, IconKind::Play, "Run Stmt")
                            })
                            .inner
                            .on_hover_text("Execute statement at cursor (Shift+Ctrl+Enter)")
                            .clicked()
                        {
                            self.trigger_execute_statement_at_cursor();
                        }
                    });
                });
            });

        ui.add_space(6.0);
        self.render_query_results(ui, &query_tab);
    }
}
