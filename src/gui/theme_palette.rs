//! Concrete color palettes for the Light, Dark and High-contrast themes.
//!
//! Every pair is verified against WCAG thresholds by `theme_contrast` tests. One accent
//! (burnt orange) drives primary actions; blue is reserved for links, selection and focus.

use super::theme::AppTheme;
use super::theme_tokens::{Density, Motion, ThemeMode};
use eframe::egui::Color32 as C;

impl AppTheme {
    /// Neutral dark theme.
    pub const DARK: Self = Self {
        mode: ThemeMode::Dark,
        is_dark: true,
        density: Density::Compact,
        motion: Motion::DEFAULT,
        bg_canvas: C::from_rgb(18, 20, 24),
        bg_surface: C::from_rgb(26, 29, 35),
        bg_elevated: C::from_rgb(37, 41, 49),
        bg_header: C::from_rgb(22, 25, 30),
        bg_hover: C::from_rgb(45, 50, 60),
        bg_selected: C::from_rgb(72, 42, 28),
        border_hairline: C::from_rgb(52, 58, 70),
        border_strong: C::from_rgb(120, 130, 148),
        focus_ring: C::from_rgb(110, 177, 240),
        text_primary: C::from_rgb(232, 235, 240),
        text_muted: C::from_rgb(160, 168, 182),
        text_disabled: C::from_rgb(105, 112, 126),
        accent_primary: C::from_rgb(232, 112, 58),
        accent_primary_fg: C::from_rgb(20, 12, 8),
        accent_subtle: C::from_rgb(58, 36, 28),
        accent_secondary: C::from_rgb(110, 177, 240),
        semantic_ok: C::from_rgb(74, 214, 160),
        semantic_warn: C::from_rgb(240, 180, 50),
        semantic_err: C::from_rgb(255, 125, 120),
        table_stripe: C::from_rgb(22, 25, 30),
        grid_header_bg: C::from_rgb(31, 35, 42),
        cell_number: C::from_rgb(125, 190, 255),
        cell_temporal: C::from_rgb(200, 170, 255),
        cell_bool: C::from_rgb(110, 225, 200),
    };

    /// Neutral light theme.
    pub const LIGHT: Self = Self {
        mode: ThemeMode::Light,
        is_dark: false,
        density: Density::Compact,
        motion: Motion::DEFAULT,
        bg_canvas: C::from_rgb(243, 244, 246),
        bg_surface: C::from_rgb(255, 255, 255),
        bg_elevated: C::from_rgb(233, 235, 239),
        bg_header: C::from_rgb(250, 250, 251),
        bg_hover: C::from_rgb(236, 238, 242),
        bg_selected: C::from_rgb(255, 229, 214),
        border_hairline: C::from_rgb(208, 213, 221),
        border_strong: C::from_rgb(122, 131, 147),
        focus_ring: C::from_rgb(0, 92, 185),
        text_primary: C::from_rgb(22, 26, 34),
        text_muted: C::from_rgb(80, 90, 108),
        text_disabled: C::from_rgb(140, 148, 162),
        accent_primary: C::from_rgb(192, 66, 22),
        accent_primary_fg: C::from_rgb(255, 255, 255),
        accent_subtle: C::from_rgb(253, 236, 228),
        accent_secondary: C::from_rgb(14, 98, 156),
        semantic_ok: C::from_rgb(4, 120, 87),
        semantic_warn: C::from_rgb(146, 80, 0),
        semantic_err: C::from_rgb(192, 28, 28),
        table_stripe: C::from_rgb(247, 248, 250),
        grid_header_bg: C::from_rgb(238, 240, 244),
        cell_number: C::from_rgb(9, 90, 150),
        cell_temporal: C::from_rgb(104, 56, 150),
        cell_bool: C::from_rgb(0, 110, 95),
    };

    /// High-contrast theme (AAA text, thick yellow focus ring).
    pub const HIGH_CONTRAST: Self = Self {
        mode: ThemeMode::HighContrast,
        is_dark: true,
        density: Density::Compact,
        motion: Motion::DEFAULT,
        bg_canvas: C::from_rgb(0, 0, 0),
        bg_surface: C::from_rgb(10, 10, 10),
        bg_elevated: C::from_rgb(28, 28, 28),
        bg_header: C::from_rgb(0, 0, 0),
        bg_hover: C::from_rgb(44, 44, 44),
        bg_selected: C::from_rgb(70, 40, 10),
        border_hairline: C::from_rgb(150, 150, 150),
        border_strong: C::from_rgb(230, 230, 230),
        focus_ring: C::from_rgb(255, 255, 0),
        text_primary: C::from_rgb(255, 255, 255),
        text_muted: C::from_rgb(214, 214, 214),
        text_disabled: C::from_rgb(150, 150, 150),
        accent_primary: C::from_rgb(255, 140, 80),
        accent_primary_fg: C::from_rgb(0, 0, 0),
        accent_subtle: C::from_rgb(60, 34, 10),
        accent_secondary: C::from_rgb(130, 195, 255),
        semantic_ok: C::from_rgb(90, 255, 175),
        semantic_warn: C::from_rgb(255, 210, 60),
        semantic_err: C::from_rgb(255, 170, 170),
        table_stripe: C::from_rgb(16, 16, 16),
        grid_header_bg: C::from_rgb(24, 24, 24),
        cell_number: C::from_rgb(150, 205, 255),
        cell_temporal: C::from_rgb(215, 190, 255),
        cell_bool: C::from_rgb(130, 255, 215),
    };
}
