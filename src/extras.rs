//! Shortcut, multi-disc, preset, diagnosa, screenshot, dan file laporan bug.

use crate::{iso, store::{Game, Tweaks}};
use std::{fs, os::unix::fs::PermissionsExt, path::{Path, PathBuf}, time::SystemTime};

// ---------- Shortcut ----------

/// Kutip argumen untuk baris `Exec=` file .desktop.
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars().filter(|c| !c.is_control()) {
        match c {
            '"' | '`' | '$' | '\\' => out.extend(['\\', '\\', c]),
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn desktop_entry(game: &Game, program: &Path) -> String {
    let name: String = game.name.chars().filter(|c| !c.is_control()).collect();
    let icon = if game.cover.as_os_str().is_empty() { "applications-games".into() } else { game.cover.display().to_string() };
    format!("[Desktop Entry]\nType=Application\nName={name}\nExec={} --launch {}\nIcon={icon}\nCategories=Game;\nTerminal=false\n", quote(&program.to_string_lossy()), game.id)
}

/// Tulis shortcut ke menu aplikasi dan desktop.
pub fn create_shortcut(game: &Game) -> Result<usize, String> {
    // Di dalam AppImage, current_exe menunjuk ke mount sementara.
    let program = std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok()).ok_or("Lokasi Lentera tidak diketahui")?;
    let entry = desktop_entry(game, &program);
    let targets = [dirs::data_dir().map(|d| d.join("applications")), dirs::desktop_dir()];
    let mut made = 0;
    for dir in targets.into_iter().flatten() {
        let path = dir.join(format!("lentera-game-{}.desktop", game.id));
        if fs::create_dir_all(&dir).and_then(|()| fs::write(&path, &entry)).is_ok() {
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o755));
            made += 1;
        }
    }
    if made == 0 { Err("Shortcut tidak bisa dibuat".into()) } else { Ok(made) }
}

// ---------- Multi-disc ----------

/// Nomor disc di nama file ("Game CD2.iso") dan nama tanpa nomornya.
fn disc_number(name: &str) -> Option<(String, u32)> {
    let lower = name.to_lowercase();
    let stem = lower.strip_suffix(".iso")?;
    for word in ["disc", "disk", "dvd", "cd"] {
        if let Some(at) = stem.rfind(word) {
            let rest = stem[at + word.len()..].trim_start_matches([' ', '_', '-', '.']);
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if let Ok(n) = digits.parse() {
                return Some((format!("{}|{}", &stem[..at], rest[digits.len()..].trim_matches([')', ']', ' '])), n));
            }
        }
    }
    None
}

/// Semua disc satu game di folder yang sama, urut nomor. Kosong bila hanya satu.
pub fn disc_set(iso: &Path) -> Vec<PathBuf> {
    let Some((key, _)) = iso.file_name().and_then(|n| disc_number(&n.to_string_lossy())) else { return Vec::new() };
    let mut found: Vec<(u32, PathBuf)> = iso
        .parent()
        .and_then(|d| fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| disc_number(&e.file_name().to_string_lossy()).filter(|(k, _)| *k == key).map(|(_, n)| (n, e.path())))
        .collect();
    found.sort();
    if found.len() < 2 { Vec::new() } else { found.into_iter().map(|f| f.1).collect() }
}

/// Gabungkan isi semua disc ke satu folder. Disc pertama disalin terakhir sehingga menang.
pub fn merge_discs(discs: &[PathBuf], scratch: &Path, progress: &dyn Fn(usize)) -> Result<PathBuf, String> {
    let merged = scratch.join("gabungan");
    let _ = fs::remove_dir_all(&merged);
    for (i, path) in discs.iter().enumerate().rev() {
        progress(i + 1);
        let disc = iso::Disc::open(path, &scratch.join(format!("disc{i}")))?;
        iso::copy_dir(&disc.root, &merged).map_err(|e| format!("Gagal menggabungkan disc: {e}"))?;
    }
    Ok(merged)
}

// ---------- Preset ----------

pub const PRESETS: [&str; 3] = ["Hemat baterai", "Seimbang", "Maksimal"];

pub fn apply_preset(game: &mut Game, index: usize) {
    game.tweaks.reset_performance();
    (game.gamemode, game.mangohud) = (false, false);
    // "Seimbang" = optimasi otomatis sesuai perangkat.
    game.manual_tune = index != 1;
    match index {
        0 => {
            game.tweaks.fps_limit = 30;
            game.tweaks.fsr = true;
        }
        2 => game.gamemode = true,
        _ => {}
    }
}

// ---------- Diagnosa "Game tidak jalan?" ----------

pub const ATTEMPTS: [&str; 5] = ["Setelan sekarang", "WineD3D (OpenGL)", "Tanpa esync dan fsync", "Large address aware", "Semua setelan bawaan"];

