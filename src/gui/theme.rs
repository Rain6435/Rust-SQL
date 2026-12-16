//! Unified visual identity: semantic color tokens, density and motion for the egui Desktop GUI.
//!
//! Palettes live in `theme_palette`, sizing tokens in `theme_tokens`, and the egui style
//! mapping in `theme_apply`.

use super::theme_tokens::{Density, Metrics, Motion, ThemeMode};
use eframe::egui::Color32;

/// Semantic token set for one resolved theme (mode + density + motion).
#[derive(Debug, Clone, Copy)]
pub struct AppTheme {
    pub mode: ThemeMode,
    /// True for Dark and High-contrast (dark base).
    pub is_dark: bool,
    pub density: Density,
    pub motion: Motion,
    /// Deepest background canvas (behind panels / editor / results).
    pub bg_canvas: Color32,
    /// Primary surface for sidebars, cards and bars.
    pub bg_surface: Color32,
    /// Elevated surface for inputs and active tabs.
    pub bg_elevated: Color32,
    /// Application header / toolbar background.
    pub bg_header: Color32,
    /// Hover background for rows, tabs and buttons.
    pub bg_hover: Color32,
    /// Selected row / tab background.
    pub bg_selected: Color32,
    /// Crisp 1px structural outline (decorative).
    pub border_hairline: Color32,
    /// Interactive-control outline; meets 3:1 against surfaces.
    pub border_strong: Color32,
    /// Keyboard focus ring.
    pub focus_ring: Color32,
    pub text_primary: Color32,
    /// Secondary text; meets 4.5:1 on every surface.
    pub text_muted: Color32,
    /// Disabled text (exempt from contrast requirements).
    pub text_disabled: Color32,
    /// The single brand accent (burnt orange) for primary actions.
    pub accent_primary: Color32,
    /// Text on `accent_primary` fills.
    pub accent_primary_fg: Color32,
    /// Faint accent tint for badges and highlights.
    pub accent_subtle: Color32,
    /// Blue for links, selection and informational marks.
    pub accent_secondary: Color32,
    pub semantic_ok: Color32,
    pub semantic_warn: Color32,
    pub semantic_err: Color32,
    /// Alternating table row tint.
    pub table_stripe: Color32,
    /// Result-grid header fill.
    pub grid_header_bg: Color32,
    /// Typed-cell colors for the results grid.
    pub cell_number: Color32,
    pub cell_temporal: Color32,
    pub cell_bool: Color32,
}

impl AppTheme {
    /// Resolves the full theme for a mode, density and reduced-motion preference.
    pub fn resolve(mode: ThemeMode, density: Density, reduce_motion: bool) -> Self {
        let base = match mode {
            ThemeMode::Light => Self::LIGHT,
            ThemeMode::Dark => Self::DARK,
            ThemeMode::HighContrast => Self::HIGH_CONTRAST,
        };
        Self {
            density,
            motion: if reduce_motion {
                Motion::OFF
            } else {
                Motion::DEFAULT
            },
            ..base
        }
    }

    /// Light or dark theme with default (compact, animated) settings.
    pub fn from_dark(dark: bool) -> Self {
        Self::resolve(
            if dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            Density::Compact,
            false,
        )
    }

    /// Density-dependent sizes for this theme.
    pub fn metrics(&self) -> Metrics {
        self.density.metrics()
    }

    /// Key identifying everything `apply` depends on, to skip redundant restyling.
    pub fn style_key(&self) -> (ThemeMode, Density, bool) {
        (self.mode, self.density, self.motion.enabled)
    }
}

pub use super::theme_widgets::{
    badge_pill, card_frame, danger_button, modal_section, primary_button, subtle_button,
};
