# Lentera

Launcher game lokal yang ringan untuk Linux, ditulis dengan Rust + egui.

## Fitur
- DirectX 9 otomatis; perbaikan otomatis lalu mulai ulang saat DLL hilang atau DXVK gagal
- Pengaturan > Library: library sistem dan komponen Windows yang kurang, dengan tombol unduh
- Uninstall komponen (DLL bawaan Wine dipulihkan), progress bar, tombol Batal, dan log langsung
- Tombol ikon ringkas dengan tooltip, termasuk buka folder game
- Reset ke default per bagian Pengaturan dan per game
- Navigasi maju/mundur, koleksi yang bisa dilipat, animasi pegas, toast
- Pengaturan per kategori dengan pencarian: tampilan, animasi, suara, runner, performa, expert, log, cadangan
- Per game dan global: gamescope, pilihan GPU, batas thread CPU, nice, skrip sebelum/sesudah, pratinjau perintah
- Splash lentera beranimasi dengan efek suara (bisa dilewati atau dimatikan)
- Sidebar, rak "Baru dimainkan", favorit, pengurutan, menu klik kanan
- Editor game bertab: Info, Gambar, Jalankan, Performa, Expert (winecfg, regedit, winetricks, DLL override, batas FPS, dll.)
- Pengaturan: suara, volume, skala antarmuka, environment global, perbarui GE-Proton
- Tampilan ala Steam: grid sampul, halaman game dengan banner, animasi transisi
- Sampul, banner, nama, dan deskripsi bisa diganti (PNG, JPG, WEBP, BMP)
- Saat dibuka: cek GE-Proton (sudah termasuk Wine) dan umu-launcher; bila belum ada wajib diunduh (checksum SHA-256 diverifikasi)
- Tarik atau pilih ISO: installer dijalankan, program game ditemukan otomatis
- Tambah game `.exe` atau Linux cukup dengan memilih filenya
- Deteksi CPU, RAM, GPU, Vulkan dan setelan otomatis (GameMode bila ada, shader cache, GPU diskrit, FSR untuk GPU Intel)
- Setelan manual tetap ada di "Setelan lanjutan"
- Lama bermain dan log per game

Data tersimpan di `~/.local/share/lentera/`.

## Menjalankan
    chmod +x Lentera-x86_64.AppImage
    ./Lentera-x86_64.AppImage

Butuh glibc 2.31+, OpenGL, dan X11 atau Wayland. Tanpa FUSE, tambahkan `--appimage-extract-and-run`.
Butuh python3. GE-Proton diunduh saat pertama dibuka. ISO dibuka dengan udisks2 (cadangan: 7z).
Drag-and-drop hanya di X11.

## Build
    cargo test
    ./packaging/build-appimage.sh

## Belum ada
Login toko (Epic/GOG/Amazon), unduh game, pembaruan GE-Proton, ISO multi-disc, cover art, cloud save.

## Kredit
Dibuat oleh [t.me/rapaldy](https://t.me/rapaldy). Game playable: [t.me/lenteraproton](https://t.me/lenteraproton).

Suara butuh salah satu dari `pw-play`, `paplay`, atau `aplay`.

## Pintasan
Esc / Alt+← kembali · Alt+→ maju · Ctrl+O tambah game · Ctrl+F cari · Ctrl+, pengaturan

## 1.0

- Game Windows bisa dipindahkan (bukan disalin) ke `C:\Program Files (x86)\Steam\steamapps\common` di prefix-nya
- Mod & tool: jalankan installer di prefix game, pasang mod dari arsip, buka Documents/AppData
- Tab Steam: klien Steam resmi, halaman Workshop, tautkan mod Workshop yang sudah diunduh
- Backup save, pindah game, penyimpanan, profil setelan, shortcut, diagnosa, preset
- Grafik CPU/GPU/RAM/suhu, laporan sesi, statistik, screenshot, mode gamepad (F11), file laporan bug
- Belum ada: bahasa Inggris

## Versi 1.1

- **Satu game dalam satu waktu.** Selama game berjalan (termasuk game Steam), game lain tidak bisa dijalankan. Mode gamepad hanya menampilkan tombol Hentikan.
- **Steam.** Tab STEAM bisa mengunduh dan memasang klien Steam resmi (Flatpak). Steam berjalan di jendelanya sendiri. Game yang terpasang muncul di perpustakaan dan diluncurkan lewat Steam. Waktu bermain game Steam tidak dicatat Lentera.
- **Batas Lentera** (Pengaturan): batas RAM (butuh systemd; hanya memperlambat bila terlampaui), jumlah thread CPU, dan kualitas gambar. Game dan Steam tidak ikut dibatasi.
- Komunitas pindah menjadi ikon di pojok kanan atas.
