//! Settings modal, cell content preview modal, SSH passphrase prompt modal,
//! keyboard shortcuts modal, and database client info modal.

use crate::gui::icons::{icon_primary_button, icon_subtle_button, IconKind};
use crate::gui::theme::{modal_section, subtle_button};
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, RichText};

impl RustSqlGuiApp {
    /// Renders the application Settings modal when `self.store.config.is_editing` is true.
    pub(crate) fn render_settings_modal(&mut self, ctx: &egui::Context) {
        if !self.store.config.is_editing {
            return;
        }
        let theme = self.current_theme();
        crate::gui::modal_window::modal_window(ctx, "Settings")
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 200.0).clamp(320.0, 760.0))
                    .show(ui, |ui| {
                        modal_section(
                            ui,
                            &theme,
                            if theme.is_dark {
                                IconKind::Moon
                            } else {
                                IconKind::Sun
                            },
                            "Appearance & Layout",
                            |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(format!(
                                        "Zoom ({}%):",
                                        (self.settings_draft.zoom_factor * 100.0).round() as i32
                                    ));
                                    ui.add(
                                        egui::Slider::new(
                                            &mut self.settings_draft.zoom_factor,
                                            0.4..=3.0,
                                        )
                                        .step_by(0.2),
                                    );
                                });
                                self.theme_choice_row(ui);
                                ui.horizontal(|ui| {
                                    ui.checkbox(
                                        &mut self.settings_draft.connections_as_list,
                                        "List Connections",
                                    );
                                    ui.checkbox(
                                        &mut self.settings_draft.disabled_open_animation,
                                        "Disable Intro",
                                    );
                                    ui.checkbox(
                                        &mut self.settings_draft.reduce_motion,
                                        "Reduce motion",
                                    );
                                });
                                ui.checkbox(
                                    &mut self.settings_draft.auto_discover_databases,
                                    "Auto-discover running local databases on startup",
                                )
                                .on_hover_text(
                                    "Probes localhost ports to preload already-running databases",
                                );
                                ui.horizontal(|ui| {
                                    ui.label("Font:");
                                    const FONT_PRESETS: &[&str] = &[
                                        "Lato",
                                        "Inter",
                                        "IBM Plex Sans",
                                        "Source Sans 3",
                                        "Roboto",
                                        "JetBrains Mono",
                                        "Fira Code",
                                        "IBM Plex Mono",
                                        "Source Code Pro",
                                        "System Default",
                                    ];
                                    let current =
                                        if self.settings_draft.custom_font.trim().is_empty() {
                                            "Lato".to_string()
                                        } else {
                                            self.settings_draft.custom_font.trim().to_string()
                                        };
                                    egui::ComboBox::from_id_salt("settings_font_combo")
                                        .selected_text(&current)
                                        .width(200.0)
                                        .show_ui(ui, |ui| {
                                            for &font in FONT_PRESETS {
                                                ui.selectable_value(
                                                    &mut self.settings_draft.custom_font,
                                                    font.to_string(),
                                                    font,
                                                );
                                            }
                                            if !FONT_PRESETS.contains(&current.as_str()) {
                                                ui.selectable_value(
                                                    &mut self.settings_draft.custom_font,
                                                    current.clone(),
                                                    &current,
                                                );
                                            }
                                        });
                                });
                            },
                        );

                        ui.add_space(6.0);

                        modal_section(
                            ui,
                            &theme,
                            IconKind::Format,
                            "Editor & Query Execution",
                            |ui| {
                                ui.horizontal(|ui| {
                                    ui.checkbox(
                                        &mut self.settings_draft.enabled_auto_complete,
                                        "Auto Complete",
                                    );
                                    ui.checkbox(
                                        &mut self.settings_draft.enabled_live_auto_complete,
                                        "Live Auto Complete",
                                    );
                                });
                                ui.checkbox(
                                    &mut self.settings_draft.persist_query_history,
                                    "Persist Query History across restarts (opt-in)",
                                );
                                ui.horizontal(|ui| {
                                    ui.label("Select Top Limit:");
                                    ui.add(
                                        egui::TextEdit::singleline(
                                            &mut self.settings_draft.limit_query_default_select_top,
                                        )
                                        .desired_width(70.0),
                                    );
                                    ui.label("Result Page Size:");
                                    ui.add(
                                        egui::TextEdit::singleline(
                                            &mut self.settings_draft.result_page_size,
                                        )
                                        .desired_width(70.0),
                                    );
                                });
                                ui.checkbox(
                                    &mut self.settings_draft.history_store_bound_values,
                                    "Keep bound parameter values in query history",
                                )
                                .on_hover_text(
                                    "Off: history keeps only the query with its placeholders",
                                );
                            },
                        );

                        ui.add_space(6.0);

                        modal_section(ui, &theme, IconKind::Download, "CSV & Export", |ui| {
                            ui.horizontal(|ui| {
                                ui.label("CSV Delimiter:");
                                ui.add_enabled(
                                    !self.settings_draft.tab_delimited,
                                    egui::TextEdit::singleline(
                                        &mut self.settings_draft.csv_delimiter,
                                    )
                                    .desired_width(50.0),
                                );
                                ui.checkbox(
                                    &mut self.settings_draft.tab_delimited,
                                    "Tab Delimited (TSV)",
                                );
                            });
                        });

                        ui.add_space(6.0);

                        modal_section(ui, &theme, IconKind::Lock, "Security & Logging", |ui| {
                            if icon_subtle_button(
                                ui,
                                &theme,
                                IconKind::Lock,
                                "Trusted SSH Host Keys...",
                            )
                            .clicked()
                            {
                                self.show_host_keys_modal = true;
                            }
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut self.settings_draft.log_console, "Console");
                                ui.checkbox(&mut self.settings_draft.log_file, "File");
                                ui.label("Level:");
                                egui::ComboBox::from_id_salt("log_level_combo")
                                    .selected_text(&self.settings_draft.log_level)
                                    .show_ui(ui, |ui| {
                                        for lvl in ["debug", "info", "warn", "error"] {
                                            ui.selectable_value(
                                                &mut self.settings_draft.log_level,
                                                lvl.to_string(),
                                                lvl,
                                            );
                                        }
                                    });
                            });
                            ui.horizontal(|ui| {
                                ui.label("Log Path:");
                                ui.text_edit_singleline(&mut self.settings_draft.log_path);
                            });
                            if let Some(ref p) = self.store.config.path {
                                ui.label(
                                    RichText::new(format!("Config: {p}"))
                                        .small()
                                        .color(theme.text_muted),
                                );
                            }
                        });
                    });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_primary_button(ui, &theme, IconKind::Save, "Save").clicked() {
                            let base = self.settings_draft.to_base_config();
                            let _ = self.store.save_config(&base);
                        }
                        if ui.add(subtle_button(&theme, "Cancel")).clicked() {
                            self.store.finish_editing_config();
                        }
                    });
                });
            });
    }
}
