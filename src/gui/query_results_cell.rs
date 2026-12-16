//! Individual result grid cell rendering, inline double-click editing, and context menu.

use crate::common::types::QueryRowResult;
use crate::common::utils::value_to_string;
use crate::core::export::write_clipboard_text;
use crate::gui::grid_cell_kind::{parse_bool, CellKind};
use crate::gui::theme::AppTheme;
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, text::LayoutJob, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind};
use serde_json::{Map, Value};

/// Paints one cell's text clipped with an ellipsis; returns true when the text was truncated.
fn paint_cell_text(
    ui: &egui::Ui,
    rect: Rect,
    text: &str,
    font: FontId,
    color: Color32,
    right: bool,
    strike: bool,
) -> bool {
    let avail = (rect.width() - 14.0).max(8.0);
    let mut job = LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(avail);
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let x = if right {
        rect.right() - 7.0 - galley.size().x
    } else {
        rect.left() + 7.0
    };
    let pos = Pos2::new(x, rect.center().y - galley.size().y / 2.0);
    let truncated = galley.size().x >= avail - 0.5 && text.chars().count() > 3;
    let painter = ui.painter().with_clip_rect(rect);
    if strike {
        let y = rect.center().y;
        painter.line_segment(
            [Pos2::new(pos.x, y), Pos2::new(pos.x + galley.size().x, y)],
            Stroke::new(1.0, color),
        );
    }
    painter.galley(pos, galley, color);
    truncated
}

/// Text color for a non-null cell of `kind`.
fn kind_color(theme: &AppTheme, kind: CellKind) -> Color32 {
    match kind {
        CellKind::Number => theme.cell_number,
        CellKind::Bool => theme.cell_bool,
        CellKind::Temporal => theme.cell_temporal,
        CellKind::Json | CellKind::Uuid => theme.text_muted,
        CellKind::Text => theme.text_primary,
    }
}

impl RustSqlGuiApp {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_result_cell(
        &mut self,
        ui: &mut egui::Ui,
        idx: usize,
        row_idx: usize,
        col_idx: usize,
        col_name: &str,
        kind: CellKind,
        row_data: &Map<String, Value>,
        res: &QueryRowResult,
        is_deleted: bool,
        read_only: bool,
    ) {
        let theme = self.current_theme();
        let staged = if idx == 0 {
            self.grid_edit
                .session
                .modified_cells
                .get(&(row_idx, col_name.to_string()))
                .cloned()
        } else {
            None
        };
        let val = row_data.get(col_name).unwrap_or(&Value::Null);
        let (display_text, is_null) = match &staged {
            Some(crate::core::grid_edit::CellEditValue::Null) => ("NULL".to_string(), true),
            Some(crate::core::grid_edit::CellEditValue::Value(v)) => (v.clone(), false),
            None if val.is_null() => ("NULL".to_string(), true),
            None => (value_to_string(val), false),
        };
        let metrics = theme.metrics();
        let (rect, resp) = ui.allocate_exact_size(ui.available_size_before_wrap(), Sense::click());
        let selected = idx == 0
            && self
                .grid_edit
                .session
                .selected_cells
                .contains(&(row_idx, col_idx));
        if selected {
            ui.painter().rect_filled(rect, 0.0, theme.bg_selected);
            ui.painter().rect_stroke(
                rect,
                0.0,
                Stroke::new(1.0, theme.focus_ring),
                StrokeKind::Inside,
            );
        } else if staged.is_some() {
            ui.painter()
                .rect_filled(rect, 0.0, theme.semantic_warn.gamma_multiply(0.14));
        }
        let (shown, color, font) = if is_null {
            (
                "NULL".to_string(),
                theme.text_muted,
                FontId::proportional(metrics.text.caption),
            )
        } else {
            let color = if staged.is_some() {
                theme.semantic_warn
            } else {
                kind_color(&theme, kind)
            };
            let font = if kind.monospace() {
                FontId::monospace(metrics.text.code)
            } else {
                FontId::proportional(metrics.text.body)
            };
            let text = match (kind, parse_bool(&display_text)) {
                (CellKind::Bool, Some(b)) => b.to_string(),
                _ => display_text.clone(),
            };
            (text, color, font)
        };
        let color = if is_deleted {
            theme.semantic_err
        } else {
            color
        };
        let truncated = paint_cell_text(
            ui,
            rect,
            &shown,
            font,
            color,
            kind.right_aligned(),
            is_deleted,
        );
        let resp = if truncated && !is_null {
            let preview: String = display_text.chars().take(400).collect();
            resp.on_hover_text(preview)
        } else {
            resp
        };
        if idx == 0 && !read_only && resp.double_clicked() {
            let init = if is_null {
                String::new()
            } else {
                display_text.clone()
            };
            self.grid_edit.editing_cell = Some((row_idx, col_name.to_string(), init, is_null));
        } else if idx == 0 && resp.clicked() {
            self.cell_inspector.selected_row = Some(row_data.clone());
            self.cell_inspector.selected_col = Some(col_name.to_string());
            if ui.input(|i| i.modifiers.shift) {
                if let Some(&(ar, ac)) = self.grid_edit.session.selected_cells.iter().next() {
                    self.grid_edit.session.select_rect(ar, ac, row_idx, col_idx);
                }
            } else {
                self.grid_edit.session.selected_cells.clear();
                self.grid_edit
                    .session
                    .selected_cells
                    .insert((row_idx, col_idx));
            }
        }
        resp.context_menu(|ui| {
            if ui.button("Inspect Row").clicked() {
                self.cell_inspector.selected_row = Some(row_data.clone());
                self.cell_inspector.selected_col = Some(col_name.to_string());
                self.cell_inspector.open = true;
                ui.close();
            }
            if !is_null && ui.button("Copy Cell").clicked() {
                write_clipboard_text(&display_text);
                self.store.status = "Cell value copied to clipboard".to_string();
                ui.close();
            }
            if idx == 0
                && self.grid_edit.session.selected_cells.len() > 1
                && ui.button("Copy Range (TSV)").clicked()
            {
                let tsv = self
                    .grid_edit
                    .session
                    .copy_selection_tsv(&res.rows, &res.fields);
                write_clipboard_text(&tsv);
                self.store.status = "Selected range copied as TSV".to_string();
                ui.close();
            }
            if ui.button("Open Preview").clicked() {
                self.preview_cell_value = Some(val.clone());
                ui.close();
            }
            if idx == 0 && !read_only {
                ui.separator();
                if ui.button("Edit Cell").clicked() {
                    let init = if is_null {
                        String::new()
                    } else {
                        display_text.clone()
                    };
                    self.grid_edit.editing_cell =
                        Some((row_idx, col_name.to_string(), init, is_null));
                    ui.close();
                }
                if ui.button("Duplicate Row").clicked() {
                    self.grid_edit.session.duplicate_row(row_data);
                    ui.close();
                }
                let del_label = if is_deleted {
                    "Undo Delete Row"
                } else {
                    "Delete Row"
                };
                if ui.button(del_label).clicked() {
                    if !self.grid_edit.session.deleted_rows.remove(&row_idx) {
                        self.grid_edit.session.deleted_rows.insert(row_idx);
                    }
                    ui.close();
                }
            }
        });
    }
}
