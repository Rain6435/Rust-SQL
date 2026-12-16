//! Official database-engine brand logos, embedded as PNG (rendered from `assets/engines/*.svg`).

use crate::gui::theme::AppTheme;
use eframe::egui::{self, Color32, CornerRadius, Rect, Stroke, StrokeKind, TextureHandle};

/// Maps a client key to its embedded logo name and PNG bytes.
fn logo_bytes(client_key: &str) -> Option<(&'static str, &'static [u8])> {
    macro_rules! png {
        ($n:literal) => {
            Some((
                $n,
                include_bytes!(concat!("../../assets/engines/", $n, ".png")) as &[u8],
            ))
        };
    }
    match client_key.to_ascii_lowercase().as_str() {
        "postgresql" | "postgres" => png!("postgresql"),
        "mysql" => png!("mysql"),
        "mariadb" => png!("mariadb"),
        "sqlite" => png!("sqlite"),
        "sqlserver" | "mssql" => png!("sqlserver"),
        "cassandra" => png!("cassandra"),
        "redshift" => png!("redshift"),
        _ => None,
    }
}

/// Returns the (cached) GPU texture for `client_key`'s official logo, if one is embedded.
pub fn engine_texture(ctx: &egui::Context, client_key: &str) -> Option<TextureHandle> {
    let (name, bytes) = logo_bytes(client_key)?;
    let id = egui::Id::NULL.with(("engine_logo_texture", name));
    if let Some(tex) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(tex);
    }
    let icon = eframe::icon_data::from_png_bytes(bytes).ok()?;
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    let options = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
    let tex = ctx.load_texture(format!("engine-{name}"), image, options);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

/// Paints the official logo for `client_key` in `rect`; returns false when none is embedded.
///
/// On dark surfaces the logo sits on a light chip because several brand marks are dark blue.
pub fn paint_official_logo(
    painter: &egui::Painter,
    rect: Rect,
    client_key: &str,
    theme: &AppTheme,
) -> bool {
    let Some(tex) = engine_texture(painter.ctx(), client_key) else {
        return false;
    };
    let mut inner = rect;
    if theme.is_dark {
        let chip = CornerRadius::same(3);
        painter.rect_filled(rect, chip, Color32::from_rgb(244, 246, 249));
        painter.rect_stroke(
            rect,
            chip,
            Stroke::new(1.0, theme.border_hairline),
            StrokeKind::Inside,
        );
        inner = rect.shrink(rect.width() * 0.14);
    }
    painter.image(
        tex.id(),
        inner,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    true
}
