//! Crisp vector icons painted directly with `egui::Painter` using `AppTheme` colors.

use crate::gui::theme::AppTheme;
use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Stroke, Vec2};

/// Vector icon variants used across the Desktop GUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Search,
    Plus,
    Settings,
    Grid,
    List,
    Edit,
    Play,
    Stop,
    Refresh,
    Disconnect,
    Database,
    Table,
    View,
    Column,
    Function,
    Index,
    Bookmark,
    Diagram,
    Import,
    FolderOpen,
    Save,
    Trash,
    Format,
    Lock,
    Chart,
    Copy,
    Download,
    Sun,
    Moon,
    Keyboard,
    Server,
    Check,
    Warning,
}

/// Allocates a square icon slot of `size` points and paints `kind` in `color`.
pub fn paint_icon_ui(ui: &mut egui::Ui, kind: IconKind, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_icon(ui.painter(), rect, kind, color);
    }
}

/// Renders an outlined secondary button with a leading vector icon and text label.
pub fn icon_subtle_button(
    ui: &mut egui::Ui,
    theme: &AppTheme,
    kind: IconKind,
    label: &str,
) -> egui::Response {
    icon_button_inner(
        ui,
        kind,
        label,
        theme.text_primary,
        theme.text_primary,
        theme.bg_surface,
        theme.border_hairline,
        theme.border_strong,
    )
}

/// Renders a primary rust-accented button with a leading vector icon and text label.
pub fn icon_primary_button(
    ui: &mut egui::Ui,
    theme: &AppTheme,
    kind: IconKind,
    label: &str,
) -> egui::Response {
    icon_button_inner(
        ui,
        kind,
        label,
        theme.accent_primary_fg,
        theme.accent_primary_fg,
        theme.accent_primary,
        theme.accent_primary,
        theme.accent_primary,
    )
}

/// Renders a full-width primary button with a centered vector icon and text label.
pub fn icon_primary_button_wide(
    ui: &mut egui::Ui,
    theme: &AppTheme,
    kind: IconKind,
    label: &str,
    width: f32,
    height: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if resp.hovered() {
            theme.accent_primary.gamma_multiply(0.9)
        } else {
            theme.accent_primary
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(4),
            fill,
            Stroke::new(1.0, theme.accent_primary),
            egui::StrokeKind::Inside,
        );

        let galley = ui.painter().layout_no_wrap(
            label.to_string(),
            egui::FontId::proportional(13.0),
            theme.accent_primary_fg,
        );
        let icon_sz = 13.0;
        let gap = 6.0;
        let total_w = icon_sz + gap + galley.size().x;
        let start_x = rect.center().x - total_w * 0.5;
        let icon_rect = Rect::from_center_size(
            Pos2::new(start_x + icon_sz * 0.5, rect.center().y),
            Vec2::splat(icon_sz),
        );
        paint_icon(ui.painter(), icon_rect, kind, theme.accent_primary_fg);
        ui.painter().galley(
            Pos2::new(
                start_x + icon_sz + gap,
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            theme.accent_primary_fg,
        );
    }
    resp
}

#[allow(clippy::too_many_arguments)]
fn icon_button_inner(
    ui: &mut egui::Ui,
    kind: IconKind,
    label: &str,
    icon_color: Color32,
    text_color: Color32,
    fill: Color32,
    stroke_color: Color32,
    hover_stroke: Color32,
) -> egui::Response {
    let icon_sz = 13.0;
    let gap = if label.is_empty() { 0.0 } else { 5.0 };
    let pad = Margin::symmetric(9, 4);
    let galley = if label.is_empty() {
        None
    } else {
        Some(ui.painter().layout_no_wrap(
            label.to_string(),
            egui::FontId::proportional(13.0),
            text_color,
        ))
    };
    let text_w = galley.as_ref().map_or(0.0, |g| g.size().x);
    let text_h = galley.as_ref().map_or(icon_sz, |g| g.size().y);
    let desired = Vec2::new(
        pad.left as f32 + icon_sz + gap + text_w + pad.right as f32,
        (text_h.max(icon_sz) + pad.top as f32 + pad.bottom as f32).max(24.0),
    );
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let stroke = Stroke::new(1.0, if hovered { hover_stroke } else { stroke_color });
        let bg = if hovered && fill != stroke_color {
            fill.gamma_multiply(1.15)
        } else {
            fill
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(4),
            bg,
            stroke,
            egui::StrokeKind::Inside,
        );
        let icon_rect = Rect::from_center_size(
            Pos2::new(
                rect.left() + pad.left as f32 + icon_sz * 0.5,
                rect.center().y,
            ),
            Vec2::splat(icon_sz),
        );
        paint_icon(ui.painter(), icon_rect, kind, icon_color);
        if let Some(g) = galley {
            let tx = icon_rect.right() + gap;
            let ty = rect.center().y - g.size().y * 0.5;
            ui.painter().galley(Pos2::new(tx, ty), g, text_color);
        }
    }
    resp
}

/// Renders a compact icon-only subtle button with a hover tooltip.
pub fn icon_only_button(
    ui: &mut egui::Ui,
    theme: &AppTheme,
    kind: IconKind,
    tooltip: &str,
) -> egui::Response {
    icon_subtle_button(ui, theme, kind, "").on_hover_text(tooltip)
}

/// Renders a small inline icon + colored label (for sidebar sections, badges, etc.).
pub fn icon_label(ui: &mut egui::Ui, kind: IconKind, icon_color: Color32, text: RichText) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        paint_icon_ui(ui, kind, 13.0, icon_color);
        ui.label(text);
    });
}

pub use super::icons_engines::{engine_logo_ui, paint_engine_logo};
pub use super::icons_paint::paint_icon;
