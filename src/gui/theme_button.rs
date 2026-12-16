//! Themed buttons with animated hover/press fills, a visible focus ring and readable disabled state.

use super::theme::AppTheme;
use super::theme_contrast::readable_on;
use super::theme_tokens::Radius;
use eframe::egui::{self, Color32, CornerRadius, Response, Sense, Stroke, StrokeKind, Widget};

/// Visual role of a [`ThemedButton`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// Brand accent call to action.
    Primary,
    /// Neutral outlined action.
    Secondary,
    /// Destructive action.
    Danger,
}

/// A text button that fades between rest, hover and pressed states using the theme's motion tokens.
pub struct ThemedButton {
    theme: AppTheme,
    kind: ButtonKind,
    label: String,
}

impl ThemedButton {
    /// Creates a button of `kind` with `label`.
    pub fn new(theme: &AppTheme, kind: ButtonKind, label: &str) -> Self {
        Self {
            theme: *theme,
            kind,
            label: label.to_string(),
        }
    }

    /// (rest, hover, pressed) fills and the border color for the current kind.
    fn fills(&self) -> (Color32, Color32, Color32, Color32) {
        let t = &self.theme;
        let toward = if t.is_dark {
            Color32::WHITE
        } else {
            Color32::BLACK
        };
        match self.kind {
            ButtonKind::Secondary => (t.bg_surface, t.bg_hover, t.bg_selected, t.border_strong),
            ButtonKind::Primary => {
                let b = t.accent_primary;
                (
                    b,
                    b.lerp_to_gamma(toward, 0.12),
                    b.lerp_to_gamma(toward, 0.22),
                    b,
                )
            }
            ButtonKind::Danger => {
                let b = t.semantic_err;
                (
                    b,
                    b.lerp_to_gamma(toward, 0.12),
                    b.lerp_to_gamma(toward, 0.22),
                    b,
                )
            }
        }
    }
}

impl Widget for ThemedButton {
    fn ui(self, ui: &mut egui::Ui) -> Response {
        let t = self.theme;
        let enabled = ui.is_enabled();
        let (rest, hover, pressed, border) = self.fills();
        let fg = match self.kind {
            ButtonKind::Secondary => t.text_primary,
            ButtonKind::Primary => t.accent_primary_fg,
            ButtonKind::Danger => readable_on(rest),
        };
        let fg = if enabled { fg } else { t.text_disabled };

        let font = egui::TextStyle::Button.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(self.label.clone(), font, fg);
        let pad = ui.spacing().button_padding;
        let size = egui::vec2(
            galley.size().x + 2.0 * pad.x,
            (galley.size().y + 2.0 * pad.y).max(ui.spacing().interact_size.y),
        );
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &self.label));

        if ui.is_rect_visible(rect) {
            let ctx = ui.ctx();
            let hot = enabled && resp.hovered();
            let down = enabled && resp.is_pointer_button_down_on();
            let h = ctx.animate_bool_with_time(resp.id.with("hov"), hot, t.motion.fast);
            let p = ctx.animate_bool_with_time(resp.id.with("prs"), down, t.motion.fast * 0.5);
            let (fill, stroke) = if enabled {
                (
                    rest.lerp_to_gamma(hover, h).lerp_to_gamma(pressed, p),
                    border.lerp_to_gamma(
                        t.text_muted,
                        h * f32::from(self.kind == ButtonKind::Secondary),
                    ),
                )
            } else {
                (t.bg_elevated, t.border_hairline)
            };
            let radius = CornerRadius::same(Radius::MD);
            let painter = ui.painter();
            painter.rect_filled(rect, radius, fill);
            painter.rect_stroke(rect, radius, Stroke::new(1.0, stroke), StrokeKind::Inside);
            if resp.has_focus() {
                let ring = Stroke::new(2.0, t.focus_ring);
                painter.rect_stroke(
                    rect.expand(2.0),
                    CornerRadius::same(Radius::MD + 2),
                    ring,
                    StrokeKind::Outside,
                );
            }
            let pos = rect.center() - galley.size() / 2.0;
            painter.galley(pos, galley, fg);
        }
        if enabled {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            resp
        }
    }
}
