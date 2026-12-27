//! Halaman "Alat game", diagnosa, mode gamepad, penyimpanan, statistik, dan grafik.

use crate::{App, Page, extras, gamepad::Pad, icons::{self, Icon}, monitor, process, profile, saves, storage, store::Game, theme, wizard};
use eframe::egui::{self, Color32, RichText, Ui, pos2, vec2};
use std::path::PathBuf;

/// Sesi "Game tidak jalan?".
pub struct Trouble {
    pub original: Game,
    pub step: usize,
}

fn card(ui: &mut Ui, title: &str, hint: &str, body: impl FnOnce(&mut Ui)) {
    egui::Frame::new().fill(theme::CARD).corner_radius(10).inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width().min(760.0));
        ui.label(RichText::new(title).strong().size(16.0));
        ui.label(RichText::new(hint).small().color(theme::MUTED));
        ui.add_space(4.0);
        body(ui);
    });
}

fn ago(when: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let s = now.saturating_sub(when);
    match s {
        0..60 => "baru saja".into(),
        60..3600 => format!("{} menit lalu", s / 60),
        3600..86_400 => format!("{} jam lalu", s / 3600),
        _ => format!("{} hari lalu", s / 86_400),
    }
}

impl App {
    /// Tombol yang perlu diklik dua kali.
    pub fn sure(&mut self, ui: &mut Ui, key: String, label: &str) -> bool {
        let asking = self.confirm_remove.as_deref() == Some(key.as_str());
        let button = if asking { egui::Button::new("Yakin?").fill(theme::RED) } else { egui::Button::new(label) };
        if !ui.add(button).clicked() {
            return false;
        }
        self.confirm_remove = (!asking).then_some(key);
        asking
    }

    pub fn replace_game(&mut self, game: Game) {
        if let Some(old) = self.library.games.iter_mut().find(|g| g.id == game.id) {
            *old = game;
            self.save();
        }
    }

