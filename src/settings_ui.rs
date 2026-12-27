//! Halaman pengaturan bergaya klien game: kategori di kiri, isi di kanan.

use crate::{App, icons::{self, Icon}, motion, process, runner, settings::Settings, sound::Fx, store::{GpuChoice, Runner, Tweaks}, theme, views::Sort, wizard};
use eframe::egui::{self, RichText, Ui, vec2};
use std::{fs, path::Path, process::Command};

/// Nama kategori dan kata kunci pencariannya.
pub const LIBRARY: usize = 10;

const CATEGORIES: [(&str, &str); 14] = [
    ("Umum", "splash minimize jendela skala"),
    ("Tampilan", "warna aksen kartu sidebar rak urutan tersembunyi"),
    ("Animasi", "pegas kecepatan membal transisi"),
    ("Suara", "volume intro klik sorot efek"),
    ("Kompatibilitas", "directx d3dx9 proton wine runner perbarui unduh prefix"),
    ("Performa", "fps fsr gamemode mangohud gamescope gpu cpu nice hud ray tracing"),
    ("Expert", "environment dll wrapper pembungkus skrip esync fsync wined3d log locale"),
    ("Log", "log error debug"),
    ("Data", "backup pulihkan reset folder cache"),
    ("Pintasan", "keyboard tombol"),
    ("Library", "directx visual c++ vulkan unduh pasang komponen dll kurang"),
    ("Penyimpanan", "ukuran disk bersihkan cache prefix"),
    ("Statistik", "jam bermain grafik minggu"),
    ("Batas Lentera", "ram cpu memori prosesor gambar aplikasi ringan"),
];

fn row(ui: &mut Ui, label: &str, help: &str, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new().fill(theme::CARD).corner_radius(6).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width().min(680.0));
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(label);
                if !help.is_empty() {
                    ui.label(RichText::new(help).small().color(theme::MUTED));
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
        });
    });
}

fn switch(ui: &mut Ui, label: &str, help: &str, value: &mut bool) {
    row(ui, label, help, |ui| {
        motion::toggle(ui, value, label);
    });
}

fn text(ui: &mut Ui, label: &str, help: &str, value: &mut String, hint: &str) {
    row(ui, label, help, |ui| {
        ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(300.0));
    });
}

fn number(ui: &mut Ui, label: &str, help: &str, value: &mut u32, max: u32, zero: &'static str) {
    row(ui, label, help, |ui| {
        ui.add(egui::DragValue::new(value).range(0..=max).speed(1.0).custom_formatter(move |v, _| if v == 0.0 { zero.into() } else { format!("{v}") }));
    });
}

fn heading(ui: &mut Ui, title: &str) {
    ui.add_space(12.0);
    ui.label(RichText::new(title.to_uppercase()).small().strong().color(theme::accent()));
}

/// Opsi performa; dipakai untuk default global dan per game.
pub fn performance(ui: &mut Ui, t: &mut Tweaks, threads: u32) {
    heading(ui, "Grafis");
    number(ui, "Batas FPS", "DXVK dan gamescope", &mut t.fps_limit, 360, "tanpa batas");
    switch(ui, "Tampilkan FPS (DXVK HUD)", "Game DirectX 9–11", &mut t.dxvk_hud);
    switch(ui, "FSR layar penuh", "Turunkan resolusi di game, lalu diperbesar", &mut t.fsr);
    switch(ui, "Ray tracing (VKD3D DXR)", "DirectX 12, butuh GPU pendukung", &mut t.ray_tracing);
    switch(ui, "Wayland native", "Eksperimental", &mut t.wayland);
    row(ui, "GPU", "Untuk laptop dengan dua GPU", |ui| {
        for (value, name) in [(GpuChoice::Integrated, "Terintegrasi"), (GpuChoice::Discrete, "Diskrit"), (GpuChoice::Auto, "Otomatis")] {
            ui.selectable_value(&mut t.gpu, value, name);
        }
    });
    heading(ui, "Gamescope (butuh paket gamescope)");
    switch(ui, "Jalankan lewat gamescope", "Compositor mini untuk atur resolusi dan upscaling", &mut t.gamescope);
    number(ui, "Lebar layar", "-W", &mut t.gs_width, 7680, "bawaan");
    number(ui, "Tinggi layar", "-H", &mut t.gs_height, 4320, "bawaan");
    number(ui, "Lebar render game", "-w", &mut t.gs_game_width, 7680, "bawaan");
    number(ui, "Tinggi render game", "-h", &mut t.gs_game_height, 4320, "bawaan");
    switch(ui, "Layar penuh", "-f", &mut t.gs_fullscreen);
    text(ui, "Argumen tambahan", "", &mut t.gs_args, "-F fsr --adaptive-sync");
    heading(ui, "Prosesor");
    number(ui, "Batasi jumlah thread CPU", "taskset", &mut t.cpu_cores, threads, "semua");
    number(ui, "Nilai nice", "Makin besar makin rendah prioritas", &mut t.nice, 19, "normal");
}

