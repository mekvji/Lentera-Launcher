//! Animasi pegas (rasa iOS) dan kontrol yang memakainya.

use crate::theme;
use eframe::egui::{self, Color32, Id, Ui, pos2, vec2};

#[derive(Clone, Copy)]
pub struct Feel {
    /// 0 = tanpa animasi.
    pub speed: f32,
    /// 0 = kaku, 1 = sangat membal.
    pub bounce: f32,
}

impl Default for Feel {
    fn default() -> Self {
        Feel { speed: 1.0, bounce: 0.3 }
    }
}

pub fn set_feel(ctx: &egui::Context, feel: Feel) {
    ctx.data_mut(|d| d.insert_temp(Id::unique("feel"), feel));
}

/// Satu langkah pegas. Dipisah agar bisa diuji tanpa GUI.
fn step(mut x: f32, mut v: f32, target: f32, dt: f32, feel: Feel) -> (f32, f32) {
    let stiffness = 260.0 * feel.speed * feel.speed;
    let damping = 2.0 * stiffness.sqrt() * (1.0 - 0.6 * feel.bounce.clamp(0.0, 1.0));
    let n = (dt / 0.004).ceil().max(1.0);
    for _ in 0..n as u32 {
        v += (stiffness * (target - x) - damping * v) * dt / n;
        x += v * dt / n;
    }
    (x, v)
}

/// Nilai yang mengejar `target` seperti pegas. Pemakaian pertama mulai dari `from`.
pub fn spring_from(ctx: &egui::Context, id: Id, from: f32, target: f32) -> f32 {
    let feel: Feel = ctx.data(|d| d.get_temp(Id::unique("feel"))).unwrap_or_default();
    if feel.speed <= 0.0 {
        return target;
    }
    let (x, v) = ctx.data(|d| d.get_temp::<(f32, f32)>(id)).unwrap_or((from, 0.0));
    let dt = ctx.input(|i| i.stable_dt).min(0.05);
    let (mut x, mut v) = step(x, v, target, dt, feel);
    if (x - target).abs() < 0.001 && v.abs() < 0.01 {
        (x, v) = (target, 0.0);
    } else {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, (x, v)));
    x
}

pub fn spring(ctx: &egui::Context, id: Id, target: f32) -> f32 {
    spring_from(ctx, id, target, target)
}

/// Ulangi animasi dari awal pada pemakaian berikutnya.
pub fn reset(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| d.remove::<(f32, f32)>(id));
}

/// Skala kartu/tombol: membesar saat disorot, mengecil saat ditekan.
pub fn press_scale(ctx: &egui::Context, response: &egui::Response, hover: f32) -> f32 {
    let target = if response.is_pointer_button_down_on() {
        0.96
    } else if response.hovered() || response.has_focus() {
        1.0 + hover
    } else {
        1.0
    };
    spring(ctx, response.id.with("scale"), target)
}

/// Saklar ala iOS.
pub fn toggle(ui: &mut Ui, on: &mut bool, label: &str) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(44.0, 24.0), egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, label));
    let t = spring(ui.ctx(), response.id, if *on { 1.0 } else { 0.0 });
    let fill = Color32::from_rgb(62, 72, 88).lerp_to_gamma(theme::accent(), t.clamp(0.0, 1.0));
    ui.painter().rect_filled(rect, 12.0, fill);
    let squash = if response.is_pointer_button_down_on() { 3.0 } else { 0.0 };
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0 - squash, t);
    ui.painter().rect_filled(egui::Rect::from_center_size(pos2(x + squash / 2.0, rect.center().y), vec2(19.0 + squash, 19.0)), 10.0, Color32::WHITE);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_settles_and_bounces_only_when_asked() {
        let run = |bounce| {
            let (mut x, mut v, mut peak) = (0.0, 0.0, 0.0f32);
            for _ in 0..180 {
                (x, v) = step(x, v, 1.0, 1.0 / 60.0, Feel { speed: 1.0, bounce });
                peak = peak.max(x);
            }
            (x, peak)
        };
        let (end, peak) = run(0.0);
        assert!((end - 1.0).abs() < 0.01 && peak <= 1.01);
        let (end, peak) = run(1.0);
        assert!((end - 1.0).abs() < 0.01 && peak > 1.1);
    }
}
