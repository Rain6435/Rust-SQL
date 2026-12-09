//! Interactive Schema ER Diagram modal (with Mermaid source export toggle).

use crate::core::export::write_clipboard_text;
use crate::gui::icons::{icon_primary_button, IconKind};
use crate::gui::theme::{modal_section, subtle_button};
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, CornerRadius, Margin, Stroke};

impl RustSqlGuiApp {
    pub(crate) fn render_erd_modal(&mut self, ctx: &egui::Context) {
        let theme = self.current_theme();
        if let Some(ref erd) = self.erd_modal_diagram.clone() {
            crate::gui::modal_window::modal_window(ctx, "Schema ER Diagram")
                .collapsible(false)
                .resizable(true)
                .default_width(740.0)
                .show(ctx, |ui| {
                    crate::gui::erd_canvas::render_erd_canvas(
                        ui,
                        &theme,
                        &mut self.erd_canvas,
                        erd,
                    );
                    if self.erd_canvas.show_mermaid_source {
                        ui.add_space(6.0);
                        modal_section(ui, &theme, IconKind::Diagram, "Mermaid Source", |ui| {
                            egui::Frame::new()
                                .fill(theme.bg_surface)
                                .stroke(Stroke::new(1.0, theme.border_hairline))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::same(8))
                                .show(ui, |ui| {
                                    egui::ScrollArea::vertical()
                                        .max_height(150.0)
                                        .show(ui, |ui| {
                                            ui.monospace(erd);
                                        });
                                });
                        });
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_primary_button(ui, &theme, IconKind::Copy, "Copy Mermaid")
                                .clicked()
                            {
                                write_clipboard_text(erd);
                                self.store.status = "Mermaid ERD copied to clipboard".to_string();
                            }
                            if ui.add(subtle_button(&theme, "Close")).clicked() {
                                self.erd_modal_diagram = None;
                            }
                        });
                    });
                });
        }
    }
}
