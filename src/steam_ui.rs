//! Tab Steam, dialog pindah ke pustaka Steam, dan kartu mod.

use crate::{App, Page, icons::{self, Icon}, steam_client, steamlib, store::{Game, Runner}, theme, wizard};
use eframe::egui::{self, RichText, Ui};
use std::{path::{Path, PathBuf}, process::Command};

/// Game yang menunggu persetujuan untuk dipindahkan.
pub struct Organize {
    pub id: u64,
    pub folder: PathBuf,
    pub dir_name: String,
    pub appid: String,
}

/// Isi Workshop yang sudah diunduh klien Steam milik pengguna.
fn workshop_content(appid: &str) -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    [".steam/steam", ".local/share/Steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam"]
        .iter()
        .map(|s| home.join(s).join("steamapps/workshop/content").join(appid))
        .find(|p| p.is_dir())
}

impl App {
    /// Tawarkan pemindahan untuk game Windows yang belum ada di pustaka Steam.
    pub fn offer_organize(&mut self, id: u64) {
        let Some(game) = self.library.games.iter().find(|g| g.id == id) else { return };
        let windows = !game.from_steam && game.runner != Runner::Native && crate::components::is_windows_game(game, &self.tools);
        if !windows || steamlib::is_organized(game, &self.data) {
            return;
        }
        let Some(folder) = game.executable.parent().map(Path::to_path_buf) else { return };
        let (appid, dir_name) = steamlib::detect(&game.name, &game.executable);
        self.organize = Some(Organize { id, folder, dir_name, appid });
    }

