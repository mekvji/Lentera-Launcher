//! Klien Steam resmi: pemasangan, peluncuran, dan game terpasang.

use crate::store::Game;
use std::{fs, path::{Path, PathBuf}, process::Command};

const APP: &str = "com.valvesoftware.Steam";

fn on_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

pub fn has_flatpak() -> bool {
    on_path("flatpak")
}

/// Perintah klien Steam yang terpasang.
pub fn command() -> Option<Vec<&'static str>> {
    if on_path("steam") {
        return Some(vec!["steam"]);
    }
    let user = dirs::data_dir().map(|d| d.join("flatpak/app").join(APP));
    let system = PathBuf::from("/var/lib/flatpak/app").join(APP);
    (system.is_dir() || user.is_some_and(|p| p.is_dir())).then(|| vec!["flatpak", "run", APP])
}

pub fn process(args: &[&str]) -> Result<Command, String> {
    let base = command().ok_or("Steam belum terpasang. Pasang lewat tab Steam.")?;
    let mut cmd = Command::new(base[0]);
    cmd.args(&base[1..]).args(args);
    Ok(crate::limits::escape(cmd))
}

/// App ID game yang sedang dijalankan Steam, dilihat dari proses `reaper` miliknya.
pub fn running_appid() -> Option<String> {
    fs::read_dir("/proc").ok()?.flatten().find_map(|e| {
        e.file_name().to_str()?.parse::<u32>().ok()?;
        launched_appid(&fs::read(e.path().join("cmdline")).ok()?)
    })
}

fn launched_appid(cmdline: &[u8]) -> Option<String> {
    let mut args = cmdline.split(|b| *b == 0);
    args.find(|a| *a == b"SteamLaunch")?;
    let id = args.next()?.strip_prefix(b"AppId=")?;
    String::from_utf8(id.to_vec()).ok()
}

/// Skrip pemasangan Steam lewat Flatpak untuk pengguna (tanpa kata sandi).
pub const INSTALL: &str = "flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo && flatpak install --user -y flathub com.valvesoftware.Steam";

fn roots() -> Vec<PathBuf> {
    let Some(home) = dirs::home_dir() else { return Vec::new() };
    [".steam/steam", ".local/share/Steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam"].iter().map(|s| home.join(s)).filter(|p| p.join("steamapps").is_dir()).collect()
}

/// Semua nilai untuk satu kunci di berkas VDF/ACF.
fn values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = String> + 'a {
    text.lines().filter_map(move |line| {
        let mut parts = line.split('"').skip(1).step_by(2);
        (parts.next()?.eq_ignore_ascii_case(key)).then(|| parts.next().map(|v| v.replace("\\\\", "\\")))?
    })
}

#[derive(Debug, PartialEq)]
pub struct Installed {
    pub appid: String,
    pub name: String,
    pub dir: PathBuf,
    pub prefix: Option<PathBuf>,
}

/// Game yang selesai terpasang di satu folder pustaka.
fn scan(library: &Path) -> Vec<Installed> {
    let apps = library.join("steamapps");
    let mut found = Vec::new();
    for entry in fs::read_dir(&apps).into_iter().flatten().flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if !file.starts_with("appmanifest_") || !file.ends_with(".acf") {
            continue;
        }
        let text = fs::read_to_string(entry.path()).unwrap_or_default();
        let get = |key: &'static str| values(&text, key).next().unwrap_or_default();
        let (appid, name, installdir) = (get("appid"), get("name"), get("installdir"));
        let complete = get("StateFlags").parse::<u32>().is_ok_and(|f| f & 4 != 0);
        let tool = name.starts_with("Proton") || name.starts_with("Steam Linux Runtime") || name.starts_with("Steamworks");
        let dir = apps.join("common").join(&installdir);
        if complete && !tool && !installdir.is_empty() && !appid.is_empty() && appid.chars().all(|c| c.is_ascii_digit()) && dir.is_dir() {
            let prefix = Some(apps.join("compatdata").join(&appid).join("pfx")).filter(|p| p.is_dir());
            found.push(Installed { appid, name, dir, prefix });
        }
    }
    found
}

