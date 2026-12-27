//! Halaman-halaman antarmuka.

use crate::steam_client;
use crate::monitor;
use crate::icons::{self, Icon};
use crate::{App, Page, art, components, editor::Tab, motion, process, sound::Fx, store::Game, theme, wizard};
use eframe::egui::{self, Color32, RichText, Ui, pos2, vec2};
use std::path::PathBuf;

pub const AUTHOR: &str = "https://t.me/rapaldy";
pub const CHANNEL: &str = "https://t.me/lenteraproton";

#[derive(Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Sort {
    #[default]
    Name,
    Recent,
    Playtime,
}

impl Sort {
    pub fn label(self) -> &'static str {
        match self {
            Sort::Name => "Nama",
            Sort::Recent => "Terakhir dimainkan",
            Sort::Playtime => "Paling lama dimainkan",
        }
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn last_played(at: u64) -> String {
    match now_secs().saturating_sub(at) / 86_400 {
        _ if at == 0 => "belum pernah".into(),
        0 => "hari ini".into(),
        1 => "kemarin".into(),
        d => format!("{d} hari lalu"),
    }
}

/// Penyebab umum popup "butuh DirectX 9" yang tidak bisa dibereskan tanpa sudo.
fn graphics_warnings(h: &crate::hardware::Hardware) -> Vec<&'static str> {
    let mut w = Vec::new();
    if !h.vulkan {
        w.push("GPU/driver belum mendukung Vulkan 1.3, jadi dipakai WineD3D (lebih lambat).");
    } else if !h.vulkan32 {
        w.push("Vulkan 32-bit belum ada, game DirectX 9 bisa gagal. Mint/Ubuntu: sudo dpkg --add-architecture i386 && sudo apt update && sudo apt install libvulkan1:i386 mesa-vulkan-drivers:i386");
    }
    w
}

/// Kilau diagonal yang menyapu kartu sekali saat mulai disorot.
fn shine(ui: &Ui, id: egui::Id, rect: egui::Rect, hovered: bool) {
    let t = ui.ctx().animate_bool_with_time(id.with("shine"), hovered, 0.55);
    if !hovered || t >= 1.0 {
        return;
    }
    let x = rect.left() - 90.0 + (rect.width() + 180.0) * t;
    let pts = vec![pos2(x, rect.top()), pos2(x + 45.0, rect.top()), pos2(x - 5.0, rect.bottom()), pos2(x - 50.0, rect.bottom())];
    ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).add(egui::Shape::convex_polygon(pts, Color32::from_white_alpha(28), egui::Stroke::NONE));
}

fn playtime(seconds: u64) -> String {
    format!("{} jam {} menit", seconds / 3600, seconds % 3600 / 60)
}

impl App {
    fn link(&mut self, ui: &mut Ui, text: &str, url: &'static str) {
        if ui.link(text).on_hover_text(url).clicked() {
            match std::process::Command::new("xdg-open").arg(url).spawn() {
                Ok(mut child) => {
                    std::thread::spawn(move || child.wait());
                }
                Err(_) => self.status = format!("Buka manual: {url}"),
            }
        }
    }

