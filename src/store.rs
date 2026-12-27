//! Data game dan penyimpanannya (JSON di ~/.local/share/lentera).

use serde::{Deserialize, Serialize};
use std::{fs, io, path::{Path, PathBuf}};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Runner {
    /// Proton bawaan untuk file Windows, langsung untuk program Linux.
    #[default]
    Auto,
    /// Program Linux biasa.
    Native,
    /// Path ke binary `wine`.
    Wine(PathBuf),
    /// Folder Proton (berisi skrip `proton`).
    Proton(PathBuf),
}

/// Setelan tingkat lanjut per game.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tweaks {
    pub dxvk_hud: bool,
    /// 0 = tanpa batas.
    pub fps_limit: u32,
    pub fsr: bool,
    pub wayland: bool,
    pub no_esync: bool,
    pub no_fsync: bool,
    pub wined3d: bool,
    pub large_address: bool,
    pub proton_log: bool,
    pub dll_overrides: String,
    /// Perintah pembungkus, mis. `strangle 60`.
    pub wrapper: String,
    pub gamescope: bool,
    /// 0 = bawaan gamescope.
    pub gs_width: u32,
    pub gs_height: u32,
    pub gs_game_width: u32,
    pub gs_game_height: u32,
    pub gs_fullscreen: bool,
    pub gs_args: String,
    /// 0 = semua core.
    pub cpu_cores: u32,
    /// 0..19; makin besar makin rendah prioritasnya.
    pub nice: u32,
    pub gpu: GpuChoice,
    pub ray_tracing: bool,
    pub locale: String,
    pub pre_command: String,
    pub post_command: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum GpuChoice {
    #[default]
    Auto,
    Discrete,
    Integrated,
}

impl Tweaks {
    /// Kembalikan isian halaman Expert saja.
    pub fn reset_expert(&mut self) {
        let mut fresh = Tweaks::default();
        self.copy_performance(&mut fresh);
        *self = fresh;
    }

    /// Kembalikan isian halaman Performa saja.
    pub fn reset_performance(&mut self) {
        Tweaks::default().copy_performance(self);
    }

    fn copy_performance(&self, to: &mut Tweaks) {
        macro_rules! copy {
            ($($f:ident),*) => {{ $(to.$f = self.$f.clone();)* }};
        }
        copy!(dxvk_hud, fps_limit, fsr, wayland, ray_tracing, gpu, gamescope, gs_width, gs_height, gs_game_width, gs_game_height, gs_fullscreen, gs_args, cpu_cores, nice);
    }

