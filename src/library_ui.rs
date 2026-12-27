//! Pengaturan > Library: apa yang kurang, dengan tombol unduh.

use crate::{App, icons::{self, Icon}, components::{self, COMPONENTS}, runner, store::Game, theme, wizard};
use eframe::egui::{self, RichText, Ui};

/// Tombol diletakkan tepat di sebelah teks status.
fn line(ui: &mut Ui, name: &str, ok: bool, state: &str, button: impl FnOnce(&mut Ui)) {
    egui::Frame::new().fill(theme::CARD).corner_radius(6).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width().min(680.0));
        let row = egui::vec2(ui.available_width(), 36.0);
        ui.allocate_ui_with_layout(row, egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_height(36.0);
            ui.label(name);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                button(ui);
                ui.label(RichText::new(state).color(if ok { theme::GREEN } else { theme::MUTED }));
            });
        });
    });
}

impl App {
    pub fn library_settings(&mut self, ui: &mut Ui) {
        let idle = self.job.is_none() && self.running.is_empty();
        ui.label(RichText::new("LIBRARY SISTEM").small().strong().color(theme::accent()));
        let libs = components::system_libs(&self.tools.hardware);
        let can_apt = components::can_apt();
        let mut install: Vec<&'static str> = Vec::new();
        let mut remove: Option<&'static str> = None;
        for lib in &libs {
            line(ui, lib.name, lib.ok, if lib.ok { "Terpasang" } else { "Belum ada" }, |ui| {
                if lib.ok {
                    if can_apt && components::OPTIONAL.contains(&lib.packages) {
                        if self.confirm(ui, lib.packages, idle) {
                            remove = Some(lib.packages);
                        }
                    } else {
                        ui.add_enabled_ui(false, |ui| icons::button(ui, Icon::Trash, "Dipakai sistem, tidak dilepas dari sini"));
                    }
                    return;
                }
                if can_apt && ui.add_enabled_ui(idle, |ui| icons::button(ui, Icon::Download, &format!("Unduh: apt install {}", lib.packages))).inner.clicked() {
                    install.extend(lib.packages.split(' '));
                }
                if !can_apt && icons::button(ui, Icon::Copy, &format!("Salin nama paket: {}", lib.packages)).clicked() {
                    ui.ctx().copy_text(lib.packages.into());
                }
            });
        }
        ui.label(RichText::new("Unduh memakai apt dan meminta kata sandimu. GPU NVIDIA: pasang driver lewat Driver Manager.").small().color(theme::MUTED));
        ui.horizontal(|ui| {
            if icons::button(ui, Icon::Refresh, "Cek ulang").clicked() {
                self.tools.hardware = crate::hardware::detect();
            }
        });
        if !install.is_empty() {
            self.job = Some(wizard::system_packages(components::apt_script(&install), self.data.clone(), ui.ctx().clone()));
        } else if let Some(package) = remove {
            self.job = Some(wizard::system_packages(components::apt_remove_script(package), self.data.clone(), ui.ctx().clone()));
        }

        ui.add_space(16.0);
        ui.label(RichText::new("KOMPONEN WINDOWS (PERMANEN DI PREFIX GAME)").small().strong().color(theme::accent()));
        let games: Vec<Game> = self.library.games.iter().filter(|g| components::is_windows_game(g, &self.tools)).cloned().collect();
        if games.is_empty() {
            ui.label("Belum ada game Windows.");
            return;
        }
        let current = games.iter().find(|g| Some(g.id) == self.library_game).unwrap_or(&games[0]).clone();
        egui::ComboBox::from_id_salt("library-game").width(320.0).selected_text(&current.name).show_ui(ui, |ui| {
            for g in &games {
                if ui.selectable_label(g.id == current.id, &g.name).clicked() {
                    self.library_game = Some(g.id);
                }
            }
        });
        let prefix = runner::prefix_path(&current, &self.data);
        let mut wanted: Option<(Vec<&'static str>, bool)> = None;
        ui.horizontal(|ui| {
            if ui.add_enabled(idle, egui::Button::new("Unduh paket umum")).on_hover_text("DirectX 9–11 dan Visual C++").clicked() {
                wanted = Some((vec!["d3dx9", "d3dcompiler_43", "d3dcompiler_47", "d3dx11_43", "vcrun2008", "vcrun2010", "vcrun2013", "vcrun2022"], false));
            }
            if ui.add_enabled(idle && games.len() > 1, egui::Button::new("Paket umum ke semua game")).clicked() {
                wanted = Some((vec!["d3dx9", "d3dcompiler_43", "d3dcompiler_47", "d3dx11_43", "vcrun2008", "vcrun2010", "vcrun2013", "vcrun2022"], true));
            }
        });
        let mut unwanted: Option<&'static str> = None;
        for c in &COMPONENTS {
            let ok = components::installed(&prefix, c.verb);
            line(ui, c.name, ok, if ok { "Terpasang" } else { "Belum dipasang" }, |ui| {
                if ok {
                    if !components::removable(c.verb) {
                        ui.add_enabled_ui(false, |ui| icons::button(ui, Icon::Trash, "Tidak bisa dilepas dengan aman"));
                    } else if self.confirm(ui, c.verb, idle) {
                        unwanted = Some(c.verb);
                    }
                } else if ui.add_enabled_ui(idle, |ui| icons::button(ui, Icon::Download, "Unduh")).inner.clicked() {
                    wanted = Some((vec![c.verb], false));
                }
            });
        }
        if let Some(verb) = unwanted {
            match components::uninstall(&current, &self.data, &self.tools, verb) {
                Ok(()) => self.status = format!("{verb} di-uninstall dari {}", current.name),
                Err(e) => self.fail(e),
            }
        }
        if let Some((verbs, all)) = wanted {
            let targets = if all { games } else { vec![current] };
            self.job = Some(wizard::install_components(targets, verbs, self.data.clone(), self.tools.clone(), None, ui.ctx().clone()));
        }
    }

    /// Tombol uninstall dua langkah.
    fn confirm(&mut self, ui: &mut Ui, key: &str, enabled: bool) -> bool {
        let asking = self.confirm_remove.as_deref() == Some(key);
        let response = ui.add_enabled_ui(enabled, |ui| {
            if asking {
                ui.add(egui::Button::new("Yakin uninstall?").fill(theme::RED))
            } else {
                icons::button(ui, Icon::Trash, "Uninstall")
            }
        });
        if !response.inner.clicked() {
            return false;
        }
        self.confirm_remove = (!asking).then(|| key.to_string());
        asking
    }
}
