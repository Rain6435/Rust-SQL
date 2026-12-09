//! Find/Replace and bound-parameter bars shown above and below the SQL editor.

use crate::core::params::{extract_query_parameters, ParamKind};
use crate::gui::theme::badge_pill;
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};

impl RustSqlGuiApp {
    /// Renders the Find & Replace bar when open; returns the (possibly rewritten) SQL text.
    pub(crate) fn render_find_replace_bar(
        &mut self,
        ui: &mut egui::Ui,
        mut sql_text: String,
    ) -> String {
        let theme = self.current_theme();
        if self.find_replace.open {
            egui::Frame::new()
                .fill(theme.bg_surface)
                .stroke(Stroke::new(1.0, theme.border_hairline))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Find:").small().color(theme.text_muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.find_replace.query)
                                .desired_width(160.0),
                        );
                        ui.checkbox(&mut self.find_replace.case_sensitive, "Aa");
                        ui.checkbox(&mut self.find_replace.use_regex, ".*");
                        match self.find_replace.find_matches(&sql_text) {
                            Ok(m) if !self.find_replace.query.is_empty() => {
                                badge_pill(
                                    ui,
                                    &format!("{} matches", m.len()),
                                    theme.accent_secondary,
                                );
                            }
                            Err(e) => {
                                ui.colored_label(theme.semantic_err, e);
                            }
                            _ => {}
                        }
                        if ui.small_button("Replace").clicked() {
                            self.find_replace.show_replace = !self.find_replace.show_replace;
                        }
                        if ui.small_button("×").clicked() {
                            self.find_replace.open = false;
                        }
                    });
                    if self.find_replace.show_replace {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Replace:").small().color(theme.text_muted));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.find_replace.replacement)
                                    .desired_width(160.0),
                            );
                            if ui.small_button("Replace All").clicked() {
                                if let Ok((replaced, count)) =
                                    self.find_replace.replace_all(&sql_text)
                                {
                                    sql_text = replaced;
                                    self.store.status = format!("Replaced {count} occurrence(s)");
                                }
                            }
                        });
                    }
                });
            ui.add_space(4.0);
        }
        sql_text
    }

    /// Renders the inline bound-parameter inputs for `:name` placeholders found in `sql`.
    pub(crate) fn render_param_bar(&mut self, ui: &mut egui::Ui, sql: &str) {
        let theme = self.current_theme();
        let detected_params = extract_query_parameters(sql);
        if !detected_params.is_empty() {
            egui::Frame::new()
                .fill(theme.bg_surface)
                .stroke(Stroke::new(1.0, theme.border_hairline))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        badge_pill(ui, "PARAMS", theme.accent_secondary);
                        for p_name in detected_params {
                            ui.label(RichText::new(format!("{p_name} =")).monospace());
                            let entry = self.store.query_params.entry(p_name.clone()).or_default();
                            egui::ComboBox::from_id_salt(("param_kind", &p_name))
                                .width(80.0)
                                .selected_text(entry.kind.label())
                                .show_ui(ui, |ui| {
                                    for kind in ParamKind::ALL {
                                        ui.selectable_value(&mut entry.kind, kind, kind.label());
                                    }
                                });
                            match entry.kind {
                                ParamKind::Null => {}
                                ParamKind::Boolean => {
                                    let mut on = entry.text.eq_ignore_ascii_case("true");
                                    ui.checkbox(&mut on, "");
                                    entry.text = on.to_string();
                                }
                                ParamKind::Text | ParamKind::Number => {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut entry.text)
                                            .desired_width(100.0),
                                    );
                                }
                            }
                        }
                    });
                });
        }
    }
}
