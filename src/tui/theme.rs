//! Terminal palette and semantic styles, built from the same tokens as the desktop GUI.
//!
//! Colours come from [`AppTheme`], so the TUI, GUI and web UI share one palette. The terminal's
//! own background is left alone (only a few chrome bars and zebra rows are filled), which keeps
//! transparent and themed terminals looking right. Terminals without truecolor get the nearest
//! xterm-256 colour, and `NO_COLOR` removes colour entirely while keeping bold and reverse.
//!
//! The palette is dark unless `RUST_SQL_TUI_THEME=light` is set or `COLORFGBG` reports a light
//! background; a `high-contrast` config setting selects the high-contrast palette.

use super::theme_quantize::xterm256;
use crate::gui::theme::AppTheme;
use eframe::egui::Color32;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders};

/// How colours are emitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorDepth {
    /// 24-bit RGB.
    TrueColor,
    /// xterm 256-colour palette.
    Indexed,
    /// No colour at all (`NO_COLOR`).
    None,
}

/// Semantic colours for the terminal UI.
#[derive(Debug, Clone, Copy)]
pub struct TuiTheme {
    depth: ColorDepth,
    palette: AppTheme,
}

impl TuiTheme {
    /// Builds a theme for an explicit palette and colour depth.
    pub fn new(palette: AppTheme, depth: ColorDepth) -> Self {
        Self { depth, palette }
    }

