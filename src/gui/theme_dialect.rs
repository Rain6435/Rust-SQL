//! Per-engine accent colors used for dialect badges and fallbacks.

use super::theme::AppTheme;
use eframe::egui::Color32;

impl AppTheme {
    /// Returns a distinct, readable accent color for each SQL dialect key.
    pub fn dialect_color(&self, client: &str) -> Color32 {
        match client.to_ascii_lowercase().as_str() {
            "postgresql" | "postgres" => {
                if self.is_dark {
                    Color32::from_rgb(96, 165, 250)
                } else {
                    Color32::from_rgb(37, 99, 235)
                }
            }
            "mysql" | "mariadb" => {
                if self.is_dark {
                    Color32::from_rgb(245, 158, 11)
                } else {
                    Color32::from_rgb(180, 83, 9)
                }
            }
            "sqlite" => {
                if self.is_dark {
                    Color32::from_rgb(52, 211, 153)
                } else {
                    Color32::from_rgb(5, 150, 105)
                }
            }
            "sqlserver" => {
                if self.is_dark {
                    Color32::from_rgb(248, 113, 113)
                } else {
                    Color32::from_rgb(185, 28, 28)
                }
            }
            "cassandra" => {
                if self.is_dark {
                    Color32::from_rgb(167, 139, 250)
                } else {
                    Color32::from_rgb(109, 40, 217)
                }
            }
            _ => self.accent_secondary,
        }
    }
}
