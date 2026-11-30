//! Confirmation dialog for closing tabs or disconnecting with an uncommitted transaction.

use crate::gui::theme::{danger_button, subtle_button};
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, RichText};

impl RustSqlGuiApp {
    /// Renders the confirmation modal when closing a query tab that has an open transaction.
    pub(crate) fn render_close_tx_tab_modal(&mut self, ctx: &egui::Context) {
        let Some(qid) = self.pending_close_tx_tab else {
            return;
        };
        let theme = self.current_theme();
        let tab_name = self
            .store
            .queries
            .queries_by_id
            .get(&qid)
            .map(|q| q.name.clone())
            .unwrap_or_else(|| format!("Tab #{qid}"));

        egui::Window::new("Uncommitted Transaction")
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
}
