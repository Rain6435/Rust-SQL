//! Reusable themed button, badge, card, and modal-section widgets.

use super::theme::AppTheme;
use super::theme_button::{ButtonKind, ThemedButton};
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};

/// Renders a compact outlined pill badge (e.g., dialect tag, status indicator, completion kind).
pub fn badge_pill(ui: &mut egui::Ui, text: &str, accent: Color32) {
    let fill = accent.gamma_multiply(0.16);
    let stroke = Stroke::new(1.0, accent.gamma_multiply(0.55));
    egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().strong().color(accent));
        });
}

/// Builds a primary CTA button in the theme's single brand accent.
pub fn primary_button(theme: &AppTheme, label: &str) -> ThemedButton {
    ThemedButton::new(theme, ButtonKind::Primary, label)
}

/// Builds a destructive-action button in the theme's semantic error color.
pub fn danger_button(theme: &AppTheme, label: &str) -> ThemedButton {
    ThemedButton::new(theme, ButtonKind::Danger, label)
}

/// Builds a subtle outlined secondary button.
pub fn subtle_button(theme: &AppTheme, label: &str) -> ThemedButton {
    ThemedButton::new(theme, ButtonKind::Secondary, label)
}

/// Builds a framed card container with consistent 1px outline and surface fill.
pub fn card_frame(theme: &AppTheme) -> egui::Frame {
    egui::Frame::new()
        .fill(theme.bg_surface)
        .stroke(Stroke::new(1.0, theme.border_hairline))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(12))
}

/// Renders an outlined section card inside a modal with a leading vector icon and title.
pub fn modal_section(
    ui: &mut egui::Ui,
    theme: &AppTheme,
    icon: crate::gui::icons::IconKind,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::new()
        .fill(theme.bg_canvas)
        .stroke(Stroke::new(1.0, theme.border_hairline))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                crate::gui::icons::paint_icon_ui(ui, icon, 13.0, theme.accent_secondary);
                ui.label(
                    RichText::new(title)
                        .strong()
                        .size(13.5)
                        .color(theme.accent_secondary),
                );
            });
            ui.add_space(4.0);
            add_contents(ui);
        });
}

#[cfg(test)]
mod tests {
    use super::AppTheme;

    #[test]
    fn from_dark_selects_matching_theme_polarity() {
        let dark = AppTheme::from_dark(true);
        let light = AppTheme::from_dark(false);
        assert!(dark.is_dark);
        assert!(!light.is_dark);
        assert_ne!(dark.bg_canvas, light.bg_canvas);
        assert_ne!(dark.accent_primary, light.accent_primary);
    }

    #[test]
    fn reduce_motion_makes_every_transition_instant() {
        use crate::gui::theme_tokens::{Density, ThemeMode};
        let t = AppTheme::resolve(ThemeMode::Dark, Density::Compact, true);
        assert!(!t.motion.enabled);
        assert_eq!(
            (t.motion.fast, t.motion.base, t.motion.slow),
            (0.0, 0.0, 0.0)
        );
        let t = AppTheme::resolve(ThemeMode::Dark, Density::Compact, false);
        assert!(t.motion.enabled && t.motion.fast > 0.0);
    }

    #[test]
    fn dialect_colors_are_distinct_across_major_engines() {
        let theme = AppTheme::DARK;
        let pg = theme.dialect_color("postgresql");
        let mysql = theme.dialect_color("mysql");
        let sqlite = theme.dialect_color("sqlite");
        let mssql = theme.dialect_color("sqlserver");
        let cass = theme.dialect_color("cassandra");
        assert_ne!(pg, mysql);
        assert_ne!(mysql, sqlite);
        assert_ne!(sqlite, mssql);
        assert_ne!(mssql, cass);
    }
}