    /// Gabungkan dengan default global: saklar di-OR, isian game menang bila diisi.
    pub fn or(&self, d: &Tweaks) -> Tweaks {
        let num = |a: u32, b: u32| if a == 0 { b } else { a };
        let text = |a: &String, b: &String| if a.trim().is_empty() { b.clone() } else { a.clone() };
        Tweaks {
            dxvk_hud: self.dxvk_hud || d.dxvk_hud,
            fps_limit: num(self.fps_limit, d.fps_limit),
            fsr: self.fsr || d.fsr,
            wayland: self.wayland || d.wayland,
            no_esync: self.no_esync || d.no_esync,
            no_fsync: self.no_fsync || d.no_fsync,
            wined3d: self.wined3d || d.wined3d,
            large_address: self.large_address || d.large_address,
            proton_log: self.proton_log || d.proton_log,
            dll_overrides: text(&self.dll_overrides, &d.dll_overrides),
            wrapper: text(&self.wrapper, &d.wrapper),
            gamescope: self.gamescope || d.gamescope,
            gs_width: num(self.gs_width, d.gs_width),
            gs_height: num(self.gs_height, d.gs_height),
            gs_game_width: num(self.gs_game_width, d.gs_game_width),
            gs_game_height: num(self.gs_game_height, d.gs_game_height),
            gs_fullscreen: self.gs_fullscreen || d.gs_fullscreen,
            gs_args: text(&self.gs_args, &d.gs_args),
            cpu_cores: num(self.cpu_cores, d.cpu_cores),
            nice: num(self.nice, d.nice),
            gpu: if self.gpu == GpuChoice::Auto { d.gpu } else { self.gpu },
            ray_tracing: self.ray_tracing || d.ray_tracing,
            locale: text(&self.locale, &d.locale),
            pre_command: text(&self.pre_command, &d.pre_command),
            post_command: text(&self.post_command, &d.post_command),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Game {
    pub id: u64,
    pub name: String,
    pub description: String,
    pub developer: String,
    pub genre: String,
    pub year: String,
    pub favorite: bool,
    pub hidden: bool,
    pub collection: String,
    /// Detik sejak epoch; 0 = belum pernah dimainkan.
    pub last_played: u64,
    pub tweaks: Tweaks,
    /// Gambar kustom; kosong = sampul otomatis.
    pub cover: PathBuf,
    pub banner: PathBuf,
    pub executable: PathBuf,
    pub runner: Runner,
    /// Kosong = prefix otomatis per game.
    pub prefix: String,
    pub args: String,
    /// Satu `KUNCI=nilai` per baris.
    pub env: String,
    /// False = setelan dipilih otomatis sesuai perangkat.
    pub manual_tune: bool,
    pub mangohud: bool,
    pub gamemode: bool,
    pub play_seconds: u64,
    /// Folder save tambahan di luar prefix.
    pub save_dir: String,
    /// Folder asal sebelum dipindahkan ke pustaka Steam.
    pub origin: String,
    pub steam_appid: String,
    /// Dipasang dan diluncurkan oleh klien Steam; `executable` = folder game.
    pub from_steam: bool,
    /// Installer atau mod manager yang pernah dijalankan untuk game ini.
    pub mod_tools: Vec<PathBuf>,
}

impl Game {
    /// Setelan peluncuran kembali ke bawaan. Info, gambar, file, waktu bermain, dan prefix (tempat save) tetap.
    pub fn reset_settings(&mut self) {
        let d = Game::default();
        (self.runner, self.args, self.env, self.tweaks) = (d.runner, d.args, d.env, d.tweaks);
        (self.manual_tune, self.mangohud, self.gamemode) = (false, false, false);
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub games: Vec<Game>,
}

impl Library {
    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::from),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// Tulis ke file sementara lalu rename, supaya data tidak rusak bila mati listrik.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        let file = fs::File::create(&tmp)?;
        serde_json::to_writer_pretty(&file, self)?;
        file.sync_all()?;
        fs::rename(tmp, path)
    }

    pub fn next_id(&self) -> u64 {
        self.games.iter().map(|g| g.id).max().unwrap_or(0) + 1
    }
}

pub fn data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("lentera")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_keeps_identity_and_splits_tweak_groups() {
        let tweaks = Tweaks { fps_limit: 60, wined3d: true, ..Default::default() };
        let mut t = tweaks.clone();
        t.reset_performance();
        assert_eq!((t.fps_limit, t.wined3d), (0, true));
        let mut t = tweaks.clone();
        t.reset_expert();
        assert_eq!((t.fps_limit, t.wined3d), (60, false));

        let mut g = Game { name: "A".into(), prefix: "/p".into(), play_seconds: 9, favorite: true, args: "-x".into(), manual_tune: true, gamemode: true, tweaks, ..Default::default() };
        g.reset_settings();
        assert_eq!((g.name.as_str(), g.prefix.as_str(), g.play_seconds, g.favorite), ("A", "/p", 9, true));
        assert!(g.args.is_empty() && !g.manual_tune && !g.gamemode && g.tweaks == Tweaks::default());
    }

    #[test]
    fn save_then_load() {
        let dir = std::env::temp_dir().join(format!("lentera-test-{}", std::process::id()));
        let path = dir.join("library.json");
        assert!(Library::load(&path).unwrap().games.is_empty());
        let mut lib = Library::default();
        lib.games.push(Game { id: lib.next_id(), name: "A".into(), ..Default::default() });
        lib.save(&path).unwrap();
        assert_eq!(Library::load(&path).unwrap().games[0].name, "A");
        assert_eq!(lib.next_id(), 2);
        fs::write(&path, "rusak").unwrap();
        assert!(Library::load(&path).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
