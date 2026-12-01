//! Visual `EXPLAIN` plan tree & cost flamegraph renderer (Issue #52).

use crate::common::types::QueryRowResult;
use crate::common::utils::value_to_string;
use crate::core::explain_plan::{parse_explain_result, ExplainNode};
use crate::gui::theme::{badge_pill, AppTheme};
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};

fn render_explain_node(ui: &mut egui::Ui, theme: &AppTheme, node: &ExplainNode, depth: usize) {
    let border_color = if node.is_slow {
        theme.semantic_err.gamma_multiply(0.85)
    } else {
        theme.border_hairline
    };
    let fill_color = if node.is_slow {
        theme.semantic_err.gamma_multiply(0.08)
    } else {
        theme.bg_surface
    };

    ui.indent(format!("explain_node_{depth}_{}", node.node_type), |ui| {
        egui::Frame::new()
            .fill(fill_color)
            .stroke(Stroke::new(
                if node.is_slow { 1.5 } else { 1.0 },
                border_color,
            ))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let badge_color = if node.is_slow {
                        theme.semantic_err
                    } else if node.node_type.to_uppercase().contains("INDEX") {
                        theme.semantic_ok
                    } else {
                        theme.accent_primary
                    };
                    badge_pill(ui, &node.node_type, badge_color);
                    if let Some(ref rel) = node.relation {
                        ui.label(RichText::new(format!("on {rel}")).strong());
                    }
                    if node.cost_pct > 0.0 {
                        ui.label(
                            RichText::new(format!("{:.1}% cost", node.cost_pct))
                                .monospace()
                                .small()
                                .color(if node.is_slow {
                                    theme.semantic_err
                                } else {
                                    theme.text_muted
                                }),
                        );
                    }
                    if let Some(est) = node.plan_rows {
                        let rows_lbl = match node.actual_rows {
                            Some(act) => format!("rows est:{est} / actual:{act}"),
                            None => format!("est rows:{est}"),
                        };
                        ui.label(RichText::new(rows_lbl).small().monospace());
                    }
                    if let Some(ms) = node.actual_time_ms {
                        ui.label(
                            RichText::new(format!("{ms:.2}ms"))
                                .small()
                                .monospace()
                                .color(theme.accent_secondary),
                        );
                    }
                });
                if node.cost_pct > 0.0 {
                    ui.add(
                        egui::ProgressBar::new((node.cost_pct as f32 / 100.0).clamp(0.02, 1.0))
                            .desired_height(6.0),
                    );
                }
                if let Some(ref detail) = node.detail {
                    ui.label(
                        RichText::new(detail)
                            .monospace()
                            .small()
                            .color(theme.text_muted),
                    );
                }
            });
        ui.add_space(4.0);
        for child in &node.children {
            render_explain_node(ui, theme, child, depth + 1);
        }
    });
}

/// Renders a visual `EXPLAIN` node tree & cost flamegraph (with collapsible raw plan text).
pub(crate) fn render_visual_explain(ui: &mut egui::Ui, theme: &AppTheme, res: &QueryRowResult) {
    if let Some(root) = parse_explain_result(res) {
        ui.label(
            RichText::new("Visual Execution Plan (slow / full-scan nodes highlighted in red)")
                .small()
                .color(theme.text_muted),
        );
        ui.add_space(4.0);
        render_explain_node(ui, theme, &root, 0);
        ui.add_space(6.0);
    }

    let col = res
        .fields
        .first()
        .map(|f| f.name.as_str())
        .unwrap_or("QUERY PLAN");
    let raw_lines: Vec<String> = res
        .rows
        .iter()
        .filter_map(|r| r.get(col).map(value_to_string))
        .collect();
    ui.collapsing("Raw Plan Text", |ui| {
        egui::Frame::new()
            .fill(theme.bg_surface)
            .stroke(Stroke::new(1.0, theme.border_hairline))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.monospace(raw_lines.join("\n"));
            });
    });
}
