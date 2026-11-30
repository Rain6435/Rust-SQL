//! Interactive pan/zoom ERD canvas with draggable table nodes, PK/FK column badges,
//! crow's-foot relationship lines, and Mermaid source export toggle (Issue #52).

use crate::gui::theme::{subtle_button, AppTheme};
use eframe::egui::{
    self, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use std::collections::HashMap;

/// Parsed table node for the interactive ERD canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErdTableNode {
    /// Table name.
    pub name: String,
    /// `(type_name, column_name, key_badge)` tuples.
    pub columns: Vec<(String, String, Option<String>)>,
}

/// Parsed foreign-key relationship edge between two ERD tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErdRelation {
    /// Source table name.
    pub from_table: String,
    /// Target table name.
    pub to_table: String,
    /// Relationship label (e.g. foreign key column name).
    pub label: String,
}

/// Interactive pan/zoom and drag state for the ERD canvas.
#[derive(Debug, Clone)]
pub struct ErdCanvasState {
    /// Pan offset in canvas pixels.
    pub pan: Vec2,
    /// Zoom factor (`0.4..=2.5`).
    pub zoom: f32,
    /// World positions of each table node keyed by table name.
    pub node_positions: HashMap<String, Pos2>,
    /// Currently dragged table node, if any.
    pub dragging_node: Option<String>,
    /// Toggle to view/copy raw Mermaid source alongside the interactive canvas.
    pub show_mermaid_source: bool,
}

impl Default for ErdCanvasState {
    fn default() -> Self {
        Self {
            pan: Vec2::new(24.0, 24.0),
            zoom: 1.0,
            node_positions: HashMap::new(),
            dragging_node: None,
            show_mermaid_source: false,
        }
    }
}

/// Parses a Mermaid `erDiagram` string into structured [`ErdTableNode`]s and [`ErdRelation`]s.
pub fn parse_mermaid_erd(mermaid: &str) -> (Vec<ErdTableNode>, Vec<ErdRelation>) {
    let mut tables: Vec<ErdTableNode> = Vec::new();
    let mut relations: Vec<ErdRelation> = Vec::new();
    let mut current: Option<ErdTableNode> = None;

    for raw in mermaid.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("erDiagram") {
            continue;
        }
        if let Some(ref mut node) = current {
            if line == "}" {
                tables.push(current.take().unwrap());
            } else {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 2 {
                    let ty = parts[0].to_string();
                    let col = parts[1].to_string();
                    let badge = parts.get(2).map(|s| (*s).to_string());
                    node.columns.push((ty, col, badge));
                }
            }
            continue;
        }
        if line.ends_with('{') {
            let name = line.trim_end_matches('{').trim().to_string();
            if !name.is_empty() {
                current = Some(ErdTableNode {
                    name,
                    columns: Vec::new(),
                });
            }
        } else if line.contains("--") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 {
                let from_table = parts[0].to_string();
                let to_table = parts[2].to_string();
                let label = line
                    .split_once(':')
                    .map(|(_, l)| l.trim().trim_matches('"').to_string())
                    .unwrap_or_default();
                relations.push(ErdRelation {
                    from_table,
                    to_table,
                    label,
                });
            }
        }
    }
    if let Some(node) = current {
        tables.push(node);
    }
    (tables, relations)
}

