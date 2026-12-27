//! Profil setelan yang bisa dibagikan. Apa pun yang bisa menjalankan perintah dibuang.

use crate::store::{Game, Runner, Tweaks};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Serialize, Deserialize)]
pub struct Profile {
    /// Penanda dan versi format.
    pub lentera_profile: u32,
    pub name: String,
    #[serde(default)]
    pub args: String,
    #[serde(default)]
    pub env: String,
    #[serde(default)]
    pub tweaks: Tweaks,
    #[serde(default)]
    pub manual_tune: bool,
    #[serde(default)]
    pub gamemode: bool,
    #[serde(default)]
    pub mangohud: bool,
}

/// Awalan variabel yang hanya mengatur grafis dan kompatibilitas.
const SAFE_ENV: [&str; 8] = ["DXVK_", "VKD3D_", "PROTON_", "WINE_FULLSCREEN_", "__GL_", "MESA_", "RADV_", "SDL_"];

/// Buang skrip, pembungkus, argumen gamescope, dan variabel di luar daftar aman.
fn sanitize(mut p: Profile) -> (Profile, Vec<String>) {
    let mut dropped = Vec::new();
    for (label, value) in [("perintah sebelum game", &mut p.tweaks.pre_command), ("perintah setelah game", &mut p.tweaks.post_command), ("pembungkus", &mut p.tweaks.wrapper), ("argumen gamescope", &mut p.tweaks.gs_args)] {
        if !std::mem::take(value).trim().is_empty() {
            dropped.push(label.to_string());
        }
    }
    p.env = p
        .env
        .lines()
        .map(str::trim)
        .filter(|line| {
            let key = line.split('=').next().unwrap_or_default();
            let safe = SAFE_ENV.iter().any(|s| key.starts_with(s));
            if !safe && !line.is_empty() && !line.starts_with('#') {
                dropped.push(format!("variabel {key}"));
            }
            safe
        })
        .collect::<Vec<_>>()
        .join("\n");
    (p, dropped)
}

pub fn export(game: &Game, path: &Path) -> Result<Vec<String>, String> {
    let (profile, dropped) = sanitize(Profile {
        lentera_profile: 1,
        name: game.name.clone(),
        args: game.args.clone(),
        env: game.env.clone(),
        tweaks: game.tweaks.clone(),
        manual_tune: game.manual_tune,
        gamemode: game.gamemode,
        mangohud: game.mangohud,
    });
    let json = serde_json::to_vec_pretty(&profile).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())?;
    Ok(dropped)
}

/// Terapkan profil ke `game`; mengembalikan daftar isian yang ditolak.
pub fn import(game: &mut Game, path: &Path) -> Result<Vec<String>, String> {
    if fs::metadata(path).map_err(|e| e.to_string())?.len() > 64 << 10 {
        return Err("File terlalu besar untuk sebuah profil".into());
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let profile: Profile = serde_json::from_slice(&bytes).map_err(|_| "Bukan file profil Lentera".to_string())?;
    if profile.lentera_profile != 1 {
        return Err("Versi profil tidak dikenal".into());
    }
    let (p, dropped) = sanitize(profile);
    (game.args, game.env, game.tweaks) = (p.args, p.env, p.tweaks);
    (game.manual_tune, game.gamemode, game.mangohud) = (p.manual_tune, p.gamemode, p.mangohud);
    if game.runner == Runner::Native {
        game.runner = Runner::Auto;
    }
    Ok(dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_drops_anything_executable() {
        let path = std::env::temp_dir().join(format!("lentera-profile-{}.json", std::process::id()));
        fs::write(&path, r#"{"lentera_profile":1,"name":"x","env":"DXVK_HUD=1\nLD_PRELOAD=/tmp/a.so","tweaks":{"pre_command":"rm -rf ~","wrapper":"sh","gs_args":"-- sh","fps_limit":60}}"#).unwrap();
        let mut game = Game::default();
        let dropped = import(&mut game, &path).unwrap();
        assert_eq!(dropped.len(), 4);
        assert_eq!((game.env.as_str(), game.tweaks.fps_limit), ("DXVK_HUD=1", 60));
        assert!(game.tweaks.pre_command.is_empty() && game.tweaks.wrapper.is_empty() && game.tweaks.gs_args.is_empty());
        fs::write(&path, "{}").unwrap();
        assert!(import(&mut game, &path).is_err());
        fs::remove_file(path).unwrap();
    }
}
