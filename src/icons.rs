//! Tombol ikon. Ikon digambar sendiri agar tidak bergantung pada font emoji.

use crate::{motion, theme};
use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, Ui, vec2};

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Edit,
    Image,
    Sliders,
    Heart(bool),
    Package,
    Terminal,
    Folder,
    Trash,
    Plus,
    NewEntry,
    Download,
    Copy,
    Close,
    Refresh,
    Gamepad,
    Community,
}

/// Gambar ikon pada kisi 24×24 yang dipetakan ke `rect`.
fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let k = rect.width() / 24.0;
    let p = |x: f32, y: f32| rect.min + vec2(x, y) * k;
    let stroke = Stroke::new(1.7 * k, color);
    let line = |pts: &[(f32, f32)]| {
        painter.add(Shape::line(pts.iter().map(|&(x, y)| p(x, y)).collect(), stroke));
    };
    let closed = |pts: &[(f32, f32)]| {
        painter.add(Shape::closed_line(pts.iter().map(|&(x, y)| p(x, y)).collect(), stroke));
    };
    let arc = |cx: f32, cy: f32, r: f32, from: f32, to: f32| -> Vec<Pos2> {
        (0..=20).map(|i| {
            let a = (from + (to - from) * i as f32 / 20.0).to_radians();
            p(cx + r * a.cos(), cy + r * a.sin())
        }).collect()
    };
    match icon {
        Icon::Edit => {
            closed(&[(4.0, 20.0), (5.0, 15.5), (16.0, 4.5), (19.5, 8.0), (8.5, 19.0)]);
            line(&[(13.5, 7.0), (17.0, 10.5)]);
        }
        Icon::Image => {
            closed(&[(3.0, 5.0), (21.0, 5.0), (21.0, 19.0), (3.0, 19.0)]);
            painter.circle_stroke(p(8.5, 9.5), 1.6 * k, stroke);
            line(&[(4.0, 18.0), (10.0, 13.0), (13.0, 15.5), (16.5, 11.5), (21.0, 16.0)]);
        }
        Icon::Sliders => {
            for (y, x) in [(6.0, 15.0), (12.0, 8.0), (18.0, 13.0)] {
                line(&[(4.0, y), (x - 2.2, y)]);
                line(&[(x + 2.2, y), (20.0, y)]);
                painter.circle_stroke(p(x, y), 2.2 * k, stroke);
            }
        }
        Icon::Heart(filled) => {
            let mut pts = arc(8.0, 9.0, 4.3, 135.0, 340.0);
            pts.extend(arc(16.0, 9.0, 4.3, 200.0, 405.0));
            pts.push(p(12.0, 20.0));
            if filled {
                // Dua lingkaran dan segitiga: bentuk hati tidak cembung.
                for x in [8.0, 16.0] {
                    painter.circle_filled(p(x, 9.0), 4.3 * k, color);
                }
                painter.add(Shape::convex_polygon(vec![p(4.9, 12.0), p(12.0, 7.5), p(19.1, 12.0), p(12.0, 20.0)], color, Stroke::NONE));
            } else {
                painter.add(Shape::closed_line(pts, stroke));
            }
        }
        Icon::Package => {
            closed(&[(12.0, 3.0), (20.0, 7.5), (20.0, 16.5), (12.0, 21.0), (4.0, 16.5), (4.0, 7.5)]);
            line(&[(4.0, 7.5), (12.0, 12.0), (20.0, 7.5)]);
            line(&[(12.0, 12.0), (12.0, 21.0)]);
        }
        Icon::Terminal => {
            closed(&[(3.0, 5.0), (21.0, 5.0), (21.0, 19.0), (3.0, 19.0)]);
            line(&[(6.5, 9.0), (10.0, 12.0), (6.5, 15.0)]);
            line(&[(12.0, 15.0), (17.0, 15.0)]);
        }
        Icon::Folder => closed(&[(3.0, 6.0), (9.0, 6.0), (11.0, 8.5), (21.0, 8.5), (21.0, 19.0), (3.0, 19.0)]),
        Icon::Trash => {
            line(&[(4.0, 7.0), (20.0, 7.0)]);
            line(&[(9.0, 7.0), (9.5, 4.0), (14.5, 4.0), (15.0, 7.0)]);
            line(&[(6.0, 7.0), (7.0, 20.0), (17.0, 20.0), (18.0, 7.0)]);
            line(&[(10.0, 10.5), (10.0, 16.5)]);
            line(&[(14.0, 10.5), (14.0, 16.5)]);
        }
        Icon::Plus => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        Icon::NewEntry => {
            line(&[(13.0, 3.0), (5.0, 3.0), (5.0, 21.0), (19.0, 21.0), (19.0, 9.0), (13.0, 3.0), (13.0, 9.0), (19.0, 9.0)]);
            line(&[(12.0, 11.5), (12.0, 17.5)]);
            line(&[(9.0, 14.5), (15.0, 14.5)]);
        }
        Icon::Download => {
            line(&[(12.0, 4.0), (12.0, 15.0)]);
            line(&[(7.5, 11.0), (12.0, 15.5), (16.5, 11.0)]);
            line(&[(5.0, 16.0), (5.0, 20.0), (19.0, 20.0), (19.0, 16.0)]);
        }
        Icon::Copy => {
            closed(&[(9.0, 9.0), (20.0, 9.0), (20.0, 20.0), (9.0, 20.0)]);
            line(&[(15.0, 6.0), (15.0, 4.0), (4.0, 4.0), (4.0, 15.0), (6.0, 15.0)]);
        }
        Icon::Close => {
            line(&[(6.0, 6.0), (18.0, 18.0)]);
            line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
        Icon::Gamepad => {
            closed(&[(6.0, 7.0), (18.0, 7.0), (22.0, 17.0), (19.0, 18.5), (15.5, 14.5), (8.5, 14.5), (5.0, 18.5), (2.0, 17.0)]);
            line(&[(6.5, 10.5), (10.5, 10.5)]);
            line(&[(8.5, 8.8), (8.5, 12.4)]);
            painter.circle_filled(p(16.0, 10.5), 1.3 * k, color);
        }
        Icon::Community => {
            painter.circle_stroke(p(9.0, 8.0), 3.2 * k, stroke);
            painter.add(Shape::line(arc(9.0, 20.0, 6.0, 180.0, 360.0), stroke));
            painter.circle_stroke(p(17.0, 9.5), 2.4 * k, stroke);
            painter.add(Shape::line(arc(17.0, 20.0, 4.5, 250.0, 360.0), stroke));
        }
        Icon::Refresh => {
            painter.add(Shape::line(arc(12.0, 12.0, 7.5, 20.0, 320.0), stroke));
            line(&[(18.5, 3.5), (18.0, 7.5), (14.0, 7.0)]);
        }
    }
}

/// Tombol ikon persegi; nama aksinya muncul sebagai tooltip.
pub fn button(ui: &mut Ui, icon: Icon, tip: &str) -> egui::Response {
    let size = 36.0;
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), egui::Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tip));
    let hovered = enabled && (response.hovered() || response.has_focus());
    let t = ui.ctx().animate_bool(response.id, hovered);
    let scale = motion::press_scale(ui.ctx(), &response, 0.08);
    let rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    ui.painter().rect_filled(rect, 10.0, Color32::from_white_alpha(10 + (t * 16.0) as u8));
    ui.painter().rect_stroke(rect, 10.0, Stroke::new(1.0, theme::accent().gamma_multiply(t * 0.8)), egui::StrokeKind::Inside);
    let color = match icon {
        _ if !enabled => theme::MUTED.gamma_multiply(0.4),
        Icon::Heart(true) => Color32::from_rgb(240, 100, 130),
        _ => theme::TEXT.lerp_to_gamma(Color32::WHITE, t),
    };
    paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(20.0, 20.0) * scale), icon, color);
    response.on_hover_text(tip).on_disabled_hover_text(tip)
}
