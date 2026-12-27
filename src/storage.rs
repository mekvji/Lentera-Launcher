//! Ukuran folder, pembersihan, dan pemindahan game.

use crate::{runner, store::Game};
use std::{fs, io, os::unix::fs::symlink, path::{Path, PathBuf}};

/// Ukuran semua file biasa; symlink tidak diikuti (prefix Wine menautkan ke `/`).
pub fn size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if meta.is_dir() {
        fs::read_dir(path).map_or(0, |d| d.flatten().map(|e| size(&e.path())).sum())
    } else if meta.is_file() {
        meta.len()
    } else {
        0
    }
}

pub fn human(bytes: u64) -> String {
    let gb = bytes as f64 / (1u64 << 30) as f64;
    if gb >= 1.0 { format!("{gb:.1} GB") } else { format!("{:.0} MB", bytes as f64 / (1u64 << 20) as f64) }
}

/// Ruang kosong pada disk yang memuat `path` (atau folder terdekat yang ada).
pub fn free_space(path: &Path) -> Option<u64> {
    let existing = path.ancestors().find(|p| p.exists())?;
    let c = std::ffi::CString::new(std::os::unix::ffi::OsStrExt::as_bytes(existing.as_os_str())).ok()?;
    // SAFETY: statvfs hanya mengisi struct yang kita sediakan; path diakhiri NUL.
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(c.as_ptr(), &mut s) == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
    }
}

/// Salin pohon folder, mempertahankan symlink dan izin file.
pub fn copy_tree(from: &Path, to: &Path, cancel: &dyn Fn() -> bool) -> io::Result<()> {
    if cancel() {
        return Err(io::Error::other("dibatalkan"));
    }
    let meta = fs::symlink_metadata(from)?;
    if meta.file_type().is_symlink() {
        symlink(fs::read_link(from)?, to)
    } else if meta.is_dir() {
        fs::create_dir(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()), cancel)?;
        }
        Ok(())
    } else if meta.is_file() {
        fs::copy(from, to).map(|_| ())
    } else {
        Ok(())
    }
}

/// Apa yang akan dipindahkan untuk sebuah game.
#[derive(Debug, PartialEq)]
pub enum Source {
    /// Seluruh prefix (game dipasang di dalamnya).
    Prefix(PathBuf),
    Folder(PathBuf),
}

/// Tentukan folder yang aman dipindahkan.
pub fn move_source(game: &Game, all: &[Game], data: &Path) -> Result<Source, String> {
    if game.from_steam {
        return Err("Game ini dikelola Steam. Pindahkan lewat Steam.".into());
    }
    let prefix = runner::prefix_path(game, data);
    let source = if game.executable.starts_with(&prefix) {
        Source::Prefix(prefix)
    } else {
        Source::Folder(game.executable.parent().ok_or("Folder game tidak diketahui")?.into())
    };
    let (Source::Prefix(dir) | Source::Folder(dir)) = &source;
    if matches!(source, Source::Folder(_)) {
        check_folder(dir, game.id, all, data)?;
    }
    Ok(source)
}

/// Tolak folder yang terlalu luas atau dipakai game lain.
pub fn check_folder(dir: &Path, id: u64, all: &[Game], data: &Path) -> Result<(), String> {
    let dir = dir.canonicalize().map_err(|e| format!("{}: {e}", dir.display()))?;
    let home = dirs::home_dir();
    let shared = [home.clone(), dirs::download_dir(), dirs::desktop_dir(), dirs::document_dir()];
    let too_wide = dir.parent().is_none()
        || home.as_ref().is_some_and(|h| h.starts_with(&dir))
        || data.starts_with(&dir)
        || shared.iter().flatten().any(|s| *s == dir)
        // drive_c atau prefix utuh, bukan folder game.
        || dir.join("windows").is_dir()
        || dir.join("drive_c").is_dir();
    if too_wide {
        return Err(format!("{} adalah folder umum. Taruh game di foldernya sendiri dulu.", dir.display()));
    }
    if all.iter().any(|g| g.id != id && (g.executable.starts_with(&dir) || (!g.prefix.is_empty() && runner::prefix_path(g, data).starts_with(&dir)))) {
        return Err("Folder ini juga dipakai game lain".into());
    }
    Ok(())
}

