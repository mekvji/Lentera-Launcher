//! Deteksi Wine/Proton dan penyusunan perintah peluncuran.

use crate::{hardware::Hardware, store::{Game, GpuChoice, Runner, Tweaks}};
use std::{env, fs, path::{Path, PathBuf}, process::Command};

/// Komponen yang diunduh Lentera plus spesifikasi perangkat.
#[derive(Clone, Default)]
pub struct Tools {
    pub umu: Option<PathBuf>,
    pub proton: Option<PathBuf>,
    pub hardware: Hardware,
    pub global_env: String,
    pub defaults: Tweaks,
    pub gamemode_all: bool,
    pub mangohud_all: bool,
    /// Pengganti GE-Proton untuk runner "Otomatis".
    pub default_runner: Option<Runner>,
}

pub fn is_windows(path: &Path) -> bool {
    path.extension().is_some_and(|e| ["exe", "msi", "bat"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn resolve(game: &Game, tools: &Tools) -> Result<Runner, String> {
    match &game.runner {
        Runner::Auto if is_windows(&game.executable) && tools.default_runner.as_ref().is_some_and(|r| *r != Runner::Auto) => Ok(tools.default_runner.clone().unwrap_or_default()),
        Runner::Auto if is_windows(&game.executable) => tools.proton.clone().map(Runner::Proton).ok_or("GE-Proton belum terpasang".into()),
        Runner::Auto => Ok(Runner::Native),
        other => Ok(other.clone()),
    }
}

pub fn find_in_path(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.is_file())
}

/// Cari Wine sistem, Proton milik Steam, dan runner yang diunduh Heroic/Lutris.
pub fn detect() -> Vec<(String, Runner)> {
    let mut found = vec![("Otomatis (disarankan)".to_string(), Runner::Auto), ("Native (Linux)".to_string(), Runner::Native)];
    if let Some(wine) = find_in_path("wine") {
        found.push(("Wine sistem".into(), Runner::Wine(wine)));
    }
    let Some(home) = dirs::home_dir() else { return found };
    let dirs = [
        ".steam/root/compatibilitytools.d",
        ".local/share/Steam/compatibilitytools.d",
        ".local/share/Steam/steamapps/common",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common",
        ".config/heroic/tools/wine",
        ".config/heroic/tools/proton",
        ".local/share/lutris/runners/wine",
    ];
    let mut seen = Vec::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(home.join(dir)) else { continue };
        for path in entries.flatten().map(|e| e.path()) {
            // Folder Steam sering berupa symlink ke tempat yang sama.
            let real = path.canonicalize().unwrap_or_else(|_| path.clone());
            if seen.contains(&real) {
                continue;
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if path.join("proton").is_file() {
                found.push((name, Runner::Proton(path)));
            } else if path.join("bin/wine").is_file() {
                found.push((name, Runner::Wine(path.join("bin/wine"))));
            }
            seen.push(real);
        }
    }
    found
}

pub fn prefix_path(game: &Game, data: &Path) -> PathBuf {
    if game.prefix.trim().is_empty() {
        data.join("prefixes").join(game.id.to_string())
    } else {
        PathBuf::from(game.prefix.trim())
    }
}

pub fn parse_env(text: &str) -> Result<Vec<(String, String)>, String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| match l.split_once('=') {
            Some((k, v)) if !k.trim().is_empty() => Ok((k.trim().into(), v.into())),
            _ => Err(format!("Environment tidak valid: {l}")),
        })
        .collect()
}

