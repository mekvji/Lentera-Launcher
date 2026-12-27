//! Komponen Windows (DirectX, Visual C++, dll.) per prefix game, dan library sistem host.

use crate::{hardware::Hardware, runner::{self, Tools}, store::{Game, Runner}};
use std::{fs, os::unix::process::CommandExt, path::{Path, PathBuf}, process::{Command, Stdio}, sync::atomic::{AtomicBool, Ordering}, thread, time::{Duration, Instant}};

pub struct Component {
    /// Nama verb winetricks.
    pub verb: &'static str,
    pub name: &'static str,
    /// Awalan nama DLL yang menandakan komponen ini dibutuhkan.
    dlls: &'static [&'static str],
}

const fn c(verb: &'static str, name: &'static str, dlls: &'static [&'static str]) -> Component {
    Component { verb, name, dlls }
}

pub const COMPONENTS: [Component; 17] = [
    c("d3dx9", "DirectX 9 (D3DX9)", &["d3dx9_"]),
    c("d3dcompiler_43", "Shader compiler 43", &["d3dcompiler_43"]),
    c("d3dcompiler_47", "Shader compiler 47", &["d3dcompiler_47"]),
    c("d3dx10", "DirectX 10 (D3DX10)", &["d3dx10_"]),
    c("d3dx11_43", "DirectX 11 (D3DX11)", &["d3dx11_"]),
    c("xact", "Audio XACT", &["xactengine", "x3daudio"]),
    c("xinput", "Kontroler XInput", &["xinput1_"]),
    c("vcrun2005", "Visual C++ 2005", &["msvcr80", "msvcp80"]),
    c("vcrun2008", "Visual C++ 2008", &["msvcr90", "msvcp90"]),
    c("vcrun2010", "Visual C++ 2010", &["msvcr100", "msvcp100"]),
    c("vcrun2012", "Visual C++ 2012", &["msvcr110", "msvcp110"]),
    c("vcrun2013", "Visual C++ 2013", &["msvcr120", "msvcp120"]),
    c("vcrun2022", "Visual C++ 2015–2022", &["msvcp140", "vcruntime140"]),
    c("dotnet48", ".NET Framework 4.8 (lama dipasang)", &["mscoree"]),
    c("physx", "NVIDIA PhysX", &["physxloader", "physx3"]),
    c("xna40", "XNA 4.0", &["microsoft.xna"]),
    c("openal", "OpenAL", &["openal32"]),
];

/// Dipasang otomatis sebelum pertama dimainkan.
pub const DIRECTX9: [&str; 2] = ["d3dx9", "d3dcompiler_43"];

pub fn is_windows_game(game: &Game, tools: &Tools) -> bool {
    // Game Steam diurus Steam sendiri.
    !game.from_steam && matches!(runner::resolve(game, tools), Ok(Runner::Wine(_) | Runner::Proton(_)))
}

pub fn installed(prefix: &Path, verb: &str) -> bool {
    fs::read_to_string(prefix.join("winetricks.log")).unwrap_or_default().lines().any(|l| l.trim() == verb)
}

/// Percobaan otomatis hanya sekali per komponen, supaya tidak berputar terus.
fn marker(prefix: &Path, key: &str) -> PathBuf {
    prefix.join(format!(".lentera-auto-{key}"))
}

