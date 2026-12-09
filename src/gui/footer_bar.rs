//! Desktop GUI bottom status footer bar (status, Read-Only, transaction, and connection badges).

use crate::common::types::ConnectionMode;
use crate::gui::{ActiveRoute, RustSqlGuiApp};
use eframe::egui::{self, RichText};

impl RustSqlGuiApp {
    /// Renders the bottom status bar and quick links footer.
    pub(crate) fn render_footer(&mut self, ui: &mut egui::Ui) {
        let theme = self.current_theme();
        ui.horizontal(|ui| {
            if self.store.connections.mode == Some(ConnectionMode::Emulated) {
                crate::gui::query_results::render_emulated_banner(ui);
            } else if matches!(self.route, ActiveRoute::QueryBrowser(_)) {
                crate::gui::theme::badge_pill(ui, "LIVE", theme.semantic_ok);
            }

            if let Some(q) = self.store.current_query() {
                if q.tx_aborted {
                    crate::gui::theme::badge_pill(ui, "ABORTED TRANSACTION", theme.semantic_err);
                } else if q.in_transaction {
                    crate::gui::theme::badge_pill(ui, "IN TRANSACTION", theme.semantic_warn);
                }
            }

            if self.async_ops.in_flight > 0 {
                ui.spinner();
            }

            if !self.store.status.is_empty() {
                ui.label(RichText::new(&self.store.status).color(theme.text_primary));
            } else {
                ui.label(RichText::new("Ready").color(theme.text_muted));
            }

            if let Some(t) = self.store.statement_timeout_label() {
                ui.separator();
                ui.label(RichText::new(t).small().color(theme.text_muted))
                    .on_hover_text("Per-statement timeout for this connection");
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (theme_icon, theme_label) = if theme.is_dark {
                    (crate::gui::icons::IconKind::Sun, "Light")
                } else {
                    (crate::gui::icons::IconKind::Moon, "Dark")
                };
                if ui
                    .horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        crate::gui::icons::paint_icon_ui(ui, theme_icon, 12.0, theme.text_muted);
                        ui.small_button(theme_label)
                    })
                    .inner
                    .on_hover_text("Switch color theme")
                    .clicked()
                {
                    self.settings_draft.theme_mode =
                        if theme.is_dark { "light" } else { "dark" }.to_string();
                    let base = self.settings_draft.to_base_config();
                    let _ = self.store.save_config(&base);
                }
                if ui
                    .horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        crate::gui::icons::paint_icon_ui(
                            ui,
                            crate::gui::icons::IconKind::Keyboard,
                            12.0,
                            theme.text_muted,
                        );
                        ui.small_button("Shortcuts")
                    })
                    .inner
                    .clicked()
                {
                    self.show_shortcuts_modal = true;
                }
                ui.hyperlink_to("GitHub", "https://github.com/Rain6435/Rust-SQL");
                if let Some(ref cfg) = self.store.config.data {
                    if cfg.log.console || cfg.log.file {
                        crate::gui::theme::badge_pill(
                            ui,
                            &format!("Log: {}", cfg.log.level),
                            theme.semantic_warn,
                        );
                    }
                }
            });
        });
    }
}
