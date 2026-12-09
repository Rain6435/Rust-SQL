//! SQL editor bottom action toolbar (Wrap, font size, Read-Only, TX controls, Execute, Format).

use crate::gui::icons::{icon_primary_button, icon_subtle_button, paint_icon_ui, IconKind};
use crate::gui::theme::badge_pill;
use crate::gui::RustSqlGuiApp;
use crate::state::QueryTab;
use eframe::egui::{self, CornerRadius, Margin, Stroke};

impl RustSqlGuiApp {
    pub(crate) fn render_editor_action_bar(
        &mut self,
        ui: &mut egui::Ui,
        qid: u64,
        query_tab: &QueryTab,
        client_key: &str,
        allow_cancel: bool,
    ) {
        let theme = self.current_theme();
        egui::Frame::new()
            .fill(theme.bg_surface)
            .stroke(Stroke::new(1.0, theme.border_hairline))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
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
                    if matches!(client_key, "mysql" | "sqlserver")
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
    }
}