fn pending(prefix: &Path, verbs: &[&'static str]) -> Vec<&'static str> {
    verbs.iter().copied().filter(|v| !installed(prefix, v) && !marker(prefix, v).exists()).collect()
}

/// DirectX 9 yang belum terpasang dan belum pernah dicoba otomatis.
pub fn directx_needed(game: &Game, data: &Path, tools: &Tools) -> Vec<&'static str> {
    if !is_windows_game(game, tools) {
        return Vec::new();
    }
    pending(&runner::prefix_path(game, data), &DIRECTX9)
}

#[derive(Debug, PartialEq)]
pub enum Repair {
    Install(Vec<&'static str>),
    /// DXVK tidak bisa memakai GPU; beralih ke OpenGL.
    UseWineD3d,
}

/// DLL yang disebut hilang oleh Wine: `err:module:import_dll Library X.dll ... not found`.
fn missing_from_log(log: &str) -> Vec<&'static str> {
    let missing: Vec<String> = log
        .lines()
        .filter(|l| l.contains("import_dll") && l.contains("not found"))
        .filter_map(|l| Some(l.split_once("Library ")?.1.split_whitespace().next()?.to_lowercase()))
        .collect();
    COMPONENTS.iter().filter(|c| missing.iter().any(|m| c.dlls.iter().any(|d| m.starts_with(d)))).map(|c| c.verb).collect()
}

/// Tentukan perbaikan setelah game keluar. `seconds` = lama game berjalan.
pub fn diagnose(game: &Game, data: &Path, tools: &Tools, seconds: u64) -> Option<Repair> {
    if !is_windows_game(game, tools) {
        return None;
    }
    let prefix = runner::prefix_path(game, data);
    let log = fs::read(crate::process::log_path(data, game.id)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let missing = pending(&prefix, &missing_from_log(&log));
    if !missing.is_empty() {
        return Some(Repair::Install(missing));
    }
    let no_vulkan = ["DXVK: No adapters found", "Vulkan 1.3 capable driver is required", "DxvkAdapter: Failed to create device"].iter().any(|m| log.contains(m));
    if no_vulkan && !game.tweaks.wined3d && !tools.defaults.wined3d {
        return Some(Repair::UseWineD3d);
    }
    // Keluar cepat tanpa petunjuk: popup dari game tidak tercatat di log, jadi coba DirectX 9.
    let directx = directx_needed(game, data, tools);
    (seconds < 90 && !directx.is_empty()).then_some(Repair::Install(directx))
}

pub fn log_path(data: &Path, id: u64) -> PathBuf {
    data.join("logs").join(format!("{id}-library.log"))
}

/// Pasang satu komponen. Permanen di prefix game. Memblokir; panggil dari thread latar.
pub fn install(game: &Game, data: &Path, tools: &Tools, verb: &str, cancel: &AtomicBool) -> Result<(), String> {
    let prefix = runner::prefix_path(game, data);
    let mut cmd = runner::prefix_tool(game, data, tools, "winetricks")?;
    if matches!(runner::resolve(game, tools)?, Runner::Wine(_)) {
        cmd.arg("-q");
    }
    let io = |e: std::io::Error| e.to_string();
    fs::write(marker(&prefix, verb), "").map_err(io)?;
    fs::create_dir_all(data.join("logs")).map_err(io)?;
    let log = fs::OpenOptions::new().create(true).append(true).open(log_path(data, game.id)).map_err(io)?;
    // Setelah di-uninstall, installer bawaan bisa mengira komponennya masih ada.
    let removed = marker(&prefix, &format!("removed-{verb}"));
    if removed.exists() {
        cmd.arg("--force");
    }
    // Satu verb per panggilan: umu melewati semuanya bila salah satu sudah terpasang.
    cmd.arg(verb).stdin(Stdio::null()).stdout(log.try_clone().map_err(io)?).stderr(log).process_group(0);
    let mut child = cmd.spawn().map_err(|e| format!("winetricks gagal dijalankan: {e}"))?;
    let started = Instant::now();
    while child.try_wait().map_err(io)?.is_none() {
        if cancel.load(Ordering::SeqCst) || started.elapsed() > Duration::from_secs(30 * 60) {
            // SAFETY: grup proses ini dibuat oleh spawn di atas.
            unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
            let _ = child.wait();
            break;
        }
        thread::sleep(Duration::from_millis(500));
    }
    // Kode keluar tidak dipakai: umu keluar 1 bila sudah terpasang.
    if cancel.load(Ordering::SeqCst) && !installed(&prefix, verb) {
        // Batal oleh pengguna: boleh dicoba lagi nanti.
        let _ = fs::remove_file(marker(&prefix, verb));
        return Err(format!("{verb} dibatalkan"));
    }
    if installed(&prefix, verb) {
        let _ = fs::remove_file(removed);
        Ok(())
    } else { Err(format!("{verb} gagal dipasang. Cek {}", log_path(data, game.id).display())) }
}

/// .NET mengganti bagian Wine yang tidak bisa dipulihkan dengan aman.
pub fn removable(verb: &str) -> bool {
    !matches!(verb, "dotnet48" | "xna40")
}

/// Folder DLL bawaan Wine/Proton (64-bit, 32-bit).
fn builtin_dirs(runner: &Runner) -> (Option<PathBuf>, Option<PathBuf>) {
    let root = match runner {
        Runner::Proton(dir) => dir.join("files"),
        Runner::Wine(bin) => bin.parent().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default(),
        _ => return (None, None),
    };
    let find = |arch: &str| {
        ["lib/wine", "lib64/wine", "lib/x86_64-linux-gnu/wine", "lib/i386-linux-gnu/wine"].iter().map(|l| root.join(l).join(arch)).find(|p| p.is_dir())
    };
    (find("x86_64-windows"), find("i386-windows"))
}

/// Hapus override DLL "native" milik komponen dari isi user.reg.
fn strip_overrides(reg: &str, dlls: &[&str]) -> String {
    let mut inside = false;
    reg.split_inclusive('\n')
        .filter(|line| {
            if line.starts_with('[') {
                inside = line.starts_with(r"[Software\\Wine\\DllOverrides]");
                return true;
            }
            let Some((key, value)) = line.split_once('=') else { return true };
            let key = key.trim_matches('"').trim_start_matches('*').to_lowercase();
            !(inside && value.contains("native") && dlls.iter().any(|d| key.starts_with(d)))
        })
        .collect()
}

/// Lepas komponen: kembalikan DLL bawaan Wine, hapus override, dan catatan winetricks.
pub fn uninstall(game: &Game, data: &Path, tools: &Tools, verb: &str) -> Result<(), String> {
    let component = COMPONENTS.iter().find(|c| c.verb == verb && removable(verb)).ok_or("Komponen ini tidak bisa di-uninstall")?;
    let prefix = runner::prefix_path(game, data);
    let (dir64, dir32) = builtin_dirs(&runner::resolve(game, tools)?);
    let windows = prefix.join("drive_c/windows");
    let wow = windows.join("syswow64");
    let targets = if wow.is_dir() { vec![(windows.join("system32"), dir64), (wow, dir32)] } else { vec![(windows.join("system32"), dir32)] };
    let io = |e: std::io::Error| e.to_string();
    // Periksa dulu, supaya tidak ada DLL yang dihapus tanpa pengganti.
    if targets.iter().any(|(_, builtin)| builtin.is_none()) {
        return Err("DLL bawaan Wine/Proton tidak ditemukan, uninstall dibatalkan".into());
    }
    for (dir, builtin) in targets {
        let builtin = builtin.unwrap_or_default();
        for entry in fs::read_dir(&dir).map_err(io)?.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".dll") && component.dlls.iter().any(|d| name.starts_with(d)) {
                fs::remove_file(entry.path()).map_err(io)?;
                let original = builtin.join(&name);
                if original.is_file() {
                    fs::copy(original, entry.path()).map_err(io)?;
                }
            }
        }
    }
    let registry = prefix.join("user.reg");
    if let Ok(text) = fs::read_to_string(&registry) {
        fs::write(&registry, strip_overrides(&text, component.dlls)).map_err(io)?;
    }
    let log = prefix.join("winetricks.log");
    let lines: String = fs::read_to_string(&log).map_err(io)?.lines().filter(|l| l.trim() != verb).map(|l| format!("{l}\n")).collect();
    fs::write(log, lines).map_err(io)?;
    // Penanda ini mencegah pemasangan otomatis mengembalikannya.
    fs::write(marker(&prefix, verb), "").map_err(io)?;
    fs::write(marker(&prefix, &format!("removed-{verb}")), "").map_err(io)
}

