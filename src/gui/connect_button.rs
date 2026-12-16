//! The Connect button on a server card, which turns into a spinner while connecting.

use crate::gui::icons::{icon_primary_button, icon_primary_button_wide, IconKind};
use crate::gui::theme::AppTheme;
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, RichText};

impl RustSqlGuiApp {
    /// Draws the Connect button for server `id`. `wide` is the width to fill in grid cards.
    ///
    /// The card that was clicked shows a spinner and "Connecting…"; the others are disabled so a
    /// second connection cannot start while one is in progress.
    pub(crate) fn connect_button(
        &mut self,
        ui: &mut egui::Ui,
        theme: &AppTheme,
        id: &str,
        wide: Option<f32>,
    ) {
        let busy = self.store.connections.connecting;
        let mem = egui::Id::NULL.with("connecting_server");
        let mine = busy && ui.data(|d| d.get_temp::<String>(mem)).as_deref() == Some(id);
        if mine {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(14.0).color(theme.accent_primary));
                ui.label(RichText::new("Connecting…").color(theme.text_muted));
            });
            return;
        }
        let clicked = ui
            .add_enabled_ui(!busy, |ui| match wide {
                Some(w) => icon_primary_button_wide(ui, theme, IconKind::Play, "Connect", w, 28.0),
                None => icon_primary_button(ui, theme, IconKind::Play, "Connect"),
            })
            .inner
            .clicked();
        if clicked {
            ui.data_mut(|d| d.insert_temp(mem, id.to_string()));
            self.connect_to_server(id, None, None);
        }
    }
}
