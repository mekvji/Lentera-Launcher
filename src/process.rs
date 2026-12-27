//! Menjalankan game, menghentikan, dan mencatat lama bermain.

use crate::{runner, store::{Game, Runner}};
use std::{fs, os::unix::process::CommandExt, path::{Path, PathBuf}, process::Stdio, sync::mpsc::Sender, thread, time::{Duration, Instant}};

pub struct Running {
    pid: i32,
    /// Dihentikan pengguna, jadi tidak perlu diperbaiki otomatis.
    pub stopped: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub started: Instant,
    wineserver: Option<(PathBuf, PathBuf)>,
}

pub struct Exit {
    pub id: u64,
    pub seconds: u64,
    pub error: Option<String>,
    pub stopped: bool,
}

pub fn log_path(data: &Path, id: u64) -> PathBuf {
    data.join("logs").join(format!("{id}.log"))
}

pub fn launch(game: &Game, data: &Path, tools: &runner::Tools, done: Sender<Exit>, wake: impl FnOnce() + Send + 'static) -> Result<Running, String> {
    // Game tidak ikut batas RAM/CPU milik Lentera.
    let mut cmd = crate::limits::escape(runner::build(game, data, tools)?);
    let resolved = runner::resolve(game, tools)?;
    let io = |e: std::io::Error| e.to_string();
    if resolved != Runner::Native {
        fs::create_dir_all(runner::prefix_path(game, data)).map_err(io)?;
    }
    fs::create_dir_all(data.join("logs")).map_err(io)?;
    let log = fs::File::create(log_path(data, game.id)).map_err(io)?;
    cmd.stdin(Stdio::null())
        .stdout(log.try_clone().map_err(io)?)
        .stderr(log)
        // Grup proses sendiri agar "Hentikan" ikut mematikan proses anaknya.
        .process_group(0);
    let mut child = cmd.spawn().map_err(|e| format!("Gagal menjalankan: {e}"))?;
    let pid = child.id() as i32;
    let started = Instant::now();
    let id = game.id;
    let stopped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let was_stopped = stopped.clone();
    thread::spawn(move || {
        let status = child.wait();
        // Sebagian launcher keluar duluan; tunggu sampai seluruh grup selesai.
        // SAFETY: sinyal 0 hanya memeriksa apakah grup proses masih ada.
        while unsafe { libc::kill(-pid, 0) } == 0 {
            thread::sleep(Duration::from_secs(1));
        }
        let error = match status {
            Ok(s) if s.code().is_some_and(|c| c != 0) => Some(format!("Keluar dengan {s}, cek log")),
            Err(e) => Some(e.to_string()),
            _ => None,
        };
        let _ = done.send(Exit { id, seconds: started.elapsed().as_secs(), error, stopped: was_stopped.load(std::sync::atomic::Ordering::SeqCst) });
        wake();
    });
    let wineserver = match &resolved {
        Runner::Wine(w) => Some((w.with_file_name("wineserver"), runner::prefix_path(game, data))),
        _ => None,
    };
    Ok(Running { pid, started, wineserver, stopped })
}

impl Running {
    pub fn stop(&self) {
        self.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
        // SAFETY: pid negatif mengirim SIGTERM ke grup proses yang kita buat.
        unsafe { libc::kill(-self.pid, libc::SIGTERM) };
        if let Some((server, prefix)) = &self.wineserver
            && let Ok(mut c) = std::process::Command::new(server).arg("-k").env("WINEPREFIX", prefix).spawn() {
                thread::spawn(move || c.wait());
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_then_stop_whole_group() {
        let data = std::env::temp_dir().join(format!("lentera-proc-{}", std::process::id()));
        let game = Game { id: 1, executable: "/bin/sh".into(), args: "-c \"echo halo; sleep 30 & wait\"".into(), ..Default::default() };
        let (tx, rx) = std::sync::mpsc::channel();
        let run = launch(&game, &data, &Default::default(), tx, || {}).unwrap();
        thread::sleep(Duration::from_millis(300));
        run.stop();
        let exit = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(exit.id, 1);
        assert_eq!(fs::read_to_string(log_path(&data, 1)).unwrap().trim(), "halo");
        fs::remove_dir_all(data).unwrap();
    }
}
