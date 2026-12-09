//! Server-side table browse toolbar (WHERE, ORDER BY, keyset paging) and collapsible
//! side-panel rich cell/row inspector (JSON tree, hex dump, UUID, timestamp) (Issue #46).

use crate::common::types::QueryRowResult;
use crate::core::export::write_clipboard_text;
use crate::core::table_browse::{
    build_browse_sql, classify_cell_value, format_hex_dump, CellInspectKind, TableBrowseSpec,
};
use crate::gui::cell_inspector_json::render_json_tree;
use crate::gui::icons::{icon_only_button, IconKind};
use crate::gui::theme::{badge_pill, subtle_button};
use crate::gui::theme_tokens::Radius;
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};
use serde_json::{Map, Value};
use std::collections::HashSet;

/// UI state for server-side table browsing, pinned columns, and the side-panel row inspector.
#[derive(Debug, Clone, Default)]
pub struct CellInspectorState {
    /// Whether the collapsible side-panel row inspector is open.
    pub open: bool,
    /// Currently inspected row map.
    pub selected_row: Option<Map<String, Value>>,
    /// Currently focused column name.
    pub selected_col: Option<String>,
    /// Server-side `WHERE` filter expression (without `WHERE`).
    pub server_where: String,
    /// Server-side `ORDER BY` column name.
    pub server_order_col: String,
    /// Whether `ORDER BY` is ascending.
    pub server_order_asc: bool,
    /// Pinned column names (rendered first in the grid).
    pub pinned_columns: HashSet<String>,
    /// Last error from building a server-side browse query.
    pub browse_error: Option<String>,
}

