//! Pekerjaan latar: unduh komponen wajib dan pasang game dari ISO.

use crate::{components, extras, saves, steamlib, storage, hardware, iso, process, runner::{self, Tools}, setup, store::Game};
use std::{fs, io::Write, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc}, thread, time::{Duration, Instant}};

pub enum Msg {
    Status(String),
    /// Bagian yang selesai (0..1); None = belum bisa diperkirakan.
    Progress(Option<f32>),
    /// File log yang sedang ditulis.
    Log(PathBuf),
    /// Game beserta kandidat program utamanya.
    Installed(Game, Vec<PathBuf>),
    SetupDone,
    /// (hasil, id game yang dijalankan setelahnya)
    Components(Result<(), String>, Option<u64>),
    System(Result<(), String>),
    Done(String),
    /// Game dengan lokasi baru, dan folder lamanya.
    Moved(Box<Game>, PathBuf),
    Sizes(Vec<(String, u64)>),
    Organized(Box<Game>),
    Failed(String),
}

pub struct Job {
    pub rx: mpsc::Receiver<Msg>,
    pub status: String,
    pub progress: Option<f32>,
    pub log: Option<PathBuf>,
    pub started: Instant,
    pub cancel: Arc<AtomicBool>,
    /// False bila proses tidak aman dihentikan.
    pub cancellable: bool,
}

pub fn tools(data: &Path) -> Tools {
    Tools {
        umu: setup::installed(data, &setup::UMU).map(|d| d.join("umu-run")),
        proton: setup::installed(data, &setup::PROTON),
        hardware: hardware::detect(),
        ..Default::default()
    }
}

/// Kebutuhan sistem yang tidak bisa dipasang tanpa root.
pub fn system_problems(vulkan: bool) -> Vec<&'static str> {
    let mut p = Vec::new();
    if runner::find_in_path("python3").is_none() {
        p.push("python3 belum ada. Mint/Ubuntu: sudo apt install python3");
    }
    if !vulkan {
        p.push("Vulkan belum ada (game bisa lambat). Mint/Ubuntu: sudo apt install mesa-vulkan-drivers libvulkan1, atau driver NVIDIA resmi.");
    }
    p
}

fn spawn(ctx: eframe::egui::Context, status: &str, work: impl FnOnce(&(dyn Fn(Msg) + Sync), &AtomicBool) -> Result<(), String> + Send + 'static) -> Job {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    thread::spawn(move || {
        let send = |m: Msg| {
            let _ = tx.send(m);
            ctx.request_repaint();
        };
        if let Err(e) = work(&send, &flag) {
            send(Msg::Failed(e));
        }
    });
    Job { rx, status: status.into(), progress: None, log: None, started: Instant::now(), cancel, cancellable: true }
}

/// `update` = unduh ulang GE-Proton terbaru meski sudah ada.
pub fn download(data: PathBuf, update: bool, ctx: eframe::egui::Context) -> Job {
    spawn(ctx, "Menghubungi GitHub…", move |send, cancel| {
        let path = data.join("logs/setup.log");
        let _ = fs::create_dir_all(data.join("logs"));
        let mut log = fs::File::create(&path).map_err(|e| e.to_string())?;
        send(Msg::Log(path));
        for c in [&setup::UMU, &setup::PROTON] {
            if setup::installed(&data, c).is_some() && !(update && c.dir == setup::PROTON.dir) {
                continue;
            }
            let _ = writeln!(log, "Mencari rilis {} di github.com/{}", c.name, c.repo);
            let (mut last, mut step, start) = (u64::MAX, u64::MAX, Instant::now());
            let result = setup::install(&data, c, "https://api.github.com", |done, total| {
                let mb = done >> 20;
                if mb != last && total > 0 {
                    last = mb;
                    let fraction = done as f32 / total as f32;
                    let left = start.elapsed().as_secs_f32() * (1.0 - fraction) / fraction.max(0.001);
                    send(Msg::Status(format!("Mengunduh {}: {mb} / {} MB, sisa sekitar {}", c.name, total >> 20, crate::livelog::duration(left as u64))));
                    send(Msg::Progress(Some(fraction)));
                    if done * 20 / total != step {
                        step = done * 20 / total;
                        let _ = writeln!(log, "{mb} MB ({}%)", done * 100 / total);
                    }
                }
                if done == total {
                    let _ = writeln!(log, "Selesai diunduh, memeriksa checksum dan mengekstrak…");
                    send(Msg::Status(format!("Mengekstrak {}…", c.name)));
                    send(Msg::Progress(None));
                }
                !cancel.load(Ordering::SeqCst)
            });
            if let Err(e) = &result {
                let _ = writeln!(log, "{e}");
            }
            result?;
            let _ = writeln!(log, "{} terpasang", c.name);
        }
        send(Msg::SetupDone);
        Ok(())
    })
}

