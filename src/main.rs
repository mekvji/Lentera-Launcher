mod art;
mod components;
mod editor;
mod hardware;
mod icons;
mod iso;
mod livelog;
mod library_ui;
mod motion;
mod process;
mod runner;
mod settings;
mod settings_ui;
mod setup;
mod sound;
mod splash;
mod wizard;
mod extras;
mod gamepad;
mod gametools_ui;
mod monitor;
mod profile;
mod limits;
mod saves;
mod steam_client;
mod steam_ui;
mod steamlib;
mod storage;
mod store;
mod theme;
mod views;

use eframe::egui;
use std::{collections::HashMap, path::PathBuf, sync::mpsc, time::Duration};
use store::{Game, Library, Runner};
use settings::Settings;
use sound::{Fx, Sounds};
use wizard::{Job, Msg};

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Library,
    Detail,
    Edit,
    Settings,
    About,
    Tools,
    Big,
    Steam,
}

/// Splash yang sedang tampil; `start` diisi pada frame pertama.
#[derive(Default)]
struct Splash {
    start: Option<f64>,
    audio: Option<std::process::Child>,
}

struct App {
    settings: Settings,
    pending_settings: bool,
    sounds: Sounds,
    splash: Option<Splash>,
    tab: editor::Tab,
    sort: views::Sort,
    hovered: Option<egui::Id>,
    back: Vec<(Page, Option<u64>)>,
    forward: Vec<(Page, Option<u64>)>,
    collapsed: std::collections::HashSet<String>,
    category: usize,
    settings_search: String,
    log_game: Option<u64>,
    library_game: Option<u64>,
    /// Pesan terakhir yang sudah muncul sebagai toast, dan waktunya.
    toast: (String, f64),
    minimized: bool,
    page: Page,
    /// Waktu halaman terakhir berganti, dasar animasi transisi.
    changed: f64,
    art: art::Cache,
    data: PathBuf,
    library: Library,
    /// False bila file lama gagal dibaca, supaya tidak tertimpa.
    can_save: bool,
    runners: Vec<(String, Runner)>,
    selected: Option<u64>,
    draft: Option<Game>,
    search: String,
    status: String,
    /// Panel log langsung: judul dan file yang diikuti.
    log: Option<(String, PathBuf)>,
    /// Komponen yang menunggu konfirmasi uninstall.
    confirm_remove: Option<String>,
    confirm_delete: bool,
    running: HashMap<u64, process::Running>,
    tools: runner::Tools,
    job: Option<Job>,
    /// Hasil pemasangan ISO yang menunggu konfirmasi: game, kandidat, pilihan.
    pick: Option<(Game, Vec<PathBuf>, usize)>,
    monitors: HashMap<u64, monitor::Monitor>,
    reports: HashMap<u64, monitor::Report>,
    trouble: Option<gametools_ui::Trouble>,
    /// Pemindahan yang menunggu konfirmasi, dan folder lama yang belum dihapus.
    moving: Option<(u64, storage::Source, PathBuf)>,
    old_folder: Option<(u64, PathBuf)>,
    sizes: Vec<(String, u64)>,
    pad: Option<mpsc::Receiver<gamepad::Pad>>,
    big_index: usize,
    /// Game yang diminta lewat `--launch`.
    autostart: Option<u64>,
    organize: Option<steam_ui::Organize>,
    /// Nilai RAM, CPU, dan ukuran gambar yang belum diterapkan.
    limit_draft: Option<(u32, u32, u32)>,
    synced_at: std::time::Instant,
    /// Game Steam yang baru saja diminta jalan.
    steam_launch: Option<(String, std::time::Instant)>,
    note_tx: mpsc::Sender<String>,
    note_rx: mpsc::Receiver<String>,
    tx: mpsc::Sender<process::Exit>,
    rx: mpsc::Receiver<process::Exit>,
}