pub fn build(game: &Game, data: &Path, tools: &Tools) -> Result<Command, String> {
    if !game.executable.is_file() {
        return Err(format!("File tidak ditemukan: {}", game.executable.display()));
    }
    let prefix = prefix_path(game, data);
    let mut envs: Vec<(String, PathBuf)> = Vec::new();
    let mut argv: Vec<PathBuf> = Vec::new();

    let auto = !game.manual_tune;
    let tweaks = game.tweaks.or(&tools.defaults);
    let need = |name: &str| find_in_path(name).ok_or(format!("{name} belum terpasang"));
    if tweaks.cpu_cores > 0 {
        argv.extend([need("taskset")?, "-c".into(), format!("0-{}", tweaks.cpu_cores - 1).into()]);
    }
    if tweaks.nice > 0 {
        argv.extend([need("nice")?, "-n".into(), tweaks.nice.min(19).to_string().into()]);
    }
    if tweaks.gamescope {
        argv.push(need("gamescope")?);
        argv.extend(gamescope_args(&tweaks)?.into_iter().map(PathBuf::from));
    }
    let wanted = game.gamemode || tools.gamemode_all;
    if let Some(path) = find_in_path("gamemoderun").filter(|_| auto || wanted) {
        argv.push(path);
    } else if wanted {
        return Err("gamemoderun belum terpasang".into());
    }
    if game.mangohud || tools.mangohud_all {
        argv.push(need("mangohud")?);
    }
    let wrapper = shell_words::split(&tweaks.wrapper).map_err(|e| format!("Pembungkus: {e}"))?;
    argv.extend(wrapper.into_iter().map(PathBuf::from));
    let umu = tools.umu.clone().or_else(|| find_in_path("umu-run"));
    match &resolve(game, tools)? {
        Runner::Native | Runner::Auto => {}
        Runner::Wine(wine) => {
            envs.push(("WINEPREFIX".into(), prefix));
            argv.push(wine.clone());
        }
        // umu-launcher menyiapkan Steam Runtime, jadi dipakai bila ada.
        Runner::Proton(dir) => match umu {
            Some(umu) => {
                envs.push(("WINEPREFIX".into(), prefix));
                envs.push(("PROTONPATH".into(), dir.clone()));
                envs.push(("GAMEID".into(), "umu-default".into()));
                argv.push(umu);
            }
            None => {
                let steam = dirs::home_dir().unwrap_or_default().join(".steam/steam");
                envs.push(("STEAM_COMPAT_DATA_PATH".into(), prefix));
                envs.push(("STEAM_COMPAT_CLIENT_INSTALL_PATH".into(), steam));
                argv.push(dir.join("proton"));
                argv.push("run".into());
            }
        },
    }
    if game.executable.extension().is_some_and(|e| e.eq_ignore_ascii_case("msi")) {
        argv.push("msiexec".into());
        argv.push("/i".into());
    }
    argv.push(game.executable.clone());
    argv.extend(shell_words::split(&game.args).map_err(|e| format!("Argumen: {e}"))?.into_iter().map(PathBuf::from));

    let hooks = !tweaks.pre_command.trim().is_empty() || !tweaks.post_command.trim().is_empty();
    if hooks {
        // Shell mengabaikan TERM supaya skrip "setelah keluar" tetap jalan saat dihentikan.
        const SCRIPT: &str = r#"trap : TERM; eval "$LENTERA_PRE"; "$@"; code=$?; eval "$LENTERA_POST"; exit $code"#;
        argv.splice(0..0, ["/bin/sh", "-c", SCRIPT, "lentera"].map(PathBuf::from));
    }
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]);
    if hooks {
        cmd.env("LENTERA_PRE", &tweaks.pre_command).env("LENTERA_POST", &tweaks.post_command);
    }
    if auto {
        cmd.envs(tools.hardware.tuning());
    }
    if matches!(resolve(game, tools)?, Runner::Wine(_) | Runner::Proton(_)) {
        // Catat DLL yang hilang supaya bisa diperbaiki otomatis.
        cmd.env("WINEDEBUG", "err+module");
    }
    cmd.envs(parse_env(&tools.global_env)?);
    cmd.envs(tweak_env(&tweaks, &tools.hardware)).envs(envs).envs(parse_env(&game.env)?);
    if let Some(dir) = game.executable.parent() {
        cmd.current_dir(dir);
    }
    Ok(cmd)
}

fn gamescope_args(t: &Tweaks) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    for (flag, value) in [("-W", t.gs_width), ("-H", t.gs_height), ("-w", t.gs_game_width), ("-h", t.gs_game_height), ("-r", t.fps_limit)] {
        if value > 0 {
            args.extend([flag.to_string(), value.to_string()]);
        }
    }
    if t.gs_fullscreen {
        args.push("-f".into());
    }
    args.extend(shell_words::split(&t.gs_args).map_err(|e| format!("Gamescope: {e}"))?);
    args.push("--".into());
    Ok(args)
}

