//! Vector stroke/fill painters for [`IconKind`] UI glyphs.

use super::icons::IconKind;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke};

/// Paints a crisp 1.4px-stroke vector icon inside `rect`.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, kind: IconKind, color: Color32) {
    let r = rect.shrink(1.0);
    let c = r.center();
    let w = r.width();
    let h = r.height();
    let s = Stroke::new(1.4, color);
    let pt = |nx: f32, ny: f32| Pos2::new(r.left() + nx * w, r.top() + ny * h);

    match kind {
        IconKind::Search => {
            let center = pt(0.42, 0.42);
            painter.circle_stroke(center, w * 0.28, s);
            painter.line_segment([pt(0.62, 0.62), pt(0.92, 0.92)], s);
        }
        IconKind::Plus => {
            painter.line_segment([pt(0.5, 0.15), pt(0.5, 0.85)], s);
            painter.line_segment([pt(0.15, 0.5), pt(0.85, 0.5)], s);
        }
        IconKind::Settings => {
            painter.circle_stroke(c, w * 0.22, s);
            for i in 0..6 {
                let a = (i as f32) * std::f32::consts::TAU / 6.0;
                let p1 = Pos2::new(c.x + a.cos() * w * 0.28, c.y + a.sin() * h * 0.28);
                let p2 = Pos2::new(c.x + a.cos() * w * 0.44, c.y + a.sin() * h * 0.44);
                painter.line_segment([p1, p2], s);
            }
        }
        IconKind::Grid => {
            for (x, y) in [(0.12, 0.12), (0.56, 0.12), (0.12, 0.56), (0.56, 0.56)] {
                let cell = Rect::from_min_max(pt(x, y), pt(x + 0.32, y + 0.32));
                painter.rect_stroke(cell, CornerRadius::same(1), s, egui::StrokeKind::Inside);
            }
        }
        IconKind::List => {
            for y in [0.24, 0.50, 0.76] {
                painter.circle_filled(pt(0.16, y), 1.3, color);
                painter.line_segment([pt(0.32, y), pt(0.90, y)], s);
            }
        }
        IconKind::Edit => {
            painter.line_segment([pt(0.20, 0.82), pt(0.76, 0.18)], s);
            painter.line_segment([pt(0.16, 0.86), pt(0.34, 0.80)], s);
            painter.line_segment([pt(0.68, 0.14), pt(0.84, 0.28)], s);
        }
        IconKind::Play => {
            painter.add(egui::Shape::convex_polygon(
                vec![pt(0.24, 0.15), pt(0.86, 0.50), pt(0.24, 0.85)],
                color,
                Stroke::NONE,
            ));
        }
        IconKind::Stop => {
            let box_r = Rect::from_min_max(pt(0.22, 0.22), pt(0.78, 0.78));
            painter.rect_filled(box_r, CornerRadius::same(1), color);
        }
        IconKind::Refresh => {
            let pts: Vec<Pos2> = (0..=10)
                .map(|i| {
                    let a = -0.4 + (i as f32 / 10.0) * std::f32::consts::PI * 1.55;
                    Pos2::new(c.x + a.cos() * w * 0.36, c.y + a.sin() * h * 0.36)
                })
                .collect();
            painter.add(egui::Shape::line(pts, s));
            painter.line_segment([pt(0.78, 0.15), pt(0.84, 0.38)], s);
            painter.line_segment([pt(0.84, 0.38), pt(0.62, 0.38)], s);
        }
        IconKind::Disconnect => {
            painter.line_segment([pt(0.50, 0.12), pt(0.50, 0.46)], s);
            let pts: Vec<Pos2> = (0..=10)
                .map(|i| {
                    let a = -0.9 + (i as f32 / 10.0) * (std::f32::consts::TAU - 1.3);
                    Pos2::new(
                        c.x + (a - std::f32::consts::FRAC_PI_2).cos() * w * 0.35,
                        c.y + (a - std::f32::consts::FRAC_PI_2).sin() * h * 0.35,
                    )
                })
                .collect();
            painter.add(egui::Shape::line(pts, s));
        }
        IconKind::Database => {
            let top = Rect::from_min_max(pt(0.16, 0.12), pt(0.84, 0.36));
            painter.rect_stroke(top, CornerRadius::same(3), s, egui::StrokeKind::Inside);
            painter.line_segment([pt(0.16, 0.24), pt(0.16, 0.78)], s);
            painter.line_segment([pt(0.84, 0.24), pt(0.84, 0.78)], s);
            painter.line_segment([pt(0.16, 0.54), pt(0.84, 0.54)], s);
            painter.line_segment([pt(0.16, 0.78), pt(0.84, 0.78)], s);
        }
        IconKind::Table => {
            let box_r = Rect::from_min_max(pt(0.12, 0.16), pt(0.88, 0.84));
            painter.rect_stroke(box_r, CornerRadius::same(2), s, egui::StrokeKind::Inside);
            painter.line_segment([pt(0.12, 0.38), pt(0.88, 0.38)], s);
            painter.line_segment([pt(0.46, 0.38), pt(0.46, 0.84)], s);
        }
        IconKind::View => {
            painter.line_segment([pt(0.10, 0.50), pt(0.50, 0.24)], s);
            painter.line_segment([pt(0.50, 0.24), pt(0.90, 0.50)], s);
            painter.line_segment([pt(0.10, 0.50), pt(0.50, 0.76)], s);
            painter.line_segment([pt(0.50, 0.76), pt(0.90, 0.50)], s);
            painter.circle_filled(c, 1.8, color);
        }
        IconKind::Column => {
            let box_r = Rect::from_min_max(pt(0.30, 0.12), pt(0.70, 0.88));
            painter.rect_stroke(box_r, CornerRadius::same(1), s, egui::StrokeKind::Inside);
            painter.line_segment([pt(0.30, 0.36), pt(0.70, 0.36)], s);
            painter.line_segment([pt(0.30, 0.62), pt(0.70, 0.62)], s);
        }
        IconKind::Function => {
            painter.line_segment([pt(0.34, 0.18), pt(0.22, 0.50)], s);
            painter.line_segment([pt(0.22, 0.50), pt(0.34, 0.82)], s);
            painter.line_segment([pt(0.66, 0.18), pt(0.78, 0.50)], s);
            painter.line_segment([pt(0.78, 0.50), pt(0.66, 0.82)], s);
            painter.circle_filled(c, 1.4, color);
        }
        IconKind::Index => {
            painter.line_segment([pt(0.58, 0.12), pt(0.28, 0.52)], s);
            painter.line_segment([pt(0.28, 0.52), pt(0.54, 0.52)], s);
            painter.line_segment([pt(0.54, 0.52), pt(0.42, 0.88)], s);
        }
        IconKind::Bookmark => {
            let pts = vec![
                pt(0.26, 0.14),
                pt(0.74, 0.14),
                pt(0.74, 0.86),
                pt(0.50, 0.66),
                pt(0.26, 0.86),
                pt(0.26, 0.14),
            ];
            painter.add(egui::Shape::line(pts, s));
        }
        IconKind::Diagram => {
            let n1 = Rect::from_min_max(pt(0.10, 0.16), pt(0.44, 0.44));
            let n2 = Rect::from_min_max(pt(0.56, 0.56), pt(0.90, 0.84));
            painter.rect_stroke(n1, CornerRadius::same(1), s, egui::StrokeKind::Inside);
            painter.rect_stroke(n2, CornerRadius::same(1), s, egui::StrokeKind::Inside);
            painter.line_segment([pt(0.44, 0.30), pt(0.72, 0.30)], s);
            painter.line_segment([pt(0.72, 0.30), pt(0.72, 0.56)], s);
        }
        IconKind::Import => {
            painter.line_segment([pt(0.50, 0.14), pt(0.50, 0.64)], s);
            painter.line_segment([pt(0.32, 0.46), pt(0.50, 0.64)], s);
            painter.line_segment([pt(0.68, 0.46), pt(0.50, 0.64)], s);
            painter.line_segment([pt(0.16, 0.68), pt(0.16, 0.84)], s);
            painter.line_segment([pt(0.16, 0.84), pt(0.84, 0.84)], s);
            painter.line_segment([pt(0.84, 0.84), pt(0.84, 0.68)], s);
        }
        IconKind::FolderOpen => {
            let pts = vec![
                pt(0.12, 0.24),
                pt(0.42, 0.24),
                pt(0.50, 0.34),
                pt(0.88, 0.34),
                pt(0.88, 0.80),
                pt(0.12, 0.80),
                pt(0.12, 0.24),
            ];
            painter.add(egui::Shape::line(pts, s));
        }
        IconKind::Save => {
            let box_r = Rect::from_min_max(pt(0.14, 0.14), pt(0.86, 0.86));
            painter.rect_stroke(box_r, CornerRadius::same(1), s, egui::StrokeKind::Inside);
            let top = Rect::from_min_max(pt(0.28, 0.14), pt(0.70, 0.42));
            painter.rect_stroke(top, CornerRadius::ZERO, s, egui::StrokeKind::Inside);
            let bot = Rect::from_min_max(pt(0.26, 0.56), pt(0.74, 0.86));
            painter.rect_stroke(bot, CornerRadius::ZERO, s, egui::StrokeKind::Inside);
        }
        IconKind::Trash => {
            painter.line_segment([pt(0.18, 0.26), pt(0.82, 0.26)], s);
            painter.line_segment([pt(0.38, 0.14), pt(0.62, 0.14)], s);
            let body = Rect::from_min_max(pt(0.26, 0.26), pt(0.74, 0.86));
            painter.rect_stroke(body, CornerRadius::same(1), s, egui::StrokeKind::Inside);
            painter.line_segment([pt(0.42, 0.40), pt(0.42, 0.72)], s);
            painter.line_segment([pt(0.58, 0.40), pt(0.58, 0.72)], s);
        }
        IconKind::Format => {
            painter.line_segment([pt(0.16, 0.24), pt(0.84, 0.24)], s);
            painter.line_segment([pt(0.32, 0.50), pt(0.84, 0.50)], s);
            painter.line_segment([pt(0.16, 0.76), pt(0.68, 0.76)], s);
        }
        IconKind::Lock => {
            let body = Rect::from_min_max(pt(0.20, 0.46), pt(0.80, 0.86));
            painter.rect_stroke(body, CornerRadius::same(2), s, egui::StrokeKind::Inside);
            painter.line_segment([pt(0.32, 0.46), pt(0.32, 0.26)], s);
            painter.line_segment([pt(0.32, 0.26), pt(0.68, 0.26)], s);
            painter.line_segment([pt(0.68, 0.26), pt(0.68, 0.46)], s);
        }
        IconKind::Chart => {
            painter.line_segment([pt(0.22, 0.82), pt(0.22, 0.52)], s);
            painter.line_segment([pt(0.50, 0.82), pt(0.50, 0.22)], s);
            painter.line_segment([pt(0.78, 0.82), pt(0.78, 0.38)], s);
            painter.line_segment([pt(0.12, 0.84), pt(0.88, 0.84)], s);
        }
        IconKind::Copy => {
            let back = Rect::from_min_max(pt(0.16, 0.16), pt(0.66, 0.66));
            let front = Rect::from_min_max(pt(0.34, 0.34), pt(0.84, 0.84));
            painter.rect_stroke(back, CornerRadius::same(1), s, egui::StrokeKind::Inside);
            painter.rect_stroke(front, CornerRadius::same(1), s, egui::StrokeKind::Inside);
        }
        IconKind::Download => {
            painter.line_segment([pt(0.50, 0.16), pt(0.50, 0.68)], s);
            painter.line_segment([pt(0.30, 0.50), pt(0.50, 0.70)], s);
            painter.line_segment([pt(0.70, 0.50), pt(0.50, 0.70)], s);
            painter.line_segment([pt(0.18, 0.84), pt(0.82, 0.84)], s);
        }
        IconKind::Sun => {
            painter.circle_stroke(c, w * 0.20, s);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::TAU / 8.0;
                let p1 = Pos2::new(c.x + a.cos() * w * 0.30, c.y + a.sin() * h * 0.30);
                let p2 = Pos2::new(c.x + a.cos() * w * 0.44, c.y + a.sin() * h * 0.44);
                painter.line_segment([p1, p2], s);
            }
        }
        IconKind::Moon => {
            let pts: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = 0.6 + (i as f32 / 12.0) * std::f32::consts::PI * 1.45;
                    Pos2::new(c.x + a.cos() * w * 0.34, c.y + a.sin() * h * 0.34)
                })
                .collect();
            painter.add(egui::Shape::line(pts, s));
        }
        IconKind::Keyboard => {
            let box_r = Rect::from_min_max(pt(0.10, 0.24), pt(0.90, 0.76));
            painter.rect_stroke(box_r, CornerRadius::same(2), s, egui::StrokeKind::Inside);
            for x in [0.26, 0.42, 0.58, 0.74] {
                painter.circle_filled(pt(x, 0.44), 1.0, color);
            }
            painter.line_segment([pt(0.30, 0.62), pt(0.70, 0.62)], s);
        }
        IconKind::Server => {
            let top = Rect::from_min_max(pt(0.14, 0.16), pt(0.86, 0.44));
            let bot = Rect::from_min_max(pt(0.14, 0.56), pt(0.86, 0.84));
            painter.rect_stroke(top, CornerRadius::same(2), s, egui::StrokeKind::Inside);
            painter.rect_stroke(bot, CornerRadius::same(2), s, egui::StrokeKind::Inside);
            painter.circle_filled(pt(0.28, 0.30), 1.4, color);
            painter.circle_filled(pt(0.28, 0.70), 1.4, color);
        }
        IconKind::Check => {
            painter.line_segment([pt(0.18, 0.54), pt(0.42, 0.78)], s);
            painter.line_segment([pt(0.42, 0.78), pt(0.84, 0.24)], s);
        }
        IconKind::Warning => {
            let pts = vec![
                pt(0.50, 0.14),
                pt(0.88, 0.84),
                pt(0.12, 0.84),
                pt(0.50, 0.14),
            ];
            painter.add(egui::Shape::line(pts, s));
            painter.line_segment([pt(0.50, 0.38), pt(0.50, 0.58)], s);
            painter.circle_filled(pt(0.50, 0.72), 1.2, color);
        }
        other => super::icons_paint_extra::paint_icon_extra(painter, rect, other, color),
    }
}