pub fn installed() -> Vec<Installed> {
    let mut libraries: Vec<PathBuf> = Vec::new();
    for root in roots() {
        let folders = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
        libraries.extend(values(&folders, "path").map(PathBuf::from));
        libraries.push(root);
    }
    let mut libraries: Vec<PathBuf> = libraries.iter().filter_map(|p| p.canonicalize().ok()).collect();
    libraries.sort();
    libraries.dedup();
    let mut games: Vec<Installed> = libraries.iter().flat_map(|l| scan(l)).collect();
    games.sort_by(|a, b| a.appid.cmp(&b.appid));
    games.dedup_by(|a, b| a.appid == b.appid);
    games
}

/// Selaraskan entri Steam di perpustakaan Lentera. Mengembalikan true bila ada perubahan.
pub fn sync(games: &mut Vec<Game>, found: Vec<Installed>, ignored: &[String], mut next_id: u64) -> bool {
    let mut changed = false;
    // Game yang sudah dicopot dari Steam ikut hilang.
    let before = games.len();
    // Bila pustakanya sendiri tidak terbaca (disk dilepas), entri dipertahankan.
    games.retain(|g| !g.from_steam || found.iter().any(|f| f.appid == g.steam_appid) || !g.executable.parent().is_some_and(Path::is_dir));
    changed |= games.len() != before;
    for f in found {
        let prefix = f.prefix.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        match games.iter_mut().find(|g| g.from_steam && g.steam_appid == f.appid) {
            Some(g) => {
                if g.executable != f.dir || g.prefix != prefix {
                    (g.executable, g.prefix) = (f.dir, prefix);
                    changed = true;
                }
            }
            None if !ignored.contains(&f.appid) => {
                games.push(Game { id: next_id, name: f.name, executable: f.dir, prefix, steam_appid: f.appid, from_steam: true, collection: "Steam".into(), ..Default::default() });
                next_id += 1;
                changed = true;
            }
            None => {}
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_appid_in_reaper_command() {
        assert_eq!(launched_appid(b"/x/reaper\0SteamLaunch\0AppId=108600\0--\0game\0").as_deref(), Some("108600"));
        assert_eq!(launched_appid(b"sh\0-c\0ls\0"), None);
    }

    #[test]
    fn reads_installed_games_and_syncs() {
        let lib = std::env::temp_dir().join(format!("lentera-client-{}", std::process::id()));
        let apps = lib.join("steamapps");
        fs::create_dir_all(apps.join("common/PZ")).unwrap();
        fs::create_dir_all(apps.join("common/Proton 9.0")).unwrap();
        let acf = |id, name, dir, flags| format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"StateFlags\"\t\t\"{flags}\"\n\t\"installdir\"\t\t\"{dir}\"\n}}\n");
        fs::write(apps.join("appmanifest_108600.acf"), acf(108600, "Project Zomboid", "PZ", 4)).unwrap();
        fs::write(apps.join("appmanifest_2.acf"), acf(2, "Proton 9.0", "Proton 9.0", 4)).unwrap();
        fs::write(apps.join("appmanifest_3.acf"), acf(3, "Belum selesai", "PZ", 2)).unwrap();
        let found = scan(&lib);
        assert_eq!(found.len(), 1);

        let mut games = vec![Game { id: 1, name: "manual".into(), ..Default::default() }];
        assert!(sync(&mut games, found, &[], 2));
        assert!(games.len() == 2 && games[1].from_steam && games[1].id == 2);
        assert!(!sync(&mut games, scan(&lib), &[], 3));
        assert!(sync(&mut games, Vec::new(), &[], 3));
        assert_eq!(games.len(), 1);
        assert!(!sync(&mut games, scan(&lib), &["108600".into()], 3));
        fs::remove_dir_all(lib).unwrap();
    }
}
