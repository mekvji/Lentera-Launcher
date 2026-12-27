//! Gambar sampul dan banner: salin ke folder data, muat di latar belakang.

use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::{collections::HashMap, fs, path::{Path, PathBuf}, sync::mpsc, thread, time::SystemTime, sync::atomic::{AtomicU32, Ordering}};

/// Batas ukuran gambar di memori, diatur dari Pengaturan.
pub static MAX_SIDE: AtomicU32 = AtomicU32::new(1600);

#[derive(Default)]
pub struct Cache {
    /// `None` = sedang dimuat atau gagal.
    textures: HashMap<PathBuf, Option<TextureHandle>>,
    channel: Option<(mpsc::Sender<Loaded>, mpsc::Receiver<Loaded>)>,
}

type Loaded = (PathBuf, ColorImage);

impl Cache {
    pub fn get(&mut self, ctx: &Context, path: &Path) -> Option<TextureHandle> {
        if path.as_os_str().is_empty() {
            return None;
        }
        let (tx, rx) = self.channel.get_or_insert_with(mpsc::channel);
        while let Ok((p, image)) = rx.try_recv() {
            let texture = ctx.load_texture(p.to_string_lossy(), image, TextureOptions::LINEAR);
            self.textures.insert(p, Some(texture));
        }
        if let Some(t) = self.textures.get(path) {
            return t.clone();
        }
        self.textures.insert(path.into(), None);
        let (tx, ctx, path) = (tx.clone(), ctx.clone(), path.to_path_buf());
        thread::spawn(move || {
            if let Ok(image) = decode(&path) {
                let _ = tx.send((path, image));
                ctx.request_repaint();
            }
        });
        None
    }
}

fn decode(path: &Path) -> Result<ColorImage, String> {
    let image = image::ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;
    // Batasi ukuran supaya hemat memori dan aman untuk GPU lama.
    let max = MAX_SIDE.load(Ordering::Relaxed);
    let image = if image.width() > max || image.height() > max { image.thumbnail(max, max) } else { image }.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, &image))
}

/// Salin gambar pilihan pengguna ke `data/art` supaya tidak hilang bila file asal dipindah.
/// Bila `source` sudah ada di sana, dikembalikan apa adanya.
pub fn import(data: &Path, source: &Path, id: u64, kind: &str) -> Result<PathBuf, String> {
    let dir = data.join("art");
    if source.as_os_str().is_empty() || source.parent() == Some(&dir) {
        return Ok(source.into());
    }
    decode(source).map_err(|e| format!("Gambar {kind} tidak bisa dibaca (pakai PNG, JPG, WEBP, atau BMP): {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let ext = source.extension().and_then(|e| e.to_str()).unwrap_or("img");
    let target = dir.join(format!("{id}-{kind}-{stamp}.{ext}"));
    fs::copy(source, &target).map_err(|e| e.to_string())?;
    Ok(target)
}

/// Hapus hanya salinan milik Lentera, tidak pernah file asli pengguna.
pub fn discard(data: &Path, path: &Path) {
    if path.parent() == Some(&data.join("art")) {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_copies_and_discard_is_safe() {
        let data = std::env::temp_dir().join(format!("lentera-art-{}", std::process::id()));
        fs::create_dir_all(&data).unwrap();
        let src = data.join("asal.png");
        image::RgbaImage::new(4, 6).save(&src).unwrap();
        let copy = import(&data, &src, 1, "sampul").unwrap();
        assert!(copy.starts_with(data.join("art")) && copy.is_file());
        assert_eq!(import(&data, &copy, 1, "sampul").unwrap(), copy);
        discard(&data, &src);
        discard(&data, &copy);
        assert!(src.is_file() && !copy.exists());
        fs::write(&src, "bukan gambar").unwrap();
        assert!(import(&data, &src, 1, "banner").is_err());
        fs::remove_dir_all(data).unwrap();
    }
}
