//! Editor game bertab dan halaman pengaturan.

use crate::{App, icons::{self, Icon}, Page, motion, runner, settings_ui, sound::Fx, store::{Game, Runner}, theme};
use eframe::egui::{self, RichText, Ui, vec2};
use std::{path::{Path, PathBuf}, process::Stdio};

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Tab {
    #[default]
    Info,
    Art,
    Launch,
    Performance,
    Expert,
}

const TABS: [(Tab, &str); 5] = [(Tab::Info, "Info"), (Tab::Art, "Gambar"), (Tab::Launch, "Jalankan"), (Tab::Performance, "Performa"), (Tab::Expert, "Expert")];

fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str) {
    ui.label(RichText::new(label).color(theme::MUTED));
    ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(420.0));
    ui.end_row();
}

fn check(ui: &mut Ui, value: &mut bool, label: &str, help: &str) {
    ui.horizontal(|ui| {
        motion::toggle(ui, value, label);
        ui.label(label);
    });
    ui.label(RichText::new(help).small().color(theme::MUTED));
    ui.end_row();
}

fn grid(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id).num_columns(2).spacing([18.0, 10.0]).show(ui, add);
}

fn image_buttons(ui: &mut Ui, kind: &str, path: &mut PathBuf) {
    ui.horizontal(|ui| {
        if ui.button(format!("Ganti {kind}")).clicked()
            && let Some(file) = rfd::FileDialog::new().add_filter("Gambar", &["png", "jpg", "jpeg", "webp", "bmp"]).pick_file()
        {
            *path = file;
        }
        if !path.as_os_str().is_empty() && ui.button("Hapus").clicked() {
            path.clear();
        }
    });
    // Bisa juga ditempel langsung bila dialog file tidak tersedia.
    let mut text = path.to_string_lossy().into_owned();
    if ui.add(egui::TextEdit::singleline(&mut text).hint_text("atau ketik lokasi gambar").desired_width(230.0)).changed() {
        *path = text.into();
    }
}

