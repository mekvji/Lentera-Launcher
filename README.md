<div align="center">

# 🏮 Lentera Launcher

**Lightweight local game launcher for Linux**  
*Built with Rust + egui — play your games, locally.*

[![Platform](https://flat.badgen.net/badge/Platform/Linux/FCC624?labelColor=555&icon=https://cdn.simpleicons.org/linux/FCC624)](https://kernel.org)
[![Language](https://flat.badgen.net/badge/Language/Rust/000000?labelColor=555&icon=https://cdn.simpleicons.org/rust/FFFFFF)](https://www.rust-lang.org)
[![UI](https://flat.badgen.net/badge/UI/egui/6E4AFF?labelColor=555)](https://github.com/emilk/egui)
[![Version](https://flat.badgen.net/badge/Version/1.1/00C853?labelColor=555)](#-changelog)

[![Runner](https://flat.badgen.net/badge/Runner/GE--Proton/8B0000?labelColor=555)](https://github.com/GloriousEggroll/proton-ge-custom)
[![Steam](https://flat.badgen.net/badge/Steam/Flatpak/1B2838?labelColor=555&icon=https://cdn.simpleicons.org/steam/FFFFFF)](https://flathub.org)

</div>

---

## 📖 Table of Contents

> [!TIP]
> Use the links below to jump straight to any section.

| | Section |
|:---:|---|
| 🎮 | [Features](#-features) |
| 🚀 | [Running](#-running) |
| 🛠️ | [Build](#️-build) |
| 🧩 | [Not Yet Implemented](#-not-yet-implemented) |
| 👤 | [Credits](#-credits) |
| ⌨️ | [Shortcuts](#️-shortcuts) |
| 📜 | [Changelog](#-changelog) |

---

## ✨ Features

<table>
<tr>
<td width="50%" valign="top">

### 🎮 Game Management

- 🪟 Automatic **DirectX 9** — auto-repair & restart when DLLs are missing or DXVK fails
- 🖱️ Add Windows `.exe` or Linux games by simply selecting the file
- 💿 Drag or select an **ISO** — installer runs, game executable is found automatically
- 📦 Windows games can be **moved** (not copied) to `C:\Program Files (x86)\Steam\steamapps\common` in their prefix
- 🧩 **Mods & tools** — run installers in the game prefix, install mods from archives, open Documents/AppData

### ⚙️ Settings & Tuning

- 🗂️ Settings by category with search — appearance, animation, sound, runner, performance, expert, log, backup
- 🎛️ Per-game and global — **gamescope**, GPU selection, CPU thread limit, nice, pre/post scripts, command preview
- 🔄 Reset to defaults per Settings section and per game
- 🛠️ **Advanced settings** remain manual — winecfg, regedit, winetricks, DLL override, FPS limit

### 🖥️ Detection & Automation

- 🧠 CPU, RAM, GPU, **Vulkan** detection with automatic settings
- ⚡ **GameMode** if available, shader cache, discrete GPU, **FSR** for Intel GPUs

</td>
<td width="50%" valign="top">

### 🎨 Interface

- 🖼️ Steam-style layout — cover grid, game page with banner, transition animations
- 🏮 Animated **lantern splash screen** with sound effects (skippable or disableable)
- 📚 Sidebar, "Recently played" shelf, favorites, sorting, right-click menu
- 🗂️ Tabbed game editor — **Info · Images · Run · Performance · Expert**
- 🎯 Compact icon buttons with tooltips, including open game folder
- 🔙 Forward/back navigation, collapsible collections, spring animations, toasts
- 🖌️ Cover, banner, name, and description can be replaced (**PNG · JPG · WEBP · BMP**)

### 🔊 Sound & Experience

- 🎵 Sound requires one of `pw-play`, `paplay`, or `aplay`
- 🔉 Volume, UI scale, global environment settings
- 📝 Playtime and **per-game logs**

### 📦 Library & Components

- 📚 **Settings > Library** — missing system libraries and Windows components, with download buttons
- 🧹 Uninstall components (built-in Wine DLLs restored), progress bar, **Cancel**, live log

### 🔧 Startup

- 🔍 Checks **GE-Proton** (includes Wine) and **umu-launcher** on startup
- ⬇️ Missing? Must be downloaded — **SHA-256 checksum verified**

### 💾 Data Location

> 📁 Data is stored in `~/.local/share/lentera/`

</td>
</tr>
</table>

---

## 🚀 Running

```bash
chmod +x Lentera-x86_64.AppImage
./Lentera-x86_64.AppImage
```

### 📋 Requirements

| Icon | Requirement |
|:---:|---|
| 🐧 | `glibc 2.31+` |
| 🎨 | `OpenGL` |
| 🖥️ | `X11` or `Wayland` |
| 🐍 | `python3` |
| 🔊 | Sound: one of `pw-play`, `paplay`, or `aplay` |

### 📝 Notes

> [!NOTE]
> - 🧩 Without **FUSE**, add `--appimage-extract-and-run`
> - ⬇️ **GE-Proton** is downloaded on first launch
> - 💿 **ISO** is opened with `udisks2` (fallback: `7z`)
> - 🖱️ **Drag-and-drop** only on X11

---

## 🛠️ Build

```bash
cargo test
./packaging/build-appimage.sh
```

---

## 🧩 Not Yet Implemented

| Icon | Area | Status |
|:---:|---|:---:|
| 🛒 | Store login (Epic / GOG / Amazon) | ❌ |
| ⬇️ | Game downloads | ❌ |
| 🔄 | GE-Proton updates | ❌ |
| 💿 | Multi-disc ISO | ❌ |
| 🎨 | Cover art | ❌ |
| ☁️ | Cloud saves | ❌ |
| 🌐 | English language | ❌ |

---

## 👤 Credits

<table>
<tr>
<td align="center" width="50%">

### 🏮 Creator

[![Telegram](assets/badges/telegram-creator.svg)](https://t.me/rapaldy)

**Rapaldy** — developer & maintainer

</td>
<td align="center" width="50%">

### 🎮 Playable Games

[![Telegram](assets/badges/telegram-games.svg)](https://t.me/lenteraproton)

Community channel for playable games

</td>
</tr>
</table>

---

## ⌨️ Shortcuts

<table>
<tr>
<th align="center">Keys</th>
<th align="left">Action</th>
</tr>
<tr>
<td align="center"><kbd>Esc</kbd> / <kbd>Alt</kbd> + <kbd>←</kbd></td>
<td>⬅️ Back</td>
</tr>
<tr>
<td align="center"><kbd>Alt</kbd> + <kbd>→</kbd></td>
<td>➡️ Forward</td>
</tr>
<tr>
<td align="center"><kbd>Ctrl</kbd> + <kbd>O</kbd></td>
<td>➕ Add game</td>
</tr>
<tr>
<td align="center"><kbd>Ctrl</kbd> + <kbd>F</kbd></td>
<td>🔍 Search</td>
</tr>
<tr>
<td align="center"><kbd>Ctrl</kbd> + <kbd>,</kbd></td>
<td>⚙️ Settings</td>
</tr>
<tr>
<td align="center"><kbd>F11</kbd></td>
<td>🎮 Gamepad mode</td>
</tr>
</table>

---

## 📜 Changelog

### 🏷️ Version 1.0

<details open>
<summary><b>Click to toggle</b></summary>

<br>

- 📦 Windows games can be **moved** (not copied) to `C:\Program Files (x86)\Steam\steamapps\common` in their prefix
- 🧩 **Mods & tools** — run installers in the game prefix, install mods from archives, open Documents/AppData
- 🎮 **Steam tab** — official Steam client, Workshop page, link already-downloaded Workshop mods
- 💾 **Save backup**, move game, storage, settings profiles, shortcuts, diagnostics, presets
- 📊 CPU/GPU/RAM/temperature graphs, session reports, statistics, screenshots, **gamepad mode (F11)**, bug report file
- 🚫 Not yet implemented — English language

</details>

### 🏷️ Version 1.1

<details open>
<summary><b>Click to toggle</b></summary>

<br>

- 🎯 **One game at a time** — while a game is running (including Steam games), other games cannot be launched. Gamepad mode only shows the **Stop** button.
- 🎮 **Steam** — the STEAM tab can download and install the official Steam client (**Flatpak**). Steam runs in its own window. Installed games appear in the library and are launched through Steam. Playtime for Steam games is **not** recorded by Lentera.
- 🚦 **Lentera limits** (Settings) — RAM limit (requires `systemd`; only slows down when exceeded), CPU thread count, and image quality. Games and Steam are **not** limited.
- 🌐 **Community** has moved to an icon in the top-right corner.

</details>

---

<div align="center">

### 💖 Made with love for Linux gamers

[![Rust](https://flat.badgen.net/badge/Made%20with/Rust/000000?labelColor=555&icon=https://cdn.simpleicons.org/rust/FFFFFF)](https://www.rust-lang.org)
[![egui](https://flat.badgen.net/badge/Powered%20by/egui/6E4AFF?labelColor=555)](https://github.com/emilk/egui)
[![Linux](https://flat.badgen.net/badge/Linux/FCC624?labelColor=555&icon=https://cdn.simpleicons.org/linux/FCC624)](https://kernel.org)

<br>

> 🏮 **Lentera** — *play your games, locally.*

</div>
