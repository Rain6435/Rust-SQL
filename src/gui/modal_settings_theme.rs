//! Theme mode and density pickers for the Settings modal.

use crate::gui::theme_tokens::{Density, ThemeMode};
use crate::gui::RustSqlGuiApp;
use eframe::egui;

impl RustSqlGuiApp {
    /// Renders the Theme and Density combo boxes bound to the settings draft.
    pub(crate) fn theme_choice_row(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.settings_draft;
        ui.horizontal(|ui| {
            let mode = ThemeMode::from_config(&d.theme_mode);
            ui.label("Theme:");
            egui::ComboBox::from_id_salt("settings_theme_mode")
                .selected_text(mode.label())
                .show_ui(ui, |ui| {
                    for m in ThemeMode::ALL {
                        ui.selectable_value(
                            &mut d.theme_mode,
                            m.as_config().to_string(),
                            m.label(),
                        );
                    }
                });
            let density = Density::from_config(&d.ui_density);
            ui.label("Density:");
            egui::ComboBox::from_id_salt("settings_ui_density")
                .selected_text(density.label())
                .show_ui(ui, |ui| {
                    for x in Density::ALL {
                        ui.selectable_value(
                            &mut d.ui_density,
                            x.as_config().to_string(),
                            x.label(),
                        );
                    }
                });
        });
    }
}