    pub fn tools_page(&mut self, ui: &mut Ui) {
        let Some(game) = self.library.games.iter().find(|g| Some(g.id) == self.selected).cloned() else {
            self.go(Page::Library, ui.ctx());
            return;
        };
        let idle = self.job.is_none() && !self.running.contains_key(&game.id);
        ui.label(RichText::new(format!("Alat game · {}", game.name)).size(26.0).strong());
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            self.mod_card(ui, &game);
            if let Some(r) = self.reports.get(&game.id) {
                let mut text = format!("{} dimainkan · CPU rata-rata {:.0}% · RAM tersisa terendah {:.1} GB", crate::livelog::duration(r.seconds), r.cpu, r.ram_min);
                if let Some(t) = r.temp_max {
                    text += &format!(" · suhu tertinggi {t:.0}°C");
                }
                if let Some(g) = r.gpu {
                    text += &format!(" · GPU rata-rata {g:.0}%");
                }
                card(ui, "Laporan sesi terakhir", &text, |ui| {
                    for a in &r.advice {
                        ui.label(*a);
                    }
                });
            }
            if !game.from_steam {
            card(ui, "Game tidak jalan?", "Mencoba beberapa setelan satu per satu dan menyimpan yang berhasil", |ui| {
                if ui.add_enabled(idle && self.trouble.is_none(), egui::Button::new("Mulai diagnosa")).clicked() {
                    self.trouble = Some(Trouble { original: game.clone(), step: 0 });
                }
            });
            }
            card(ui, "Cadangan save", "Menyimpan 5 cadangan terakhir. Save di folder game perlu dipilih di bawah.", |ui| {
                ui.horizontal(|ui| {
                    if ui.add_enabled(idle, egui::Button::new("Cadangkan sekarang")).clicked() {
                        self.job = Some(wizard::backup_save(game.clone(), self.data.clone(), ui.ctx().clone()));
                    }
                    if ui.button("Folder save tambahan…").clicked()
                        && let Some(dir) = rfd::FileDialog::new().pick_folder()
                    {
                        let mut g = game.clone();
                        g.save_dir = dir.to_string_lossy().into_owned();
                        self.replace_game(g);
                    }
                });
                if !game.save_dir.is_empty() {
                    ui.label(RichText::new(&game.save_dir).small());
                }
                for b in saves::list(&self.data, game.id) {
                    ui.horizontal(|ui| {
                        ui.label(format!("{} · {}", ago(b.when), storage::human(b.size)));
                        ui.add_enabled_ui(idle, |ui| {
                            if self.sure(ui, b.path.display().to_string(), "Pulihkan") {
                                match saves::restore(&game, &self.data, &b.path) {
                                    Ok(()) => self.status = "Save dipulihkan".into(),
                                    Err(e) => self.fail(e),
                                }
                            }
                        });
                    });
                }
            });
            card(ui, "Profil setelan", "Bagikan setelan yang berhasil. Skrip dan perintah tidak ikut.", |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Ekspor…").clicked()
                        && let Some(path) = rfd::FileDialog::new().set_file_name("profil.lentera.json").save_file()
                    {
                        match profile::export(&game, &path) {
                            Ok(_) => self.status = "Profil diekspor".into(),
                            Err(e) => self.fail(e),
                        }
                    }
                    if ui.add_enabled(idle, egui::Button::new("Impor…")).clicked()
                        && let Some(path) = rfd::FileDialog::new().add_filter("Profil", &["json"]).pick_file()
                    {
                        let mut g = game.clone();
                        match profile::import(&mut g, &path) {
                            Ok(dropped) => {
                                self.replace_game(g);
                                self.status = if dropped.is_empty() { "Profil diterapkan".into() } else { format!("Profil diterapkan. Ditolak demi keamanan: {}", dropped.join(", ")) };
                            }
                            Err(e) => self.fail(e),
                        }
                    }
                });
            });
            card(ui, "Shortcut", "Main langsung dari menu aplikasi atau desktop", |ui| {
                if ui.button("Buat shortcut").clicked() {
                    match extras::create_shortcut(&game) {
                        Ok(n) => self.status = format!("{n} shortcut dibuat"),
                        Err(e) => self.fail(e),
                    }
                }
            });
            if !game.from_steam {
            card(ui, "Pindahkan game", "Disalin ke lokasi baru. Folder lama baru dihapus kalau kamu memintanya.", |ui| {
                if ui.add_enabled(idle, egui::Button::new("Pilih tujuan…")).clicked()
                    && let Some(target) = rfd::FileDialog::new().pick_folder()
                {
                    match storage::move_source(&game, &self.library.games, &self.data) {
                        Ok(source) => self.moving = Some((game.id, source, target)),
                        Err(e) => self.fail(e),
                    }
                }
                if let Some((id, source, target)) = self.moving.take() {
                    if id != game.id {
                        return;
                    }
                    let (storage::Source::Prefix(from) | storage::Source::Folder(from)) = &source;
                    ui.label(format!("{} → {}", from.display(), target.display()));
                    let mut keep = true;
                    ui.horizontal(|ui| {
                        if ui.add_enabled(idle, egui::Button::new("Pindahkan").fill(theme::GREEN)).clicked() {
                            self.job = Some(wizard::move_game(game.clone(), self.data.clone(), self.library.games.clone(), target.clone(), ui.ctx().clone()));
                            keep = false;
                        }
                        if ui.button("Batal").clicked() {
                            keep = false;
                        }
                    });
                    if keep {
                        self.moving = Some((id, source, target));
                    }
                }
                if let Some((id, old)) = self.old_folder.clone()
                    && id == game.id
                {
                    ui.label(format!("Folder lama masih ada: {}", old.display()));
                    if self.sure(ui, "old-folder".into(), "Hapus folder lama") {
                        storage::remove(&old);
                        self.old_folder = None;
                    }
                }
            });
            }
            card(ui, "Galeri screenshot", "Gambar baru di folder Pictures selama bermain disalin ke sini otomatis", |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Tambah gambar…").clicked()
                        && let Some(files) = rfd::FileDialog::new().add_filter("Gambar", &["png", "jpg", "jpeg", "webp", "bmp"]).pick_files()
                    {
                        let dir = extras::screenshot_dir(&self.data, game.id);
                        let _ = std::fs::create_dir_all(&dir);
                        for f in files {
                            if let Some(name) = f.file_name() {
                                let _ = std::fs::copy(&f, dir.join(name));
                            }
                        }
                    }
                    if ui.button("Buka folder").clicked() {
                        let dir = extras::screenshot_dir(&self.data, game.id);
                        let _ = std::fs::create_dir_all(&dir);
                        self.open_path(&dir);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for path in extras::screenshots(&self.data, game.id).into_iter().take(24) {
                        let (rect, response) = ui.allocate_exact_size(vec2(170.0, 96.0), egui::Sense::click());
                        let texture = self.art.get(ui.ctx(), &path);
                        theme::artwork(ui, rect, texture, "?", 6);
                        if response.on_hover_text("Buka").clicked() {
                            self.open_path(&path);
                        }
                    }
                });
            });
        });
    }

    /// Panel bawah selama diagnosa berlangsung.
    pub fn trouble_panel(&mut self, ui: &mut Ui) {
        let Some((original, step)) = self.trouble.as_ref().map(|t| (t.original.clone(), t.step)) else { return };
        egui::Panel::bottom("trouble").frame(egui::Frame::new().fill(theme::SIDE).inner_margin(12)).show(ui, |ui| {
            ui.label(RichText::new(format!("DIAGNOSA · {} · percobaan {} dari {}: {}", original.name, step + 1, extras::ATTEMPTS.len(), extras::ATTEMPTS[step])).strong().color(theme::accent()));
            let running = self.running.contains_key(&original.id);
            ui.horizontal(|ui| {
                if ui.add_enabled(!running && self.job.is_none(), egui::Button::new("Jalankan").fill(theme::GREEN)).clicked() {
                    let mut game = extras::attempt(&original, step);
                    if let Some(now) = self.library.games.iter().find(|g| g.id == game.id) {
                        (game.play_seconds, game.last_played) = (now.play_seconds, now.last_played);
                    }
                    self.replace_game(game.clone());
                    self.start_game(&game, ui.ctx());
                }
                if ui.button("Berhasil, simpan").clicked() {
                    self.status = format!("Setelan \"{}\" disimpan", extras::ATTEMPTS[step]);
                    self.trouble = None;
                }
                if ui.add_enabled(!running && step + 1 < extras::ATTEMPTS.len(), egui::Button::new("Belum, coba berikutnya")).clicked()
                    && let Some(t) = &mut self.trouble
                {
                    t.step += 1;
                }
                if ui.add_enabled(!running, egui::Button::new("Batalkan")).clicked() {
                    self.stop_trouble();
                }
            });
        });
    }

    /// Kembalikan setelan sebelum diagnosa.
    pub fn stop_trouble(&mut self) {
        let Some(t) = self.trouble.take() else { return };
        let mut game = t.original;
        if let Some(now) = self.library.games.iter().find(|g| g.id == game.id) {
            (game.play_seconds, game.last_played) = (now.play_seconds, now.last_played);
        }
        self.replace_game(game);
    }

    /// Grafik kecil untuk game yang sedang berjalan.
    pub fn graphs(&self, ui: &mut Ui) {
        let Some(samples) = self.monitors.values().next().map(|m| m.samples()) else { return };
        let Some(last) = samples.last().copied() else { return };
        let tail = &samples[samples.len().saturating_sub(120)..];
        let series: [(String, Vec<f32>, f32); 4] = [
            (format!("CPU {:.0}%", last.cpu), tail.iter().map(|s| s.cpu).collect(), 100.0),
            (last.gpu.map_or("GPU tidak tersedia".into(), |g| format!("GPU {g:.0}%")), tail.iter().filter_map(|s| s.gpu).collect(), 100.0),
            (format!("RAM bebas {:.1} GB", last.ram_free_gb), tail.iter().map(|s| s.ram_free_gb).collect(), tail.iter().map(|s| s.ram_free_gb).fold(1.0, f32::max)),
            (last.temp.map_or("Suhu tidak tersedia".into(), |t| format!("Suhu {t:.0}°C")), tail.iter().filter_map(|s| s.temp).collect(), 110.0),
        ];
        ui.horizontal(|ui| {
            let width = ((ui.available_width() - 30.0) / 4.0).clamp(120.0, 230.0);
            for (label, values, max) in series {
                let (rect, _) = ui.allocate_exact_size(vec2(width, 52.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 6.0, theme::BAR);
                let step = rect.width() / 119.0;
                let points: Vec<_> = values.iter().enumerate().map(|(i, v)| pos2(rect.left() + i as f32 * step, rect.bottom() - 3.0 - (v / max).clamp(0.0, 1.0) * 32.0)).collect();
                ui.painter().add(egui::Shape::line(points, egui::Stroke::new(1.5, theme::accent())));
                ui.painter().text(rect.left_top() + vec2(8.0, 4.0), egui::Align2::LEFT_TOP, label, egui::FontId::proportional(12.0), theme::TEXT);
            }
        });
    }

    pub fn storage_page(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.add_enabled(self.job.is_none(), egui::Button::new("Hitung ukuran")).clicked() {
                self.job = Some(wizard::measure(self.library.games.clone(), self.data.clone(), ui.ctx().clone()));
            }
            if let Some(free) = storage::free_space(&self.data) {
                ui.label(format!("Ruang kosong: {}", storage::human(free)));
            }
        });
        for (name, bytes) in &self.sizes {
            ui.horizontal(|ui| {
                ui.monospace(format!("{:>9}", storage::human(*bytes)));
                ui.label(name);
            });
        }
        ui.add_space(12.0);
        let idle = self.job.is_none() && self.running.is_empty();
        card(ui, "Bersihkan sementara", "Log dan sisa ekstrak ISO atau unduhan", |ui| {
            ui.add_enabled_ui(idle, |ui| {
                if ui.button("Bersihkan").clicked() {
                    let freed: u64 = storage::temp_paths(&self.data).iter().map(|p| {
                        let n = storage::size(p);
                        storage::remove(p);
                        n
                    }).sum();
                    self.status = format!("{} dibersihkan", storage::human(freed));
                }
            });
        });
        let orphans = storage::orphan_prefixes(&self.library.games, &self.data);
        if !orphans.is_empty() {
            card(ui, "Prefix tanpa game", "Sisa game yang sudah dihapus. Bisa berisi save game lama.", |ui| {
                for p in &orphans {
                    ui.label(RichText::new(p.display().to_string()).small());
                }
                ui.add_enabled_ui(idle && self.can_save, |ui| {
                    if self.sure(ui, "orphans".into(), "Hapus semua") {
                        orphans.iter().for_each(|p| storage::remove(p));
                        self.status = "Prefix lama dihapus".into();
                    }
                });
            });
        }
    }

    pub fn stats_page(&mut self, ui: &mut Ui) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let week = monitor::week(&monitor::sessions(&self.data), now);
        let total: u64 = self.library.games.iter().map(|g| g.play_seconds).sum();
        ui.label(format!("Total bermain: {:.1} jam · 7 hari terakhir: {:.1} jam", total as f32 / 3600.0, week.iter().sum::<u64>() as f32 / 3600.0));
        let (rect, _) = ui.allocate_exact_size(vec2(520.0, 160.0), egui::Sense::hover());
        let max = week.iter().copied().max().unwrap_or(0).max(3600) as f32;
        for (i, seconds) in week.iter().enumerate() {
            let x = rect.left() + i as f32 * 74.0;
            let height = *seconds as f32 / max * 120.0;
            let bar = egui::Rect::from_min_max(pos2(x, rect.bottom() - 20.0 - height), pos2(x + 52.0, rect.bottom() - 20.0));
            ui.painter().rect_filled(bar, 5.0, theme::accent());
            let label = if i == 6 { "kini".into() } else { format!("-{} hr", 6 - i) };
            ui.painter().text(pos2(x + 26.0, rect.bottom() - 8.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(11.0), theme::MUTED);
        }
        ui.add_space(10.0);
        ui.label(RichText::new("Paling sering dimainkan").strong());
        let mut top: Vec<&Game> = self.library.games.iter().filter(|g| g.play_seconds > 0).collect();
        top.sort_by_key(|g| std::cmp::Reverse(g.play_seconds));
        let best = top.first().map_or(1, |g| g.play_seconds) as f32;
        for g in top.iter().take(8) {
            ui.add(egui::ProgressBar::new(g.play_seconds as f32 / best).desired_width(520.0).text(format!("{} · {:.1} jam", g.name, g.play_seconds as f32 / 3600.0)));
        }
    }

    pub fn toggle_big(&mut self, ctx: &egui::Context) {
        let entering = self.page != Page::Big;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(entering));
        self.go(if entering { Page::Big } else { Page::Library }, ctx);
    }

    /// Layar penuh untuk gamepad: panah/stik memilih, A/Enter main, B/Esc keluar.
    pub fn big_picture(&mut self, ui: &mut Ui) {
        let games: Vec<Game> = self.library.games.iter().filter(|g| !g.hidden).cloned().collect();
        let columns = ((ui.available_width() / 236.0) as usize).max(1);
        // Saat game yang fokus, input tidak boleh menggerakkan Lentera.
        let focused = ui.input(|i| i.viewport().focused.unwrap_or(true));
        let mut pads: Vec<Pad> = self.pad.as_ref().map(|r| r.try_iter().collect()).unwrap_or_default();
        ui.input_mut(|i| {
            for (key, pad) in [(egui::Key::ArrowUp, Pad::Up), (egui::Key::ArrowDown, Pad::Down), (egui::Key::ArrowLeft, Pad::Left), (egui::Key::ArrowRight, Pad::Right), (egui::Key::Enter, Pad::Accept), (egui::Key::Escape, Pad::Back)] {
                if i.consume_key(egui::Modifiers::NONE, key) {
                    pads.push(pad);
                }
            }
        });
        if !focused {
            pads.clear();
        }
        // Selama game berjalan hanya ada satu pilihan: menghentikannya.
        if let Some(id) = self.running.keys().next().copied() {
            let name = games.iter().find(|g| g.id == id).map_or("Game", |g| &g.name).to_string();
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.35);
                ui.label(RichText::new(format!("{name} sedang berjalan")).size(30.0).strong());
                ui.label(RichText::new("Tutup gamenya untuk memilih game lain").color(theme::MUTED));
                if theme::big_button(ui, "HENTIKAN", theme::RED).clicked()
                    && let Some(run) = self.running.get(&id)
                {
                    run.stop();
                }
            });
            return;
        }
        let mut play = None;
        let before = self.big_index;
        for pad in pads {
            let last = games.len().saturating_sub(1);
            match pad {
                Pad::Left => self.big_index = self.big_index.saturating_sub(1),
                Pad::Right => self.big_index = (self.big_index + 1).min(last),
                Pad::Up => self.big_index = self.big_index.saturating_sub(columns),
                Pad::Down => self.big_index = (self.big_index + columns).min(last),
                Pad::Accept => play = games.get(self.big_index).cloned(),
                Pad::Back => return self.toggle_big(ui.ctx()),
            }
        }
        self.big_index = self.big_index.min(games.len().saturating_sub(1));
        ui.horizontal(|ui| {
            ui.label(RichText::new("LENTERA").size(34.0).strong().color(theme::accent()));
            ui.label(RichText::new("A / Enter: main   B / Esc: kembali").color(theme::MUTED));
            if icons::button(ui, Icon::Close, "Keluar mode gamepad").clicked() {
                self.toggle_big(ui.ctx());
            }
        });
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (row, chunk) in games.chunks(columns).enumerate() {
                ui.horizontal_top(|ui| {
                    for (column, game) in chunk.iter().enumerate() {
                        let index = row * columns + column;
                        let (rect, response) = ui.allocate_exact_size(vec2(220.0, 366.0), egui::Sense::click());
                        let chosen = index == self.big_index;
                        let art = egui::Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(204.0, 306.0)).expand(if chosen { 6.0 } else { 0.0 });
                        let texture = self.art.get(ui.ctx(), &game.cover);
                        theme::artwork(ui, art, texture, &game.name, 10);
                        if chosen {
                            ui.painter().rect_stroke(art, 10.0, egui::Stroke::new(4.0, theme::accent()), egui::StrokeKind::Outside);
                            if before != self.big_index {
                                ui.scroll_to_rect(rect, None);
                            }
                        }
                        let name = if self.running.contains_key(&game.id) { format!("{} (berjalan)", game.name) } else { game.name.clone() };
                        ui.painter().with_clip_rect(rect).text(pos2(rect.center().x, rect.bottom() - 18.0), egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(17.0), if chosen { Color32::WHITE } else { theme::MUTED });
                        if response.clicked() {
                            self.big_index = index;
                            play = Some(game.clone());
                        }
                    }
                });
            }
        });
        if let Some(game) = play {
            self.play(&game, ui.ctx());
        }
    }

    /// Catat sesi, buat laporan, kumpulkan screenshot, dan cadangkan save.
    pub fn after_game(&mut self, exit: &process::Exit, ctx: &egui::Context) {
        let samples = self.monitors.remove(&exit.id).map(|m| m.samples()).unwrap_or_default();
        self.reports.insert(exit.id, monitor::report(&samples, exit.seconds));
        let now = std::time::SystemTime::now();
        let start = now - std::time::Duration::from_secs(exit.seconds);
        let epoch = start.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        monitor::record(&self.data, monitor::Session { game: exit.id, start: epoch, seconds: exit.seconds });
        let Some(game) = self.library.games.iter().find(|g| g.id == exit.id).cloned() else { return };
        let (data, auto, tx, ctx) = (self.data.clone(), self.settings.auto_backup, self.note_tx.clone(), ctx.clone());
        let pictures: Vec<PathBuf> = dirs::picture_dir().into_iter().flat_map(|p| [p.join("Screenshots"), p]).collect();
        std::thread::spawn(move || {
            extras::collect_screenshots(&data, game.id, &pictures, start);
            if auto
                && let Err(e) = saves::backup(&game, &data)
            {
                let _ = tx.send(format!("Cadangan save gagal: {e}"));
                ctx.request_repaint();
            }
        });
    }

    /// Peringatan sebelum main; tidak menghalangi.
    pub fn preflight(&self, game: &Game) -> Option<String> {
        let ram = monitor::ram_free_gb();
        let disk = storage::free_space(&crate::runner::prefix_path(game, &self.data));
        if ram > 0.0 && ram < 2.0 {
            return Some(format!("RAM tersedia hanya {ram:.1} GB, tutup aplikasi lain bila game lambat"));
        }
        disk.filter(|d| *d < 3 << 30).map(|d| format!("Disk hampir penuh: sisa {}", storage::human(d)))
    }
}
