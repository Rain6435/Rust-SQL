//! Multi-tab SQL query bar, code editor, inline parameter binding inputs, and action toolbar.

use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, CornerRadius, FontId, Key, Margin, RichText, Stroke};

impl RustSqlGuiApp {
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

        sql_text = self.render_find_replace_bar(ui, sql_text);

        let editor_stroke = if focused {
            Stroke::new(1.5, theme.accent_primary)
        } else {
            Stroke::new(1.0, theme.border_hairline)
        };
        let mut cursor = None;
        let mut selection_slice: Option<String> = None;
        let line_count = sql_text.lines().count().max(1);
        let font_size = self.editor_font_size;
        // Bound the editor: ~line-height per row, never more than 40% of the panel.
        let editor_height = (line_count.max(8) as f32 * font_size * 1.4 + 16.0)
            .min((ui.available_height() * 0.4).max(140.0));
        let theme_for_hl = theme;
        egui::Frame::new()
            .fill(theme.bg_surface)
            .stroke(editor_stroke)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("sql_editor_vscroll", qid))
                    .max_height(editor_height)
                    .auto_shrink([false, true])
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

        self.render_param_bar(ui, &query_tab.query);

        ui.add_space(4.0);
        self.render_editor_action_bar(ui, qid, &query_tab, &client_key, allow_cancel);
        ui.add_space(6.0);
        self.render_query_results(ui, &query_tab);
    }
}
