//! Collapsible "Table tools" section: inline edit controls and server-side browse filters.

use crate::common::types::QueryRowResult;
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, RichText};

impl RustSqlGuiApp {
    /// Renders edit and server-filter bars inside a collapsed-by-default header.
    ///
    /// The section is forced open while edits are staged so pending changes are never hidden.
    pub(crate) fn render_grid_tools(&mut self, ui: &mut egui::Ui, res: &QueryRowResult) {
        let theme = self.current_theme();
        let staged = self.grid_edit.session.staged_count();
        let title = if staged > 0 {
            format!("Table tools ({staged} staged)")
        } else {
            "Table tools: edit rows, server-side filter".to_string()
        };
        let color = if staged > 0 {
            theme.semantic_warn
        } else {
            theme.text_muted
        };
        egui::CollapsingHeader::new(
            RichText::new(title)
                .size(theme.metrics().text.label)
                .color(color),
        )
        .id_salt("grid_tools_header")
        .default_open(false)
        .open(if staged > 0 { Some(true) } else { None })
        .show(ui, |ui| {
            self.render_grid_edit_bar(ui, res);
            self.render_server_browse_bar(ui, res);
        });
    }
}