impl App {
    fn new() -> Self {
        let data = store::data_dir();
        let (library, can_save, status) = match Library::load(&data.join("library.json")) {
            Ok(l) => (l, true, String::new()),
            Err(e) => (Library::default(), false, format!("library.json tidak bisa dibaca ({e}). Perubahan tidak disimpan.")),
        };
        let (tx, rx) = mpsc::channel();
                let settings = Settings::load(&data);
        let tools = wizard::tools(&data);
        let (note_tx, note_rx) = mpsc::channel();
        App {
            monitors: Default::default(),
            reports: Default::default(),
            trouble: None,
            moving: None,
            old_folder: None,
            sizes: Vec::new(),
            pad: None,
            big_index: 0,
            autostart: None,
            organize: None,
            limit_draft: None,
            synced_at: std::time::Instant::now(),
            steam_launch: None,
            note_tx,
            note_rx,
            sounds: Sounds::new(&data, settings.sounds, settings.volume),
            splash: settings.splash.then(Splash::default),
            sort: settings.default_sort,
            settings,
            pending_settings: false,
            tab: Default::default(),
            hovered: None,
            back: Vec::new(),
            forward: Vec::new(),
            collapsed: Default::default(),
            category: 0,
            settings_search: String::new(),
            log_game: None,
            library_game: None,
            toast: (String::new(), -10.0),
            minimized: false,
            tools,
            data, library, can_save, status, tx, rx,
            selected: None,
            page: Page::Library,
            changed: 0.0,
            art: art::Cache::default(),
            job: None,
            pick: None,
            runners: runner::detect(),
            draft: None,
            search: String::new(),
            log: None,
            confirm_remove: None,
            confirm_delete: false,
            running: HashMap::new(),
        }
    }

    fn save(&mut self) {
        if self.can_save
            && let Err(e) = self.library.save(&self.data.join("library.json")) {
                self.status = format!("Gagal menyimpan: {e}");
            }
    }

    fn go(&mut self, page: Page, ctx: &egui::Context) {
        if page != self.page {
            if self.page != Page::Edit {
                self.back.push((self.page, self.selected));
                self.forward.clear();
            }
            self.back.truncate(50);
        }
        self.show(page, ctx);
    }

    /// Maju atau mundur di riwayat, seperti tombol panah klien game.
    fn travel(&mut self, backwards: bool, ctx: &egui::Context) {
        let (from, to) = if backwards { (&mut self.back, &mut self.forward) } else { (&mut self.forward, &mut self.back) };
        while let Some((page, selected)) = from.pop() {
            let gone = page == Page::Detail && !self.library.games.iter().any(|g| Some(g.id) == selected);
            if gone || (page, selected) == (self.page, self.selected) {
                continue;
            }
            if self.page != Page::Edit {
                to.push((self.page, self.selected));
            }
            self.selected = selected;
            self.show(page, ctx);
            break;
        }
    }

    fn show(&mut self, page: Page, ctx: &egui::Context) {
        if page != Page::Edit {
            self.draft = None;
        }
        self.page = page;
        self.changed = if self.settings.animations { ctx.input(|i| i.time) } else { -10.0 };
        motion::reset(ctx, egui::Id::unique("page"));
        self.sounds.play(Fx::Click);
        self.confirm_remove = None;
        self.confirm_delete = false;
        ctx.request_repaint();
    }

    fn reload(&mut self) -> Result<(), String> {
        self.library = Library::load(&self.data.join("library.json")).map_err(|e| e.to_string())?;
        self.settings = Settings::load(&self.data);
        self.can_save = true;
        self.art = Default::default();
        self.selected = None;
        self.back.clear();
        self.forward.clear();
        Ok(())
    }