/// Opsi kompatibilitas dan skrip; dipakai global dan per game.
pub fn expert(ui: &mut Ui, t: &mut Tweaks) {
    heading(ui, "Kompatibilitas");
    switch(ui, "Matikan esync", "Coba bila game macet saat mulai", &mut t.no_esync);
    switch(ui, "Matikan fsync", "Coba bila game macet saat mulai", &mut t.no_fsync);
    switch(ui, "Pakai WineD3D (OpenGL)", "Untuk GPU tanpa Vulkan", &mut t.wined3d);
    switch(ui, "Large address aware", "Game 32-bit yang kehabisan memori", &mut t.large_address);
    switch(ui, "Log Proton lengkap", "Tersimpan di folder home", &mut t.proton_log);
    text(ui, "DLL override", "WINEDLLOVERRIDES", &mut t.dll_overrides, "d3d9=n,b;winmm=n,b");
    text(ui, "Locale", "LC_ALL, mis. untuk game Jepang", &mut t.locale, "ja_JP.UTF-8");
    heading(ui, "Perintah dan skrip");
    text(ui, "Pembungkus", "Diletakkan sebelum runner", &mut t.wrapper, "strace -f -o /tmp/trace");
    text(ui, "Sebelum game", "Dijalankan lewat sh", &mut t.pre_command, "xset r off");
    text(ui, "Setelah game keluar", "Dijalankan lewat sh", &mut t.post_command, "xset r on");
}

/// Cadangkan data, pengaturan, dan gambar (bukan file game atau prefix).
pub fn backup(data: &Path, archive: &Path) -> Result<(), String> {
    let items: Vec<&str> = ["library.json", "settings.json", "art"].into_iter().filter(|p| data.join(p).exists()).collect();
    if items.is_empty() {
        return Err("Belum ada data untuk dicadangkan".into());
    }
    let file = fs::File::create(archive).map_err(|e| e.to_string())?;
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(file, Default::default()));
    for item in items {
        let path = data.join(item);
        if path.is_dir() { tar.append_dir_all(item, path) } else { tar.append_path_with_name(path, item) }.map_err(|e| e.to_string())?;
    }
    tar.into_inner().and_then(|gz| gz.finish()).map_err(|e| e.to_string())?;
    Ok(())
}

