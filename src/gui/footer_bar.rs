//! Desktop GUI bottom status bar: connection state, transaction flags, status text and quick actions.

use crate::common::types::ConnectionMode;
use crate::gui::icons::{icon_ghost_button, IconKind};
use crate::gui::theme::{badge_pill, AppTheme};
use crate::gui::theme_tokens::ThemeMode;
use crate::gui::{ActiveRoute, RustSqlGuiApp};
use eframe::egui::{self, Color32, RichText, Vec2};

/// Paints a connection-state dot that gently pulses while background work is in flight.
fn status_dot(ui: &mut egui::Ui, theme: &AppTheme, color: Color32, busy: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
    let mut alpha = 1.0;
    if busy && theme.motion.enabled {
        let t = ui.input(|i| i.time) as f32;
        alpha = 0.55 + 0.45 * (t * std::f32::consts::TAU * 0.9).sin().abs();
        ui.ctx().request_repaint();
    }
    ui.painter()
        .circle_filled(rect.center(), 3.5, color.gamma_multiply(alpha));
}

impl RustSqlGuiApp {
    /// Renders the bottom status bar.
    pub(crate) fn render_footer(&mut self, ui: &mut egui::Ui) {
        let theme = self.current_theme();
        let small = theme.metrics().text.label;
        let busy = self.async_ops.in_flight > 0;
        ui.horizontal_centered(|ui| {
            if self.store.connections.mode == Some(ConnectionMode::Emulated) {
                crate::gui::query_results::render_emulated_banner(ui);
            } else if matches!(self.route, ActiveRoute::QueryBrowser(_)) {
                status_dot(ui, &theme, theme.semantic_ok, busy);
                ui.label(
                    RichText::new("Connected")
                        .size(small)
                        .color(theme.text_muted),
                );
            } else {
                status_dot(ui, &theme, theme.text_disabled, busy);
            }
            if let Some(q) = self.store.current_query() {
                if q.tx_aborted {
                    badge_pill(ui, "ABORTED TRANSACTION", theme.semantic_err);
                } else if q.in_transaction {
                    badge_pill(ui, "IN TRANSACTION", theme.semantic_warn);
                }
            }
            ui.separator();
            let (text, color) = if self.store.status.is_empty() {
                ("Ready".to_string(), theme.text_muted)
            } else {
                (self.store.status.clone(), theme.text_primary)
            };
            ui.label(RichText::new(text).size(small).color(color));
            if let Some(t) = self.store.statement_timeout_label() {
                ui.separator();
                ui.label(RichText::new(t).size(small).color(theme.text_muted))
                    .on_hover_text("Per-statement timeout for this connection");
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (icon, label, next) = match theme.mode {
                    ThemeMode::Light => (IconKind::Sun, "Light", "dark"),
                    ThemeMode::Dark => (IconKind::Moon, "Dark", "light"),
                    ThemeMode::HighContrast => (IconKind::Sun, "High contrast", "light"),
                };
                if icon_ghost_button(ui, &theme, icon, label)
                    .on_hover_text(format!("Theme: {label}. Click to switch to {next}"))
                    .clicked()
                {
                    self.settings_draft.theme_mode = next.to_string();
                    let base = self.settings_draft.to_base_config();
                    let _ = self.store.save_config(&base);
                }
                if icon_ghost_button(ui, &theme, IconKind::Keyboard, "Shortcuts").clicked() {
                    self.show_shortcuts_modal = true;
                }
                ui.hyperlink_to(
                    RichText::new("GitHub").size(small),
                    "https://github.com/Rain6435/Rust-SQL",
                );
                if let Some(ref cfg) = self.store.config.data {
                    if cfg.log.console || cfg.log.file {
                        badge_pill(ui, &format!("Log: {}", cfg.log.level), theme.semantic_warn);
                    }
                }
            });
        });
    }
}