pub fn install_iso(mut game: Game, data: PathBuf, tools: Tools, ctx: eframe::egui::Context) -> Job {
    spawn(ctx.clone(), "Membuka ISO…", move |send, cancel| {
        // Game multi-disc digabung dulu agar installer tidak minta ganti disc.
        let discs = extras::disc_set(&game.executable);
        let mut disc = None;
        let root = if discs.is_empty() {
            let opened = iso::Disc::open(&game.executable, &data.join("iso").join(game.id.to_string()))?;
            disc.insert(opened).root.clone()
        } else {
            extras::merge_discs(&discs, &data.join("discs").join(game.id.to_string()), &|n| send(Msg::Status(format!("Menyalin disc {n} dari {}…", discs.len()))))?
        };
        let Some(installer) = iso::find_installer(&root) else {
            // Tanpa installer: anggap game portabel dan salin ke disk.
            send(Msg::Status("Menyalin isi disc…".into()));
            let dest = data.join("games").join(game.id.to_string());
            iso::copy_dir(&root, &dest).map_err(|e| format!("Gagal menyalin: {e}"))?;
            let found = iso::find_games(&dest);
            if found.is_empty() {
                return Err("Tidak ada installer maupun .exe di ISO ini".into());
            }
            send(Msg::Installed(game, found));
            return Ok(());
        };
        send(Msg::Status("Installer terbuka. Ikuti sampai selesai, lalu tutup. (Pemakaian pertama mengunduh Steam Runtime, bisa beberapa menit.)".into()));
        let setup_game = Game { executable: installer, ..game.clone() };
        let (tx, rx) = mpsc::channel();
        send(Msg::Log(process::log_path(&data, game.id)));
        let run = process::launch(&setup_game, &data, &tools, tx, || {})?;
        let exit = loop {
            match rx.recv_timeout(Duration::from_millis(300)) {
                Ok(exit) => break exit,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if cancel.load(Ordering::SeqCst) && !run.stopped.load(Ordering::SeqCst) {
                        run.stop();
                    }
                }
                Err(e) => return Err(e.to_string()),
            }
        };
        if cancel.load(Ordering::SeqCst) {
            return Err("Pemasangan dibatalkan".into());
        }
        let found = iso::find_games(&runner::prefix_path(&game, &data).join("drive_c"));
        if found.is_empty() {
            let detail = exit.error.unwrap_or_default();
            return Err(format!("Game hasil pasang tidak ditemukan. {detail} Log: {}", process::log_path(&data, game.id).display()));
        }
        game.executable = PathBuf::new();
        send(Msg::Installed(game, found));
        Ok(())
    })
}

/// Pasang komponen ke satu atau beberapa game; `play` = jalankan game itu setelah selesai.
pub fn install_components(games: Vec<Game>, verbs: Vec<&'static str>, data: PathBuf, tools: Tools, play: Option<u64>, ctx: eframe::egui::Context) -> Job {
    let repaint = ctx.clone();
    spawn(ctx, "Menyiapkan library game…", move |send, cancel| {
        let todo: Vec<(&Game, &str)> = games
            .iter()
            .flat_map(|g| {
                let prefix = runner::prefix_path(g, &data);
                verbs.iter().filter(move |v| !components::installed(&prefix, v)).map(move |v| (g, *v))
            })
            .collect();
        let total = todo.len();
        let mut failed = Vec::new();
        for (i, (game, verb)) in todo.into_iter().enumerate() {
            if cancel.load(Ordering::SeqCst) {
                break;
            }
            send(Msg::Status(format!("Memasang {verb} untuk {} ({} dari {total})", game.name, i + 1)));
            let log = components::log_path(&data, game.id);
            send(Msg::Log(log.clone()));
            let start = fs::metadata(&log).map_or(0, |m| m.len());
            // Persentase unduhan file yang sedang berjalan dibaca dari log.
            let done = AtomicBool::new(false);
            thread::scope(|scope| {
                let watcher = scope.spawn(|| {
                    let mut file = 0.0;
                    while !done.load(Ordering::SeqCst) {
                        file = crate::livelog::percent(&crate::livelog::read_from(&log, start)).map_or(file, |p| p / 100.0);
                        send(Msg::Progress(Some((i as f32 + file * 0.9) / total as f32)));
                        repaint.request_repaint();
                        thread::park_timeout(Duration::from_millis(500));
                    }
                });
                if let Err(e) = components::install(game, &data, &tools, verb, cancel) {
                    failed.push(e);
                }
                done.store(true, Ordering::SeqCst);
                watcher.thread().unpark();
            });
        }
        if cancel.load(Ordering::SeqCst) {
            return Err("Pemasangan library dibatalkan".into());
        }
        send(Msg::Progress(Some(1.0)));
        send(Msg::Components(failed.first().map_or(Ok(()), |e| Err(e.clone())), play));
        Ok(())
    })
}

