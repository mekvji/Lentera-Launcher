//! Splash screen: lentera digambar garis demi garis, dinyalakan, lalu judul muncul.

use crate::theme;
use eframe::egui::{self, Color32, FontId, Pos2, Stroke, Ui, pos2, vec2};
use std::f32::consts::{PI, TAU};

pub const DURATION: f32 = 3.8;
const FLAME: Color32 = Color32::from_rgb(255, 176, 66);

/// 0..1 untuk rentang waktu `from..to`, dengan percepatan halus.
fn phase(t: f32, from: f32, to: f32) -> f32 {
    let x = ((t - from) / (to - from)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Gambar sebagian panjang garis, sehingga tampak sedang dilukis.
fn trace(ui: &Ui, points: &[Pos2], progress: f32, stroke: Stroke) {
    let total: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = total * progress;
    for w in points.windows(2) {
        let len = w[0].distance(w[1]);
        if left <= 0.0 || len == 0.0 {
            break;
        }
        ui.painter().line_segment([w[0], w[0] + (w[1] - w[0]) * (left / len).min(1.0)], stroke);
        left -= len;
    }
}

pub fn draw(ui: &mut Ui, t: f32) {
    let rect = ui.max_rect();
    theme::gradient(ui, rect, Color32::from_rgb(6, 9, 18), Color32::from_rgb(22, 30, 48));
    let fade = 1.0 - phase(t, DURATION - 0.45, DURATION);
    ui.multiply_opacity(fade);
    let painter = ui.painter().clone();
    let scale = (rect.height() / 720.0).clamp(0.7, 1.4);
    let lit = phase(t, 1.1, 1.7);
    let flicker = 1.0 + 0.05 * (t * 23.0).sin() + 0.03 * (t * 37.0).sin();

    // Lentera berayun dari kaitnya, lalu tenang.
    let anchor = pos2(rect.center().x, rect.center().y - 215.0 * scale);
    let swing = 0.16 * (t * 3.1).sin() * (-t * 0.7).exp();
    let at = |x: f32, y: f32| {
        let (s, c) = swing.sin_cos();
        anchor + vec2(x * c - y * s, x * s + y * c) * scale
    };
    let core = at(0.0, 150.0);

    // Cahaya berlapis dan sinar berputar.
    for i in (1..=28).rev() {
        let r = i as f32 * 12.0 * scale * lit * flicker;
        painter.circle_filled(core, r, FLAME.gamma_multiply(0.012 * lit));
    }
    for i in 0..12 {
        let a = i as f32 * TAU / 12.0 + t * 0.25;
        let dir = |d: f32| vec2((a + d).cos(), (a + d).sin());
        let far = 420.0 * scale * phase(t, 1.3, 2.4);
        if far > 1.0 {
            let pts = vec![core, core + dir(-0.05) * far, core + dir(0.05) * far];
            painter.add(egui::Shape::convex_polygon(pts, FLAME.gamma_multiply(0.035), Stroke::NONE));
        }
    }
    // Gelombang kejut saat api menyala.
    let wave = phase(t, 1.15, 2.1);
    if wave > 0.0 && wave < 1.0 {
        painter.circle_stroke(core, 40.0 + 460.0 * scale * wave, Stroke::new(3.0 * (1.0 - wave), FLAME.gamma_multiply(1.0 - wave)));
    }
    // Bara yang naik.
    for i in 0..60 {
        let seed = (i as f32 * 12.9898).sin().abs().fract() * 997.0 % 1.0;
        let life = (t * (0.18 + seed * 0.25) + i as f32 / 60.0).fract();
        let x = rect.left() + rect.width() * ((i as f32 * 0.618) % 1.0) + (t * 1.5 + i as f32).sin() * 14.0;
        let y = rect.bottom() - rect.height() * life;
        painter.circle_filled(pos2(x, y), 1.0 + seed * 2.0, FLAME.gamma_multiply((life * PI).sin() * 0.6 * lit.max(0.15)));
    }

    // Kaca menyala.
    let glass = vec![at(-52.0, 92.0), at(52.0, 92.0), at(66.0, 150.0), at(48.0, 215.0), at(-48.0, 215.0), at(-66.0, 150.0)];
    painter.add(egui::Shape::convex_polygon(glass.clone(), FLAME.gamma_multiply(0.16 * lit), Stroke::NONE));
    // Api.
    let flame = |w: f32, h: f32, color: Color32| {
        let sway = (t * 11.0).sin() * 4.0;
        let pts = (0..24)
            .map(|i| {
                let a = i as f32 / 24.0 * TAU;
                let (x, y) = (a.sin() * w, -a.cos() * h);
                let tip = if y < 0.0 { (-y / h).powi(3) } else { 0.0 };
                at(x * (1.0 - tip * 0.8) * lit + sway * tip, 170.0 + y * lit * flicker - tip * 10.0 * lit)
            })
            .collect();
        painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
    };
    if lit > 0.02 {
        flame(20.0, 34.0, FLAME);
        flame(11.0, 21.0, Color32::from_rgb(255, 236, 170));
    }
    // Percikan korek.
    let spark = phase(t, 0.8, 1.2);
    if spark > 0.0 && spark < 1.0 {
        for i in 0..14 {
            let a = i as f32 * TAU / 14.0;
            let d = vec2(a.cos(), a.sin());
            let p = at(0.0, 175.0);
            painter.line_segment([p + d * 60.0 * spark * scale, p + d * 78.0 * spark * scale], Stroke::new(2.0, FLAME.gamma_multiply(1.0 - spark)));
        }
    }

    // Rangka lentera, dilukis bertahap.
    let metal = Stroke::new(5.0 * scale, Color32::from_rgb(205, 214, 224));
    let handle: Vec<Pos2> = (0..=24).map(|i| PI + i as f32 / 24.0 * PI).map(|a| at(a.cos() * 34.0, 40.0 + a.sin() * 40.0)).collect();
    trace(ui, &handle, phase(t, 0.0, 0.5), metal);
    let top = [at(-34.0, 40.0), at(34.0, 40.0), at(64.0, 92.0), at(-64.0, 92.0), at(-34.0, 40.0)];
    trace(ui, &top, phase(t, 0.2, 0.8), metal);
    let mut ring = glass;
    ring.push(ring[0]);
    trace(ui, &ring, phase(t, 0.35, 1.0), metal);
    for x in [-26.0, 26.0] {
        trace(ui, &[at(x, 92.0), at(x * 1.35, 150.0), at(x * 0.95, 215.0)], phase(t, 0.6, 1.05), Stroke::new(2.0 * scale, metal.color));
    }
    let base = [at(-48.0, 215.0), at(-62.0, 245.0), at(62.0, 245.0), at(48.0, 215.0)];
    trace(ui, &base, phase(t, 0.5, 1.1), metal);

    // Judul: huruf naik satu per satu.
    let y = anchor.y + 320.0 * scale;
    let spacing = 52.0 * scale;
    for (i, ch) in "LENTERA".chars().enumerate() {
        let p = phase(t, 1.75 + i as f32 * 0.09, 2.15 + i as f32 * 0.09);
        let x = rect.center().x + (i as f32 - 3.0) * spacing;
        let color = FLAME.lerp_to_gamma(Color32::WHITE, p).gamma_multiply(p * fade);
        painter.text(pos2(x, y + (1.0 - p) * 30.0), egui::Align2::CENTER_CENTER, ch, FontId::proportional(58.0 * scale), color);
    }
    let line = phase(t, 2.3, 2.9) * 190.0 * scale;
    painter.line_segment([pos2(rect.center().x - line, y + 40.0 * scale), pos2(rect.center().x + line, y + 40.0 * scale)], Stroke::new(2.0, FLAME.gamma_multiply(fade)));
    painter.text(
        pos2(rect.center().x, y + 64.0 * scale),
        egui::Align2::CENTER_CENTER,
        "nyalakan permainanmu · by t.me/rapaldy",
        FontId::proportional(15.0 * scale),
        theme::MUTED.gamma_multiply(phase(t, 2.5, 3.0) * fade),
    );
}
