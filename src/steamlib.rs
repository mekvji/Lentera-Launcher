//! Tata folder seperti Windows + Steam, supaya installer mod menemukan gamenya:
//! `drive_c/Program Files (x86)/Steam/steamapps/common/<Game>`.

use crate::{runner, storage, store::Game};
use std::{fs, os::unix::fs::symlink, path::{Path, PathBuf}};

/// (potongan nama tanpa spasi, App ID, nama folder resmi)
const KNOWN: [(&str, &str, &str); 10] = [
    ("projectzomboid", "108600", "ProjectZomboid"),
    ("grandtheftautov", "271590", "Grand Theft Auto V"),
    ("gtav", "271590", "Grand Theft Auto V"),
    ("gtasanandreas", "12120", "Grand Theft Auto San Andreas"),
    ("grandtheftautosanandreas", "12120", "Grand Theft Auto San Andreas"),
    ("skyrimspecial", "489830", "Skyrim Special Edition"),
    ("fallout4", "377160", "Fallout 4"),
    ("stardewvalley", "413150", "Stardew Valley"),
    ("witcher3", "292030", "The Witcher 3"),
    ("rimworld", "294100", "RimWorld"),
];

pub fn steam_dir(prefix: &Path) -> PathBuf {
    prefix.join("drive_c/Program Files (x86)/Steam")
}

fn common(prefix: &Path) -> PathBuf {
    steam_dir(prefix).join("steamapps/common")
}

/// Nama folder yang sah di Windows.
pub fn folder_name(text: &str) -> String {
    let clean: String = text.chars().filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c)).collect();
    let clean = clean.trim().trim_end_matches('.').trim();
    if clean.is_empty() { "Game".into() } else { clean.into() }
}

/// Tebak App ID dan nama folder dari `steam_appid.txt` atau nama game.
pub fn detect(name: &str, exe: &Path) -> (String, String) {
    let key: String = format!("{name}{}", exe.file_stem().unwrap_or_default().to_string_lossy()).to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
    let known = KNOWN.iter().find(|k| key.contains(k.0));
    let from_file = exe.ancestors().skip(1).take(3).find_map(|d| {
        let text = fs::read_to_string(d.join("steam_appid.txt")).ok()?;
        let id = text.trim().to_string();
        (!id.is_empty() && id.chars().all(|c| c.is_ascii_digit())).then_some(id)
    });
    let appid = from_file.or_else(|| known.map(|k| k.1.to_string())).unwrap_or_default();
    let dir = KNOWN.iter().find(|k| k.1 == appid).or(known).map_or_else(|| folder_name(name), |k| k.2.to_string());
    (appid, dir)
}

pub fn is_organized(game: &Game, data: &Path) -> bool {
    game.executable.starts_with(common(&runner::prefix_path(game, data)))
}

/// Pindahkan folder (bukan menyalin). Antar-disk: salin, cocokkan ukuran, baru hapus asal.
fn relocate(from: &Path, to: &Path, cancel: &dyn Fn() -> bool) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    let needed = storage::size(from);
    if storage::free_space(to).is_some_and(|free| free < needed + (256 << 20)) {
        return Err(format!("Ruang kosong kurang, butuh {}", storage::human(needed)));
    }
    if let Err(e) = storage::copy_tree(from, to, cancel) {
        let _ = fs::remove_dir_all(to);
        return Err(format!("Gagal memindahkan: {e}"));
    }
    if storage::size(to) != needed {
        let _ = fs::remove_dir_all(to);
        return Err("Hasil pindahan tidak sama dengan aslinya, folder asal tidak disentuh".into());
    }
    fs::remove_dir_all(from).map_err(|e| format!("Sudah dipindahkan, tetapi folder lama gagal dihapus: {e}"))
}

/// Pindahkan `folder` (yang memuat file game) ke pustaka Steam di prefix game.
pub fn organize(game: &Game, folder: &Path, dir_name: &str, appid: &str, all: &[Game], data: &Path, cancel: &dyn Fn() -> bool) -> Result<Game, String> {
    let folder = folder.to_path_buf();
    let rest = game.executable.strip_prefix(&folder).map_err(|_| "File game tidak berada di folder itu".to_string())?.to_path_buf();
    storage::check_folder(&folder, game.id, all, data)?;
    let prefix = runner::prefix_path(game, data);
    let target = common(&prefix).join(folder_name(dir_name));
    if target.exists() {
        return Err(format!("{} sudah ada", target.display()));
    }
    if target.starts_with(&folder) {
        return Err("Folder itu memuat tujuan pindahannya sendiri".into());
    }
    relocate(&folder, &target, cancel)?;
    // Game hasil installer tercatat di registry dengan path lama: tinggalkan tautan.
    if folder.starts_with(&prefix) {
        let _ = symlink(&target, &folder);
    }
    let mut moved = game.clone();
    moved.executable = target.join(rest);
    moved.origin = folder.to_string_lossy().into_owned();
    moved.steam_appid = appid.trim().chars().filter(char::is_ascii_digit).collect();
    write_manifests(&prefix, &moved, &folder_name(dir_name))?;
    Ok(moved)
}