/// Pasang (atau lepas) paket sistem lewat apt, dengan progres dari apt.
pub fn system_packages(script: String, data: PathBuf, ctx: eframe::egui::Context) -> Job {
    let repaint = ctx.clone();
    spawn(ctx, "Menunggu kata sandi…", move |send, cancel| {
        let log = components::system_log(&data);
        let flag = data.join("batal-apt");
        let _ = fs::remove_file(&flag);
        let _ = fs::remove_file(&log);
        send(Msg::Log(log.clone()));
        let done = AtomicBool::new(false);
        let mut result = Ok(());
        thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Ordering::SeqCst) {
                    if cancel.load(Ordering::SeqCst) {
                        let _ = fs::write(&flag, "");
                    }
                    let text = crate::livelog::read_from(&log, 0);
                    if let Some((phase, percent)) = crate::livelog::apt_progress(&text) {
                        send(Msg::Status(format!("{phase} paket sistem")));
                        send(Msg::Progress(Some(percent / 100.0)));
                    }
                    repaint.request_repaint();
                    thread::sleep(Duration::from_millis(500));
                }
            });
            result = components::apt_run(&script, &data, &flag);
            done.store(true, Ordering::SeqCst);
        });
        let _ = fs::remove_file(&flag);
        send(Msg::System(result));
        Ok(())
    })
}

/// Jalankan installer patch/DLC/mod di prefix milik game.
pub fn run_installer(game: Game, file: PathBuf, data: PathBuf, tools: Tools, ctx: eframe::egui::Context) -> Job {
    spawn(ctx, "Menjalankan installer. Selesaikan lalu tutup.", move |send, cancel| {
        let prefix = runner::prefix_path(&game, &data).to_string_lossy().into_owned();
        let setup = Game { executable: file, prefix, args: String::new(), ..game.clone() };
        let (tx, rx) = mpsc::channel();
        send(Msg::Log(process::log_path(&data, game.id)));
        let run = process::launch(&setup, &data, &tools, tx, || {})?;
        let exit = loop {
            match rx.recv_timeout(Duration::from_millis(300)) {
                Ok(exit) => break exit,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if cancel.load(Ordering::SeqCst) && !run.stopped.load(Ordering::SeqCst) {
                        run.stop();
                    }
                }
                Err(e) => return Err(e.to_string()),
            }
        };
        if cancel.load(Ordering::SeqCst) {
            return Err("Dibatalkan".into());
        }
        match exit.error {
            Some(e) => Err(e),
            None => {
                send(Msg::Done("Installer selesai".into()));
                Ok(())
            }
        }
    })
}

pub fn organize(game: Game, folder: PathBuf, dir_name: String, appid: String, all: Vec<Game>, data: PathBuf, ctx: eframe::egui::Context) -> Job {
    spawn(ctx, "Memindahkan game…", move |send, cancel| {
        let moved = steamlib::organize(&game, &folder, &dir_name, &appid, &all, &data, &|| cancel.load(Ordering::SeqCst))?;
        send(Msg::Organized(Box::new(moved)));
        Ok(())
    })
}

pub fn restore_folder(game: Game, data: PathBuf, ctx: eframe::egui::Context) -> Job {
    spawn(ctx, "Mengembalikan game…", move |send, cancel| {
        let moved = steamlib::restore(&game, &data, &|| cancel.load(Ordering::SeqCst))?;
        send(Msg::Organized(Box::new(moved)));
        Ok(())
    })
}

