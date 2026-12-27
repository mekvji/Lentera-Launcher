//! Pasang game dari file ISO: mount, cari installer, temukan program hasil pasang.

use std::{fs, path::{Path, PathBuf}, process::Command};

fn output(cmd: &mut Command) -> Result<String, String> {
    let out = cmd.output().map_err(|e| format!("{:?}: {e}", cmd.get_program()))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// ISO yang sedang dibuka. Dilepas/dibersihkan otomatis saat di-drop.
pub struct Disc {
    pub root: PathBuf,
    device: Option<String>,
}

impl Disc {
    /// Mount lewat udisks (tanpa root); bila gagal, ekstrak dengan 7z.
    pub fn open(iso: &Path, scratch: &Path) -> Result<Self, String> {
        match Self::mount(iso) {
            Ok(disc) => Ok(disc),
            Err(mount_error) => {
                let _ = fs::remove_dir_all(scratch);
                fs::create_dir_all(scratch).map_err(|e| e.to_string())?;
                let mut out = std::ffi::OsString::from("-o");
                out.push(scratch);
                output(Command::new("7z").args(["x", "-y"]).arg(out).arg("--").arg(iso))
                    .map_err(|e| format!("ISO tidak bisa dibuka. udisks: {mount_error}; 7z: {e}"))?;
                Ok(Disc { root: scratch.into(), device: None })
            }
        }
    }

    fn mount(iso: &Path) -> Result<Self, String> {
        let text = output(Command::new("udisksctl").args(["loop-setup", "--read-only", "--no-user-interaction", "--file"]).arg(iso))?;
        let device = text.trim().trim_end_matches('.').rsplit(' ').next().unwrap_or_default().to_string();
        let mounted = output(Command::new("udisksctl").args(["mount", "--no-user-interaction", "-b", &device]));
        // Desktop bisa sudah me-mount otomatis, jadi titik mount dibaca dari /proc/mounts.
        let mounts = fs::read_to_string("/proc/mounts").unwrap_or_default();
        match mount_point(&mounts, &device) {
            Some(root) => Ok(Disc { root, device: Some(device) }),
            None => {
                let _ = output(Command::new("udisksctl").args(["loop-delete", "-b", &device]));
                Err(mounted.err().unwrap_or_else(|| "titik mount tidak ditemukan".into()))
            }
        }
    }
}

impl Drop for Disc {
    fn drop(&mut self) {
        match &self.device {
            Some(d) => {
                let _ = output(Command::new("udisksctl").args(["unmount", "--no-user-interaction", "-b", d]));
                let _ = output(Command::new("udisksctl").args(["loop-delete", "--no-user-interaction", "-b", d]));
            }
            None => {
                let _ = fs::remove_dir_all(&self.root);
            }
        }
    }
}

fn mount_point(mounts: &str, device: &str) -> Option<PathBuf> {
    mounts.lines().find_map(|l| {
        let mut f = l.split(' ');
        (f.next()? == device).then(|| f.next().map(|p| p.replace("\\040", " ").into()))?
    })
}

fn child_ignore_case(dir: &Path, name: &str) -> Option<PathBuf> {
    fs::read_dir(dir).ok()?.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name)).map(|e| e.path())
}

/// Installer menurut autorun.inf, lalu nama yang umum.
pub fn find_installer(root: &Path) -> Option<PathBuf> {
    if let Some(inf) = child_ignore_case(root, "autorun.inf") {
        let text = String::from_utf8_lossy(&fs::read(inf).unwrap_or_default()).into_owned();
        let target = text.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            k.trim().eq_ignore_ascii_case("open").then(|| v.trim().trim_matches('"').replace('\\', "/"))
        });
        if let Some(target) = target {
            let mut path = root.to_path_buf();
            let found = target.split('/').filter(|p| !p.is_empty() && *p != "." && *p != "..").all(|part| {
                child_ignore_case(&path, part).map(|p| path = p).is_some()
            });
            if found && path.is_file() {
                return Some(path);
            }
        }
    }
    ["setup.exe", "install.exe", "setup.msi"].iter().find_map(|n| child_ignore_case(root, n))
}

/// Semua .exe yang kemungkinan game, terbesar dulu.
pub fn find_games(dir: &Path) -> Vec<PathBuf> {
    const SKIP_DIRS: [&str; 6] = ["windows", "common files", "internet explorer", "windows media player", "windows nt", "temp"];
    const SKIP_FILES: [&str; 8] = ["unins", "setup", "install", "redist", "dxwebsetup", "dotnet", "crash", "iexplore"];
    let mut found: Vec<(u64, PathBuf)> = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            // file_type() tidak mengikuti symlink, jadi tidak keluar dari folder.
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() && depth < 6 && !SKIP_DIRS.contains(&name.as_str()) {
                stack.push((entry.path(), depth + 1));
            } else if kind.is_file() && name.ends_with(".exe") && !SKIP_FILES.iter().any(|s| name.contains(s)) {
                found.push((entry.metadata().map_or(0, |m| m.len()), entry.path()));
            }
        }
    }
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().map(|f| f.1).collect()
}

pub fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if entry.file_type()?.is_file() {
            fs::copy(entry.path(), &target)?;
            // File dari disc bersifat read-only; game perlu bisa menulis.
            let mut perm = fs::metadata(&target)?.permissions();
            std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
            fs::set_permissions(&target, perm)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_installer_and_game() {
        let d = std::env::temp_dir().join(format!("lentera-iso-{}", std::process::id()));
        let write = |p: &str, n: usize| {
            let p = d.join(p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, vec![0; n]).unwrap();
        };
        write("disc/AUTORUN.INF", 0);
        fs::write(d.join("disc/AUTORUN.INF"), "[autorun]\r\nOPEN=BIN\\Start.exe\r\n").unwrap();
        write("disc/bin/start.exe", 1);
        assert_eq!(find_installer(&d.join("disc")).unwrap(), d.join("disc/bin/start.exe"));

        write("c/windows/notepad.exe", 99);
        write("c/Program Files/G/unins000.exe", 50);
        write("c/Program Files/G/tool.exe", 5);
        write("c/Program Files/G/game.exe", 20);
        let games = find_games(&d.join("c"));
        assert_eq!(games.len(), 2);
        assert!(games[0].ends_with("game.exe"));
        assert_eq!(mount_point("/dev/loop3 /media/a/My\\040Disc udf ro 0 0", "/dev/loop3").unwrap(), Path::new("/media/a/My Disc"));
        fs::remove_dir_all(d).unwrap();
    }
}