/// Kembalikan ke folder asal.
pub fn restore(game: &Game, data: &Path, cancel: &dyn Fn() -> bool) -> Result<Game, String> {
    let prefix = runner::prefix_path(game, data);
    let rest = game.executable.strip_prefix(common(&prefix)).map_err(|_| "Game ini tidak ada di pustaka Steam".to_string())?;
    let mut parts = rest.components();
    let folder = common(&prefix).join(parts.next().ok_or("Folder game tidak diketahui")?);
    let origin = PathBuf::from(&game.origin);
    if game.origin.is_empty() {
        return Err("Folder asal tidak tercatat".into());
    }
    if fs::symlink_metadata(&origin).is_ok_and(|m| m.file_type().is_symlink()) {
        fs::remove_file(&origin).map_err(|e| e.to_string())?;
    }
    if origin.exists() {
        return Err(format!("{} sudah ada", origin.display()));
    }
    relocate(&folder, &origin, cancel)?;
    let _ = fs::remove_file(steam_dir(&prefix).join(format!("steamapps/appmanifest_{}.acf", game.steam_appid)));
    let mut moved = game.clone();
    moved.executable = origin.join(parts.as_path());
    moved.origin.clear();
    Ok(moved)
}

fn escape(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect::<String>().replace('\\', "\\\\").replace('"', "\\\"")
}

/// Berkas yang dibaca installer mod untuk menemukan game.
pub fn write_manifests(prefix: &Path, game: &Game, dir_name: &str) -> Result<(), String> {
    if game.steam_appid.is_empty() {
        return Ok(());
    }
    let io = |e: std::io::Error| e.to_string();
    let apps = steam_dir(prefix).join("steamapps");
    fs::create_dir_all(&apps).map_err(io)?;
    let id = &game.steam_appid;
    let manifest = format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"Universe\"\t\t\"1\"\n\t\"name\"\t\t\"{}\"\n\t\"StateFlags\"\t\t\"4\"\n\t\"installdir\"\t\t\"{}\"\n}}\n", escape(&game.name), escape(dir_name));
    fs::write(apps.join(format!("appmanifest_{id}.acf")), manifest).map_err(io)?;
    let folders = format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"apps\"\n\t\t{{\n\t\t\t\"{id}\"\t\t\"0\"\n\t\t}}\n\t}}\n}}\n");
    fs::write(apps.join("libraryfolders.vdf"), &folders).map_err(io)?;
    let config = steam_dir(prefix).join("config");
    fs::create_dir_all(&config).map_err(io)?;
    fs::write(config.join("libraryfolders.vdf"), folders).map_err(io)
}

/// Folder yang sering dipakai untuk menaruh mod.
pub fn mod_folders(game: &Game, data: &Path) -> Vec<(&'static str, PathBuf)> {
    let drive = runner::prefix_path(game, data).join("drive_c");
    let user = fs::read_dir(drive.join("users")).into_iter().flatten().flatten().map(|e| e.path()).find(|p| !p.ends_with("Public"));
    let mut found = vec![("Folder game", game.executable.parent().map(Path::to_path_buf).unwrap_or_default())];
    if let Some(user) = user {
        found.push(("Documents", user.join("Documents")));
        found.push(("AppData", user.join("AppData")));
        found.push(("Folder user", user));
    }
    found.push(("Drive C:", drive));
    found.retain(|f| f.1.is_dir());
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_into_steam_layout_and_back() {
        let root = std::env::temp_dir().join(format!("lentera-steam-{}", std::process::id()));
        let data = root.join("data");
        let folder = root.join("unduhan/PZ");
        fs::create_dir_all(folder.join("bin")).unwrap();
        fs::write(folder.join("bin/pz.exe"), "exe").unwrap();
        let game = Game { id: 1, name: "Project Zomboid".into(), executable: folder.join("bin/pz.exe"), ..Default::default() };
        let (appid, dir) = detect(&game.name, &game.executable);
        assert_eq!((appid.as_str(), dir.as_str()), ("108600", "ProjectZomboid"));
        let moved = organize(&game, &folder, &dir, &appid, std::slice::from_ref(&game), &data, &|| false).unwrap();
        assert!(!folder.exists() && moved.executable.is_file() && is_organized(&moved, &data));
        let steam = steam_dir(&data.join("prefixes/1"));
        assert!(fs::read_to_string(steam.join("steamapps/appmanifest_108600.acf")).unwrap().contains("ProjectZomboid"));
        assert!(fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")).unwrap().contains(r"C:\\Program Files (x86)\\Steam"));
        let back = restore(&moved, &data, &|| false).unwrap();
        assert_eq!(back.executable, game.executable);
        assert!(back.executable.is_file());
        assert_eq!(folder_name("A: B/C?."), "A BC");
        fs::remove_dir_all(root).unwrap();
    }
}
