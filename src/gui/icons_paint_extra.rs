//! Painters for chevron, close, sort, pin, panel and schema icons (replacing glyphs that
//! egui's bundled fonts render as tofu boxes).

use super::icons::IconKind;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke};

/// Paints the secondary icon set inside `rect`.
pub fn paint_icon_extra(painter: &egui::Painter, rect: Rect, kind: IconKind, color: Color32) {
    let r = rect.shrink(1.0);
    let (w, h) = (r.width(), r.height());
    let s = Stroke::new(1.5, color);
    let pt = |nx: f32, ny: f32| Pos2::new(r.left() + nx * w, r.top() + ny * h);
    let line = |a: Pos2, b: Pos2| painter.line_segment([a, b], s);
    match kind {
        IconKind::ChevronRight => {
            line(pt(0.38, 0.22), pt(0.66, 0.5));
            line(pt(0.66, 0.5), pt(0.38, 0.78));
        }
        IconKind::ChevronLeft => {
            line(pt(0.62, 0.22), pt(0.34, 0.5));
            line(pt(0.34, 0.5), pt(0.62, 0.78));
        }
        IconKind::ChevronDown => {
            line(pt(0.22, 0.38), pt(0.5, 0.66));
            line(pt(0.5, 0.66), pt(0.78, 0.38));
        }
        IconKind::Close => {
            line(pt(0.26, 0.26), pt(0.74, 0.74));
            line(pt(0.74, 0.26), pt(0.26, 0.74));
        }
        IconKind::SortAsc => {
            line(pt(0.5, 0.2), pt(0.5, 0.8));
            line(pt(0.5, 0.2), pt(0.28, 0.44));
            line(pt(0.5, 0.2), pt(0.72, 0.44));
        }
        IconKind::SortDesc => {
            line(pt(0.5, 0.2), pt(0.5, 0.8));
            line(pt(0.5, 0.8), pt(0.28, 0.56));
            line(pt(0.5, 0.8), pt(0.72, 0.56));
        }
        IconKind::Pin | IconKind::PinOff => {
            let head = Rect::from_min_max(pt(0.3, 0.12), pt(0.7, 0.46));
            let fill = kind == IconKind::Pin;
            if fill {
                painter.rect_filled(head, CornerRadius::same(1), color);
            } else {
                painter.rect_stroke(head, CornerRadius::same(1), s, egui::StrokeKind::Inside);
            }
            line(pt(0.2, 0.46), pt(0.8, 0.46));
            line(pt(0.5, 0.46), pt(0.5, 0.9));
        }
        IconKind::PanelLeft => {
            painter.rect_stroke(
                Rect::from_min_max(pt(0.1, 0.18), pt(0.9, 0.82)),
                CornerRadius::same(2),
                s,
                egui::StrokeKind::Inside,
            );
            line(pt(0.38, 0.18), pt(0.38, 0.82));
        }
        IconKind::Schema => {
            let tab = Rect::from_min_max(pt(0.1, 0.22), pt(0.9, 0.8));
            painter.rect_stroke(tab, CornerRadius::same(2), s, egui::StrokeKind::Inside);
            line(pt(0.1, 0.4), pt(0.9, 0.4));
        }
        _ => {}
    }
}