pub fn extract_mod(archive: PathBuf, dest: PathBuf, ctx: eframe::egui::Context) -> Job {
    spawn(ctx, "Mengekstrak mod…", move |send, _| {
        let mut out = std::ffi::OsString::from("-o");
        out.push(&dest);
        // File dengan nama sama ditimpa, seperti memasang mod di Windows.
        let status = std::process::Command::new("7z").args(["x", "-y"]).arg(out).arg("--").arg(&archive).status().map_err(|e| format!("7z: {e}. Pasang p7zip-full lewat Pengaturan > Library."))?;
        if !status.success() {
            return Err("Arsip tidak bisa diekstrak".into());
        }
        send(Msg::Done(format!("Mod diekstrak ke {}", dest.display())));
        Ok(())
    })
}

/// Pasang klien Steam (Flatpak, milik pengguna) dengan log dan tombol batal.
pub fn install_steam(data: PathBuf, ctx: eframe::egui::Context) -> Job {
    let repaint = ctx.clone();
    spawn(ctx, "Mengunduh Steam. Bisa beberapa menit…", move |send, cancel| {
        use std::os::unix::process::CommandExt;
        let path = data.join("logs/steam-install.log");
        fs::create_dir_all(data.join("logs")).map_err(|e| e.to_string())?;
        let log = fs::File::create(&path).map_err(|e| e.to_string())?;
        send(Msg::Log(path.clone()));
        let mut child = std::process::Command::new("sh")
            .args(["-c", crate::steam_client::INSTALL])
            .stdin(std::process::Stdio::null())
            .stdout(log.try_clone().map_err(|e| e.to_string())?)
            .stderr(log)
            .process_group(0)
            .spawn()
            .map_err(|e| e.to_string())?;
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break status;
            }
            if cancel.load(Ordering::SeqCst) {
                // SAFETY: grup proses milik kita sendiri.
                unsafe { libc::kill(-(child.id() as i32), libc::SIGTERM) };
                let _ = child.wait();
                return Err("Pemasangan Steam dibatalkan".into());
            }
            send(Msg::Progress(crate::livelog::percent(&crate::livelog::read_from(&path, 0)).map(|p| p / 100.0)));
            repaint.request_repaint();
            thread::sleep(Duration::from_millis(500));
        };
        if !status.success() {
            return Err(format!("Steam gagal dipasang, cek {}", path.display()));
        }
        send(Msg::Done("Steam terpasang. Klik Buka Steam untuk masuk ke akunmu.".into()));
        Ok(())
    })
}

pub fn backup_save(game: Game, data: PathBuf, ctx: eframe::egui::Context) -> Job {
    spawn(ctx, "Mencadangkan save…", move |send, _| {
        let made = saves::backup(&game, &data)?;
        send(Msg::Done(if made.is_some() { "Save dicadangkan".into() } else { "Belum ada file save untuk dicadangkan".into() }));
        Ok(())
    })
}

pub fn move_game(game: Game, data: PathBuf, all: Vec<Game>, target: PathBuf, ctx: eframe::egui::Context) -> Job {
    spawn(ctx, "Menyalin game ke lokasi baru…", move |send, cancel| {
        let source = storage::move_source(&game, &all, &data)?;
        let (moved, old) = storage::move_game(&game, &source, &target, &|| cancel.load(Ordering::SeqCst))?;
        send(Msg::Moved(Box::new(moved), old));
        Ok(())
    })
}

pub fn measure(games: Vec<Game>, data: PathBuf, ctx: eframe::egui::Context) -> Job {
    spawn(ctx, "Menghitung ukuran…", move |send, cancel| {
        let mut sizes = Vec::new();
        for g in &games {
            if cancel.load(Ordering::SeqCst) {
                return Err("Dibatalkan".into());
            }
            send(Msg::Status(format!("Menghitung {}…", g.name)));
            let prefix = runner::prefix_path(g, &data);
            let mut total = storage::size(&prefix) + storage::size(&data.join("saves").join(g.id.to_string()));
            if g.from_steam {
                total += storage::size(&g.executable);
            }
            // Folder game dihitung bila aman diketahui dan berada di luar prefix.
            if let Ok(storage::Source::Folder(dir)) = storage::move_source(g, &games, &data) {
                total += storage::size(&dir);
            }
            sizes.push((g.name.clone(), total));
        }
        sizes.push(("GE-Proton dan alat".into(), storage::size(&data.join("tools"))));
        sizes.sort_by_key(|s| std::cmp::Reverse(s.1));
        send(Msg::Sizes(sizes));
        Ok(())
    })
}

/// Id yang belum dipakai game maupun sisa prefix dari pemasangan yang batal.
pub fn free_id(data: &Path, next: u64) -> u64 {
    let leftover = fs::read_dir(data.join("prefixes"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_string_lossy().parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    next.max(leftover + 1)
}