impl RustSqlGuiApp {
    /// Renders the server-side `WHERE` / `ORDER BY` / Keyset Next Page bar above results.
    pub(crate) fn render_server_browse_bar(&mut self, ui: &mut egui::Ui, res: &QueryRowResult) {
        let theme = self.current_theme();
        let table = self.grid_edit.session.table.clone();
        let pk = self.grid_edit.session.pk_column.clone();
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Server WHERE:")
                    .small()
                    .color(theme.text_muted),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.cell_inspector.server_where)
                    .hint_text("e.g. status = 'active'")
                    .desired_width(160.0),
            );
            ui.label(RichText::new("ORDER BY:").small().color(theme.text_muted));
            ui.add(
                egui::TextEdit::singleline(&mut self.cell_inspector.server_order_col)
                    .hint_text("column")
                    .desired_width(90.0),
            );
            let dir_label = if self.cell_inspector.server_order_asc {
                "ASC"
            } else {
                "DESC"
            };
            if ui.add(subtle_button(&theme, dir_label)).clicked() {
                self.cell_inspector.server_order_asc = !self.cell_inspector.server_order_asc;
            }
            if ui
                .add(subtle_button(&theme, "Apply Server Filter"))
                .clicked()
            {
                self.run_server_browse(&table, &pk, None);
            }
            if !pk.trim().is_empty() {
                if let Some(last_pk) = res.rows.last().and_then(|r| r.get(pk.trim())).cloned() {
                    if !last_pk.is_null()
                        && ui
                            .add(subtle_button(&theme, "Next Page (Keyset)"))
                            .clicked()
                    {
                        self.run_server_browse(&table, &pk, Some(last_pk));
                    }
                }
            }
            if let Some(ref err) = self.cell_inspector.browse_error {
                ui.colored_label(theme.semantic_err, err);
            }
        });
    }

    fn run_server_browse(&mut self, table: &str, pk: &str, cursor: Option<Value>) {
        let dialect = self
            .store
            .connections
            .server
            .as_ref()
            .map(|s| s.client.clone())
            .unwrap_or_else(|| "sqlite".to_string());
        let order_by = (!self.cell_inspector.server_order_col.trim().is_empty()).then(|| {
            (
                self.cell_inspector.server_order_col.trim().to_string(),
                self.cell_inspector.server_order_asc,
            )
        });
        let spec = TableBrowseSpec {
            table: table.to_string(),
            schema: self.grid_edit.session.schema.clone(),
            dialect,
            where_clause: (!self.cell_inspector.server_where.trim().is_empty())
                .then(|| self.cell_inspector.server_where.clone()),
            order_by,
            pk_column: (!pk.trim().is_empty()).then(|| pk.trim().to_string()),
            cursor_value: cursor,
            page_size: 100,
            offset: 0,
        };
        match build_browse_sql(&spec) {
            Ok(sql) => {
                self.cell_inspector.browse_error = None;
                self.spawn_execute_query(&sql, false);
            }
            Err(e) => {
                self.cell_inspector.browse_error = Some(e);
            }
        }
    }

    /// Renders the collapsible right-hand side-panel rich row/cell inspector.
    pub(crate) fn render_cell_inspector_panel(&mut self, ui: &mut egui::Ui) {
        if !self.cell_inspector.open {
            return;
        }
        let theme = self.current_theme();
        egui::Panel::right("row_cell_inspector_panel")
            .resizable(true)
            .default_size(320.0)
            .min_size(220.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Row & Cell Inspector").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_only_button(ui, &theme, IconKind::Close, "Close inspector")
                            .clicked()
                        {
                            self.cell_inspector.open = false;
                        }
                    });
                });
                ui.add_space(4.0);
                let Some(ref row) = self.cell_inspector.selected_row else {
                    ui.label(
                        RichText::new("Click any cell in the result grid to inspect the row.")
                            .italics()
                            .color(theme.text_muted),
                    );
                    return;
                };
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (col, val) in row {
                        let focused = self.cell_inspector.selected_col.as_deref() == Some(col);
                        let title = RichText::new(col).strong().color(theme.text_primary);
                        let (fill, stroke) = if focused {
                            (theme.bg_selected, Stroke::new(1.0, theme.accent_primary))
                        } else {
                            (
                                egui::Color32::TRANSPARENT,
                                Stroke::new(1.0, theme.border_hairline),
                            )
                        };
                        egui::Frame::new()
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(Radius::MD))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(title);
                                    match classify_cell_value(val) {
                                        CellInspectKind::Null => {
                                            badge_pill(ui, "NULL", theme.text_muted)
                                        }
                                        CellInspectKind::Json(_) => {
                                            badge_pill(ui, "JSON", theme.accent_secondary)
                                        }
                                        CellInspectKind::Uuid(_) => {
                                            badge_pill(ui, "UUID", theme.accent_primary)
                                        }
                                        CellInspectKind::Timestamp(_) => {
                                            badge_pill(ui, "TIMESTAMP", theme.semantic_ok)
                                        }
                                        CellInspectKind::HexBlob(ref b) => badge_pill(
                                            ui,
                                            &format!("BLOB {}B", b.len()),
                                            theme.semantic_warn,
                                        ),
                                        CellInspectKind::Number(_) => {
                                            badge_pill(ui, "NUM", theme.accent_primary)
                                        }
                                        CellInspectKind::Bool(_) => {
                                            badge_pill(ui, "BOOL", theme.accent_secondary)
                                        }
                                        CellInspectKind::Text(_) => {}
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if icon_only_button(
                                                ui,
                                                &theme,
                                                IconKind::Copy,
                                                "Copy value",
                                            )
                                            .clicked()
                                            {
                                                write_clipboard_text(&val.to_string());
                                            }
                                        },
                                    );
                                });
                                match classify_cell_value(val) {
                                    CellInspectKind::Null => {}
                                    CellInspectKind::Json(j) => {
                                        render_json_tree(ui, col, "root", &j);
                                    }
                                    CellInspectKind::HexBlob(bytes) => {
                                        ui.monospace(
                                            RichText::new(format_hex_dump(&bytes, 256)).small(),
                                        );
                                    }
                                    CellInspectKind::Uuid(s)
                                    | CellInspectKind::Timestamp(s)
                                    | CellInspectKind::Number(s)
                                    | CellInspectKind::Text(s) => {
                                        ui.monospace(RichText::new(s).small());
                                    }
                                    CellInspectKind::Bool(b) => {
                                        ui.monospace(RichText::new(b.to_string()).small());
                                    }
                                }
                            });
                        ui.add_space(4.0);
                    }
                });
            });
    }
}
