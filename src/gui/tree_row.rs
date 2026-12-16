//! Explorer tree primitives: painted chevron toggle, hover-fading labels and database rows.

use crate::gui::icons::{paint_icon, IconKind};
use crate::gui::theme::AppTheme;
use eframe::egui::{
    self, Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Vec2,
};

/// Fade factor (0..=1) for hover on `resp`, using the theme's fast motion.
fn hover_t(ui: &egui::Ui, theme: &AppTheme, resp: &Response) -> f32 {
    ui.ctx()
        .animate_bool_with_time(resp.id.with("hov"), resp.hovered(), theme.motion.fast)
}

fn focus_ring(ui: &egui::Ui, theme: &AppTheme, resp: &Response, rect: Rect) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(2.0, theme.focus_ring),
            StrokeKind::Inside,
        );
    }
}

/// A small painted expand/collapse chevron; returns the click response.
pub fn chevron_button(ui: &mut egui::Ui, theme: &AppTheme, expanded: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
    // Rotate 0 -> 90deg by swapping glyphs at the midpoint of the animation.
    let open = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("open"), expanded, theme.motion.base);
    let kind = if open > 0.5 {
        IconKind::ChevronDown
    } else {
        IconKind::ChevronRight
    };
    let t = hover_t(ui, theme, &resp);
    let color = theme.text_muted.lerp_to_gamma(theme.text_primary, t);
    paint_icon(ui.painter(), rect, kind, color);
    focus_ring(ui, theme, &resp, rect);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A full-width clickable label row with an animated hover fill (replaces `ui.link`).
pub fn tree_label(ui: &mut egui::Ui, theme: &AppTheme, text: &str, selected: bool) -> Response {
    let h = theme.metrics().row_height;
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width().max(40.0), h), Sense::click());
    paint_row(ui, theme, &resp, rect, text, selected, theme.text_primary);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn paint_row(
    ui: &egui::Ui,
    theme: &AppTheme,
    resp: &Response,
    rect: Rect,
    text: &str,
    selected: bool,
    color: Color32,
) {
    let t = hover_t(ui, theme, resp);
    let fill = if selected {
        theme.bg_selected
    } else {
        Color32::TRANSPARENT.lerp_to_gamma(theme.bg_hover, t)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(3), fill);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let pos = Pos2::new(rect.left() + 6.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().with_clip_rect(rect).galley(pos, galley, color);
    focus_ring(ui, theme, resp, rect);
}

/// A database row: chevron, icon and name on one hit target. Returns the row response.
pub fn database_row(
    ui: &mut egui::Ui,
    theme: &AppTheme,
    name: &str,
    current: bool,
    expanded: bool,
) -> Response {
    let h = theme.metrics().row_height + 2.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    let t = hover_t(ui, theme, &resp);
    let fill = if current {
        theme.accent_subtle
    } else {
        Color32::TRANSPARENT.lerp_to_gamma(theme.bg_hover, t)
    };
    let open = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("open"), expanded, theme.motion.base);
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(3), fill);
    if current {
        let bar = Rect::from_min_size(rect.min, Vec2::new(2.0, rect.height()));
        p.rect_filled(bar, CornerRadius::same(1), theme.accent_primary);
    }
    let cy = rect.center().y;
    let chev = Rect::from_center_size(Pos2::new(rect.left() + 12.0, cy), Vec2::splat(14.0));
    let kind = if open > 0.5 {
        IconKind::ChevronDown
    } else {
        IconKind::ChevronRight
    };
    paint_icon(p, chev, kind, theme.text_muted);
    let icon = Rect::from_center_size(Pos2::new(rect.left() + 30.0, cy), Vec2::splat(14.0));
    let icon_color = if current {
        theme.accent_secondary
    } else {
        theme.text_muted
    };
    paint_icon(p, icon, IconKind::Database, icon_color);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = p.layout_no_wrap(name.to_string(), font, theme.text_primary);
    let pos = Pos2::new(rect.left() + 44.0, cy - galley.size().y / 2.0);
    p.with_clip_rect(rect)
        .galley(pos, galley, theme.text_primary);
    focus_ring(ui, theme, &resp, rect);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
