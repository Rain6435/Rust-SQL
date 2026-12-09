//! Shared design tokens: theme mode, density, spacing grid, radii, type scale and motion timing.
//!
//! These are plain data so the same values can later be exported to CSS custom properties (web)
//! and constants (TUI).

use eframe::egui::Vec2;

/// Visual theme mode. High-contrast is a dark base with 7:1 text and a heavy focus ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
    HighContrast,
}

impl ThemeMode {
    /// All modes in display order.
    pub const ALL: [ThemeMode; 3] = [Self::Light, Self::Dark, Self::HighContrast];

    /// Parses the persisted config string; unknown values fall back to `Light`.
    pub fn from_config(value: &str) -> Self {
        match value {
            "dark" => Self::Dark,
            "high-contrast" => Self::HighContrast,
            _ => Self::Light,
        }
    }

    /// Persisted config string.
    pub fn as_config(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::HighContrast => "high-contrast",
        }
    }

    /// Human-readable label for the settings UI.
    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::HighContrast => "High contrast",
        }
    }
}

/// UI density preset. Compact is the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Density {
    Compact,
    Comfortable,
}

impl Density {
    /// Both presets in display order.
    pub const ALL: [Density; 2] = [Self::Compact, Self::Comfortable];

    /// Parses the persisted config string; unknown values fall back to `Compact`.
    pub fn from_config(value: &str) -> Self {
        if value == "comfortable" {
            Self::Comfortable
        } else {
            Self::Compact
        }
    }

    /// Persisted config string.
    pub fn as_config(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Comfortable => "comfortable",
        }
    }

    /// Human-readable label for the settings UI.
    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Comfortable => "Comfortable",
        }
    }

    /// Density-dependent sizes.
    pub fn metrics(self) -> Metrics {
        match self {
            Self::Compact => Metrics {
                row_height: 22.0,
                control_height: 24.0,
                item_spacing: Vec2::new(6.0, 4.0),
                button_padding: Vec2::new(8.0, 3.0),
                window_margin: 10,
                text: TypeScale::BASE,
            },
            Self::Comfortable => Metrics {
                row_height: 28.0,
                control_height: 30.0,
                item_spacing: Vec2::new(8.0, 6.0),
                button_padding: Vec2::new(10.0, 5.0),
                window_margin: 14,
                text: TypeScale::BASE.grown(0.5),
            },
        }
    }
}

/// 4px spacing grid.
pub struct Space;

impl Space {
    pub const XS: f32 = 2.0;
    pub const SM: f32 = 4.0;
    pub const MD: f32 = 8.0;
    pub const LG: f32 = 12.0;
    pub const XL: f32 = 16.0;
    pub const XXL: f32 = 24.0;
}

/// Corner radii in points.
pub struct Radius;

impl Radius {
    pub const SM: u8 = 2;
    pub const MD: u8 = 4;
    pub const LG: u8 = 6;
}

/// Type scale in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypeScale {
    pub caption: f32,
    pub label: f32,
    pub body: f32,
    pub code: f32,
    pub title: f32,
    pub heading: f32,
}

impl TypeScale {
    /// Compact base scale.
    pub const BASE: Self = Self {
        caption: 11.0,
        label: 12.0,
        body: 13.0,
        code: 12.5,
        title: 14.5,
        heading: 17.0,
    };

    /// Returns the scale with body-sized steps grown by `by` points.
    pub fn grown(self, by: f32) -> Self {
        Self {
            label: self.label + by,
            body: self.body + by,
            code: self.code + by,
            ..self
        }
    }
}

/// Density-dependent layout metrics.
#[derive(Debug, Clone, Copy)]
pub struct Metrics {
    /// Table/tree row height.
    pub row_height: f32,
    /// Minimum height of buttons and inputs.
    pub control_height: f32,
    pub item_spacing: Vec2,
    pub button_padding: Vec2,
    pub window_margin: i8,
    pub text: TypeScale,
}

/// Motion timing in seconds. `OFF` makes every transition instant (reduced motion).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    pub enabled: bool,
    /// Hover/press feedback.
    pub fast: f32,
    /// Panels, tabs, collapses.
    pub base: f32,
    /// Modals and large surfaces.
    pub slow: f32,
}

impl Motion {
    pub const DEFAULT: Self = Self {
        enabled: true,
        fast: 0.12,
        base: 0.18,
        slow: 0.28,
    };
    pub const OFF: Self = Self {
        enabled: false,
        fast: 0.0,
        base: 0.0,
        slow: 0.0,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_strings_round_trip_and_default_safely() {
        for m in ThemeMode::ALL {
            assert_eq!(ThemeMode::from_config(m.as_config()), m);
        }
        for d in Density::ALL {
            assert_eq!(Density::from_config(d.as_config()), d);
        }
        assert_eq!(ThemeMode::from_config("nonsense"), ThemeMode::Light);
        assert_eq!(Density::from_config(""), Density::Compact);
    }

    #[test]
    fn compact_is_denser_than_comfortable() {
        let (c, f) = (Density::Compact.metrics(), Density::Comfortable.metrics());
        assert!(c.row_height < f.row_height && c.control_height < f.control_height);
        assert!(c.text.body < f.text.body);
    }
}