/// Hanya entri yang dikenal yang diekstrak; `unpack_in` menolak path keluar folder.
pub fn restore(data: &Path, archive: &Path) -> Result<(), String> {
    let file = fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    let staging = data.join("restore.tmp");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let result = (|| {
        for entry in tar.entries().map_err(|e| e.to_string())? {
            let mut entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path().map_err(|e| e.to_string())?.into_owned();
            let known = path == Path::new("library.json") || path == Path::new("settings.json") || path.starts_with("art");
            let kind = entry.header().entry_type();
            if known && (kind.is_file() || kind.is_dir()) {
                entry.unpack_in(&staging).map_err(|e| e.to_string())?;
            }
        }
        // Pastikan cadangannya sah sebelum menimpa data yang ada.
        if !staging.join("library.json").is_file() {
            return Err("Bukan file cadangan Lentera".into());
        }
        crate::store::Library::load(&staging.join("library.json")).map_err(|e| format!("Cadangan rusak: {e}"))?;
        fs::create_dir_all(data.join("art")).map_err(|e| e.to_string())?;
        for art in fs::read_dir(staging.join("art")).into_iter().flatten().flatten() {
            fs::rename(art.path(), data.join("art").join(art.file_name())).map_err(|e| e.to_string())?;
        }
        for name in ["library.json", "settings.json"] {
            if staging.join(name).is_file() {
                fs::rename(staging.join(name), data.join(name)).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(staging);
    result
}

impl App {
    pub fn settings_page(&mut self, ui: &mut Ui) {
        let before = self.settings.clone();
        let mut s = before.clone();
        egui::Panel::left("categories").frame(egui::Frame::new().fill(theme::SIDE).inner_margin(12)).resizable(false).default_size(200.0).show_separator_line(false).show(ui, |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.settings_search).hint_text("Cari pengaturan…").desired_width(f32::INFINITY));
            ui.add_space(8.0);
            let query = self.settings_search.to_lowercase();
            let found: Vec<usize> = (0..CATEGORIES.len()).filter(|&i| format!("{} {}", CATEGORIES[i].0, CATEGORIES[i].1).to_lowercase().contains(&query)).collect();
            if !found.contains(&self.category) && let Some(&first) = found.first() {
                self.category = first;
            }
            let mut marker = None;
            egui::ScrollArea::vertical().id_salt("category-list").show(ui, |ui| {
            // "Batas Lentera" ditampilkan tepat di bawah Umum supaya tidak terpotong.
            let mut found = found;
            found.sort_by_key(|&i| if i == 13 { 1 } else { i * 2 });
            for i in found {
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), egui::Sense::click());
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, CATEGORIES[i].0));
                let color = if i == self.category { egui::Color32::WHITE } else { theme::MUTED };
                if i == self.category {
                    marker = Some(rect);
                } else if response.hovered() {
                    ui.painter().rect_filled(rect, 6.0, egui::Color32::from_white_alpha(8));
                }
                ui.painter().text(rect.left_center() + vec2(12.0, 0.0), egui::Align2::LEFT_CENTER, CATEGORIES[i].0, egui::FontId::proportional(15.0), color);
                if response.clicked() {
                    self.category = i;
                    self.sounds.play(Fx::Click);
                }
            }
            // Penanda kategori meluncur seperti pegas.
            if let Some(rect) = marker {
                let y = motion::spring(ui.ctx(), ui.scope_id().with("marker"), rect.top());
                let pill = egui::Rect::from_min_size(egui::pos2(rect.left(), y), rect.size());
                ui.painter().rect_filled(pill, 6.0, theme::accent().gamma_multiply(0.2));
                ui.painter().rect_filled(egui::Rect::from_min_size(pill.min, vec2(3.0, pill.height())), 2.0, theme::accent());
            }
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(18, 0))).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(CATEGORIES[self.category].0).size(28.0).strong());
                // Hanya kategori yang punya setelan (Umum sampai Expert).
                if self.category <= 6 {
                    ui.add_space(8.0);
                    let key = format!("reset-{}", self.category);
                    if self.confirm_remove.as_deref() == Some(key.as_str()) {
                        if ui.add(egui::Button::new("Yakin reset?").fill(theme::RED)).clicked() {
                            s.reset_category(self.category);
                            self.confirm_remove = None;
                            self.status = format!("{} kembali ke default", CATEGORIES[self.category].0);
                        }
                    } else if icons::button(ui, Icon::Refresh, "Reset bagian ini ke default").clicked() {
                        self.confirm_remove = Some(key);
                    }
                }
            });
            egui::ScrollArea::vertical().id_salt(self.category).auto_shrink(false).show(ui, |ui| self.category_page(ui, &mut s));
        });
        // Perubahan diterapkan setelah mouse dilepas supaya tidak menulis file tiap frame.
        if s != before {
            self.settings = s;
            self.pending_settings = true;
        }
        if self.pending_settings && !ui.input(|i| i.pointer.any_down()) {
            self.apply_settings(ui.ctx());
        }
    }

    fn category_page(&mut self, ui: &mut Ui, s: &mut Settings) {
        let threads = self.tools.hardware.threads as u32;
        match self.category {
            0 => {
                switch(ui, "Splash screen lentera", "Saat aplikasi dibuka", &mut s.splash);
                row(ui, "Putar splash sekarang", "", |ui| {
                    if ui.button("Putar").clicked() {
                        self.start_splash();
                    }
                });
                switch(ui, "Cadangkan save otomatis", "Setiap game ditutup, 5 cadangan terakhir", &mut s.auto_backup);
                switch(ui, "Kecilkan jendela saat bermain", "Muncul lagi setelah game ditutup", &mut s.minimize_on_launch);
                row(ui, "Skala antarmuka", "", |ui| {
                    ui.add(egui::Slider::new(&mut s.ui_scale, 0.8..=1.6).step_by(0.1));
                });
                heading(ui, "Perangkat");
                ui.label(self.tools.hardware.summary());
                let auto: Vec<String> = self.tools.hardware.tuning().iter().map(|(k, v)| format!("{k}={v}")).collect();
                ui.label(RichText::new(format!("Setelan otomatis: {}", auto.join("  "))).small().color(theme::MUTED));
            }
            1 => {
                row(ui, "Warna aksen", "", |ui| {
                    for (i, (name, color)) in theme::ACCENTS.iter().enumerate().rev() {
                        let (rect, response) = ui.allocate_exact_size(vec2(26.0, 26.0), egui::Sense::click());
                        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::RadioButton, true, *name));
                        let chosen = usize::from(s.accent) == i;
                        let r = motion::spring(ui.ctx(), response.id, if chosen { 12.0 } else if response.hovered() { 11.0 } else { 9.0 });
                        ui.painter().circle_filled(rect.center(), r, *color);
                        if chosen {
                            ui.painter().circle_filled(rect.center(), 4.0, egui::Color32::WHITE);
                        }
                        if response.on_hover_text(*name).clicked() {
                            s.accent = i as u8;
                        }
                    }
                });
                row(ui, "Ukuran sampul", "", |ui| {
                    ui.add(egui::Slider::new(&mut s.card_width, 120.0..=240.0).step_by(10.0));
                });
                switch(ui, "Sidebar daftar game", "", &mut s.sidebar);
                switch(ui, "Rak \"Baru dimainkan\"", "", &mut s.recent_shelf);
                switch(ui, "Tampilkan game tersembunyi", "", &mut s.show_hidden);
                row(ui, "Urutan bawaan", "", |ui| {
                    egui::ComboBox::from_id_salt("default-sort").width(200.0).selected_text(s.default_sort.label()).show_ui(ui, |ui| {
                        for sort in [Sort::Name, Sort::Recent, Sort::Playtime] {
                            ui.selectable_value(&mut s.default_sort, sort, sort.label());
                        }
                    });
                });
            }
            2 => {
                switch(ui, "Animasi antarmuka", "Matikan untuk perangkat lambat", &mut s.animations);
                row(ui, "Kecepatan", "", |ui| {
                    ui.add(egui::Slider::new(&mut s.anim_speed, 0.5..=2.0));
                });
                row(ui, "Kekenyalan pegas", "0 = halus tanpa membal", |ui| {
                    ui.add(egui::Slider::new(&mut s.anim_bounce, 0.0..=1.0));
                });
            }
            3 => {
                switch(ui, "Efek suara", "", &mut s.sounds);
                row(ui, "Volume", "", |ui| {
                    ui.add(egui::Slider::new(&mut s.volume, 0.0..=1.0));
                });
                switch(ui, "Suara intro", "Mengiringi splash", &mut s.intro_sound);
                switch(ui, "Suara antarmuka", "Sorot dan klik", &mut s.ui_sounds);
                switch(ui, "Suara kejadian", "Mainkan, berhasil, error", &mut s.event_sounds);
                row(ui, "Tes", "", |ui| {
                    if ui.button("Putar").clicked() {
                        self.sounds.play(Fx::Success);
                    }
                });
                if !self.sounds.available() {
                    ui.colored_label(ui.visuals().warn_fg_color, "Pemutar suara tidak ditemukan (pw-play, paplay, atau aplay).");
                }
            }
            4 => {
                switch(ui, "Pasang DirectX 9 otomatis", "Sekali per game Windows, sebelum pertama dimainkan", &mut s.auto_directx);
                switch(ui, "Perbaiki error otomatis", "Pasang library yang kurang lalu mulai ulang game", &mut s.auto_repair);
                row(ui, "Runner bawaan", "Dipakai game dengan pilihan \"Otomatis\"", |ui| {
                    let current = if s.default_runner == Runner::Auto { "GE-Proton terbaru" } else { self.runners.iter().find(|r| r.1 == s.default_runner).map_or("Tidak ditemukan", |r| &r.0) };
                    egui::ComboBox::from_id_salt("default-runner").width(260.0).selected_text(current).show_ui(ui, |ui| {
                        ui.selectable_value(&mut s.default_runner, Runner::Auto, "GE-Proton terbaru");
                        for (name, r) in self.runners.iter().filter(|r| matches!(r.1, Runner::Proton(_) | Runner::Wine(_))) {
                            ui.selectable_value(&mut s.default_runner, r.clone(), name);
                        }
                    });
                });
                let installed = self.tools.proton.as_ref().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy().into_owned();
                row(ui, "GE-Proton", &installed, |ui| {
                    if ui.add_enabled(self.running.is_empty() && self.job.is_none(), egui::Button::new("Perbarui")).clicked() {
                        self.job = Some(wizard::download(self.data.clone(), true, ui.ctx().clone()));
                    }
                });
                row(ui, "Pindai ulang Wine/Proton", &format!("{} runner ditemukan", self.runners.len().saturating_sub(2)), |ui| {
                    if ui.button("Pindai").clicked() {
                        self.runners = runner::detect();
                    }
                });
            }
            5 => {
                ui.label(RichText::new("Berlaku untuk semua game; isian per game menang.").color(theme::MUTED));
                switch(ui, "GameMode untuk semua game", "Butuh paket gamemode", &mut s.gamemode_all);
                switch(ui, "MangoHud untuk semua game", "Butuh paket mangohud", &mut s.mangohud_all);
                performance(ui, &mut s.defaults, threads);
            }
            6 => {
                ui.label(RichText::new("Berlaku untuk semua game; isian per game menang.").color(theme::MUTED));
                expert(ui, &mut s.defaults);
                heading(ui, "Environment global (KUNCI=nilai per baris)");
                ui.add(egui::TextEdit::multiline(&mut s.global_env).desired_width(680.0).desired_rows(5).code_editor());
                if let Err(e) = runner::parse_env(&s.global_env) {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
            }
            7 => {
                let name = self.library.games.iter().find(|g| Some(g.id) == self.log_game).map_or("Pilih game", |g| &g.name).to_string();
                egui::ComboBox::from_id_salt("log-game").width(300.0).selected_text(name).show_ui(ui, |ui| {
                    for g in &self.library.games {
                        ui.selectable_value(&mut self.log_game, Some(g.id), &g.name);
                    }
                });
                if let Some(id) = self.log_game {
                    let text = fs::read(process::log_path(&self.data, id))
                        .map(|b| String::from_utf8_lossy(&b[b.len().saturating_sub(30_000)..]).into_owned())
                        .unwrap_or_else(|_| "Belum ada log.".into());
                    ui.horizontal(|ui| {
                        if ui.button("Salin").clicked() {
                            ui.ctx().copy_text(text.clone());
                        }
                        if ui.button("Buka folder log").clicked() {
                            let dir = self.data.join("logs");
                            self.open_path(&dir);
                        }
                    });
                    ui.add(egui::Label::new(RichText::new(text).monospace().small()).wrap());
                }
            }
            8 => self.data_page(ui, s),
            LIBRARY => self.library_settings(ui),
            11 => self.storage_page(ui),
            12 => self.stats_page(ui),
            13 => self.limits_page(ui, s),
            _ => {
                for (keys, action) in [("Esc / Alt+←", "Kembali"), ("Alt+→", "Maju"), ("Ctrl+O", "Tambah game"), ("Ctrl+F", "Cari di perpustakaan"), ("Ctrl+,", "Pengaturan"), ("Klik kanan", "Menu game")] {
                    row(ui, action, "", |ui| {
                        ui.monospace(keys);
                    });
                }
            }
        }
    }

    fn limits_page(&mut self, ui: &mut Ui, s: &mut Settings) {
        let saved = (s.limit_ram_mb, s.limit_cpu, s.image_size);
        let (mut ram, mut cpu, mut image) = self.limit_draft.unwrap_or(saved);
        ui.label(RichText::new("Hanya untuk aplikasi Lentera. Game dan Steam tidak ikut dibatasi.").color(theme::MUTED));
        ui.label(format!("RAM yang dipakai Lentera sekarang: {} MB", crate::limits::used_mb()));
        row(ui, "Batas RAM", "Bila terlampaui, Lentera diperlambat, bukan dimatikan", |ui| {
            if !crate::limits::ram_supported() {
                ui.label("Butuh systemd");
                return;
            }
            let label = |v: u32| if v == 0 { "Tanpa batas".to_string() } else { format!("{v} MB") };
            egui::ComboBox::from_id_salt("limit-ram").width(160.0).selected_text(label(ram)).show_ui(ui, |ui| {
                for v in [0, 256, 384, 512, 768, 1024, 2048] {
                    ui.selectable_value(&mut ram, v, label(v));
                }
            });
        });
        let threads = self.tools.hardware.threads as u32;
        row(ui, "Batas CPU", "Jumlah thread yang boleh dipakai", |ui| {
            let label = |v: u32| if v == 0 { "Semua".to_string() } else { format!("{v} thread") };
            egui::ComboBox::from_id_salt("limit-cpu").width(160.0).selected_text(label(cpu)).show_ui(ui, |ui| {
                for v in 0..threads {
                    ui.selectable_value(&mut cpu, v, label(v));
                }
            });
        });
        row(ui, "Kualitas gambar", "Lebih rendah = lebih hemat RAM", |ui| {
            for (v, name) in [(1600, "Tinggi"), (800, "Sedang"), (400, "Hemat")] {
                ui.selectable_value(&mut image, v, name);
            }
        });
        let changed = (ram, cpu, image) != saved;
        self.limit_draft = changed.then_some((ram, cpu, image));
        ui.add_space(10.0);
        let idle = self.running.is_empty() && self.job.is_none() && self.can_save;
        let apply = ui.add_enabled(changed && idle, egui::Button::new("Terapkan dan mulai ulang").fill(theme::GREEN));
        if apply.on_disabled_hover_text("Tidak ada perubahan, atau game/proses masih berjalan").clicked() {
            (s.limit_ram_mb, s.limit_cpu, s.image_size) = (ram, cpu, image);
            self.settings = s.clone();
            match self.settings.save(&self.data).map_err(|e| e.to_string()).and_then(|()| crate::limits::restart()) {
                Ok(()) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                Err(e) => self.fail(e),
            }
        }
    }

    fn data_page(&mut self, ui: &mut Ui, s: &mut Settings) {
        row(ui, "Cadangkan", "Daftar game, pengaturan, dan gambar (bukan file game)", |ui| {
            if ui.button("Simpan cadangan…").clicked()
                && let Some(path) = rfd::FileDialog::new().set_file_name("lentera-backup.tar.gz").save_file()
            {
                match backup(&self.data, &path) {
                    Ok(()) => self.status = format!("Cadangan disimpan: {}", path.display()),
                    Err(e) => self.fail(e),
                }
            }
        });
        row(ui, "Pulihkan", "Menimpa daftar game dan pengaturan", |ui| {
            if ui.add_enabled(self.running.is_empty(), egui::Button::new("Pilih cadangan…")).clicked()
                && let Some(path) = rfd::FileDialog::new().pick_file()
            {
                match restore(&self.data, &path).and_then(|()| self.reload()) {
                    Ok(()) => {
                        *s = self.settings.clone();
                        self.apply_settings(ui.ctx());
                        self.status = "Cadangan dipulihkan".into();
                    }
                    Err(e) => self.fail(e),
                }
            }
        });
        row(ui, "Folder data", &self.data.display().to_string(), |ui| {
            if ui.button("Buka").clicked() {
                let dir = self.data.clone();
                self.open_path(&dir);
            }
        });
        row(ui, "Cache gambar", "Muat ulang sampul dan banner", |ui| {
            if ui.button("Muat ulang gambar").clicked() {
                self.art = Default::default();
            }
        });
        row(ui, "Hapus semua log", "", |ui| {
            if ui.add_enabled(self.running.is_empty(), egui::Button::new("Hapus log")).clicked() {
                let _ = fs::remove_dir_all(self.data.join("logs"));
                self.status = "Log dihapus".into();
            }
        });
        row(ui, "Kembalikan pengaturan bawaan", "Daftar game tidak berubah", |ui| {
            let label = if self.confirm_delete { "Yakin reset?" } else { "Reset" };
            if ui.button(label).clicked() {
                if self.confirm_delete {
                    *s = Settings::default();
                }
                self.confirm_delete = !self.confirm_delete;
            }
        });
        row(ui, "File laporan bug", "Log, daftar game, pengaturan, info sistem. Kirim manual ke pembuat.", |ui| {
            if ui.button("Buat file…").clicked()
                && let Some(path) = rfd::FileDialog::new().set_file_name("lentera-bug.tar.gz").save_file()
            {
                let info = format!("Lentera {}\n{}\n", env!("CARGO_PKG_VERSION"), self.tools.hardware.summary());
                match crate::extras::bug_report(&self.data, &info, &path) {
                    Ok(()) => self.status = format!("Laporan disimpan: {}", path.display()),
                    Err(e) => self.fail(e),
                }
            }
        });
        row(ui, "Info sistem", "Salin untuk laporan bug", |ui| {
            if ui.button("Salin").clicked() {
                let kernel = Command::new("uname").arg("-sr").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
                ui.ctx().copy_text(format!("Lentera {} · {kernel}\n{}", env!("CARGO_PKG_VERSION"), self.tools.hardware.summary()));
                self.status = "Info sistem disalin".into();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_restore_roundtrip() {
        let root = std::env::temp_dir().join(format!("lentera-backup-{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        fs::create_dir_all(a.join("art")).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(a.join("library.json"), r#"{"games":[{"id":1,"name":"X"}]}"#).unwrap();
        fs::write(a.join("art/1.png"), "img").unwrap();
        let archive = root.join("c.tar.gz");
        backup(&a, &archive).unwrap();
        restore(&b, &archive).unwrap();
        assert_eq!(fs::read_to_string(b.join("art/1.png")).unwrap(), "img");
        assert!(b.join("library.json").is_file() && !b.join("restore.tmp").exists());
        fs::write(&archive, "rusak").unwrap();
        assert!(restore(&b, &archive).is_err());
        assert!(b.join("library.json").is_file());
        fs::remove_dir_all(root).unwrap();
    }
}
