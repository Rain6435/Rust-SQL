//! Shared constructor for modal windows: consistent placement, chrome and behaviour.

use eframe::egui::{self, Align2, WidgetText};

/// A non-collapsible window centred on the screen the first time it opens.
///
/// Frame, border, radius and fade-in come from the global theme visuals, so every
/// dialog shares the same chrome; callers only add size and contents.
pub fn modal_window<'a>(ctx: &egui::Context, title: impl Into<WidgetText>) -> egui::Window<'a> {
    egui::Window::new(title)
        .collapsible(false)
        .pivot(Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .constrain_to(ctx.content_rect())
}