pub struct SystemLib {
    pub name: &'static str,
    pub ok: bool,
    /// Paket apt yang menyediakannya.
    pub packages: &'static str,
}

pub fn system_libs(h: &Hardware) -> Vec<SystemLib> {
    let has = |p: &str| runner::find_in_path(p).is_some();
    let lib = |name, ok, packages| SystemLib { name, ok, packages };
    vec![
        lib("Python 3", has("python3"), "python3"),
        lib("Vulkan 64-bit", h.vulkan, "libvulkan1 mesa-vulkan-drivers"),
        lib("Vulkan 32-bit", h.vulkan32, "libvulkan1:i386 mesa-vulkan-drivers:i386"),
        lib("Alat cek Vulkan", has("vulkaninfo"), "vulkan-tools"),
        lib("cabextract", has("cabextract"), "cabextract"),
        lib("7-Zip (cadangan buka ISO)", has("7z"), "p7zip-full"),
        lib("udisks (mount ISO)", has("udisksctl"), "udisks2"),
        lib("GameMode (opsional)", has("gamemoderun"), "gamemode"),
        lib("MangoHud (opsional)", has("mangohud"), "mangohud"),
    ]
}

/// Skrip root untuk memasang paket. `$1` = file tanda batal, hanya berlaku selama mengunduh.
/// `--no-remove` mencegah apt menghapus paket lain.
pub fn apt_script(packages: &[&str]) -> String {
    let arch = if packages.iter().any(|p| p.contains(":i386")) { "dpkg --add-architecture i386 && " } else { "" };
    let list = packages.join(" ");
    format!(
        "{arch}apt-get update || exit 1\n\
         apt-get install -y --no-remove --download-only -o APT::Status-Fd=1 {list} & p=$!\n\
         while kill -0 $p 2>/dev/null; do [ -e \"$1\" ] && {{ kill $p; wait $p; exit 130; }}; sleep 1; done\n\
         wait $p || exit 1\n\
         [ -e \"$1\" ] && exit 130\n\
         echo LENTERA-PASANG\n\
         apt-get install -y --no-remove -o APT::Status-Fd=1 {list}"
    )
}

