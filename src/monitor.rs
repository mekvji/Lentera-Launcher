//! Sampel CPU/GPU/RAM/suhu selama bermain, laporan sesi, dan riwayat bermain.

use serde::{Deserialize, Serialize};
use std::{fs, path::Path, process::Command, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}, thread, time::Duration};

#[derive(Clone, Copy, Default)]
pub struct Sample {
    /// Persen.
    pub cpu: f32,
    pub ram_free_gb: f32,
    pub temp: Option<f32>,
    pub gpu: Option<f32>,
}

/// Paling lama satu jam sampel terakhir.
const LIMIT: usize = 3600;

pub struct Monitor {
    samples: Arc<Mutex<Vec<Sample>>>,
    stop: Arc<AtomicBool>,
}

fn read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// (waktu sibuk, waktu total) dari baris "cpu" di /proc/stat.
fn cpu_times(stat: &str) -> (u64, u64) {
    let v: Vec<u64> = stat.lines().next().unwrap_or_default().split_whitespace().skip(1).take(8).filter_map(|n| n.parse().ok()).collect();
    let total: u64 = v.iter().sum();
    let idle = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
    (total - idle, total)
}

pub fn ram_free_gb() -> f32 {
    let kb = read("/proc/meminfo").lines().find_map(|l| l.strip_prefix("MemAvailable:")?.split_whitespace().next()?.parse::<f32>().ok());
    kb.unwrap_or(0.0) / 1_048_576.0
}

fn temperature() -> Option<f32> {
    let zones = fs::read_dir("/sys/class/thermal").ok()?.flatten().filter_map(|e| fs::read_to_string(e.path().join("temp")).ok());
    zones.filter_map(|t| t.trim().parse::<f32>().ok()).map(|t| t / 1000.0).filter(|t| (1.0..150.0).contains(t)).reduce(f32::max)
}

/// AMD lewat sysfs, NVIDIA lewat nvidia-smi. Intel tidak menyediakan angka ini.
fn gpu_busy() -> Option<f32> {
    let sysfs = (0..4).find_map(|i| read(&format!("/sys/class/drm/card{i}/device/gpu_busy_percent")).trim().parse().ok());
    sysfs.or_else(|| {
        let out = Command::new("nvidia-smi").args(["--query-gpu=utilization.gpu", "--format=csv,noheader,nounits"]).output().ok()?;
        String::from_utf8_lossy(&out.stdout).lines().next()?.trim().parse().ok()
    })
}

impl Monitor {
    pub fn start() -> Self {
        let (samples, stop) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
        let (out, done) = (samples.clone(), stop.clone());
        thread::spawn(move || {
            let mut last = cpu_times(&read("/proc/stat"));
            while !done.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_secs(1));
                let now = cpu_times(&read("/proc/stat"));
                let total = now.1.saturating_sub(last.1).max(1);
                let cpu = 100.0 * now.0.saturating_sub(last.0) as f32 / total as f32;
                last = now;
                let sample = Sample { cpu, ram_free_gb: ram_free_gb(), temp: temperature(), gpu: gpu_busy() };
                if let Ok(mut all) = out.lock() {
                    if all.len() >= LIMIT {
                        all.remove(0);
                    }
                    all.push(sample);
                }
            }
        });
        Monitor { samples, stop }
    }

    pub fn samples(&self) -> Vec<Sample> {
        self.samples.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

pub struct Report {
    pub seconds: u64,
    pub cpu: f32,
    pub ram_min: f32,
    pub temp_max: Option<f32>,
    pub gpu: Option<f32>,
    pub advice: Vec<&'static str>,
}

fn average(values: impl Iterator<Item = f32>) -> Option<f32> {
    let (sum, n) = values.fold((0.0, 0), |(s, n), v| (s + v, n + 1));
    (n > 0).then(|| sum / n as f32)
}

pub fn report(samples: &[Sample], seconds: u64) -> Report {
    let cpu = average(samples.iter().map(|s| s.cpu)).unwrap_or(0.0);
    let ram_min = samples.iter().map(|s| s.ram_free_gb).reduce(f32::min).unwrap_or(0.0);
    let temp_max = samples.iter().filter_map(|s| s.temp).reduce(f32::max);
    let gpu = average(samples.iter().filter_map(|s| s.gpu));
    let mut advice = Vec::new();
    if seconds < 20 {
        advice.push("Game tertutup sangat cepat. Coba \"Game tidak jalan?\" di Alat game.");
    }
    if !samples.is_empty() {
        if ram_min < 1.0 {
            advice.push("RAM hampir habis. Tutup browser dan aplikasi lain.");
        }
        if temp_max.is_some_and(|t| t >= 90.0) {
            advice.push("Suhu sangat tinggi, perangkat kemungkinan menurunkan kecepatan. Batasi FPS dan cek pendingin.");
        }
        if gpu.is_some_and(|g| g >= 95.0) {
            advice.push("GPU bekerja penuh. Turunkan resolusi atau grafik, atau nyalakan FSR.");
        }
        if cpu >= 90.0 {
            advice.push("CPU bekerja penuh. Turunkan jarak pandang dan jumlah objek di game.");
        }
    }
    if advice.is_empty() {
        advice.push("Tidak ada masalah yang terlihat.");
    }
    Report { seconds, cpu, ram_min, temp_max, gpu, advice }
}

// ---------- Riwayat bermain ----------

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct Session {
    pub game: u64,
    /// Detik sejak epoch.
    pub start: u64,
    pub seconds: u64,
}

pub fn sessions(data: &Path) -> Vec<Session> {
    fs::read(data.join("sessions.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn record(data: &Path, session: Session) {
    let mut all = sessions(data);
    all.push(session);
    let skip = all.len().saturating_sub(3000);
    if let Ok(json) = serde_json::to_vec(&all[skip..]) {
        let _ = fs::write(data.join("sessions.json"), json);
    }
}

/// Detik bermain untuk 7 hari terakhir; indeks 6 = 24 jam terakhir.
pub fn week(sessions: &[Session], now: u64) -> [u64; 7] {
    let mut days = [0; 7];
    for s in sessions {
        let ago = now.saturating_sub(s.start) / 86_400;
        if ago < 7 {
            days[6 - ago as usize] += s.seconds;
        }
    }
    days
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_and_week() {
        assert_eq!(cpu_times("cpu 10 0 10 70 10 0 0 0 5 5\ncpu0 1"), (20, 100));
        let hot = Sample { cpu: 50.0, ram_free_gb: 0.5, temp: Some(95.0), gpu: None };
        assert_eq!(report(&[hot], 600).advice.len(), 2);
        assert_eq!(report(&[], 600).advice.len(), 1);
        let s = |start| Session { game: 1, start, seconds: 60 };
        let now = 10 * 86_400;
        assert_eq!(week(&[s(now - 10), s(now - 86_400 * 2 - 1), s(0)], now), [0, 0, 0, 0, 60, 0, 60]);
    }
}