pub fn tweak_env(t: &Tweaks, hardware: &Hardware) -> Vec<(&'static str, String)> {
    let mut env: Vec<(&str, String)> = [
        (t.dxvk_hud, "DXVK_HUD", "fps,frametimes"),
        (t.fsr, "WINE_FULLSCREEN_FSR", "1"),
        (t.wayland, "PROTON_ENABLE_WAYLAND", "1"),
        (t.no_esync, "PROTON_NO_ESYNC", "1"),
        (t.no_fsync, "PROTON_NO_FSYNC", "1"),
        (t.wined3d, "PROTON_USE_WINED3D", "1"),
        (t.large_address, "PROTON_FORCE_LARGE_ADDRESS_AWARE", "1"),
        (t.proton_log, "PROTON_LOG", "1"),
        (t.ray_tracing, "VKD3D_CONFIG", "dxr"),
    ]
    .into_iter()
    .filter(|x| x.0)
    .map(|x| (x.1, x.2.to_string()))
    .collect();
    if t.fps_limit > 0 {
        env.push(("DXVK_FRAME_RATE", t.fps_limit.to_string()));
    }
    for (key, value) in [("WINEDLLOVERRIDES", &t.dll_overrides), ("LC_ALL", &t.locale)] {
        if !value.trim().is_empty() {
            env.push((key, value.trim().into()));
        }
    }
    let nvidia = hardware.gpus.contains(&crate::hardware::Gpu::Nvidia);
    match t.gpu {
        GpuChoice::Auto => {}
        GpuChoice::Discrete if nvidia => env.extend([("__NV_PRIME_RENDER_OFFLOAD", "1".into()), ("__GLX_VENDOR_LIBRARY_NAME", "nvidia".into()), ("__VK_LAYER_NV_optimus", "NVIDIA_only".into())]),
        GpuChoice::Discrete => env.push(("DRI_PRIME", "1".into())),
        GpuChoice::Integrated => env.extend([("DRI_PRIME", "0".into()), ("__NV_PRIME_RENDER_OFFLOAD", "0".into()), ("__GLX_VENDOR_LIBRARY_NAME", "mesa".into()), ("__VK_LAYER_NV_optimus", "non_NVIDIA_only".into())]),
    }
    env
}

/// Perintah lengkap seperti yang akan dijalankan, untuk diperiksa pengguna.
pub fn preview(game: &Game, data: &Path, tools: &Tools) -> String {
    match build(game, data, tools) {
        Ok(c) => {
            let mut lines: Vec<String> = c.get_envs().filter_map(|(k, v)| Some(format!("{}={}", k.to_string_lossy(), shell_words::quote(&v?.to_string_lossy())))).collect();
            let argv: Vec<String> = std::iter::once(c.get_program()).chain(c.get_args()).map(|a| shell_words::quote(&a.to_string_lossy()).into_owned()).collect();
            lines.push(argv.join(" "));
            lines.join("\n")
        }
        Err(e) => e,
    }
}

