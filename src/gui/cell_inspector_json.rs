//! Collapsible JSON tree used by the row and cell inspector.

use eframe::egui::{self, RichText};
use serde_json::Value;

/// Renders `val` as a nested, collapsible tree rooted at `key`.
pub(crate) fn render_json_tree(ui: &mut egui::Ui, id_salt: &str, key: &str, val: &Value) {
    match val {
        Value::Object(map) => {
            egui::CollapsingHeader::new(format!("{key} {{{}}}", map.len()))
                .id_salt((id_salt, key))
                .default_open(true)
                .show(ui, |ui| {
                    for (k, v) in map {
                        render_json_tree(ui, &format!("{id_salt}.{key}"), k, v);
                    }
                });
        }
        Value::Array(arr) => {
            egui::CollapsingHeader::new(format!("{key} [{}]", arr.len()))
                .id_salt((id_salt, key))
                .default_open(false)
                .show(ui, |ui| {
                    for (i, v) in arr.iter().enumerate() {
                        render_json_tree(ui, &format!("{id_salt}.{key}"), &format!("[{i}]"), v);
                    }
                });
        }
        other => {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{key}:")).strong().small());
                ui.monospace(RichText::new(other.to_string()).small());
            });
        }
    }
}