/// Renders the interactive pan/zoom draggable-node ERD canvas.
pub(crate) fn render_erd_canvas(
    ui: &mut egui::Ui,
    theme: &AppTheme,
    state: &mut ErdCanvasState,
    mermaid: &str,
) {
    let (tables, relations) = parse_mermaid_erd(mermaid);

    ui.horizontal(|ui| {
        if ui.add(subtle_button(theme, "Zoom +")).clicked() {
            state.zoom = (state.zoom * 1.15).min(2.5);
        }
        if ui.add(subtle_button(theme, "Zoom -")).clicked() {
            state.zoom = (state.zoom / 1.15).max(0.4);
        }
        if ui.add(subtle_button(theme, "Reset View")).clicked() {
            state.pan = Vec2::new(24.0, 24.0);
            state.zoom = 1.0;
            state.node_positions.clear();
        }
        ui.label(
            RichText::new(format!(
                "Zoom: {:.0}%  ·  Drag nodes or pan canvas",
                state.zoom * 100.0
            ))
            .small()
            .color(theme.text_muted),
        );
        ui.checkbox(&mut state.show_mermaid_source, "Mermaid Source");
    });
    ui.add_space(4.0);

    // Initialize grid layout for any unpositioned tables
    for (i, t) in tables.iter().enumerate() {
        state
            .node_positions
            .entry(t.name.clone())
            .or_insert_with(|| {
                let col = (i % 3) as f32;
                let row = (i / 3) as f32;
                Pos2::new(col * 240.0, row * 210.0)
            });
    }

    let desired = Vec2::new(ui.available_width(), 380.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(6), theme.bg_canvas);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, theme.border_hairline),
        egui::StrokeKind::Inside,
    );

    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let factor = if scroll > 0.0 { 1.08 } else { 0.92 };
            state.zoom = (state.zoom * factor).clamp(0.4, 2.5);
        }
    }

    let zoom = state.zoom;
    let to_screen = |world: Pos2, pan: Vec2| -> Pos2 {
        Pos2::new(
            rect.left() + pan.x + world.x * zoom,
            rect.top() + pan.y + world.y * zoom,
        )
    };

    let mut rects_by_name: HashMap<String, Rect> = HashMap::new();
    for t in &tables {
        let world = state
            .node_positions
            .get(&t.name)
            .copied()
            .unwrap_or(Pos2::ZERO);
        let top_left = to_screen(world, state.pan);
        let width = 190.0 * zoom;
        let height = (30.0 + (t.columns.len().max(1) as f32) * 18.0) * zoom;
        rects_by_name.insert(
            t.name.clone(),
            Rect::from_min_size(top_left, Vec2::new(width, height)),
        );
    }

    // Handle node dragging vs canvas panning
    if response.drag_started() {
        if let Some(pos) = response.interact_pointer_pos() {
            state.dragging_node = rects_by_name
                .iter()
                .find(|(_, r)| r.contains(pos))
                .map(|(name, _)| name.clone());
        }
    }
    if response.dragged() {
        let delta = response.drag_delta();
        if let Some(ref name) = state.dragging_node {
            if let Some(pos) = state.node_positions.get_mut(name) {
                *pos += delta / zoom;
            }
        } else {
            state.pan += delta;
        }
    }
    if response.drag_stopped() {
        state.dragging_node = None;
    }

    // Draw crow's-foot relationship lines
    for rel in &relations {
        if let (Some(r_from), Some(r_to)) = (
            rects_by_name.get(&rel.from_table),
            rects_by_name.get(&rel.to_table),
        ) {
            let p1 = r_from.center();
            let p2 = r_to.center();
            let stroke = Stroke::new(1.5, theme.accent_secondary);
            painter.line_segment([p1, p2], stroke);
            // Crow's-foot fork near `p2`
            let dir = (p1 - p2).normalized();
            let perp = Vec2::new(-dir.y, dir.x);
            let fork_base = p2 + dir * (14.0 * zoom);
            painter.line_segment([fork_base, p2 + perp * (6.0 * zoom)], stroke);
            painter.line_segment([fork_base, p2 - perp * (6.0 * zoom)], stroke);
            if !rel.label.is_empty() {
                let mid = p1.lerp(p2, 0.5);
                painter.text(
                    mid,
                    egui::Align2::CENTER_CENTER,
                    &rel.label,
                    FontId::proportional(10.0 * zoom),
                    theme.text_muted,
                );
            }
        }
    }

    // Draw table cards
    for t in &tables {
        let Some(&card) = rects_by_name.get(&t.name) else {
            continue;
        };
        painter.rect_filled(card, CornerRadius::same(6), theme.bg_surface);
        painter.rect_stroke(
            card,
            CornerRadius::same(6),
            Stroke::new(1.2, theme.accent_primary),
            egui::StrokeKind::Inside,
        );
        let header = Rect::from_min_size(card.min, Vec2::new(card.width(), 24.0 * zoom));
        painter.rect_filled(
            header,
            CornerRadius::same(6),
            theme.accent_primary.gamma_multiply(0.25),
        );
        painter.text(
            header.left_center() + Vec2::new(8.0 * zoom, 0.0),
            egui::Align2::LEFT_CENTER,
            &t.name,
            FontId::proportional(12.5 * zoom),
            theme.text_primary,
        );
        for (idx, (ty, col, badge)) in t.columns.iter().enumerate() {
            let y = card.top() + (34.0 + idx as f32 * 18.0) * zoom;
            let key_tag = badge
                .as_deref()
                .map(|b| format!("[{b}] "))
                .unwrap_or_default();
            let color = if badge.is_some() {
                Color32::from_rgb(245, 158, 11)
            } else {
                theme.text_primary
            };
            painter.text(
                Pos2::new(card.left() + 8.0 * zoom, y),
                egui::Align2::LEFT_CENTER,
                format!("{key_tag}{col}: {ty}"),
                FontId::monospace(10.5 * zoom),
                color,
            );
        }
    }
}