    fn pick_file(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new().pick_file() {
            self.add_file(path, ctx);
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if hit(Modifiers::ALT, Key::ArrowLeft) || (self.page == Page::Detail && hit(Modifiers::NONE, Key::Escape)) {
            self.travel(true, ctx);
        }
        if hit(Modifiers::ALT, Key::ArrowRight) {
            self.travel(false, ctx);
        }
        if hit(Modifiers::NONE, Key::F11) {
            self.toggle_big(ctx);
        }
        if hit(Modifiers::COMMAND, Key::O) {
            self.pick_file(ctx);
        }
        if hit(Modifiers::COMMAND, Key::Comma) {
            self.go(Page::Settings, ctx);
        }
        if hit(Modifiers::COMMAND, Key::F) {
            self.go(Page::Library, ctx);
            ctx.memory_mut(|m| m.request_focus(egui::Id::unique("search")));
        }
    }

    /// Setelah game keluar: pasang yang kurang lalu mulai ulang.
    fn repair(&mut self, id: u64, seconds: u64, ctx: &egui::Context) {
        if !self.settings.auto_repair || self.trouble.is_some() || self.job.is_some() || self.running.contains_key(&id) {
            return;
        }
        let Some(game) = self.library.games.iter().find(|g| g.id == id).cloned() else { return };
        match components::diagnose(&game, &self.data, &self.tools, seconds) {
            Some(components::Repair::Install(verbs)) => {
                self.status = format!("{} butuh library tambahan, dipasang lalu dimulai ulang", game.name);
                self.job = Some(wizard::install_components(vec![game], verbs, self.data.clone(), self.tools.clone(), Some(id), ctx.clone()));
            }
            Some(components::Repair::UseWineD3d) => {
                if let Some(g) = self.library.games.iter_mut().find(|g| g.id == id) {
                    g.tweaks.wined3d = true;
                    let game = g.clone();
                    self.save();
                    self.status = "GPU tidak cocok dengan DXVK, dimulai ulang dengan WineD3D".into();
                    self.start_game(&game, ctx);
                }
            }
            None => {}
        }
    }

    fn fail(&mut self, error: String) {
        self.status = error;
        self.sounds.play(Fx::Error);
    }

    fn apply_settings(&mut self, ctx: &egui::Context) {
        self.pending_settings = false;
        let s = &self.settings;
        self.sounds.configure(s.sounds, s.volume);
        self.sounds.categories = [s.intro_sound, s.ui_sounds, s.event_sounds];
        self.configure_tools();
        theme::apply(ctx);
        theme::set_accent(self.settings.accent);
        let s = &self.settings;
        motion::set_feel(ctx, motion::Feel { speed: if s.animations { s.anim_speed } else { 0.0 }, bounce: s.anim_bounce });
        ctx.set_zoom_factor(s.ui_scale);
        let time = if s.animations { 0.18 / s.anim_speed } else { 0.0 };
        ctx.all_styles_mut(|st| st.animation_time = time);
        if let Err(e) = self.settings.save(&self.data) {
            self.status = format!("Gagal menyimpan pengaturan: {e}");
        }
    }

    fn configure_tools(&mut self) {
        let s = &self.settings;
        self.tools.global_env = s.global_env.clone();
        self.tools.defaults = s.defaults.clone();
        self.tools.gamemode_all = s.gamemode_all;
        self.tools.mangohud_all = s.mangohud_all;
        self.tools.default_runner = Some(s.default_runner.clone());
    }

    fn start_splash(&mut self) {
        self.splash = Some(Splash::default());
    }

    /// Mengembalikan true selama splash masih menutupi layar.
    fn show_splash(&mut self, ui: &mut egui::Ui) -> bool {
        let now = ui.input(|i| i.time);
        let skip = ui.input(|i| i.pointer.any_pressed() || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. })));
        let Some(state) = &mut self.splash else { return false };
        let start = *state.start.get_or_insert_with(|| {
            state.audio = self.sounds.play_stoppable(Fx::Intro);
            now
        });
        let t = (now - start) as f32;
        // Abaikan klik pada saat pertama, yaitu klik yang memicu "Putar splash".
        if t >= splash::DURATION || (skip && t > 0.25) {
            if let Some(mut audio) = self.splash.take().and_then(|s| s.audio) {
                if skip {
                    let _ = audio.kill();
                }
                std::thread::spawn(move || audio.wait());
            }
            self.changed = now;
            return false;
        }
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| splash::draw(ui, t));
        ui.ctx().request_repaint();
        true
    }

    fn add_game(&mut self, mut game: Game, ctx: &egui::Context) {
        if game.id == 0 {
            game.id = wizard::free_id(&self.data, self.library.next_id());
        }
        self.selected = Some(game.id);
        self.library.games.push(game);
        self.library.games.sort_by_key(|g| g.name.to_lowercase());
        self.save();
        self.go(Page::Detail, ctx);
    }

    /// Simpan hasil form. Gambar disalin dulu; bila gagal, form tetap terbuka.
    fn commit(&mut self, mut game: Game, ctx: &egui::Context) {
        let new = game.id == 0;
        let id = if new { wizard::free_id(&self.data, self.library.next_id()) } else { game.id };
        let images = art::import(&self.data, &game.cover, id, "sampul")
            .and_then(|cover| Ok((cover, art::import(&self.data, &game.banner, id, "banner")?)));
        match images {
            Ok((cover, banner)) => (game.cover, game.banner) = (cover, banner),
            Err(e) => {
                self.fail(e);
                self.draft = Some(game);
                return;
            }
        }
        if new && game.executable.extension().is_some_and(|e| e.eq_ignore_ascii_case("iso")) {
            // Tampilan yang sudah diisi ikut dibawa ke game hasil pemasangan.
            self.go(Page::Library, ctx);
            game.id = id;
            self.job = Some(wizard::install_iso(game, self.data.clone(), self.tools.clone(), ctx.clone()));
        } else if new {
            game.id = id;
            self.add_game(game, ctx);
        } else if let Some(old) = self.library.games.iter_mut().find(|x| x.id == game.id) {
            game.play_seconds = old.play_seconds;
            game.last_played = old.last_played;
            for (before, after) in [(&old.cover, &game.cover), (&old.banner, &game.banner)] {
                if before != after {
                    art::discard(&self.data, before);
                }
            }
            *old = game;
            self.library.games.sort_by_key(|g| g.name.to_lowercase());
            self.save();
            self.status = "Tersimpan".into();
            self.sounds.play(Fx::Success);
            self.go(Page::Detail, ctx);
        }
    }

    /// Satu pintu untuk tombol dan drag-and-drop: ISO dipasang, selain itu langsung ditambahkan.
    fn add_file(&mut self, path: PathBuf, ctx: &egui::Context) {
        if self.job.is_some() || self.pick.is_some() {
            self.status = "Selesaikan dulu proses yang sedang berjalan".into();
            return;
        }
        let name = path.file_stem().unwrap_or_default().to_string_lossy().replace(['_', '.'], " ");
        let is_iso = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("iso"));
        let game = Game { name, executable: path, ..Default::default() };
        if is_iso {
            let game = Game { id: wizard::free_id(&self.data, self.library.next_id()), ..game };
            self.job = Some(wizard::install_iso(game, self.data.clone(), self.tools.clone(), ctx.clone()));
        } else if game.executable.is_file() {
            let before = self.library.games.len();
            self.add_game(game, ctx);
            self.status = "Game ditambahkan, tinggal klik Mainkan".into();
            if self.library.games.len() > before && let Some(id) = self.selected {
                self.offer_organize(id);
            }
        } else {
            self.status = "File tidak ditemukan".into();
        }
    }

    fn poll_job(&mut self, ctx: &egui::Context) {
        while let Some(msg) = self.job.as_ref().and_then(|j| j.rx.try_recv().ok()) {
            match msg {
                Msg::Status(text) => {
                    if let Some(job) = &mut self.job {
                        job.status = text;
                    }
                    continue;
                }
                Msg::Progress(p) => {
                    if let Some(job) = &mut self.job {
                        job.progress = p;
                    }
                    continue;
                }
                Msg::Log(path) => {
                    if let Some(job) = &mut self.job {
                        job.log = Some(path);
                    }
                    continue;
                }
                Msg::Installed(game, found) => {
                    self.sounds.play(Fx::Success);
                    self.pick = Some((game, found, 0))
                }
                Msg::SetupDone => {
                    self.tools = wizard::tools(&self.data);
                    self.configure_tools();
                    self.runners = runner::detect();
                    self.sounds.play(Fx::Success);
                    self.status = "Siap dipakai. Tambahkan game pertamamu.".into();
                }
                Msg::Components(result, play) => {
                    self.job = None;
                    match result {
                        Ok(()) => {
                            self.status = "Library terpasang".into();
                            self.sounds.play(Fx::Success);
                        }
                        Err(e) => self.fail(e),
                    }
                    // Game tetap dicoba walau pemasangan gagal.
                    if let Some(game) = self.library.games.iter().find(|g| Some(g.id) == play).cloned() {
                        self.start_game(&game, ctx);
                    }
                }
                Msg::System(result) => {
                    self.tools.hardware = hardware::detect();
                    match result {
                        Ok(()) => self.status = "Paket sistem diperbarui".into(),
                        Err(e) => self.fail(e),
                    }
                }
                Msg::Done(message) => {
                    self.status = message;
                    self.sounds.play(Fx::Success);
                }
                Msg::Moved(game, old) => {
                    if let Some(g) = self.library.games.iter_mut().find(|g| g.id == game.id) {
                        self.old_folder = Some((game.id, old));
                        *g = *game;
                        self.save();
                        self.status = "Game dipindahkan. Coba mainkan dulu sebelum menghapus folder lama.".into();
                    }
                }
                Msg::Sizes(sizes) => self.sizes = sizes,
                Msg::Organized(game) => {
                    if let Some(g) = self.library.games.iter_mut().find(|g| g.id == game.id) {
                        *g = *game;
                        self.save();
                        self.status = "Folder game sudah dipindahkan".into();
                        self.sounds.play(Fx::Success);
                    }
                }
                Msg::Failed(e) => self.fail(e),
            }
            self.job = None;
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll_job(ctx);
        // Game yang baru selesai diunduh di Steam muncul tanpa perlu dibuka ulang.
        if self.job.is_none() && self.synced_at.elapsed() > Duration::from_secs(10) {
            self.synced_at = std::time::Instant::now();
            self.sync_steam();
        }
        ctx.request_repaint_after(Duration::from_secs(10));
        let dropped = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| Some(f.path().to_path_buf()).filter(|p| p.is_absolute())));
        if let Some(path) = dropped
            && self.tools.proton.is_some() && self.tools.umu.is_some() {
                self.add_file(path, ctx);
            }
        while let Ok(exit) = self.rx.try_recv() {
            self.running.remove(&exit.id);
            self.after_game(&exit, ctx);
            if let Some(g) = self.library.games.iter_mut().find(|g| g.id == exit.id) {
                g.play_seconds += exit.seconds;
                if exit.error.is_some() {
                    self.sounds.play(Fx::Error);
                }
                self.status = exit.error.unwrap_or_else(|| format!("{} selesai", g.name));
            }
            self.save();
            if !exit.stopped {
                self.repair(exit.id, exit.seconds, ctx);
            }
            if self.running.is_empty() && std::mem::take(&mut self.minimized) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
        while let Ok(note) = self.note_rx.try_recv() {
            self.fail(note);
        }
        self.pad.get_or_insert_with(|| gamepad::listen(ctx.clone()));
        if self.page != Page::Big && let Some(pad) = &self.pad {
            pad.try_iter().for_each(drop);
        }
        if self.tools.proton.is_some() && self.tools.umu.is_some()
            && let Some(id) = self.autostart.take()
        {
            match self.library.games.iter().find(|g| g.id == id).cloned() {
                Some(game) => {
                    self.selected = Some(id);
                    self.go(Page::Detail, ctx);
                    self.play(&game, ctx);
                }
                None => self.status = "Game untuk shortcut ini sudah tidak ada".into(),
            }
        }
        if !self.running.is_empty() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        if self.show_splash(ui) {
            return;
        }
        // Komponen wajib dicek saat aplikasi dibuka; tanpa itu hanya layar persiapan.
        if self.tools.proton.is_none() || self.tools.umu.is_none() {
            egui::CentralPanel::default().show(ui, |ui| self.setup_screen(ui));
            return;
        }
        let bar = |fill| egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(18, 10));
        if self.page == Page::Big && self.job.is_none() {
            egui::CentralPanel::default().frame(bar(theme::BG)).show(ui, |ui| self.big_picture(ui));
            self.show_toast(ui.ctx());
            return;
        }
        egui::Panel::top("top").frame(bar(theme::BAR)).show_separator_line(false).show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status").frame(bar(theme::BAR)).show_separator_line(false).show(ui, |ui| self.bottom_bar(ui));
        self.shortcuts(ui.ctx());
        self.trouble_panel(ui);
        self.log_panel(ui);
        if self.job.is_none() {
            self.organize_window(ui.ctx());
        }
        let browsing = matches!(self.page, Page::Library | Page::Detail) && self.job.is_none() && self.pick.is_none();
        if browsing && self.settings.sidebar && !self.library.games.is_empty() {
            egui::Panel::left("sidebar").frame(bar(theme::SIDE)).default_size(230.0).show_separator_line(false).show(ui, |ui| self.sidebar(ui));
        }
        egui::CentralPanel::default().frame(bar(theme::BG)).show(ui, |ui| {
            // Halaman baru meluncur dari samping dengan pegas dan memudar masuk.
            let t = motion::spring_from(ui.ctx(), egui::Id::unique("page"), 0.0, 1.0);
            ui.multiply_opacity(t.clamp(0.0, 1.0));
            let area = ui.available_rect_before_wrap().translate(egui::vec2((1.0 - t) * 48.0, 0.0));
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(area));
            if self.job.is_some() {
                self.busy_screen(ui)
            } else if self.pick.is_some() {
                self.pick_screen(ui)
            } else {
                match self.page {
                    Page::Library => self.library_page(ui),
                    Page::Detail => self.detail_page(ui),
                    Page::Edit => self.edit_page(ui),
                    Page::Settings => self.settings_page(ui),
                    Page::About => self.about_page(ui),
                    Page::Tools => self.tools_page(ui),
                    Page::Big => self.big_picture(ui),
                    Page::Steam => self.steam_page(ui),
                }
            }
        });
        self.show_toast(ui.ctx());
    }

    /// Game tetap berjalan setelah launcher ditutup; simpan waktu yang sudah berlalu.
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.stop_trouble();
        for g in &mut self.library.games {
            if let Some(run) = self.running.get(&g.id) {
                g.play_seconds += run.started.elapsed().as_secs();
            }
        }
        self.save();
    }
}

fn main() -> eframe::Result {
    limits::apply_at_start(&store::data_dir());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("lentera")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([800.0, 540.0]),
        ..Default::default()
    };
    eframe::run_native("Lentera", options, Box::new(|cc| {
        theme::apply(&cc.egui_ctx);
        let mut app = App::new();
        let mut args = std::env::args().skip(1);
        if args.next().as_deref() == Some("--launch") {
            app.autostart = args.next().and_then(|a| a.parse().ok());
            app.splash = None;
        }
        art::MAX_SIDE.store(app.settings.image_size, std::sync::atomic::Ordering::Relaxed);
        app.apply_settings(&cc.egui_ctx);
        app.sync_steam();
        Ok(Box::new(app))
    }))
}
