//! Efek suara disintesis sendiri (tanpa file aset), diputar lewat pemutar sistem.

use crate::runner::find_in_path;
use std::{f32::consts::TAU, fs, path::{Path, PathBuf}, process::{Child, Command, Stdio}, thread};

const RATE: f32 = 44_100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fx {
    Intro,
    Hover,
    Click,
    Launch,
    Success,
    Error,
}

const ALL: [Fx; 6] = [Fx::Intro, Fx::Hover, Fx::Click, Fx::Launch, Fx::Success, Fx::Error];

/// Tambahkan satu nada ke `out`: mulai di `at` detik, meluruh eksponensial.
fn tone(out: &mut [f32], at: f32, len: f32, freq: f32, gain: f32, decay: f32) {
    for i in 0..(len * RATE) as usize {
        let t = i as f32 / RATE;
        let Some(s) = out.get_mut((at * RATE) as usize + i) else { break };
        let env = (t / 0.008).min(1.0) * (-t * decay).exp() * ((len - t) / 0.02).clamp(0.0, 1.0);
        *s += ((TAU * freq * t).sin() + 0.25 * (TAU * freq * 2.01 * t).sin()) * gain * env;
    }
}

/// Desis tersaring: gesekan korek dan hembusan api.
fn noise(out: &mut [f32], at: f32, len: f32, gain: f32, smooth: f32) {
    let (mut seed, mut low) = (0x2545_F491u32, 0.0);
    for i in 0..(len * RATE) as usize {
        let p = i as f32 / (len * RATE);
        let Some(s) = out.get_mut((at * RATE) as usize + i) else { break };
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        low += ((seed as f32 / u32::MAX as f32) * 2.0 - 1.0 - low) * smooth;
        *s += low * gain * (p * std::f32::consts::PI).sin().powi(2);
    }
}

pub fn synth(fx: Fx) -> Vec<f32> {
    let secs = match fx {
        Fx::Intro => 3.4,
        Fx::Hover => 0.06,
        Fx::Click => 0.12,
        Fx::Launch => 0.9,
        Fx::Success => 0.6,
        Fx::Error => 0.4,
    };
    let mut o = vec![0.0; (secs * RATE) as usize];
    match fx {
        // Waktunya mengikuti animasi splash: korek 0.8s, api 1.2s, judul 1.8s.
        Fx::Intro => {
            tone(&mut o, 0.0, 1.4, 73.4, 0.18, 1.0);
            noise(&mut o, 0.8, 0.22, 0.7, 0.6);
            noise(&mut o, 1.0, 0.9, 0.9, 0.08);
            for (i, f) in [293.7, 440.0, 554.4, 659.3].into_iter().enumerate() {
                tone(&mut o, 1.2 + i as f32 * 0.07, 2.0, f, 0.13, 1.6);
            }
            for (i, f) in [1174.7, 1318.5, 1760.0, 2349.3].into_iter().enumerate() {
                tone(&mut o, 1.8 + i as f32 * 0.13, 0.7, f, 0.06, 6.0);
            }
        }
        Fx::Hover => tone(&mut o, 0.0, 0.06, 1450.0, 0.08, 60.0),
        Fx::Click => {
            tone(&mut o, 0.0, 0.1, 660.0, 0.2, 35.0);
            tone(&mut o, 0.02, 0.1, 990.0, 0.12, 35.0);
        }
        Fx::Launch => {
            noise(&mut o, 0.0, 0.7, 0.8, 0.12);
            for (i, f) in [392.0, 523.3, 659.3, 784.0].into_iter().enumerate() {
                tone(&mut o, i as f32 * 0.09, 0.6, f, 0.16, 5.0);
            }
        }
        Fx::Success => {
            tone(&mut o, 0.0, 0.4, 784.0, 0.18, 8.0);
            tone(&mut o, 0.12, 0.48, 1046.5, 0.18, 7.0);
        }
        Fx::Error => {
            tone(&mut o, 0.0, 0.18, 233.1, 0.3, 9.0);
            tone(&mut o, 0.17, 0.22, 174.6, 0.3, 9.0);
        }
    }
    o
}

fn wav(samples: &[f32], volume: f32) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend(b"RIFF");
    b.extend((36 + data).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend([1u16, 1].iter().flat_map(|v| v.to_le_bytes()));
    b.extend((RATE as u32).to_le_bytes());
    b.extend((RATE as u32 * 2).to_le_bytes());
    b.extend([2u16, 16].iter().flat_map(|v| v.to_le_bytes()));
    b.extend(b"data");
    b.extend(data.to_le_bytes());
    for s in samples {
        b.extend(((s * volume).clamp(-1.0, 1.0) * i16::MAX as f32).to_le_bytes_i16());
    }
    b
}

trait ToI16 {
    fn to_le_bytes_i16(self) -> [u8; 2];
}

impl ToI16 for f32 {
    fn to_le_bytes_i16(self) -> [u8; 2] {
        (self as i16).to_le_bytes()
    }
}

pub struct Sounds {
    dir: PathBuf,
    player: Option<PathBuf>,
    enabled: bool,
    /// Kategori: intro, antarmuka (sorot/klik), kejadian.
    pub categories: [bool; 3],
}

impl Sounds {
    pub fn new(data: &Path, enabled: bool, volume: f32) -> Self {
        let player = ["pw-play", "paplay", "aplay"].iter().find_map(|p| find_in_path(p));
        let mut sounds = Sounds { dir: data.join("sounds"), player, enabled, categories: [true; 3] };
        sounds.configure(enabled, volume);
        sounds
    }

    /// Volume ditanam ke file WAV supaya sama di semua pemutar.
    pub fn configure(&mut self, enabled: bool, volume: f32) {
        self.enabled = enabled && fs::create_dir_all(&self.dir).is_ok();
        if self.enabled {
            for fx in ALL {
                let _ = fs::write(self.path(fx), wav(&synth(fx), volume));
            }
        }
    }

    pub fn available(&self) -> bool {
        self.player.is_some()
    }

    fn path(&self, fx: Fx) -> PathBuf {
        self.dir.join(format!("{fx:?}.wav"))
    }

    fn spawn(&self, fx: Fx) -> Option<Child> {
        let category = match fx {
            Fx::Intro => 0,
            Fx::Hover | Fx::Click => 1,
            _ => 2,
        };
        let player = self.player.as_ref().filter(|_| self.enabled && self.categories[category])?;
        Command::new(player).arg(self.path(fx)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()
    }

    pub fn play(&self, fx: Fx) {
        if let Some(mut child) = self.spawn(fx) {
            thread::spawn(move || child.wait());
        }
    }

    /// Untuk suara intro yang perlu bisa dihentikan saat splash dilewati.
    pub fn play_stoppable(&self, fx: Fx) -> Option<Child> {
        self.spawn(fx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_audible_valid_and_not_clipping() {
        for fx in ALL {
            let s = synth(fx);
            let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.05 && peak <= 1.0, "{fx:?} {peak}");
            let w = wav(&s, 1.0);
            assert_eq!(&w[..4], b"RIFF");
            assert_eq!(w.len(), 44 + s.len() * 2);
        }
    }
}
