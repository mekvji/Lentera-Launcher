//! Batas RAM dan CPU untuk aplikasi Lentera sendiri. Game dan Steam tidak ikut dibatasi.

use crate::settings::Settings;
use std::{os::unix::process::CommandExt, path::Path, process::{Command, Stdio}, sync::OnceLock};

const MARK: &str = "LENTERA_LIMITED";
/// Jatah CPU asli, untuk dikembalikan pada proses game.
static ORIGINAL_CPUS: OnceLock<libc::cpu_set_t> = OnceLock::new();

/// Apakah systemd bisa membuat scope pengguna (dibutuhkan untuk batas RAM).
pub fn ram_supported() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        Command::new("systemd-run")
            .args(["--user", "--scope", "--quiet", "--collect", "--", "true"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

/// RAM yang sedang dipakai proses Lentera (MB).
pub fn used_mb() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status.lines().find_map(|l| l.strip_prefix("VmRSS:")?.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) / 1024
}

fn limit_cpus(count: usize) {
    // SAFETY: cpu_set_t adalah data polos; hanya proses ini yang diubah.
    unsafe {
        let mut current: libc::cpu_set_t = std::mem::zeroed();
        if libc::sched_getaffinity(0, size_of::<libc::cpu_set_t>(), &mut current) != 0 {
            return;
        }
        let _ = ORIGINAL_CPUS.set(current);
        let mut limited: libc::cpu_set_t = std::mem::zeroed();
        let mut taken = 0;
        for cpu in 0..libc::CPU_SETSIZE as usize {
            if taken < count && libc::CPU_ISSET(cpu, &current) {
                libc::CPU_SET(cpu, &mut limited);
                taken += 1;
            }
        }
        if taken > 0 {
            libc::sched_setaffinity(0, size_of::<libc::cpu_set_t>(), &limited);
        }
    }
}

/// Dipanggil paling awal, sebelum ada thread. Batas RAM diterapkan dengan
/// menjalankan ulang diri sendiri di dalam scope systemd.
pub fn apply_at_start(data: &Path) {
    let s = Settings::load(data);
    if s.limit_ram_mb > 0 && std::env::var_os(MARK).is_none() && ram_supported()
        && let Ok(exe) = std::env::current_exe()
    {
        // MemoryHigh hanya memperlambat bila terlampaui, tidak mematikan aplikasi.
        let error = Command::new("systemd-run")
            .args(["--user", "--scope", "--quiet", "--collect", "-p", &format!("MemoryHigh={}M", s.limit_ram_mb), "--"])
            .arg(exe)
            .args(std::env::args_os().skip(1))
            .env(MARK, "1")
            .exec();
        eprintln!("batas RAM tidak diterapkan: {error}");
    }
    if s.limit_cpu > 0 {
        limit_cpus(s.limit_cpu as usize);
    }
}

fn wrap(cmd: Command) -> Command {
    let mut out = Command::new("systemd-run");
    out.args(["--user", "--scope", "--quiet", "--collect", "--"]).arg(cmd.get_program()).args(cmd.get_args());
    for (key, value) in cmd.get_envs() {
        match value {
            Some(v) => out.env(key, v),
            None => out.env_remove(key),
        };
    }
    if let Some(dir) = cmd.get_current_dir() {
        out.current_dir(dir);
    }
    out
}

/// Keluarkan sebuah proses dari batas milik Lentera.
pub fn escape(cmd: Command) -> Command {
    let mut cmd = if std::env::var_os(MARK).is_some() { wrap(cmd) } else { cmd };
    if let Some(set) = ORIGINAL_CPUS.get().copied() {
        // SAFETY: sched_setaffinity aman dipanggil antara fork dan exec.
        unsafe {
            cmd.pre_exec(move || {
                libc::sched_setaffinity(0, size_of::<libc::cpu_set_t>(), &set);
                Ok(())
            });
        }
    }
    cmd
}

/// Jalankan Lentera baru dengan batas sesuai pengaturan terkini.
pub fn restart() -> Result<(), String> {
    let program = std::env::var_os("APPIMAGE").map(Into::into).or_else(|| std::env::current_exe().ok()).ok_or("Lokasi Lentera tidak diketahui")?;
    let mut cmd = escape(Command::new::<std::path::PathBuf>(program));
    cmd.env_remove(MARK);
    cmd.spawn().map(|_| ()).map_err(|e| format!("Gagal memulai ulang: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_keeps_command_env_and_folder() {
        let mut cmd = Command::new("wine");
        cmd.arg("game.exe").env("WINEPREFIX", "/p").env_remove("LD_PRELOAD").current_dir("/g");
        let out = wrap(cmd);
        let args: Vec<_> = out.get_args().collect();
        assert_eq!(&args[args.len() - 2..], ["wine", "game.exe"]);
        assert_eq!(out.get_envs().count(), 2);
        assert_eq!(out.get_current_dir(), Some(Path::new("/g")));
    }
}