    pub fn organize_window(&mut self, ctx: &egui::Context) {
        let Some(mut o) = self.organize.take() else { return };
        let Some(game) = self.library.games.iter().find(|g| g.id == o.id).cloned() else { return };
        let mut keep = true;
        egui::Window::new("Rapikan seperti di Windows").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.label("Seluruh folder ini akan DIPINDAHKAN (bukan disalin):");
            ui.label(RichText::new(o.folder.display().to_string()).monospace().small());
            if ui.button("Bukan folder utama game? Pilih folder lain…").clicked()
                && let Some(dir) = rfd::FileDialog::new().set_directory(&o.folder).pick_folder()
            {
                o.folder = dir;
            }
            ui.add_space(6.0);
            ui.label("Ke dalam game ini sebagai C:\\Program Files (x86)\\Steam\\steamapps\\common\\");
            ui.add(egui::TextEdit::singleline(&mut o.dir_name).desired_width(360.0));
            ui.label("Steam App ID (opsional, membantu installer mod menemukan game)");
            ui.add(egui::TextEdit::singleline(&mut o.appid).desired_width(160.0).hint_text("mis. 108600"));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let idle = self.job.is_none() && !self.running.contains_key(&o.id);
                if ui.add_enabled(idle, egui::Button::new("Pindahkan").fill(theme::GREEN)).clicked() {
                    self.job = Some(wizard::organize(game.clone(), o.folder.clone(), o.dir_name.clone(), o.appid.clone(), self.library.games.clone(), self.data.clone(), ui.ctx().clone()));
                    keep = false;
                }
                if ui.button("Biarkan di tempatnya").clicked() {
                    keep = false;
                }
            });
        });
        if keep {
            self.organize = Some(o);
        }
    }

    /// Kartu utama untuk memasang mod dan tool di dalam "Windows" milik game.
    pub fn mod_card(&mut self, ui: &mut Ui, game: &Game) {
        let idle = self.job.is_none() && !self.running.contains_key(&game.id);
        let organized = steamlib::is_organized(game, &self.data);
        egui::Frame::new().fill(theme::CARD).corner_radius(10).inner_margin(14).show(ui, |ui| {
            ui.set_width(ui.available_width().min(760.0));
            ui.label(RichText::new("Mod dan oprek").strong().size(16.0));
            ui.label(RichText::new("Installer dan tool dijalankan di \"Windows\" yang sama dengan gamenya").small().color(theme::MUTED));
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(idle, egui::Button::new("Jalankan installer / tool…").fill(theme::GREEN)).clicked()
                    && let Some(file) = rfd::FileDialog::new().add_filter("Program Windows", &["exe", "msi", "bat"]).pick_file()
                {
                    if !game.mod_tools.contains(&file) {
                        let mut g = game.clone();
                        g.mod_tools.push(file.clone());
                        self.replace_game(g);
                    }
                    self.job = Some(wizard::run_installer(game.clone(), file, self.data.clone(), self.tools.clone(), ui.ctx().clone()));
                }
                if ui.add_enabled(idle, egui::Button::new("Pasang mod dari arsip…")).on_hover_text("ZIP, 7z, atau RAR; butuh 7z").clicked()
                    && let Some(archive) = rfd::FileDialog::new().add_filter("Arsip", &["zip", "7z", "rar"]).pick_file()
                    && let Some(dest) = rfd::FileDialog::new().set_title("Ekstrak ke folder mana?").set_directory(game.executable.parent().unwrap_or(&self.data)).pick_folder()
                {
                    self.job = Some(wizard::extract_mod(archive, dest, ui.ctx().clone()));
                }
            });
            // Tool yang pernah dijalankan, mis. mod manager.
            for tool in &game.mod_tools {
                ui.horizontal(|ui| {
                    let name = tool.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    if ui.add_enabled(idle && tool.is_file(), egui::Button::new(format!("Buka {name}"))).clicked() {
                        self.job = Some(wizard::run_installer(game.clone(), tool.clone(), self.data.clone(), self.tools.clone(), ui.ctx().clone()));
                    }
                    if ui.button("Lupakan").clicked() {
                        let mut g = game.clone();
                        g.mod_tools.retain(|t| t != tool);
                        self.replace_game(g);
                    }
                });
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Buka:");
                for (name, path) in steamlib::mod_folders(game, &self.data) {
                    if ui.button(name).clicked() {
                        self.open_path(&path);
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if game.from_steam {
                    ui.label(RichText::new("Dikelola Steam").color(theme::GREEN));
                } else if !organized {
                    if ui.add_enabled(idle, egui::Button::new("Rapikan ke folder Steam…")).clicked() {
                        self.offer_organize(game.id);
                    }
                } else {
                    ui.label(RichText::new("Sudah di pustaka Steam").color(theme::GREEN));
                    ui.add_enabled_ui(idle && !game.origin.is_empty(), |ui| {
                        if self.sure(ui, format!("restore-{}", game.id), "Kembalikan ke folder asal") {
                            self.job = Some(wizard::restore_folder(game.clone(), self.data.clone(), ui.ctx().clone()));
                        }
                    });
                }
            });
        });
    }

    fn open_url(&mut self, url: &str) {
        match Command::new("xdg-open").arg(url).spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
            }
            Err(_) => self.status = format!("Buka manual: {url}"),
        }
    }

    /// Masukkan game yang terpasang lewat Steam ke perpustakaan.
    pub fn sync_steam(&mut self) {
        if !self.can_save || !self.running.is_empty() {
            return;
        }
        let next = wizard::free_id(&self.data, self.library.next_id());
        if steam_client::sync(&mut self.library.games, steam_client::installed(), &self.settings.steam_ignored, next) {
            self.save();
        }
    }

    pub fn play_steam(&mut self, game: &Game) {
        match steam_client::process(&["-applaunch", &game.steam_appid]).and_then(|mut c| c.spawn().map_err(|e| e.to_string())) {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
                if let Some(g) = self.library.games.iter_mut().find(|g| g.id == game.id) {
                    g.last_played = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                }
                self.save();
                self.steam_launch = Some((game.name.clone(), std::time::Instant::now()));
                self.status = format!("{} dibuka lewat Steam", game.name);
            }
            Err(e) => self.fail(e),
        }
    }

    fn steam_setup(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if steam_client::command().is_some() {
                if ui.add(egui::Button::new("Buka Steam (toko dan unduhan)").fill(theme::GREEN)).clicked() {
                    match steam_client::process(&[]).and_then(|mut c| c.spawn().map_err(|e| e.to_string())) {
                        Ok(mut child) => {
                            std::thread::spawn(move || child.wait());
                        }
                        Err(e) => self.fail(e),
                    }
                }
            } else if steam_client::has_flatpak() {
                if ui.add_enabled(self.job.is_none(), egui::Button::new("Unduh dan pasang Steam").fill(theme::GREEN)).clicked() {
                    self.job = Some(wizard::install_steam(self.data.clone(), ui.ctx().clone()));
                }
            } else if crate::components::can_apt() {
                ui.label("Pemasang Steam butuh Flatpak.");
                if ui.add_enabled(self.job.is_none(), egui::Button::new("Pasang Flatpak")).clicked() {
                    self.job = Some(wizard::system_packages(crate::components::apt_script(&["flatpak"]), self.data.clone(), ui.ctx().clone()));
                }
            } else {
                ui.label("Pasang Flatpak atau Steam lewat pengelola paket distro kamu.");
            }
            if icons::button(ui, Icon::Refresh, "Muat ulang daftar game Steam").clicked() {
                self.sync_steam();
            }
        });
        let count = self.library.games.iter().filter(|g| g.from_steam).count();
        ui.label(format!("{count} game Steam ada di perpustakaan. Game yang selesai diunduh muncul otomatis."));
    }

    pub fn steam_page(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Steam").size(28.0).strong());
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label("Workshop memakai klien Steam resmi dengan akunmu. Untuk mengunduh mod, akun itu umumnya harus memiliki gamenya.");
            self.steam_setup(ui);
            ui.add_space(10.0);
            for game in self.library.games.clone() {
                if game.runner == Runner::Native {
                    continue;
                }
                egui::Frame::new().fill(theme::CARD).corner_radius(8).inner_margin(10).show(ui, |ui| {
                    ui.set_width(ui.available_width().min(760.0));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&game.name).strong());
                        if ui.button("Mod & tool").clicked() {
                            self.selected = Some(game.id);
                            self.go(Page::Tools, ui.ctx());
                        }
                        let appid = game.steam_appid.clone();
                        if appid.is_empty() {
                            ui.label(RichText::new("App ID belum diisi (Edit game > Jalankan)").small().color(theme::MUTED));
                            return;
                        }
                        if ui.button("Buka Workshop").clicked() {
                            self.open_url(&format!("https://steamcommunity.com/app/{appid}/workshop/"));
                        }
                        if let Some(content) = workshop_content(&appid)
                            && ui.button("Hubungkan mod Workshop").on_hover_text("Tautkan mod yang sudah diunduh Steam ke game ini").clicked()
                        {
                            let parent = steamlib::steam_dir(&crate::runner::prefix_path(&game, &self.data)).join("steamapps/workshop/content");
                            let linked = std::fs::create_dir_all(&parent).and_then(|()| std::os::unix::fs::symlink(&content, parent.join(&appid)));
                            match linked {
                                Ok(()) => self.status = "Mod Workshop terhubung".into(),
                                Err(e) => self.fail(format!("Tidak bisa dihubungkan: {e}")),
                            }
                        }
                    });
                });
            }
        });
    }
}
