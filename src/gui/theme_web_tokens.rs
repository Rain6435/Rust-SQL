//! Keeps `web/tokens.css` in step with the desktop palettes so both UIs share one design.

#[cfg(test)]
mod tests {
    use crate::gui::theme::AppTheme;
    use eframe::egui::Color32;

    const CSS: &str = include_str!("../../web/tokens.css");

    fn hex(c: Color32) -> String {
        format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
    }

    /// Returns the `light-dark(a, b)` pair declared for `--name` in `:root`.
    fn pair(name: &str) -> (String, String) {
        let line = CSS
            .lines()
            .find(|l| l.trim_start().starts_with(&format!("--{name}:")))
            .unwrap_or_else(|| panic!("missing token --{name}"));
        let inner = line.split("light-dark(").nth(1).expect("light-dark pair");
        let inner = inner.split(')').next().unwrap();
        let (a, b) = inner.split_once(',').unwrap();
        (a.trim().to_string(), b.trim().to_string())
    }

    /// Returns the value of `--name` inside the high-contrast block.
    fn hc(name: &str) -> String {
        let block = CSS.split("[data-theme=\"hc\"]").nth(1).unwrap();
        let block = block.split('}').next().unwrap();
        let rest = block.split(&format!("--{name}:")).nth(1).unwrap();
        rest.split(';').next().unwrap().trim().to_string()
    }

    fn tokens(t: &AppTheme) -> Vec<(&'static str, Color32)> {
        vec![
            ("bg-canvas", t.bg_canvas),
            ("bg-surface", t.bg_surface),
            ("bg-elevated", t.bg_elevated),
            ("bg-header", t.bg_header),
            ("bg-hover", t.bg_hover),
            ("bg-selected", t.bg_selected),
            ("border-hairline", t.border_hairline),
            ("border-strong", t.border_strong),
            ("focus-ring", t.focus_ring),
            ("text-primary", t.text_primary),
            ("text-muted", t.text_muted),
            ("text-disabled", t.text_disabled),
            ("accent", t.accent_primary),
            ("accent-fg", t.accent_primary_fg),
            ("accent-subtle", t.accent_subtle),
            ("accent-secondary", t.accent_secondary),
            ("ok", t.semantic_ok),
            ("warn", t.semantic_warn),
            ("err", t.semantic_err),
            ("table-stripe", t.table_stripe),
            ("grid-header-bg", t.grid_header_bg),
            ("cell-number", t.cell_number),
            ("cell-temporal", t.cell_temporal),
            ("cell-bool", t.cell_bool),
        ]
    }

    #[test]
    fn light_and_dark_tokens_match_the_desktop_palettes() {
        for ((name, light), (_, dark)) in tokens(&AppTheme::LIGHT)
            .into_iter()
            .zip(tokens(&AppTheme::DARK))
        {
            assert_eq!(pair(name), (hex(light), hex(dark)), "token --{name}");
        }
    }

    #[test]
    fn high_contrast_tokens_match_the_desktop_palette() {
        for (name, color) in tokens(&AppTheme::HIGH_CONTRAST) {
            assert_eq!(hc(name), hex(color), "high-contrast token --{name}");
        }
    }
}
