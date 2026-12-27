//! Warna, gaya, animasi, dan komponen gambar.

use std::sync::atomic::{AtomicU8, Ordering};
use crate::motion;
use eframe::egui::{self, Color32, CornerRadius, Mesh, Pos2, Rect, Stroke, TextureHandle, Ui, pos2, vec2};

pub const BG: Color32 = Color32::from_rgb(20, 26, 36);
pub const BAR: Color32 = Color32::from_rgb(14, 19, 27);
pub const SIDE: Color32 = Color32::from_rgb(17, 23, 32);
pub const CARD: Color32 = Color32::from_rgb(31, 41, 56);
pub const ACCENTS: [(&str, Color32); 6] = [
    ("Biru", Color32::from_rgb(102, 192, 244)),
    ("Jingga", Color32::from_rgb(255, 170, 70)),
    ("Hijau", Color32::from_rgb(110, 210, 140)),
    ("Ungu", Color32::from_rgb(178, 140, 255)),
    ("Merah muda", Color32::from_rgb(255, 122, 162)),
    ("Perak", Color32::from_rgb(200, 210, 222)),
];
static ACCENT: AtomicU8 = AtomicU8::new(0);

pub fn set_accent(index: u8) {
    ACCENT.store(index, Ordering::Relaxed);
}

pub fn accent() -> Color32 {
    ACCENTS[usize::from(ACCENT.load(Ordering::Relaxed)) % ACCENTS.len()].1
}
pub const GREEN: Color32 = Color32::from_rgb(76, 160, 46);
pub const RED: Color32 = Color32::from_rgb(170, 64, 64);
pub const TEXT: Color32 = Color32::from_rgb(214, 224, 235);
pub const MUTED: Color32 = Color32::from_rgb(135, 150, 168);

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.animation_time = 0.18;
        s.spacing.item_spacing = vec2(10.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 7.0);
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.extreme_bg_color = Color32::from_rgb(10, 14, 20);
        v.selection.bg_fill = Color32::from_rgb(40, 100, 145);
        v.hyperlink_color = accent();
        for (w, fill) in [
            (&mut v.widgets.inactive, Color32::from_rgb(42, 55, 74)),
            (&mut v.widgets.hovered, Color32::from_rgb(58, 80, 108)),
            (&mut v.widgets.active, Color32::from_rgb(70, 110, 150)),
            (&mut v.widgets.open, Color32::from_rgb(42, 55, 74)),
        ] {
            w.weak_bg_fill = fill;
            w.bg_fill = fill;
            w.corner_radius = CornerRadius::same(6);
            w.bg_stroke = Stroke::NONE;
            w.fg_stroke.color = TEXT;
        }
        v.widgets.noninteractive.fg_stroke.color = TEXT;
    });
}

/// 0 → 1 sejak `since`, melambat di akhir. Meminta repaint selama berjalan.
pub fn ease_in(ctx: &egui::Context, since: f64, duration: f32) -> f32 {
    let t = ((ctx.input(|i| i.time) - since) as f32 / duration).clamp(0.0, 1.0);
    if t < 1.0 {
        ctx.request_repaint();
    }
    1.0 - (1.0 - t).powi(3)
}

pub fn gradient(ui: &Ui, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    for (p, c) in [(rect.left_top(), top), (rect.right_top(), top), (rect.right_bottom(), bottom), (rect.left_bottom(), bottom)] {
        mesh.colored_vertex(p, c);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(mesh);
}

/// Bagian tengah gambar yang mengisi `rect` tanpa gepeng.
pub fn cover_uv(image: egui::Vec2, rect: egui::Vec2) -> Rect {
    let (a, b) = (image.x / image.y, rect.x / rect.y);
    let size = if a > b { vec2(b / a, 1.0) } else { vec2(1.0, a / b) };
    Rect::from_center_size(Pos2::new(0.5, 0.5), size)
}

/// Gambar kustom, atau gradien dengan inisial bila belum ada.
pub fn artwork(ui: &Ui, rect: Rect, texture: Option<TextureHandle>, name: &str, radius: u8) {
    if let Some(t) = texture {
        egui::Image::new(&t).uv(cover_uv(t.resolution_vec2(), rect.size())).corner_radius(radius).paint_at(ui, rect);
        return;
    }
    let hue = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into())) % 360;
    let color = |v: f32| Color32::from(egui::ecolor::Hsva::new(hue as f32 / 360.0, 0.55, v, 1.0));
    gradient(ui, rect, color(0.22), color(0.05));
    // Sudut membulat: tutupi pojok gradien dengan warna latar.
    ui.painter().rect_stroke(rect, radius, Stroke::new(3.0, BG), egui::StrokeKind::Outside);
    let initials: String = name.split_whitespace().take(2).filter_map(|w| w.chars().next()).flat_map(char::to_uppercase).collect();
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initials,
        egui::FontId::proportional(rect.height() * 0.22),
        Color32::from_white_alpha(170),
    );
}

/// Tombol besar bergradasi; membal saat disorot dan ditekan.
pub fn big_button(ui: &mut Ui, text: &str, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(180.0, 46.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    let scale = motion::press_scale(ui.ctx(), &response, 0.05);
    let glow = ((scale - 1.0) * 20.0).clamp(0.0, 1.0);
    let rect = egui::Rect::from_center_size(rect.center(), rect.size() * scale);
    ui.painter().rect_filled(rect.expand(5.0 * glow), 9.0, color.gamma_multiply(0.25 * glow));
    gradient(ui, rect, color.lerp_to_gamma(Color32::WHITE, 0.18 + 0.1 * glow), color);
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(20.0 * scale), Color32::WHITE);
    response
}

/// Deretan tab dengan satu indikator yang meluncur ke tab aktif.
pub fn tabs(ui: &mut Ui, id: &str, names: &[&str], active: Option<usize>, size: f32) -> Option<usize> {
    let mut clicked = None;
    let mut target = None;
    for (i, name) in names.iter().enumerate() {
        let color = if active == Some(i) { Color32::WHITE } else { MUTED };
        let response = ui.add(egui::Button::new(egui::RichText::new(*name).size(size).strong().color(color)).frame(false));
        if active == Some(i) {
            target = Some(response.rect);
        }
        if response.clicked() {
            clicked = Some(i);
        }
        ui.add_space(10.0);
    }
    if let Some(r) = target {
        let id = ui.scope_id().with(id);
        let x = motion::spring(ui.ctx(), id.with("x"), r.left());
        let w = motion::spring(ui.ctx(), id.with("w"), r.width());
        ui.painter().line_segment([pos2(x, r.bottom() + 4.0), pos2(x + w, r.bottom() + 4.0)], Stroke::new(3.0, accent()));
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uv_crops_the_longer_side() {
        let wide = cover_uv(vec2(200.0, 100.0), vec2(100.0, 100.0));
        assert_eq!((wide.width(), wide.height()), (0.5, 1.0));
        let tall = cover_uv(vec2(100.0, 200.0), vec2(100.0, 100.0));
        assert_eq!((tall.width(), tall.height()), (1.0, 0.5));
    }
}
