//! Cadangan save game: folder pengguna di dalam prefix, ditambah folder pilihan.

use crate::{runner, store::Game};
use std::{fs, io, path::{Path, PathBuf}};

/// Jumlah cadangan yang disimpan per game.
const KEEP: usize = 5;
/// File lebih besar dari ini hampir pasti cache, bukan save.
const MAX_FILE: u64 = 200 << 20;
const SKIP: [&str; 5] = ["temp", "cache", "shadercache", "crashdumps", "microsoft"];

fn dir(data: &Path, id: u64) -> PathBuf {
    data.join("saves").join(id.to_string())
}

/// Pasangan (nama di arsip, folder asli).
fn roots(game: &Game, data: &Path) -> Vec<(PathBuf, PathBuf)> {
    let users = runner::prefix_path(game, data).join("drive_c/users");
    let mut roots = Vec::new();
    for user in fs::read_dir(&users).into_iter().flatten().flatten() {
        // Semua folder nyata milik user: sebagian game (mis. Project Zomboid) menyimpan di luar
        // Documents/AppData. Symlink (mis. Documents → folder home) sengaja dilewati.
        for sub in fs::read_dir(user.path()).into_iter().flatten().flatten() {
            if sub.file_type().is_ok_and(|t| t.is_dir()) {
                roots.push((Path::new("prefix").join(user.file_name()).join(sub.file_name()), sub.path()));
            }
        }
    }
    let extra = Path::new(game.save_dir.trim());
    if !game.save_dir.trim().is_empty() && extra.is_dir() {
        roots.push(("extra".into(), extra.into()));
    }
    roots
}

fn add(tar: &mut tar::Builder<impl io::Write>, name: &Path, path: &Path, count: &mut usize) -> io::Result<()> {
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let inner = name.join(entry.file_name());
        let lower = entry.file_name().to_string_lossy().to_lowercase();
        if kind.is_dir() && !SKIP.contains(&lower.as_str()) {
            add(tar, &inner, &entry.path(), count)?;
        } else if kind.is_file() && entry.metadata()?.len() <= MAX_FILE {
            tar.append_path_with_name(entry.path(), &inner)?;
            *count += 1;
        }
    }
    Ok(())
}

/// Buat cadangan baru. `Ok(None)` = belum ada file save.
pub fn backup(game: &Game, data: &Path) -> Result<Option<PathBuf>, String> {
    let io = |e: io::Error| e.to_string();
    let folder = dir(data, game.id);
    fs::create_dir_all(&folder).map_err(io)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let part = folder.join("baru.part");
    let file = fs::File::create(&part).map_err(io)?;
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(file, flate2::Compression::fast()));
    let mut count = 0;
    for (name, path) in roots(game, data) {
        add(&mut tar, &name, &path, &mut count).map_err(io)?;
    }
    tar.into_inner().and_then(|gz| gz.finish()).map_err(io)?;
    if count == 0 {
        let _ = fs::remove_file(part);
        return Ok(None);
    }
    let done = folder.join(format!("{stamp}.tar.gz"));
    fs::rename(part, &done).map_err(io)?;
    for old in list(data, game.id).into_iter().skip(KEEP) {
        let _ = fs::remove_file(old.path);
    }
    Ok(Some(done))
}

pub struct Backup {
    pub path: PathBuf,
    /// Detik sejak epoch.
    pub when: u64,
    pub size: u64,
}

/// Terbaru dulu.
pub fn list(data: &Path, id: u64) -> Vec<Backup> {
    let mut found: Vec<Backup> = fs::read_dir(dir(data, id))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let millis: u128 = e.file_name().to_str()?.strip_suffix(".tar.gz")?.parse().ok()?;
            Some(Backup { path: e.path(), when: (millis / 1000) as u64, size: e.metadata().ok()?.len() })
        })
        .collect();
    found.sort_by(|a, b| b.path.cmp(&a.path));
    found
}

/// Kembalikan cadangan. Keadaan sekarang dicadangkan lebih dulu.
pub fn restore(game: &Game, data: &Path, archive: &Path) -> Result<(), String> {
    let io = |e: io::Error| e.to_string();
    let content = fs::read(archive).map_err(io)?;
    backup(game, data)?;
    let users = runner::prefix_path(game, data).join("drive_c/users");
    let extra = PathBuf::from(game.save_dir.trim());
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(&content[..]));
    for entry in tar.entries().map_err(io)? {
        let mut entry = entry.map_err(io)?;
        let path = entry.path().map_err(io)?.into_owned();
        let (base, rest) = match (path.strip_prefix("prefix"), path.strip_prefix("extra")) {
            (Ok(rest), _) => (&users, rest.to_path_buf()),
            (_, Ok(rest)) if !game.save_dir.trim().is_empty() => (&extra, rest.to_path_buf()),
            _ => continue,
        };
        if !entry.header().entry_type().is_file() || !rest.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
            continue;
        }
        let target = base.join(rest);
        // Jangan menulis lewat symlink ke luar folder.
        if target.ancestors().take_while(|p| p.starts_with(base)).any(|p| fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())) {
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        entry.unpack(&target).map_err(io)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_and_restore_saves() {
        let data = std::env::temp_dir().join(format!("lentera-saves-{}", std::process::id()));
        let game = Game { id: 1, ..Default::default() };
        assert!(backup(&game, &data).unwrap().is_none());
        let save = data.join("prefixes/1/drive_c/users/steamuser/AppData/Roaming/G/slot1.sav");
        fs::create_dir_all(save.parent().unwrap()).unwrap();
        fs::write(&save, "level 1").unwrap();
        let first = backup(&game, &data).unwrap().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        fs::write(&save, "rusak").unwrap();
        restore(&game, &data, &first).unwrap();
        assert_eq!(fs::read_to_string(&save).unwrap(), "level 1");
        for _ in 0..8 {
            std::thread::sleep(std::time::Duration::from_millis(3));
            backup(&game, &data).unwrap();
        }
        assert_eq!(list(&data, 1).len(), KEEP);
        fs::remove_dir_all(data).unwrap();
    }
}