/// Setelan percobaan ke-`step`, berangkat dari setelan asli.
pub fn attempt(original: &Game, step: usize) -> Game {
    let mut g = original.clone();
    match step {
        1 => g.tweaks.wined3d = true,
        2 => (g.tweaks.no_esync, g.tweaks.no_fsync) = (true, true),
        3 => g.tweaks.large_address = true,
        4 => {
            g.tweaks = Tweaks::default();
            (g.args, g.env, g.manual_tune, g.gamemode, g.mangohud) = (String::new(), String::new(), false, false, false);
        }
        _ => {}
    }
    g
}

// ---------- Screenshot ----------

pub fn screenshot_dir(data: &Path, id: u64) -> PathBuf {
    data.join("screenshots").join(id.to_string())
}

fn is_image(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["png", "jpg", "jpeg", "webp", "bmp"].contains(&e.to_lowercase().as_str()))
}

pub fn screenshots(data: &Path, id: u64) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(screenshot_dir(data, id)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| is_image(p)).collect();
    found.sort();
    found.reverse();
    found
}

/// Salin gambar di `from` yang dibuat sejak `since` (selama bermain).
pub fn collect_screenshots(data: &Path, id: u64, from: &[PathBuf], since: SystemTime) -> usize {
    let target = screenshot_dir(data, id);
    let mut count = 0;
    for entry in from.iter().filter_map(|d| fs::read_dir(d).ok()).flatten().flatten() {
        let path = entry.path();
        let new = entry.metadata().is_ok_and(|m| m.is_file() && m.modified().is_ok_and(|t| t >= since));
        if new && is_image(&path) && fs::create_dir_all(&target).and_then(|()| fs::copy(&path, target.join(entry.file_name()))).is_ok() {
            count += 1;
        }
    }
    count
}

// ---------- Laporan bug ----------

fn append(tar: &mut tar::Builder<impl std::io::Write>, name: &str, text: &str) -> Result<(), String> {
    // Nama pengguna di path disamarkan.
    let text = match dirs::home_dir() {
        Some(home) => text.replace(&*home.to_string_lossy(), "~"),
        None => text.into(),
    };
    let mut header = tar::Header::new_gnu();
    header.set_size(text.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    tar.append_data(&mut header, name, text.as_bytes()).map_err(|e| e.to_string())
}

pub fn bug_report(data: &Path, info: &str, to: &Path) -> Result<(), String> {
    let file = fs::File::create(to).map_err(|e| e.to_string())?;
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(file, Default::default()));
    append(&mut tar, "info.txt", info)?;
    for name in ["library.json", "settings.json"] {
        if let Ok(text) = fs::read_to_string(data.join(name)) {
            append(&mut tar, name, &text)?;
        }
    }
    for entry in fs::read_dir(data.join("logs")).into_iter().flatten().flatten() {
        let bytes = fs::read(entry.path()).unwrap_or_default();
        let tail = String::from_utf8_lossy(&bytes[bytes.len().saturating_sub(100_000)..]).into_owned();
        append(&mut tar, &format!("logs/{}", entry.file_name().to_string_lossy()), &tail)?;
    }
    tar.into_inner().and_then(|gz| gz.finish()).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discs_shortcut_presets_screenshots() {
        let root = std::env::temp_dir().join(format!("lentera-extra-{}", std::process::id()));
        fs::create_dir_all(root.join("shots")).unwrap();
        for name in ["Game CD2.iso", "Game CD1.iso", "Lain CD1.iso", "solo.iso"] {
            fs::write(root.join(name), "").unwrap();
        }
        assert_eq!(disc_set(&root.join("Game CD1.iso")), [root.join("Game CD1.iso"), root.join("Game CD2.iso")]);
        assert!(disc_set(&root.join("Lain CD1.iso")).is_empty() && disc_set(&root.join("solo.iso")).is_empty());

        let game = Game { id: 7, name: "A\nExec=jahat".into(), ..Default::default() };
        let entry = desktop_entry(&game, Path::new("/x y/$L"));
        assert_eq!(entry.lines().filter(|l| l.starts_with("Exec=")).collect::<Vec<_>>(), [r#"Exec="/x y/\\$L" --launch 7"#]);

        let mut g = Game::default();
        apply_preset(&mut g, 0);
        assert_eq!((g.tweaks.fps_limit, g.manual_tune), (30, true));
        apply_preset(&mut g, 1);
        assert_eq!((g.tweaks.fps_limit, g.manual_tune), (0, false));
        assert!(attempt(&g, 1).tweaks.wined3d && !g.tweaks.wined3d);

        let start = SystemTime::now() - std::time::Duration::from_secs(5);
        fs::write(root.join("shots/a.png"), "x").unwrap();
        fs::write(root.join("shots/b.txt"), "x").unwrap();
        assert_eq!(collect_screenshots(&root, 7, &[root.join("shots")], start), 1);
        assert_eq!(screenshots(&root, 7).len(), 1);
        bug_report(&root, "info", &root.join("bug.tar.gz")).unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