/// Salin ke `target_parent`, lalu arahkan `game` ke sana. Folder lama tidak dihapus di sini.
pub fn move_game(game: &Game, source: &Source, target_parent: &Path, cancel: &dyn Fn() -> bool) -> Result<(Game, PathBuf), String> {
    let (Source::Prefix(old) | Source::Folder(old)) = source;
    if target_parent.starts_with(old) {
        return Err("Tujuan berada di dalam folder yang dipindahkan".into());
    }
    let name = match source {
        Source::Prefix(_) => format!("lentera-prefix-{}", game.id),
        Source::Folder(_) => old.file_name().ok_or("Nama folder tidak diketahui")?.to_string_lossy().into_owned(),
    };
    let new = target_parent.join(name);
    if new.exists() {
        return Err(format!("{} sudah ada", new.display()));
    }
    let needed = size(old);
    if free_space(target_parent).is_some_and(|free| free < needed + (256 << 20)) {
        return Err(format!("Ruang tujuan kurang, butuh {}", human(needed)));
    }
    if let Err(e) = copy_tree(old, &new, cancel) {
        let _ = fs::remove_dir_all(&new);
        return Err(format!("Gagal menyalin: {e}"));
    }
    let mut moved = game.clone();
    if let Ok(rest) = game.executable.strip_prefix(old) {
        moved.executable = new.join(rest);
    }
    if let Source::Prefix(_) = source {
        moved.prefix = new.to_string_lossy().into_owned();
    }
    Ok((moved, old.clone()))
}

/// Folder prefix yang tidak lagi dipakai game mana pun.
pub fn orphan_prefixes(all: &[Game], data: &Path) -> Vec<PathBuf> {
    let used: Vec<PathBuf> = all.iter().map(|g| runner::prefix_path(g, data)).collect();
    fs::read_dir(data.join("prefixes"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().parse::<u64>().is_ok()) && !used.contains(p))
        .collect()
}

/// Sisa sementara yang selalu aman dihapus saat tidak ada pekerjaan berjalan.
pub fn temp_paths(data: &Path) -> Vec<PathBuf> {
    ["logs", "iso", "discs", "tools/umu.tmp", "tools/proton.tmp", "tools/umu.part", "tools/proton.part"].iter().map(|p| data.join(p)).filter(|p| p.exists()).collect()
}

pub fn remove(path: &Path) {
    let _ = if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_prefix_keeping_symlinks_and_guards_shared_folders() {
        let root = std::env::temp_dir().join(format!("lentera-move-{}", std::process::id()));
        let data = root.join("data");
        let exe = data.join("prefixes/1/drive_c/G/g.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, "x").unwrap();
        symlink("/", data.join("prefixes/1/z")).unwrap();
        fs::create_dir_all(root.join("disk2")).unwrap();
        let game = Game { id: 1, executable: exe, ..Default::default() };
        assert_eq!(size(&data.join("prefixes/1")), 1);
        let source = move_source(&game, std::slice::from_ref(&game), &data).unwrap();
        let (moved, old) = move_game(&game, &source, &root.join("disk2"), &|| false).unwrap();
        assert!(moved.executable.is_file() && moved.prefix.ends_with("lentera-prefix-1") && old.exists());
        assert!(fs::symlink_metadata(Path::new(&moved.prefix).join("z")).unwrap().file_type().is_symlink());
        assert_eq!(orphan_prefixes(&[moved], &data), [data.join("prefixes/1")]);

        let loose = Game { id: 2, executable: root.join("a.exe"), ..Default::default() };
        let other = Game { id: 3, executable: root.join("sub/b.exe"), ..Default::default() };
        fs::write(&loose.executable, "").unwrap();
        assert!(move_source(&loose, &[loose.clone(), other], &data).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
