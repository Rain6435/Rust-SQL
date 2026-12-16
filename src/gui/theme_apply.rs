//! Maps [`AppTheme`] tokens onto `egui::Visuals` and `egui::Style`.

use super::theme::AppTheme;
use super::theme_tokens::Radius;
use eframe::egui::{self, CornerRadius, Margin, Stroke, TextStyle, Vec2};

impl AppTheme {
    /// Applies this theme's palette, spacing, outlines, type scale and animation timing to `ctx`.
    pub fn apply(&self, ctx: &egui::Context) {
        let mut v = if self.is_dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        let md = CornerRadius::same(Radius::MD);
        let hc = self.mode == super::theme_tokens::ThemeMode::HighContrast;
        let ring = if hc { 2.5 } else { 1.5 };

        v.panel_fill = self.bg_canvas;
        v.window_fill = self.bg_surface;
        v.extreme_bg_color = self.bg_canvas;
        v.faint_bg_color = self.table_stripe;
        v.code_bg_color = self.bg_canvas;
        v.hyperlink_color = self.accent_secondary;
        v.warn_fg_color = self.semantic_warn;
        v.error_fg_color = self.semantic_err;
        v.window_corner_radius = CornerRadius::same(Radius::LG);
        v.window_stroke = Stroke::new(1.0, self.border_strong);
        v.menu_corner_radius = md;
        v.selection.bg_fill = self.accent_primary.gamma_multiply(0.30);
        v.selection.stroke = Stroke::new(ring, self.focus_ring);

        let w = &mut v.widgets;
        w.noninteractive.bg_fill = self.bg_surface;
        w.noninteractive.weak_bg_fill = self.bg_surface;
        w.noninteractive.bg_stroke = Stroke::new(1.0, self.border_hairline);
        w.noninteractive.fg_stroke = Stroke::new(1.0, self.text_primary);
        w.noninteractive.corner_radius = md;

        w.inactive.bg_fill = self.bg_elevated;
        w.inactive.weak_bg_fill = self.bg_surface;
        w.inactive.bg_stroke = Stroke::new(1.0, self.border_strong);
        w.inactive.fg_stroke = Stroke::new(1.0, self.text_primary);
        w.inactive.corner_radius = md;

        w.hovered.bg_fill = self.bg_hover;
        w.hovered.weak_bg_fill = self.bg_hover;
        w.hovered.bg_stroke = Stroke::new(1.0, self.text_muted);
        w.hovered.fg_stroke = Stroke::new(1.5, self.text_primary);
        w.hovered.corner_radius = md;

        w.active.bg_fill = self.bg_selected;
        w.active.weak_bg_fill = self.bg_selected;
        w.active.bg_stroke = Stroke::new(1.2, self.accent_primary);
        w.active.fg_stroke = Stroke::new(1.5, self.text_primary);
        w.active.corner_radius = md;

        w.open.bg_fill = self.bg_elevated;
        w.open.weak_bg_fill = self.bg_elevated;
        w.open.bg_stroke = Stroke::new(1.0, self.accent_primary);
        w.open.fg_stroke = Stroke::new(1.0, self.text_primary);
        w.open.corner_radius = md;

        let theme = if self.is_dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };
        ctx.set_theme(theme);
        ctx.set_visuals_of(theme, v);

        let m = self.metrics();
        let t = m.text;
        let anim = self.motion.base;
        ctx.style_mut_of(theme, |s| {
            s.animation_time = anim;
            s.spacing.item_spacing = m.item_spacing;
            s.spacing.button_padding = m.button_padding;
            s.spacing.interact_size = Vec2::new(32.0, m.control_height);
            s.spacing.window_margin = Margin::same(m.window_margin);
            s.spacing.indent = 16.0;
            s.spacing.scroll.bar_width = 8.0;
            let fonts = [
                (TextStyle::Heading, egui::FontId::proportional(t.heading)),
                (TextStyle::Body, egui::FontId::proportional(t.body)),
                (TextStyle::Button, egui::FontId::proportional(t.body)),
                (TextStyle::Small, egui::FontId::proportional(t.caption)),
                (TextStyle::Monospace, egui::FontId::monospace(t.code)),
            ];
            for (style, font) in fonts {
                s.text_styles.insert(style, font);
            }
        });
    }
}