    pub fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("LENTERA").size(24.0).strong().color(theme::accent()));
            ui.add_space(14.0);
            for (symbol, backwards, enabled) in [("‹", true, !self.back.is_empty()), ("›", false, !self.forward.is_empty())] {
                if ui.add_enabled(enabled, egui::Button::new(RichText::new(symbol).size(20.0)).frame(false)).clicked() {
                    self.travel(backwards, ui.ctx());
                }
            }
            ui.add_space(14.0);
            let active = match self.page {
                Page::Library | Page::Detail | Page::Edit | Page::Tools | Page::Big => Some(0),
                Page::Steam => Some(2),
                Page::Settings => Some(1),
                Page::About => None,
            };
            if let Some(i) = theme::tabs(ui, "nav", &["PERPUSTAKAAN", "PENGATURAN", "STEAM"], active, 17.0) {
                self.go([Page::Library, Page::Settings, Page::Steam][i], ui.ctx());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icons::button(ui, Icon::Gamepad, "Mode gamepad layar penuh (F11)").clicked() {
                    self.toggle_big(ui.ctx());
                }
                if icons::button(ui, Icon::Community, "Komunitas dan tentang").clicked() {
                    self.go(Page::About, ui.ctx());
                }
            });
        });
    }

    pub fn bottom_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if icons::button(ui, Icon::Plus, "Tambah game: ISO, EXE, atau program Linux (Ctrl+O)").clicked() {
                self.pick_file(ui.ctx());
            }
            if icons::button(ui, Icon::NewEntry, "Isi manual").clicked() {
                self.edit(Game::default(), Tab::Launch, ui.ctx());
            }
            if let Some(game) = self.library.games.iter().find(|g| self.running.contains_key(&g.id)).cloned()
                && icons::button(ui, Icon::Terminal, &format!("Log langsung: {}", game.name)).clicked() {
                    self.show_log(&game);
                }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.link(ui, "Channel game playable", CHANNEL);
                self.link(ui, "@rapaldy", AUTHOR);
                ui.with_layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight), |ui| {
                    let state = match (&self.job, self.running.len()) {
                        (Some(job), _) => job.status.clone(),
                        (None, 0) => "Tidak ada game berjalan".into(),
                        (None, n) => format!("{n} game berjalan"),
                    };
                    ui.add(egui::Label::new(RichText::new(state).color(theme::MUTED)).truncate());
                });
            });
        });
    }

    /// Pemberitahuan yang meluncur dari kanan bawah setiap ada pesan baru.
    pub fn show_toast(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if self.status != self.toast.0 {
            self.toast = (self.status.clone(), now);
        }
        let age = now - self.toast.1;
        let visible = !self.status.is_empty() && age < 4.0;
        let t = motion::spring_from(ctx, egui::Id::unique("toast"), 0.0, if visible { 1.0 } else { 0.0 });
        if visible {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(4.0 - age));
        }
        if t > 0.01 {
            egui::Area::new(egui::Id::unique("toast-area")).order(egui::Order::Foreground).anchor(egui::Align2::RIGHT_BOTTOM, vec2(-18.0 + (1.0 - t) * 380.0, -64.0)).interactable(false).show(ctx, |ui| {
                egui::Frame::new().fill(theme::CARD).corner_radius(10).inner_margin(14).stroke(egui::Stroke::new(1.0, theme::accent())).show(ui, |ui| {
                    ui.set_width(300.0);
                    ui.label(&self.toast.0);
                });
            });
        }
    }

    pub fn setup_screen(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(50.0);
            ui.label(RichText::new("LENTERA").size(44.0).strong().color(theme::accent()));
            ui.label(RichText::new("Persiapan sekali saja").size(20.0));
            ui.add_space(12.0);
            ui.label("Butuh GE-Proton (sudah termasuk Wine) dan umu-launcher untuk menjalankan game Windows.");
            ui.label("Unduhan sekitar 500 MB. Siapkan ruang kosong minimal 5 GB.");
            ui.add_space(8.0);
            ui.label(RichText::new(self.tools.hardware.summary()).color(theme::MUTED));
            for problem in wizard::system_problems(self.tools.hardware.vulkan) {
                ui.colored_label(ui.visuals().warn_fg_color, problem);
            }
            ui.add_space(20.0);
            if self.job.is_some() {
                self.job_panel(ui);
            } else {
                if theme::big_button(ui, "UNDUH", theme::GREEN).clicked() {
                    self.status.clear();
                    self.job = Some(wizard::download(self.data.clone(), false, ui.ctx().clone()));
                }
                if ui.button("Keluar").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ui.colored_label(ui.visuals().error_fg_color, &self.status);
            }
            ui.add_space(24.0);
            self.link(ui, "Dibuat oleh t.me/rapaldy", AUTHOR);
            self.link(ui, "Game playable: t.me/lenteraproton", CHANNEL);
        });
    }

    pub fn busy_screen(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            self.job_panel(ui);
        });
    }

    pub fn pick_screen(&mut self, ui: &mut Ui) {
        let Some((game, found, index)) = &mut self.pick else { return };
        ui.label(RichText::new("Hampir selesai").size(28.0).strong());
        ui.label("Nama game");
        ui.add(egui::TextEdit::singleline(&mut game.name).desired_width(360.0));
        ui.label("Program utama (pilihan pertama biasanya benar)");
        let short = |p: &PathBuf| {
            let parts: Vec<_> = p.iter().rev().take(2).map(|c| c.to_string_lossy().into_owned()).collect();
            parts.into_iter().rev().collect::<Vec<_>>().join("/")
        };
        egui::ComboBox::from_id_salt("exe").width(360.0).selected_text(short(&found[*index])).show_ui(ui, |ui| {
            for (i, p) in found.iter().enumerate() {
                ui.selectable_value(index, i, short(p));
            }
        });
        ui.add_space(12.0);
        let (mut ok, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            ok = theme::big_button(ui, "SIMPAN", theme::GREEN).clicked();
            cancel = ui.button("Batal").clicked();
        });
        if ok {
            if let Some((mut game, found, index)) = self.pick.take() {
                game.executable = found[index].clone();
                self.add_game(game, ui.ctx());
            }
        } else if cancel {
            self.pick = None;
        }
    }

    pub fn edit(&mut self, game: Game, tab: Tab, ctx: &egui::Context) {
        self.draft = Some(game);
        self.tab = tab;
        self.go(Page::Edit, ctx);
    }

    fn open(&mut self, id: u64, ctx: &egui::Context) {
        self.selected = Some(id);
        self.go(Page::Detail, ctx);
    }

    /// Hanya satu game dalam satu waktu, supaya tidak saling menimpa.
    fn another_running(&mut self) -> bool {
        let name = if let Some(id) = self.running.keys().next() {
            self.library.games.iter().find(|g| g.id == *id).map_or("Game lain", |g| &g.name).to_string()
        } else if let Some((name, _)) = self.steam_launch.as_ref().filter(|(_, at)| at.elapsed().as_secs() < 30) {
            // Steam butuh waktu sebelum prosesnya muncul.
            name.clone()
        } else if let Some(appid) = steam_client::running_appid() {
            self.library.games.iter().find(|g| g.steam_appid == appid).map_or("Game dari Steam", |g| &g.name).to_string()
        } else {
            return false;
        };
        self.status = format!("{name} masih berjalan. Tutup dulu sebelum menjalankan game lain.");
        true
    }

    pub fn play(&mut self, game: &Game, ctx: &egui::Context) {
        if self.another_running() {
            return;
        }
        if game.from_steam {
            self.play_steam(game);
            return;
        }
        if self.job.is_some() {
            self.status = "Tunggu proses yang sedang berjalan".into();
        } else {
            let verbs = if self.settings.auto_directx { components::directx_needed(game, &self.data, &self.tools) } else { Vec::new() };
            if verbs.is_empty() {
                self.start_game(game, ctx);
            } else {
                self.job = Some(wizard::install_components(vec![game.clone()], verbs, self.data.clone(), self.tools.clone(), Some(game.id), ctx.clone()));
            }
        }
    }

    pub fn start_game(&mut self, game: &Game, ctx: &egui::Context) {
        if self.another_running() {
            return;
        }
        let wake = ctx.clone();
        match process::launch(game, &self.data, &self.tools, self.tx.clone(), move || wake.request_repaint()) {
            Ok(run) => {
                self.running.insert(game.id, run);
                self.monitors.insert(game.id, monitor::Monitor::start());
                self.status = self.preflight(game).unwrap_or_else(|| format!("Menjalankan {}", game.name));
                self.sounds.play(Fx::Launch);
                if self.settings.minimize_on_launch {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    self.minimized = true;
                }
                if let Some(g) = self.library.games.iter_mut().find(|g| g.id == game.id) {
                    g.last_played = now_secs();
                }
                self.save();
            }
            Err(e) => self.fail(e),
        }
    }

    fn toggle_favorite(&mut self, id: u64) {
        if let Some(g) = self.library.games.iter_mut().find(|g| g.id == id) {
            g.favorite = !g.favorite;
            self.save();
        }
    }

    /// Menu klik kanan, sama di sidebar dan grid.
    fn game_menu(&mut self, response: &egui::Response, game: &Game) {
        response.context_menu(|ui| {
            if ui.button("Mainkan").clicked() {
                self.play(game, ui.ctx());
                ui.close();
            }
            if ui.button(if game.favorite { "Hapus dari favorit" } else { "Tambah ke favorit" }).clicked() {
                self.toggle_favorite(game.id);
                ui.close();
            }
            for (label, tab) in [("Edit info", Tab::Info), ("Ganti sampul / banner", Tab::Art), ("Pengaturan expert", Tab::Expert)] {
                if ui.button(label).clicked() {
                    self.selected = Some(game.id);
                    self.edit(game.clone(), tab, ui.ctx());
                    ui.close();
                }
            }
        });
    }

    fn visible_games(&self) -> Vec<Game> {
        let query = self.search.to_lowercase();
        self.library.games.iter().filter(|g| (self.settings.show_hidden || !g.hidden) && g.name.to_lowercase().contains(&query)).cloned().collect()
    }

    pub fn sidebar(&mut self, ui: &mut Ui) {
        ui.add(egui::TextEdit::singleline(&mut self.search).id(egui::Id::unique("search")).hint_text("Cari game…").desired_width(f32::INFINITY));
        let games = self.visible_games();
        let mut names: Vec<String> = games.iter().map(|g| g.collection.trim().to_string()).filter(|c| !c.is_empty()).collect();
        names.sort();
        names.dedup();
        let mut groups: Vec<(String, Vec<&Game>)> = vec![("FAVORIT".into(), games.iter().filter(|g| g.favorite).collect())];
        groups.extend(names.iter().map(|n| (n.to_uppercase(), games.iter().filter(|g| g.collection.trim() == n).collect())));
        groups.push(("SEMUA GAME".into(), games.iter().collect()));
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (title, group) in groups.iter().filter(|g| !g.1.is_empty()) {
                ui.add_space(8.0);
                let closed = self.collapsed.contains(title);
                let header = format!("{}  {title} ({})", if closed { "+" } else { "−" }, group.len());
                if ui.add(egui::Button::new(RichText::new(header).small().strong().color(theme::MUTED)).frame(false)).clicked() {
                    if closed {
                        self.collapsed.remove(title);
                    } else {
                        self.collapsed.insert(title.clone());
                    }
                }
                let open = motion::spring(ui.ctx(), ui.scope_id().with(title), if closed { 0.0 } else { 1.0 }).clamp(0.0, 1.0);
                if open < 0.02 {
                    continue;
                }
                for game in group {
                    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0 * open), egui::Sense::click());
                    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &game.name));
                    let selected = self.page == Page::Detail && self.selected == Some(game.id);
                    let hover = motion::spring(ui.ctx(), response.id, if response.hovered() || selected { 1.0 } else { 0.0 }).max(0.0);
                    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                    painter.rect_filled(rect, 4.0, theme::accent().gamma_multiply(0.18 * hover));
                    let icon = egui::Rect::from_min_size(rect.min + vec2(4.0 + 4.0 * hover, 3.0), vec2(16.0, 22.0 * open));
                    let texture = self.art.get(ui.ctx(), &game.cover);
                    theme::artwork(ui, icon, texture, &game.name, 2);
                    let color = if self.running.contains_key(&game.id) { theme::GREEN } else { theme::MUTED.lerp_to_gamma(Color32::WHITE, hover) };
                    let mut job = egui::text::LayoutJob::simple_singleline(game.name.clone(), egui::FontId::proportional(14.0), color.gamma_multiply(open));
                    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 40.0);
                    let galley = painter.layout_job(job);
                    painter.galley(pos2(icon.right() + 8.0, rect.center().y - galley.size().y / 2.0), galley, color);
                    self.game_menu(&response, game);
                    if response.clicked() {
                        self.open(game.id, ui.ctx());
                    }
                }
            }
        });
    }

    /// Kartu lebar "baru dimainkan".
    fn recent_card(&mut self, ui: &mut Ui, game: &Game, index: usize) {
        let (slot, response) = ui.allocate_exact_size(vec2(270.0, 130.0), egui::Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &game.name));
        let appear = theme::ease_in(ui.ctx(), self.changed + index as f64 * 0.07, 0.4);
        let hovered = response.hovered() || response.has_focus();
        let scale = motion::press_scale(ui.ctx(), &response, 0.05);
        let hover = ((scale - 1.0) * 20.0).clamp(0.0, 1.0);
        let base = slot.translate(vec2((1.0 - appear) * 40.0, -4.0 * hover));
        let rect = egui::Rect::from_center_size(base.center(), base.size() * scale);
        let image = if game.banner.as_os_str().is_empty() { &game.cover } else { &game.banner };
        let texture = self.art.get(ui.ctx(), image);
        ui.scope(|ui| {
            ui.multiply_opacity(appear);
            ui.painter().rect_filled(rect.expand(3.0 * hover), 9.0, theme::accent().gamma_multiply(0.7 * hover));
            theme::artwork(ui, rect, texture, &game.name, 8);
            let shade = egui::Rect::from_min_max(pos2(rect.left(), rect.bottom() - 62.0), rect.max);
            theme::gradient(ui, shade, Color32::TRANSPARENT, Color32::from_black_alpha(230));
            let text = ui.painter().with_clip_rect(rect.shrink(6.0).intersect(ui.clip_rect()));
            text.text(rect.left_bottom() + vec2(10.0, -24.0), egui::Align2::LEFT_BOTTOM, &game.name, egui::FontId::proportional(17.0), Color32::WHITE);
            text.text(rect.left_bottom() + vec2(10.0, -8.0), egui::Align2::LEFT_BOTTOM, last_played(game.last_played), egui::FontId::proportional(12.0), theme::MUTED);
            shine(ui, response.id, rect, hovered);
        });
        self.hover_sound(&response);
        self.game_menu(&response, game);
        if response.clicked() {
            self.open(game.id, ui.ctx());
        }
    }

    fn hover_sound(&mut self, response: &egui::Response) {
        if response.hovered() && self.hovered != Some(response.id) {
            self.hovered = Some(response.id);
            self.sounds.play(Fx::Hover);
        }
    }

    pub fn library_page(&mut self, ui: &mut Ui) {
        if self.library.games.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(160.0);
                ui.label(RichText::new("Belum ada game").size(24.0));
                ui.label(RichText::new("Tarik file ISO atau EXE ke jendela ini, atau klik “+ Tambah game”.").color(theme::MUTED));
            });
            return;
        }
        let mut games = self.visible_games();
        match self.sort {
            Sort::Name => {}
            Sort::Recent => games.sort_by_key(|g| std::cmp::Reverse(g.last_played)),
            Sort::Playtime => games.sort_by_key(|g| std::cmp::Reverse(g.play_seconds)),
        }
        let mut recent: Vec<Game> = games.iter().filter(|g| g.last_played > 0).cloned().collect();
        recent.sort_by_key(|g| std::cmp::Reverse(g.last_played));
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(18.0, 14.0);
            if self.settings.recent_shelf && !recent.is_empty() {
                ui.label(RichText::new("Baru dimainkan").size(20.0).strong());
                let fit = (((ui.available_width() + 18.0) / 288.0) as usize).max(1);
                ui.horizontal_top(|ui| {
                    for (i, game) in recent.iter().take(fit).enumerate() {
                        self.recent_card(ui, game, i);
                    }
                });
                ui.add_space(8.0);
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("Semua game").size(20.0).strong());
                ui.label(RichText::new(games.len().to_string()).color(theme::MUTED));
                if !self.settings.sidebar {
                    ui.add(egui::TextEdit::singleline(&mut self.search).id(egui::Id::unique("search")).hint_text("Cari game…").desired_width(220.0));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("sort").width(180.0).selected_text(self.sort.label()).show_ui(ui, |ui| {
                        for sort in [Sort::Name, Sort::Recent, Sort::Playtime] {
                            ui.selectable_value(&mut self.sort, sort, sort.label());
                        }
                    });
                });
            });
            ui.add_space(6.0);
            let columns = (((ui.available_width() + 18.0) / (self.settings.card_width + 18.0)) as usize).max(1);
            for (row, chunk) in games.chunks(columns).enumerate() {
                ui.horizontal_top(|ui| {
                    for (i, game) in chunk.iter().enumerate() {
                        if self.card(ui, game, row * columns + i) {
                            self.open(game.id, ui.ctx());
                        }
                    }
                });
            }
        });
    }

    /// Kartu sampul: muncul berurutan, terangkat dan bercahaya saat disorot.
    fn card(&mut self, ui: &mut Ui, game: &Game, index: usize) -> bool {
        let card = vec2(self.settings.card_width, self.settings.card_width * 1.5);
        let (slot, response) = ui.allocate_exact_size(card + vec2(0.0, 26.0), egui::Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &game.name));
        let delay = index.min(12) as f64 * 0.04;
        let appear = theme::ease_in(ui.ctx(), self.changed + delay, 0.35);
        let scale = motion::press_scale(ui.ctx(), &response, 0.07);
        let hover = ((scale - 1.0) / 0.07).clamp(0.0, 1.0);
        let base = egui::Rect::from_min_size(slot.min, card).translate(vec2(0.0, (1.0 - appear) * 30.0 - 6.0 * hover));
        let rect = egui::Rect::from_center_size(base.center(), base.size() * scale);
        let texture = self.art.get(ui.ctx(), &game.cover);
        ui.scope(|ui| {
            ui.multiply_opacity(appear);
            for (grow, alpha) in [(10.0, 0.08), (5.0, 0.18), (2.0, 0.8)] {
                ui.painter().rect_filled(rect.expand(grow * hover), 10.0, theme::accent().gamma_multiply(alpha * hover));
            }
            theme::artwork(ui, rect, texture, &game.name, 8);
            if self.running.contains_key(&game.id) {
                let badge = egui::Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(70.0, 22.0));
                ui.painter().rect_filled(badge, 4.0, theme::GREEN);
                ui.painter().text(badge.center(), egui::Align2::CENTER_CENTER, "BERJALAN", egui::FontId::proportional(12.0), Color32::WHITE);
            }
            // Digambar lewat painter supaya tidak menggeser tata letak grid.
            let color = theme::MUTED.lerp_to_gamma(Color32::WHITE, hover).gamma_multiply(appear);
            let mut job = egui::text::LayoutJob::simple_singleline(game.name.clone(), egui::FontId::proportional(14.0), color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(card.x);
            let galley = ui.painter().layout_job(job);
            let x = slot.left() + (card.x - galley.size().x) / 2.0;
            ui.painter().galley(pos2(x, slot.top() + card.y + 6.0), galley, color);
        });
        shine(ui, response.id, rect, response.hovered());
        self.hover_sound(&response);
        self.game_menu(&response, game);
        response.clicked()
    }

    pub fn detail_page(&mut self, ui: &mut Ui) {
        let Some(game) = self.library.games.iter().find(|g| Some(g.id) == self.selected).cloned() else {
            self.go(Page::Library, ui.ctx());
            return;
        };
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            // Banner dengan parallax saat digulir dan zoom masuk.
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 300.0), egui::Sense::hover());
            let parallax = (ui.clip_rect().top() - rect.top()).clamp(0.0, rect.height()) * 0.4;
            let zoom = 1.0 - theme::ease_in(ui.ctx(), self.changed, 0.8);
            let banner = if game.banner.as_os_str().is_empty() { &game.cover } else { &game.banner };
            let texture = self.art.get(ui.ctx(), banner);
            ui.scope(|ui| {
                ui.shrink_clip_rect(rect);
                theme::artwork(ui, rect.expand(30.0 * zoom).translate(vec2(0.0, parallax)), texture, &game.name, 10);
                let shade = egui::Rect::from_min_max(pos2(rect.left(), rect.bottom() - 140.0), rect.max);
                theme::gradient(ui, shade, Color32::TRANSPARENT, Color32::from_black_alpha(235));
                let slide = 40.0 * (1.0 - theme::ease_in(ui.ctx(), self.changed + 0.1, 0.5));
                ui.painter().text(rect.left_bottom() + vec2(22.0 - slide, -20.0), egui::Align2::LEFT_BOTTOM, &game.name, egui::FontId::proportional(40.0), Color32::WHITE);
            });
            self.action_row(ui, &game);
            if components::is_windows_game(&game, &self.tools) {
                for warning in graphics_warnings(&self.tools.hardware) {
                    ui.colored_label(ui.visuals().warn_fg_color, warning);
                }
            }
            ui.add_space(14.0);
            ui.horizontal_top(|ui| {
                let left = (ui.available_width() - 270.0).max(260.0);
                ui.vertical(|ui| {
                    ui.set_width(left);
                    ui.label(RichText::new("Tentang game ini").size(19.0).strong().color(theme::accent()));
                    if game.description.trim().is_empty() {
                        if ui.link("Tambahkan deskripsi").clicked() {
                            self.edit(game.clone(), Tab::Info, ui.ctx());
                        }
                    } else {
                        ui.label(&game.description);
                    }
                });
                ui.add_space(12.0);
                egui::Frame::new().fill(theme::CARD).corner_radius(8).inner_margin(14).show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(210.0);
                        for (label, value) in [("DEVELOPER", &game.developer), ("GENRE", &game.genre), ("TAHUN", &game.year)] {
                            ui.label(RichText::new(label).small().color(theme::MUTED));
                            ui.label(if value.is_empty() { "—" } else { value });
                        }
                        ui.label(RichText::new("OPTIMASI").small().color(theme::MUTED));
                        ui.label(if game.manual_tune { "Manual" } else { "Otomatis" });
                    });
                });
            });
            ui.add_space(8.0);
            ui.label(RichText::new(game.executable.display().to_string()).color(theme::MUTED).small());
        });
    }

    fn action_row(&mut self, ui: &mut Ui, game: &Game) {
        let running = self.running.contains_key(&game.id);
        let live = self.running.get(&game.id).map_or(0, |r| r.started.elapsed().as_secs());
        egui::Frame::new().fill(theme::CARD).corner_radius(8).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if let Some(run) = self.running.get(&game.id) {
                    if theme::big_button(ui, "HENTIKAN", theme::RED).clicked() {
                        run.stop();
                    }
                } else if theme::big_button(ui, "MAINKAN", theme::GREEN).clicked() {
                    self.play(game, ui.ctx());
                }
                for (label, value) in [("TERAKHIR DIMAINKAN", last_played(game.last_played)), ("WAKTU BERMAIN", playtime(game.play_seconds + live))] {
                    ui.add_space(14.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(label).small().color(theme::MUTED));
                        ui.label(value);
                    });
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if icons::button(ui, Icon::Folder, "Buka folder game").clicked() {
                match Some(game.executable.as_path()).filter(|d| d.is_dir()).or_else(|| game.executable.parent().filter(|d| d.is_dir())) {
                    Some(dir) => self.open_path(dir),
                    None => self.fail(format!("Folder game tidak ditemukan: {}", game.executable.display())),
                }
            }
            if !game.from_steam && icons::button(ui, Icon::Terminal, "Lihat log").clicked() {
                self.show_log(game);
            }
            if components::is_windows_game(game, &self.tools) && icons::button(ui, Icon::Package, "Library game").clicked() {
                self.library_game = Some(game.id);
                self.category = crate::settings_ui::LIBRARY;
                self.go(Page::Settings, ui.ctx());
            }
            if ui.add(egui::Button::new("MOD & TOOL").min_size(vec2(0.0, 36.0))).clicked() {
                self.go(Page::Tools, ui.ctx());
            }
            ui.separator();
            if icons::button(ui, Icon::Edit, "Edit game").clicked() {
                self.edit(game.clone(), Tab::Info, ui.ctx());
            }
            if icons::button(ui, Icon::Image, "Sampul & banner").clicked() {
                self.edit(game.clone(), Tab::Art, ui.ctx());
            }
            if !game.from_steam && icons::button(ui, Icon::Sliders, "Expert").clicked() {
                self.edit(game.clone(), Tab::Expert, ui.ctx());
            }
            if icons::button(ui, Icon::Heart(game.favorite), if game.favorite { "Hapus favorit" } else { "Jadikan favorit" }).clicked() {
                self.toggle_favorite(game.id);
            }
            ui.separator();
            let delete = ui.add_enabled_ui(!running, |ui| {
                if self.confirm_delete {
                    ui.add(egui::Button::new("Yakin hapus?").fill(theme::RED))
                } else {
                    icons::button(ui, Icon::Trash, "Hapus dari Lentera")
                }
            }).inner;
            if delete.clicked() {
                if self.confirm_delete {
                    // Hanya menghapus entri dan salinan gambar; file game tidak disentuh.
                    self.library.games.retain(|g| g.id != game.id);
                    if game.from_steam {
                        self.settings.steam_ignored.push(game.steam_appid.clone());
                        self.pending_settings = false;
                        let _ = self.settings.save(&self.data);
                    }
                    art::discard(&self.data, &game.cover);
                    art::discard(&self.data, &game.banner);
                    self.save();
                    self.go(Page::Library, ui.ctx());
                } else {
                    self.confirm_delete = true;
                }
            }
        });
    }

    pub fn about_page(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            ui.label(RichText::new("LENTERA").size(52.0).strong().color(theme::accent()));
            ui.label(RichText::new(format!("Launcher game ringan untuk Linux · versi {}", env!("CARGO_PKG_VERSION"))).color(theme::MUTED));
            ui.add_space(30.0);
            for (title, label, url) in [("PEMBUAT", "t.me/rapaldy", AUTHOR), ("GAME PLAYABLE", "t.me/lenteraproton", CHANNEL)] {
                egui::Frame::new().fill(theme::CARD).corner_radius(10).inner_margin(16).show(ui, |ui| {
                    ui.set_width(340.0);
                    ui.label(RichText::new(title).small().color(theme::MUTED));
                    self.link(ui, label, url);
                });
                ui.add_space(8.0);
            }
        });
    }
}

