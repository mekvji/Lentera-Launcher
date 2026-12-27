//! Pengaturan global (settings.json).

use crate::{store::{Runner, Tweaks}, views::Sort};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sounds: bool,
    pub volume: f32,
    pub splash: bool,
    pub animations: bool,
    pub ui_scale: f32,
    /// Environment untuk semua game, satu `KUNCI=nilai` per baris.
    pub global_env: String,
    pub defaults: Tweaks,
    pub gamemode_all: bool,
    pub mangohud_all: bool,
    pub default_runner: Runner,
    pub minimize_on_launch: bool,
    pub intro_sound: bool,
    pub ui_sounds: bool,
    pub event_sounds: bool,
    pub anim_speed: f32,
    pub anim_bounce: f32,
    pub accent: u8,
    pub card_width: f32,
    pub sidebar: bool,
    pub recent_shelf: bool,
    pub show_hidden: bool,
    pub auto_directx: bool,
    pub auto_repair: bool,
    pub default_sort: Sort,
    /// Cadangkan save setiap game ditutup.
    pub auto_backup: bool,
    /// 0 = Indonesia, 1 = English.
    pub language: u8,
    /// Batas untuk aplikasi Lentera (0 = tanpa batas).
    pub limit_ram_mb: u32,
    pub limit_cpu: u32,
    /// Sisi terpanjang sampul/banner saat dimuat ke memori.
    pub image_size: u32,
    /// App ID Steam yang dihapus pengguna dari Lentera.
    pub steam_ignored: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            sounds: true,
            volume: 0.6,
            splash: true,
            animations: true,
            ui_scale: 1.0,
            global_env: String::new(),
            defaults: Tweaks::default(),
            gamemode_all: false,
            mangohud_all: false,
            default_runner: Runner::Auto,
            minimize_on_launch: false,
            intro_sound: true,
            ui_sounds: true,
            event_sounds: true,
            anim_speed: 1.0,
            anim_bounce: 0.3,
            accent: 0,
            card_width: 160.0,
            sidebar: true,
            recent_shelf: true,
            show_hidden: false,
            auto_directx: true,
            auto_repair: true,
            default_sort: Sort::Name,
            auto_backup: true,
            language: 0,
            limit_ram_mb: 0,
            limit_cpu: 0,
            image_size: 1600,
            steam_ignored: Vec::new(),
        }
    }
}

impl Settings {
    /// Kembalikan hanya pengaturan milik satu kategori (urutan menu Pengaturan).
    pub fn reset_category(&mut self, category: usize) {
        let d = Settings::default();
        macro_rules! restore {
            ($($field:ident),*) => {{ $(self.$field = d.$field;)* }};
        }
        match category {
            0 => restore!(splash, minimize_on_launch, ui_scale, auto_backup, language),
            1 => restore!(accent, card_width, sidebar, recent_shelf, show_hidden, default_sort),
            2 => restore!(animations, anim_speed, anim_bounce),
            3 => restore!(sounds, volume, intro_sound, ui_sounds, event_sounds),
            4 => restore!(auto_directx, auto_repair, default_runner),
            5 => {
                restore!(gamemode_all, mangohud_all);
                self.defaults.reset_performance();
            }
            6 => {
                restore!(global_env);
                self.defaults.reset_expert();
            }
            _ => {}
        }
    }

    pub fn load(data: &Path) -> Self {
        let mut s: Settings = fs::read(data.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        s.ui_scale = s.ui_scale.clamp(0.8, 1.6);
        s.image_size = s.image_size.clamp(400, 1600);
        // Di bawah 256 MB aplikasi grafis jadi sangat lambat.
        if s.limit_ram_mb > 0 {
            s.limit_ram_mb = s.limit_ram_mb.max(256);
        }
        s.volume = s.volume.clamp(0.0, 1.0);
        s.anim_speed = s.anim_speed.clamp(0.5, 2.0);
        s.card_width = s.card_width.clamp(120.0, 240.0);
        s
    }

    pub fn save(&self, data: &Path) -> io::Result<()> {
        fs::create_dir_all(data)?;
        let tmp = data.join("settings.json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, data.join("settings.json"))
    }
}
