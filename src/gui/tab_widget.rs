//! Flat query tab with engine logo, animated active underline and fade-in close button.

use crate::gui::icons::{paint_icon, IconKind};
use crate::gui::theme::AppTheme;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Vec2};

/// Data needed to draw one tab.
pub struct TabSpec<'a> {
    pub id: u64,
    pub label: &'a str,
    pub client: Option<&'a str>,
    pub server: Option<&'a str>,
    pub in_tx: bool,
    pub active: bool,
}

/// What the user did to a tab this frame.
#[derive(Default)]
pub struct TabEvents {
    pub select: bool,
    pub close: bool,
    pub rename: bool,
}

/// Draws a tab and reports clicks, close requests (button or middle-click) and renames.
pub fn query_tab(ui: &mut egui::Ui, theme: &AppTheme, spec: &TabSpec) -> TabEvents {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let color = if spec.active {
        theme.text_primary
    } else {
        theme.text_muted
    };
    let label = ui
        .painter()
        .layout_no_wrap(spec.label.to_string(), font, color);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let server = spec.server.map(|s| {
        ui.painter()
            .layout_no_wrap(s.to_string(), small.clone(), theme.text_muted)
    });
    let tx = spec.in_tx.then(|| {
        ui.painter()
            .layout_no_wrap("TX".to_string(), small, theme.semantic_warn)
    });

    let logo = 14.0;
    let mut w = 10.0 + 18.0 + label.size().x + 8.0 + 16.0 + 6.0;
    for g in [&server, &tx].into_iter().flatten() {
        w += g.size().x + 6.0;
    }
    let h = theme.metrics().control_height + 4.0;
    let id = ui.make_persistent_id(("query_tab", spec.id));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let resp = resp
        .interact(Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let close_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 14.0, rect.center().y),
        Vec2::splat(16.0),
    );
    let close = ui.interact(close_rect, id.with("close"), Sense::click());

    let ctx = ui.ctx().clone();
    let hov = ctx.animate_bool_with_time(
        id.with("hov"),
        resp.hovered() || close.hovered(),
        theme.motion.fast,
    );
    let act = ctx.animate_bool_with_time(id.with("act"), spec.active, theme.motion.base);
    let x_alpha = if spec.active { 1.0 } else { hov };
    let fill = Color32::TRANSPARENT
        .lerp_to_gamma(theme.bg_hover, hov)
        .lerp_to_gamma(theme.bg_surface, act);
    let p = ui.painter();
    p.rect_filled(
        rect,
        CornerRadius {
            nw: 4,
            ne: 4,
            sw: 0,
            se: 0,
        },
        fill,
    );
    // Active underline grows from the center.
    let uw = rect.width() * act;
    let bar = Rect::from_center_size(
        Pos2::new(rect.center().x, rect.bottom() - 1.0),
        Vec2::new(uw, 2.0),
    );
    p.rect_filled(bar, CornerRadius::same(1), theme.accent_primary);

    let cy = rect.center().y;
    let mut x = rect.left() + 10.0;
    if let Some(cli) = spec.client {
        let slot = Rect::from_min_size(Pos2::new(x, cy - logo / 2.0), Vec2::splat(logo));
        crate::gui::icons::paint_engine_logo(p, slot, cli, theme);
    }
    x += 18.0;
    p.galley(
        Pos2::new(x, cy - label.size().y / 2.0),
        label.clone(),
        color,
    );
    x += label.size().x + 8.0;
    for g in [server, tx].into_iter().flatten() {
        p.galley(
            Pos2::new(x, cy - g.size().y / 2.0),
            g.clone(),
            theme.text_muted,
        );
        x += g.size().x + 6.0;
    }
    if x_alpha > 0.01 {
        if close.hovered() {
            p.circle_filled(close_rect.center(), 8.0, theme.bg_elevated);
        }
        let c = theme
            .text_muted
            .lerp_to_gamma(theme.text_primary, f32::from(close.hovered()));
        paint_icon(
            p,
            close_rect.shrink(3.0),
            IconKind::Close,
            c.gamma_multiply(x_alpha),
        );
    }
    TabEvents {
        select: resp.clicked() && !close.hovered(),
        close: close.clicked() || resp.middle_clicked(),
        rename: resp.double_clicked() && !close.hovered(),
    }
}