impl App {
    pub fn open_path(&mut self, path: &Path) {
        match std::process::Command::new("xdg-open").arg(path).spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
            }
            Err(e) => self.status = format!("Tidak bisa membuka {}: {e}", path.display()),
        }
    }

    fn run_tool(&mut self, game: &Game, tool: &str) {
        let spawned = runner::prefix_tool(game, &self.data, &self.tools, tool).and_then(|mut c| {
            c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())
        });
        match spawned {
            Ok(mut child) => {
                self.status = format!("Membuka {tool}…");
                std::thread::spawn(move || child.wait());
            }
            Err(e) => self.fail(e),
        }
    }

    pub fn edit_page(&mut self, ui: &mut Ui) {
        let Some(mut g) = self.draft.take() else {
            self.go(Page::Library, ui.ctx());
            return;
        };
        ui.label(RichText::new(if g.id == 0 { "Tambah game" } else { "Properti game" }).size(28.0).strong());
        ui.horizontal(|ui| {
            let active = TABS.iter().position(|t| t.0 == self.tab);
            if let Some(i) = theme::tabs(ui, "editor-tabs", &TABS.map(|t| t.1), active, 16.0) {
                self.tab = TABS[i].0;
                self.sounds.play(Fx::Click);
            }
        });
        ui.add_space(14.0);
        let (mut save, mut cancel) = (false, false);
        // Tombol simpan selalu terlihat di bawah, apa pun tabnya.
        egui::Panel::bottom("edit-actions").frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 8))).show_separator_line(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                let ready = !g.name.trim().is_empty() && !g.executable.as_os_str().is_empty();
                ui.add_enabled_ui(ready, |ui| save = theme::big_button(ui, "SIMPAN", theme::GREEN).clicked());
                cancel = ui.button("Batal").clicked();
                ui.add_space(12.0);
                if icons::button(ui, Icon::Refresh, "Reset setelan game ke default (runner, argumen, performa, expert)").clicked() {
                    g.reset_settings();
                    self.status = "Setelan game di-default-kan, klik SIMPAN".into();
                }
            });
        });
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match self.tab {
            Tab::Info => {
                grid(ui, "info", |ui| {
                    field(ui, "Nama", &mut g.name, "Nama game");
                    field(ui, "Developer", &mut g.developer, "");
                    field(ui, "Genre", &mut g.genre, "Aksi, RPG…");
                    field(ui, "Tahun rilis", &mut g.year, "");
                    field(ui, "Koleksi", &mut g.collection, "mis. Balapan");
                });
                ui.label(RichText::new("Deskripsi").color(theme::MUTED));
                ui.add(egui::TextEdit::multiline(&mut g.description).desired_width(540.0).desired_rows(7));
                grid(ui, "flags", |ui| {
                    check(ui, &mut g.favorite, "Favorit", "Muncul paling atas di sidebar");
                    check(ui, &mut g.hidden, "Sembunyikan", "Bisa ditampilkan lagi lewat Pengaturan");
                });
            }
            Tab::Art => {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Sampul (600×900)");
                        let (rect, _) = ui.allocate_exact_size(vec2(180.0, 270.0), egui::Sense::hover());
                        let texture = self.art.get(ui.ctx(), &g.cover);
                        theme::artwork(ui, rect, texture, &g.name, 8);
                        image_buttons(ui, "sampul", &mut g.cover);
                    });
                    ui.add_space(24.0);
                    ui.vertical(|ui| {
                        ui.label("Banner (1280×400)");
                        let width = ui.available_width().min(520.0);
                        let (rect, _) = ui.allocate_exact_size(vec2(width, width * 0.31), egui::Sense::hover());
                        let texture = self.art.get(ui.ctx(), &g.banner);
                        theme::artwork(ui, rect, texture, &g.name, 8);
                        image_buttons(ui, "banner", &mut g.banner);
                    });
                });
            }
            Tab::Launch => grid(ui, "launch", |ui| {
                ui.label(RichText::new("File game").color(theme::MUTED));
                ui.horizontal(|ui| {
                    let mut exe = g.executable.to_string_lossy().into_owned();
                    if ui.add(egui::TextEdit::singleline(&mut exe).desired_width(340.0)).changed() {
                        g.executable = exe.into();
                    }
                    if ui.button("Pilih…").clicked()
                        && let Some(path) = rfd::FileDialog::new().pick_file()
                    {
                        if g.name.is_empty() {
                            g.name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                        }
                        g.executable = path;
                    }
                });
                ui.end_row();
                ui.label(RichText::new("Jalankan dengan").color(theme::MUTED));
                let current = self.runners.iter().find(|r| r.1 == g.runner).map_or("Runner tidak ditemukan", |r| &r.0);
                egui::ComboBox::from_id_salt("runner").width(260.0).selected_text(current).show_ui(ui, |ui| {
                    for (name, r) in &self.runners {
                        ui.selectable_value(&mut g.runner, r.clone(), name);
                    }
                });
                ui.end_row();
                if g.runner != Runner::Native {
                    field(ui, "Prefix", &mut g.prefix, "otomatis per game");
                }
                field(ui, "Argumen", &mut g.args, "-windowed -skipintro");
                field(ui, "Steam App ID", &mut g.steam_appid, "untuk mod dan Workshop, mis. 108600");
            }),
            Tab::Performance => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Preset").color(theme::MUTED));
                    for (i, name) in crate::extras::PRESETS.iter().enumerate() {
                        if ui.button(*name).clicked() {
                            crate::extras::apply_preset(&mut g, i);
                        }
                    }
                });
                let mut auto = !g.manual_tune;
                grid(ui, "perf", |ui| {
                    check(ui, &mut auto, "Optimasi otomatis", "Dipilih sesuai CPU/GPU perangkat ini");
                    check(ui, &mut g.gamemode, "GameMode", "Butuh paket gamemode");
                    check(ui, &mut g.mangohud, "MangoHud", "Butuh paket mangohud");
                });
                g.manual_tune = !auto;
                settings_ui::performance(ui, &mut g.tweaks, self.tools.hardware.threads as u32);
            }
            Tab::Expert => {
                settings_ui::expert(ui, &mut g.tweaks);
                ui.add_space(8.0);
                ui.label(RichText::new("Environment (satu KUNCI=nilai per baris)").color(theme::MUTED));
                ui.add(egui::TextEdit::multiline(&mut g.env).desired_width(680.0).desired_rows(4).code_editor());
                ui.add_space(10.0);
                ui.label(RichText::new("Alat prefix").strong());
                ui.add_enabled_ui(g.id != 0, |ui| {
                    ui.horizontal(|ui| {
                        for tool in ["winecfg", "regedit", "winetricks"] {
                            if ui.button(tool).clicked() {
                                self.run_tool(&g, tool);
                            }
                        }
                        if ui.button("Folder game").clicked()
                            && let Some(dir) = g.executable.parent()
                        {
                            self.open_path(dir);
                        }
                        if ui.button("Folder prefix").clicked() {
                            self.open_path(&runner::prefix_path(&g, &self.data));
                        }
                    });
                });
                ui.collapsing("Pratinjau perintah peluncuran", |ui| {
                    let mut text = runner::preview(&g, &self.data, &self.tools);
                    if ui.button("Salin perintah").clicked() {
                        ui.ctx().copy_text(text.clone());
                    }
                    ui.add(egui::TextEdit::multiline(&mut text).desired_width(f32::INFINITY).code_editor().interactive(false));
                });
            }
        });
        if cancel {
            let back = if g.id == 0 { Page::Library } else { Page::Detail };
            self.go(back, ui.ctx());
        } else if save {
            self.commit(g, ui.ctx());
        } else if self.page == Page::Edit {
            self.draft = Some(g);
        }
    }
}
