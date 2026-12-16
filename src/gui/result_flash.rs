//! A brief highlight on the row-count badge when new results arrive.
//!
//! The highlight fades over the theme's slow motion duration and does nothing under "Reduce
//! motion". Whether results are new is tracked by the identity of the result set, so switching
//! tabs or repainting never re-triggers it.

use crate::gui::theme::AppTheme;
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};

/// Fade strength (1 right after `token` changes, falling to 0) for the badge identified by `key`.
pub fn flash_strength(ctx: &egui::Context, theme: &AppTheme, key: u64, token: usize) -> f32 {
    if !theme.motion.enabled {
        return 0.0;
    }
    let id = egui::Id::NULL.with(("result_flash", key));
    let now = ctx.input(|i| i.time);
    let (seen, started): (usize, f64) = ctx
        .data(|d| d.get_temp(id))
        .unwrap_or((usize::MAX, f64::NEG_INFINITY));
    let started = if seen == token { started } else { now };
    ctx.data_mut(|d| d.insert_temp(id, (token, started)));
    let t = ((now - started) / f64::from(theme.motion.slow.max(0.01))) as f32;
    if t < 1.0 {
        ctx.request_repaint();
        (1.0 - t).max(0.0)
    } else {
        0.0
    }
}

/// Like `badge_pill`, with an extra fill that fades out as `flash` falls from 1 to 0.
pub fn badge_pill_flash(ui: &mut egui::Ui, text: &str, accent: Color32, flash: f32) {
    egui::Frame::new()
        .fill(accent.gamma_multiply(0.16 + 0.45 * flash))
        .stroke(Stroke::new(1.0, accent.gamma_multiply(0.55 + 0.45 * flash)))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().strong().color(accent));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ctx: &egui::Context, time: f64, mut f: impl FnMut(&egui::Context)) {
        let raw = egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| f(ui.ctx()));
        out.textures_delta.clear();
    }

    #[test]
    fn flashes_once_per_result_set_and_fades() {
        let ctx = egui::Context::default();
        let theme = AppTheme::LIGHT;
        let strength = |time: f64, token: usize| {
            let mut out = 0.0;
            at(&ctx, time, |c| out = flash_strength(c, &theme, 1, token));
            out
        };
        // The first sighting of a result set starts the flash and it decays to nothing.
        let start = strength(10.0, 7);
        assert!(start > 0.9, "{start}");
        let mid = strength(10.0 + f64::from(theme.motion.slow) / 2.0, 7);
        assert!(mid > 0.2 && mid < 0.8, "{mid}");
        assert_eq!(strength(11.0, 7), 0.0);
        // Repainting the same results does not flash again; new results do.
        assert_eq!(strength(12.0, 7), 0.0);
        assert!(strength(13.0, 8) > 0.9);
    }

    #[test]
    fn reduce_motion_disables_the_flash() {
        let ctx = egui::Context::default();
        let theme = AppTheme::resolve(
            crate::gui::theme_tokens::ThemeMode::Light,
            crate::gui::theme_tokens::Density::Compact,
            true,
        );
        at(&ctx, 1.0, |c| {
            assert_eq!(flash_strength(c, &theme, 1, 5), 0.0)
        });
    }
}
