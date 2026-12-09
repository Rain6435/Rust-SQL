//! WCAG 2.x contrast helpers used to keep every theme palette readable.

use eframe::egui::Color32;

fn channel(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Relative luminance of an sRGB color.
pub fn luminance(c: Color32) -> f32 {
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

/// WCAG contrast ratio between two opaque colors (1.0 ..= 21.0).
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Picks black or white, whichever reads better on `bg`.
pub fn readable_on(bg: Color32) -> Color32 {
    if contrast_ratio(Color32::BLACK, bg) >= contrast_ratio(Color32::WHITE, bg) {
        Color32::from_rgb(10, 10, 12)
    } else {
        Color32::WHITE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::theme::AppTheme;

    #[test]
    fn ratio_matches_known_values() {
        assert!((contrast_ratio(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        assert!((contrast_ratio(Color32::WHITE, Color32::WHITE) - 1.0).abs() < 0.001);
    }

    fn check(name: &str, t: &AppTheme, min_text: f32, min_ui: f32) {
        let surfaces = [
            t.bg_canvas,
            t.bg_surface,
            t.bg_elevated,
            t.bg_hover,
            t.bg_selected,
            t.table_stripe,
            t.grid_header_bg,
        ];
        let text = [
            ("text_primary", t.text_primary),
            ("text_muted", t.text_muted),
            ("accent_secondary", t.accent_secondary),
            ("ok", t.semantic_ok),
            ("warn", t.semantic_warn),
            ("err", t.semantic_err),
            ("cell_number", t.cell_number),
            ("cell_temporal", t.cell_temporal),
            ("cell_bool", t.cell_bool),
        ];
        for (n, fg) in text {
            for bg in surfaces {
                let r = contrast_ratio(fg, bg);
                assert!(
                    r >= min_text,
                    "{name}: {n} on {bg:?} is {r:.2} < {min_text}"
                );
            }
        }
        let r = contrast_ratio(t.accent_primary_fg, t.accent_primary);
        assert!(r >= min_text, "{name}: accent_fg on accent {r:.2}");
        for (n, fg) in [
            ("border_strong", t.border_strong),
            ("focus_ring", t.focus_ring),
        ] {
            for bg in [t.bg_canvas, t.bg_surface, t.bg_elevated] {
                let r = contrast_ratio(fg, bg);
                assert!(r >= min_ui, "{name}: {n} on {bg:?} is {r:.2} < {min_ui}");
            }
        }
    }

    #[test]
    fn light_and_dark_meet_wcag_aa() {
        check("light", &AppTheme::LIGHT, 4.5, 3.0);
        check("dark", &AppTheme::DARK, 4.5, 3.0);
    }

    #[test]
    fn high_contrast_meets_wcag_aaa() {
        check("high-contrast", &AppTheme::HIGH_CONTRAST, 7.0, 4.5);
    }
}