/// Paket opsional yang aman dilepas. Batal bila apt mau menghapus paket lain juga.
pub fn apt_remove_script(package: &str) -> String {
    format!(
        "[ \"$(apt-get -s remove {package} | grep -c '^Remv')\" -le 1 ] || {{ echo 'Paket lain ikut terhapus, dibatalkan'; exit 1; }}\n\
         apt-get remove -y -o APT::Status-Fd=1 {package}"
    )
}

pub const OPTIONAL: [&str; 2] = ["gamemode", "mangohud"];

pub fn can_apt() -> bool {
    runner::find_in_path("apt-get").is_some() && runner::find_in_path("pkexec").is_some()
}

pub fn system_log(data: &Path) -> PathBuf {
    data.join("logs/system-install.log")
}

/// Jalankan lewat pkexec sehingga desktop meminta kata sandi.
pub fn apt_run(script: &str, data: &Path, cancel_file: &Path) -> Result<(), String> {
    fs::create_dir_all(data.join("logs")).map_err(|e| e.to_string())?;
    let path = system_log(data);
    let log = fs::File::create(&path).map_err(|e| e.to_string())?;
    let status = Command::new("pkexec")
        .args(["/bin/sh", "-c", script, "lentera"])
        .arg(cancel_file)
        .stdin(Stdio::null())
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log)
        .status()
        .map_err(|e| format!("pkexec: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("Proses gagal atau dibatalkan. Cek {}", path.display())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(name: &str) -> (PathBuf, Tools, Game) {
        let data = std::env::temp_dir().join(format!("lentera-{name}-{}", std::process::id()));
        fs::create_dir_all(data.join("logs")).unwrap();
        let tools = Tools { umu: Some(data.join("umu-run")), proton: Some("/p".into()), ..Default::default() };
        (data, tools, Game { id: 3, executable: "/x/game.exe".into(), ..Default::default() })
    }

    fn fake_umu(data: &Path, body: &str) {
        let umu = data.join("umu-run");
        fs::write(&umu, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&umu, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }

    #[test]
    fn installs_one_verb_and_stays_installed() {
        let (data, tools, game) = setup("comp");
        fake_umu(&data, "echo \"$2\" >> \"$WINEPREFIX/winetricks.log\"; exit 1");
        assert_eq!(directx_needed(&game, &data, &tools), DIRECTX9);
        install(&game, &data, &tools, "d3dx9", &Default::default()).unwrap();
        assert_eq!(directx_needed(&game, &data, &tools), ["d3dcompiler_43"]);
        fake_umu(&data, "exit 1");
        assert!(install(&game, &data, &tools, "d3dcompiler_43", &Default::default()).is_err());
        assert!(directx_needed(&game, &data, &tools).is_empty());
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn diagnosis_from_log() {
        let (data, tools, game) = setup("diag");
        let log = |text: &str| fs::write(crate::process::log_path(&data, 3), text).unwrap();
        fs::create_dir_all(runner::prefix_path(&game, &data)).unwrap();
        log("0024:err:module:import_dll Library MSVCP140.dll (which is needed by L\"Z:\\\\g.exe\") not found\n");
        assert_eq!(diagnose(&game, &data, &tools, 500), Some(Repair::Install(vec!["vcrun2022"])));
        log("warn:  DXVK: No adapters found. Please check your Vulkan setup\n");
        assert_eq!(diagnose(&game, &data, &tools, 5), Some(Repair::UseWineD3d));
        log("");
        assert_eq!(diagnose(&game, &data, &tools, 5), Some(Repair::Install(DIRECTX9.to_vec())));
        assert_eq!(diagnose(&game, &data, &tools, 500), None);
        assert!(apt_script(&["a:i386"]).starts_with("dpkg --add-architecture i386 && "));
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn cancel_stops_install_and_uninstall_restores_builtin() {
        let (data, mut tools, game) = setup("undo");
        tools.proton = Some(data.join("proton"));
        fake_umu(&data, "sleep 30");
        let cancel = AtomicBool::new(true);
        assert!(install(&game, &data, &tools, "d3dx9", &cancel).unwrap_err().contains("dibatalkan"));
        assert_eq!(directx_needed(&game, &data, &tools), DIRECTX9);

        let prefix = runner::prefix_path(&game, &data);
        let system = prefix.join("drive_c/windows/system32");
        let builtin = data.join("proton/files/lib/wine/i386-windows");
        fs::create_dir_all(&system).unwrap();
        fs::write(prefix.join("winetricks.log"), "d3dx9\nxact\n").unwrap();
        fs::write(system.join("d3dx9_43.dll"), "native").unwrap();
        assert!(uninstall(&game, &data, &tools, "d3dx9").is_err());
        assert_eq!(fs::read_to_string(system.join("d3dx9_43.dll")).unwrap(), "native");

        fs::create_dir_all(&builtin).unwrap();
        fs::write(builtin.join("d3dx9_43.dll"), "builtin").unwrap();
        fs::write(prefix.join("user.reg"), "[Software\\\\Wine\\\\DllOverrides] 1\n\"*d3dx9_43\"=\"native\"\n\"*xaudio\"=\"native\"\n").unwrap();
        uninstall(&game, &data, &tools, "d3dx9").unwrap();
        assert_eq!(fs::read_to_string(system.join("d3dx9_43.dll")).unwrap(), "builtin");
        assert!(!fs::read_to_string(prefix.join("user.reg")).unwrap().contains("d3dx9"));
        assert_eq!(fs::read_to_string(prefix.join("winetricks.log")).unwrap(), "xact\n");
        assert_eq!(directx_needed(&game, &data, &tools), ["d3dcompiler_43"]);
        fs::remove_dir_all(data).unwrap();
    }
}