/// `winecfg`, `regedit`, atau `winetricks` di dalam prefix game.
pub fn prefix_tool(game: &Game, data: &Path, tools: &Tools, tool: &str) -> Result<Command, String> {
    let prefix = prefix_path(game, data);
    fs::create_dir_all(&prefix).map_err(|e| e.to_string())?;
    let mut cmd = match resolve(game, tools)? {
        Runner::Proton(dir) => {
            let mut c = Command::new(tools.umu.clone().or_else(|| find_in_path("umu-run")).ok_or("umu-launcher belum terpasang")?);
            c.arg(tool).env("PROTONPATH", dir).env("GAMEID", "umu-default");
            c
        }
        Runner::Wine(wine) if tool == "winetricks" => {
            let mut c = Command::new(find_in_path("winetricks").ok_or("winetricks belum terpasang")?);
            c.env("WINE", wine);
            c
        }
        Runner::Wine(wine) => {
            let mut c = Command::new(wine);
            c.arg(tool);
            c
        }
        _ => return Err("Alat ini hanya untuk game Windows".into()),
    };
    cmd.env("WINEPREFIX", prefix);
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(runner: Runner) -> Game {
        Game { manual_tune: true, id: 7, executable: "/bin/sh".into(), runner, args: "-a \"b c\"".into(), ..Default::default() }
    }

    fn args(c: &Command) -> Vec<String> {
        c.get_args().map(|a| a.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn native_keeps_quoted_args() {
        let c = build(&game(Runner::Native), Path::new("/d"), &Tools::default()).unwrap();
        assert_eq!(c.get_program(), "/bin/sh");
        assert_eq!(args(&c), ["-a", "b c"]);
    }

    #[test]
    fn wine_and_proton() {
        let c = build(&game(Runner::Wine("/usr/bin/wine".into())), Path::new("/d"), &Tools::default()).unwrap();
        assert_eq!(args(&c)[0], "/bin/sh");
        assert!(c.get_envs().any(|(k, v)| k == "WINEPREFIX" && v.unwrap() == "/d/prefixes/7"));

        let c = build(&game(Runner::Proton("/p".into())), Path::new("/d"), &Tools::default()).unwrap();
        assert_eq!(c.get_program(), "/p/proton");
        assert_eq!(args(&c)[..2], ["run", "/bin/sh"]);

        let c = build(&game(Runner::Proton("/p".into())), Path::new("/d"), &Tools { umu: Some("/umu-run".into()), ..Default::default() }).unwrap();
        assert_eq!(c.get_program(), "/umu-run");
    }

    #[test]
    fn auto_picks_proton_for_exe() {
        let mut g = game(Runner::Auto);
        let tools = Tools { proton: Some("/p".into()), ..Default::default() };
        assert_eq!(resolve(&g, &tools).unwrap(), Runner::Native);
        g.executable = "/x/Game.EXE".into();
        assert_eq!(resolve(&g, &tools).unwrap(), Runner::Proton("/p".into()));
        assert!(resolve(&g, &Tools::default()).is_err());
    }

    #[test]
    fn tweaks_become_env_and_user_env_wins() {
        let mut g = game(Runner::Native);
        g.tweaks.fps_limit = 60;
        g.tweaks.wrapper = "/usr/bin/env -i".into();
        g.env = "DXVK_FRAME_RATE=30".into();
        let tools = Tools { global_env: "A=1".into(), ..Default::default() };
        let c = build(&g, Path::new("/d"), &tools).unwrap();
        assert_eq!(c.get_program(), "/usr/bin/env");
        assert_eq!(args(&c)[..2], ["-i", "/bin/sh"]);
        let var = |k: &str| c.get_envs().find(|e| e.0 == k).and_then(|e| e.1).map(|v| v.to_string_lossy().into_owned());
        assert_eq!(var("DXVK_FRAME_RATE").unwrap(), "30");
        assert_eq!(var("A").unwrap(), "1");
    }

    #[test]
    fn global_defaults_gpu_and_hooks() {
        let tools = Tools { defaults: Tweaks { post_command: "echo post".into(), fps_limit: 90, gpu: GpuChoice::Discrete, ..Default::default() }, ..Default::default() };
        let mut g = game(Runner::Native);
        g.args = String::new();
        let c = build(&g, Path::new("/d"), &tools).unwrap();
        assert_eq!(c.get_program(), "/bin/sh");
        let text = preview(&g, Path::new("/d"), &tools);
        assert!(text.contains("DXVK_FRAME_RATE=90") && text.contains("DRI_PRIME=1"), "{text}");
        g.tweaks.fps_limit = 30;
        assert!(preview(&g, Path::new("/d"), &tools).contains("DXVK_FRAME_RATE=30"));
        let t = Tweaks { gs_width: 1920, gs_fullscreen: true, ..Default::default() };
        assert_eq!(gamescope_args(&t).unwrap(), ["-W", "1920", "-f", "--"]);
    }

    #[test]
    fn hook_runs_after_stop() {
        let data = std::env::temp_dir().join(format!("lentera-hook-{}", std::process::id()));
        let mut g = game(Runner::Native);
        g.args = "-c 'sleep 30'".into();
        g.tweaks.pre_command = "echo pre".into();
        g.tweaks.post_command = "echo post".into();
        let (tx, rx) = std::sync::mpsc::channel();
        let run = crate::process::launch(&g, &data, &Tools::default(), tx, || {}).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(400));
        run.stop();
        rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        let log = fs::read_to_string(crate::process::log_path(&data, g.id)).unwrap();
        assert!(log.contains("pre") && log.contains("post"), "{log}");
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn bad_input_is_rejected() {
        assert!(parse_env("A=1\n# x\nB=x=y").unwrap().len() == 2);
        assert!(parse_env("SALAH").is_err());
        let mut g = game(Runner::Native);
        g.args = "\"belum ditutup".into();
        assert!(build(&g, Path::new("/d"), &Tools::default()).is_err());
        g.executable = "/tidak/ada".into();
        assert!(build(&g, Path::new("/d"), &Tools::default()).is_err());
    }
}