    /// Picks palette and depth from the environment and the saved `theme_mode`.
    pub fn detect(config_mode: &str) -> Self {
        let get = |k: &str| std::env::var(k).unwrap_or_default();
        let light = get("RUST_SQL_TUI_THEME") == "light"
            || (get("RUST_SQL_TUI_THEME").is_empty()
                && get("COLORFGBG")
                    .rsplit(';')
                    .next()
                    .is_some_and(|bg| bg.parse::<u8>().is_ok_and(|n| n == 7 || n == 15)));
        let palette = if config_mode == "high-contrast" {
            AppTheme::HIGH_CONTRAST
        } else if light {
            AppTheme::LIGHT
        } else {
            AppTheme::DARK
        };
        let colorterm = get("COLORTERM");
        let depth = if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
            ColorDepth::None
        } else if colorterm == "truecolor" || colorterm == "24bit" {
            ColorDepth::TrueColor
        } else {
            ColorDepth::Indexed
        };
        Self::new(palette, depth)
    }

    fn color(&self, c: Color32) -> Color {
        match self.depth {
            ColorDepth::TrueColor => Color::Rgb(c.r(), c.g(), c.b()),
            ColorDepth::Indexed => Color::Indexed(xterm256(c.r(), c.g(), c.b())),
            ColorDepth::None => Color::Reset,
        }
    }

    fn fg(&self, c: Color32) -> Style {
        Style::default().fg(self.color(c))
    }

    /// Default text.
    pub fn text(&self) -> Style {
        Style::default()
    }
    /// Secondary text, hints and labels.
    pub fn muted(&self) -> Style {
        self.fg(self.palette.text_muted)
    }
    /// Accent colour for focus and emphasis.
    pub fn accent(&self) -> Style {
        self.fg(self.palette.accent_primary)
            .add_modifier(Modifier::BOLD)
    }
    /// Informational blue (links, secondary accent).
    pub fn info(&self) -> Style {
        self.fg(self.palette.accent_secondary)
    }
    /// Success text.
    pub fn ok(&self) -> Style {
        self.fg(self.palette.semantic_ok)
    }
    /// Warning text.
    pub fn warn(&self) -> Style {
        self.fg(self.palette.semantic_warn)
    }
    /// Error text.
    pub fn err(&self) -> Style {
        self.fg(self.palette.semantic_err)
    }
    /// Top and bottom bar.
    pub fn bar(&self) -> Style {
        match self.depth {
            ColorDepth::None => Style::default().add_modifier(Modifier::REVERSED),
            _ => self
                .fg(self.palette.text_primary)
                .bg(self.color(self.palette.bg_header)),
        }
    }
    /// Highlighted list row or active field.
    pub fn selected(&self) -> Style {
        match self.depth {
            ColorDepth::None => Style::default().add_modifier(Modifier::REVERSED),
            _ => Style::default()
                .bg(self.color(self.palette.bg_selected))
                .add_modifier(Modifier::BOLD),
        }
    }
    /// Result-grid header cell.
    pub fn grid_header(&self) -> Style {
        match self.depth {
            ColorDepth::None => {
                Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
            }
            _ => Style::default()
                .bg(self.color(self.palette.grid_header_bg))
                .add_modifier(Modifier::BOLD),
        }
    }
    /// Alternate result-grid row.
    pub fn stripe(&self) -> Style {
        match self.depth {
            ColorDepth::None => Style::default(),
            _ => Style::default().bg(self.color(self.palette.table_stripe)),
        }
    }
    /// Numeric cell.
    pub fn number(&self) -> Style {
        self.fg(self.palette.cell_number)
    }
    /// Date/time cell.
    pub fn temporal(&self) -> Style {
        self.fg(self.palette.cell_temporal)
    }
    /// Boolean cell.
    pub fn boolean(&self) -> Style {
        self.fg(self.palette.cell_bool)
    }
    /// Alert banner (emulated mode).
    pub fn alert(&self) -> Style {
        match self.depth {
            ColorDepth::None => Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD),
            _ => Style::default()
                .fg(self.color(self.palette.accent_primary_fg))
                .bg(self.color(self.palette.semantic_err))
                .add_modifier(Modifier::BOLD),
        }
    }

    /// A bordered panel: accent border and bold title when focused, hairline border otherwise.
    pub fn panel<'a>(&self, title: impl Into<Line<'a>>, focused: bool) -> Block<'a> {
        let (border, kind) = if focused {
            (self.fg(self.palette.accent_primary), BorderType::Thick)
        } else {
            (self.fg(self.palette.border_strong), BorderType::Plain)
        };
        let title_style = if focused {
            self.accent()
        } else {
            self.muted().add_modifier(Modifier::BOLD)
        };
        Block::default()
            .borders(Borders::ALL)
            .border_type(kind)
            .border_style(border)
            .title(title.into().style(title_style))
    }

    /// Footer hints: `[key] label` pairs become a bold accent key followed by a muted label.
    pub fn key_hints(&self, text: &str) -> Line<'static> {
        let mut spans: Vec<Span<'static>> = vec![Span::raw(" ")];
        let mut rest = text.trim_start();
        while let Some(open) = rest.find('[') {
            let (before, after) = rest.split_at(open);
            if !before.is_empty() {
                spans.push(Span::styled(before.to_string(), self.muted()));
            }
            match after.find(']') {
                Some(close) => {
                    spans.push(Span::styled(after[..=close].to_string(), self.accent()));
                    rest = &after[close + 1..];
                }
                None => {
                    rest = after;
                    break;
                }
            }
        }
        if !rest.is_empty() {
            spans.push(Span::styled(rest.to_string(), self.muted()));
        }
        Line::from(spans)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_color_theme_emits_no_colours() {
        let t = TuiTheme::new(AppTheme::DARK, ColorDepth::None);
        for s in [
            t.accent(),
            t.err(),
            t.ok(),
            t.number(),
            t.muted(),
            t.bar(),
            t.selected(),
        ] {
            assert_eq!(s.fg.unwrap_or(Color::Reset), Color::Reset);
            assert_eq!(s.bg.unwrap_or(Color::Reset), Color::Reset);
        }
        assert!(t.selected().add_modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn key_hints_split_keys_from_labels() {
        let t = TuiTheme::new(AppTheme::DARK, ColorDepth::TrueColor);
        let line = t.key_hints(" [Enter] Connect  [q] Quit");
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(text, " [Enter] Connect  [q] Quit");
        assert!(line
            .spans
            .iter()
            .any(|s| s.content == "[Enter]" && s.style.fg.is_some()));
    }
}
