//! Icon + label buttons with animated hover/press fills and visible keyboard focus.

use super::icons::{paint_icon, IconKind};
use super::theme::AppTheme;
use super::theme_tokens::Radius;
use eframe::egui::{
    self, Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Vec2,
};

/// Colors for one button style.
struct Look {
    fg: Color32,
    rest: Color32,
    hover: Color32,
    press: Color32,
    border: Color32,
    hover_border: Color32,
}

fn subtle(t: &AppTheme) -> Look {
    Look {
        fg: t.text_primary,
        rest: t.bg_surface,
        hover: t.bg_hover,
        press: t.bg_selected,
        border: t.border_hairline,
        hover_border: t.border_strong,
    }
}

fn ghost(t: &AppTheme) -> Look {
    Look {
        fg: t.text_muted,
        rest: Color32::TRANSPARENT,
        hover: t.bg_hover,
        press: t.bg_selected,
        border: Color32::TRANSPARENT,
        hover_border: Color32::TRANSPARENT,
    }
}

fn primary(t: &AppTheme) -> Look {
    let toward = if t.is_dark {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    let b = t.accent_primary;
    Look {
        fg: t.accent_primary_fg,
        rest: b,
        hover: b.lerp_to_gamma(toward, 0.12),
        press: b.lerp_to_gamma(toward, 0.22),
        border: b,
        hover_border: b,
    }
}

/// Renders an outlined secondary button with a leading vector icon and text label.
pub fn icon_subtle_button(
    ui: &mut egui::Ui,
    theme: &AppTheme,
    kind: IconKind,
    label: &str,
) -> Response {
    icon_button_inner(ui, theme, kind, label, &subtle(theme), None)
}

/// Renders a primary accent button with a leading vector icon and text label.
pub fn icon_primary_button(
    ui: &mut egui::Ui,
    theme: &AppTheme,
    kind: IconKind,
    label: &str,
) -> Response {
    icon_button_inner(ui, theme, kind, label, &primary(theme), None)
}

/// Renders a fixed-size primary button with a centered vector icon and text label.
pub fn icon_primary_button_wide(
    ui: &mut egui::Ui,
    theme: &AppTheme,
    kind: IconKind,
    label: &str,
    width: f32,
    height: f32,
) -> Response {
    icon_button_inner(
        ui,
        theme,
        kind,
        label,
        &primary(theme),
        Some(Vec2::new(width, height)),
    )
}

/// Renders a frameless icon + label button (status bars, toolbars) with a hover fill.
pub fn icon_ghost_button(
    ui: &mut egui::Ui,
    theme: &AppTheme,
    kind: IconKind,
    label: &str,
) -> Response {
    icon_button_inner(ui, theme, kind, label, &ghost(theme), None)
}

/// Renders a compact frameless icon button that reveals a hover fill, with a tooltip.
pub fn icon_only_button(
    ui: &mut egui::Ui,
    theme: &AppTheme,
    kind: IconKind,
    tooltip: &str,
) -> Response {
    let r = icon_button_inner(ui, theme, kind, "", &ghost(theme), None);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tooltip));
    r.on_hover_text(tooltip)
}

fn icon_button_inner(
    ui: &mut egui::Ui,
    theme: &AppTheme,
    kind: IconKind,
    label: &str,
    look: &Look,
    fixed: Option<Vec2>,
) -> Response {
    let icon_sz = 14.0;
    let gap = if label.is_empty() { 0.0 } else { 6.0 };
    let pad = ui.spacing().button_padding;
    let font = egui::TextStyle::Button.resolve(ui.style());
    let enabled = ui.is_enabled();
    let fg = if enabled {
        look.fg
    } else {
        theme.text_disabled
    };
    let galley =
        (!label.is_empty()).then(|| ui.painter().layout_no_wrap(label.to_string(), font, fg));
    let text_w = galley.as_ref().map_or(0.0, |g| g.size().x);
    let h = ui.spacing().interact_size.y;
    let natural = Vec2::new(pad.x * 2.0 + icon_sz + gap + text_w, h);
    let (rect, resp) = ui.allocate_exact_size(fixed.unwrap_or(natural), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let ctx = ui.ctx();
    let hot = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    let hv = ctx.animate_bool_with_time(resp.id.with("hov"), hot, theme.motion.fast);
    let pv = ctx.animate_bool_with_time(resp.id.with("prs"), down, theme.motion.fast * 0.5);
    let fill = look
        .rest
        .lerp_to_gamma(look.hover, hv)
        .lerp_to_gamma(look.press, pv);
    let border = look.border.lerp_to_gamma(look.hover_border, hv);
    let radius = CornerRadius::same(Radius::MD);
    let p = ui.painter();
    p.rect_filled(rect, radius, fill);
    if border.a() > 0 {
        p.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
    }
    if resp.has_focus() {
        let ring = Stroke::new(2.0, theme.focus_ring);
        p.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(Radius::MD + 2),
            ring,
            StrokeKind::Outside,
        );
    }
    let content_w = icon_sz + gap + text_w;
    let start_x = rect.center().x - content_w * 0.5;
    let icon_rect = Rect::from_center_size(
        Pos2::new(start_x + icon_sz * 0.5, rect.center().y),
        Vec2::splat(icon_sz),
    );
    let icon_color = if hv > 0.0 && look.fg == theme.text_muted {
        theme.text_primary
    } else {
        fg
    };
    paint_icon(p, icon_rect, kind, icon_color);
    if let Some(g) = galley {
        let pos = Pos2::new(icon_rect.right() + gap, rect.center().y - g.size().y * 0.5);
        p.galley(pos, g, fg);
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}
