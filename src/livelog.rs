//! Log langsung, progres, dan tombol batal.

use crate::{App, icons::{self, Icon}, process, store::Game, theme};
use eframe::egui::{self, RichText, Ui};
use std::{fs, io::{Read, Seek, SeekFrom}, path::Path, sync::atomic::Ordering, time::Duration};

const TAIL: u64 = 16_000;

/// Isi file mulai dari `start`, paling banyak `TAIL` byte terakhir.
pub fn read_from(path: &Path, start: u64) -> String {
    let read = || -> std::io::Result<Vec<u8>> {
        let mut file = fs::File::open(path)?;
        let len = file.metadata()?.len();
        file.seek(SeekFrom::Start(start.max(len.saturating_sub(TAIL)).min(len)))?;
        let mut buf = Vec::new();
        file.take(TAIL).read_to_end(&mut buf)?;
        Ok(buf)
    };
    // Progres wget/curl memakai '\r' untuk menimpa baris.
    String::from_utf8_lossy(&read().unwrap_or_default()).replace('\r', "\n")
}

/// Angka persen terakhir di log.
pub fn percent(text: &str) -> Option<f32> {
    text.rmatch_indices('%').find_map(|(end, _)| {
        let head = &text[..end];
        let digits = head.len() - head.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').len();
        head[head.len() - digits..].parse::<f32>().ok().filter(|p| *p <= 100.0)
    })
}

/// Baris status apt (`dlstatus:`/`pmstatus:paket:persen:…`).
pub fn apt_progress(text: &str) -> Option<(&'static str, f32)> {
    text.lines().rev().find_map(|line| {
        let mut parts = line.split(':');
        let phase = match parts.next()? {
            "dlstatus" => "Mengunduh",
            "pmstatus" => "Memasang",
            _ => return None,
        };
        // Nama paket bisa berisi ':' (mis. paket:i386), jadi ambil angka pertama.
        Some((phase, parts.skip(1).find_map(|p| p.parse::<f32>().ok().filter(|v| *v <= 100.0))?))
    })
}

pub fn duration(seconds: u64) -> String {
    if seconds < 60 { format!("{seconds} dtk") } else { format!("{} mnt {} dtk", seconds / 60, seconds % 60) }
}

/// Keadaan komputer, untuk menilai kenapa game terasa lambat.
fn system_load() -> String {
    let read = |p: &str| fs::read_to_string(p).unwrap_or_default();
    let free = read("/proc/meminfo").lines().find_map(|l| l.strip_prefix("MemAvailable:")?.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0);
    let load = read("/proc/loadavg").split_whitespace().next().unwrap_or("?").to_string();
    let cpus = std::thread::available_parallelism().map_or(1, |n| n.get());
    format!("RAM tersedia {:.1} GB · beban CPU {load} dari {cpus} thread", free as f32 / 1_048_576.0)
}

fn log_box(ui: &mut Ui, path: &Path, height: f32) {
    let text = read_from(path, 0);
    ui.horizontal(|ui| {
        if icons::button(ui, Icon::Copy, "Salin log").clicked() {
            ui.ctx().copy_text(text.clone());
        }
        ui.label(RichText::new(path.display().to_string()).small().color(theme::MUTED));
    });
    egui::Frame::new().fill(theme::BAR).corner_radius(8).inner_margin(10).show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt(path).max_height(height).auto_shrink([false, true]).stick_to_bottom(true).show(ui, |ui| {
            let text = if text.is_empty() { "Menunggu keluaran…" } else { &text };
            ui.add(egui::Label::new(RichText::new(text).monospace().small()).wrap());
        });
    });
    ui.ctx().request_repaint_after(Duration::from_millis(500));
}

impl App {
    pub fn show_log(&mut self, game: &Game) {
        self.log = Some((game.name.clone(), process::log_path(&self.data, game.id)));
    }

    /// Panel bawah berisi log yang terus diperbarui selama game berjalan.
    pub fn log_panel(&mut self, ui: &mut Ui) {
        if self.job.is_some() {
            return;
        }
        let Some((name, path)) = self.log.clone() else { return };
        egui::Panel::bottom("live-log").default_size(290.0).frame(egui::Frame::new().fill(theme::SIDE).inner_margin(12)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("LOG LANGSUNG · {name}")).strong().color(theme::accent()));
                if icons::button(ui, Icon::Close, "Tutup log").clicked() {
                    self.log = None;
                }
                ui.label(RichText::new(system_load()).small());
            });
            self.graphs(ui);
            log_box(ui, &path, 190.0);
        });
    }

    /// Progres pekerjaan latar: bar, waktu berjalan, tombol batal, dan log.
    pub fn job_panel(&mut self, ui: &mut Ui) {
        let Some(job) = &mut self.job else { return };
        let width = ui.available_width().min(720.0);
        ui.label(RichText::new(&job.status).size(17.0));
        ui.add_space(8.0);
        let bar = match job.progress {
            Some(p) => egui::ProgressBar::new(p).show_percentage(),
            None => egui::ProgressBar::new(1.0).animate(true).fill(theme::CARD).text("Sedang diproses…"),
        };
        ui.add(bar.desired_width(width));
        ui.label(RichText::new(format!("Berjalan {}", duration(job.started.elapsed().as_secs()))).small().color(theme::MUTED));
        let cancelled = job.cancel.load(Ordering::SeqCst);
        // Apt hanya aman dibatalkan selagi mengunduh.
        job.cancellable = !job.status.starts_with("Memasang paket sistem");
        let label = if cancelled { "Membatalkan…" } else { "Batal" };
        if ui.add_enabled(job.cancellable && !cancelled, egui::Button::new(label)).on_disabled_hover_text("Tidak aman dihentikan sekarang").clicked() {
            job.cancel.store(true, Ordering::SeqCst);
        }
        ui.add_space(10.0);
        if let Some(path) = &job.log {
            ui.allocate_ui_with_layout(egui::vec2(width, 0.0), egui::Layout::top_down(egui::Align::LEFT), |ui| log_box(ui, path, 230.0));
        }
        ui.ctx().request_repaint_after(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_progress_from_logs() {
        assert_eq!(percent("10% ... 5K .......... 42% 1.2M 3s"), Some(42.0));
        assert_eq!(percent("tanpa angka %"), None);
        assert_eq!(apt_progress("pmstatus:libvulkan1:i386:55.5:Installing"), Some(("Memasang", 55.5)));
        assert_eq!(apt_progress("dlstatus:1:12.0000:Retrieving"), Some(("Mengunduh", 12.0)));
        assert_eq!(duration(125), "2 mnt 5 dtk");
    }
}
