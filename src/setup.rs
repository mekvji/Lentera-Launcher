//! Komponen wajib (umu-launcher + GE-Proton): cek, unduh, verifikasi, ekstrak.

use sha2::{Digest, Sha256};
use std::{fs, io::{Read, Write}, path::{Path, PathBuf}};

pub struct Component {
    pub name: &'static str,
    pub repo: &'static str,
    pub dir: &'static str,
    matches: fn(&str) -> bool,
    /// File penanda bahwa komponen sudah lengkap.
    marker: &'static str,
}

pub const UMU: Component = Component {
    name: "umu-launcher",
    repo: "Open-Wine-Components/umu-launcher",
    dir: "umu",
    matches: |n| n.ends_with("-zipapp.tar"),
    marker: "umu-run",
};

pub const PROTON: Component = Component {
    name: "GE-Proton (Wine)",
    repo: "GloriousEggroll/proton-ge-custom",
    dir: "proton",
    matches: |n| n.starts_with("GE-Proton") && n.ends_with(".tar.gz") && !n.contains("aarch64"),
    marker: "proton",
};

/// Cari folder berisi file penanda, di `tools/<dir>` atau satu tingkat di bawahnya.
pub fn installed(data: &Path, c: &Component) -> Option<PathBuf> {
    let root = data.join("tools").join(c.dir);
    if root.join(c.marker).is_file() {
        return Some(root);
    }
    fs::read_dir(root).ok()?.flatten().map(|e| e.path()).find(|p| p.join(c.marker).is_file())
}

fn get(url: &str) -> Result<ureq::Body, String> {
    ureq::get(url)
        .header("User-Agent", "lentera")
        .call()
        .map(|r| r.into_body())
        .map_err(|e| format!("Unduhan gagal: {e}"))
}

pub fn install(data: &Path, c: &Component, api: &str, progress: impl FnMut(u64, u64) -> bool) -> Result<(), String> {
    let text = get(&format!("{api}/repos/{}/releases/latest", c.repo))?.read_to_string().map_err(|e| e.to_string())?;
    let release: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let asset = release["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|a| a["name"].as_str().is_some_and(c.matches)))
        .ok_or_else(|| format!("File {} tidak ada di rilis terbaru", c.name))?;
    let url = asset["browser_download_url"].as_str().ok_or("URL unduhan kosong")?;
    // GitHub menyertakan SHA-256 tiap file; tanpa itu unduhan ditolak.
    let expected = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).ok_or("Checksum tidak tersedia")?;
    let size = asset["size"].as_u64().unwrap_or(0);

    let tools = data.join("tools");
    fs::create_dir_all(&tools).map_err(|e| e.to_string())?;
    let part = tools.join(format!("{}.part", c.dir));
    let tmp = tools.join(format!("{}.tmp", c.dir));
    let result = download(url, &part, expected, size, progress).and_then(|()| {
        let _ = fs::remove_dir_all(&tmp);
        let name = asset["name"].as_str().unwrap_or_default();
        unpack(&part, &tmp, name.ends_with(".gz"))?;
        let dest = tools.join(c.dir);
        let _ = fs::remove_dir_all(&dest);
        fs::rename(&tmp, dest).map_err(|e| e.to_string())
    });
    let _ = fs::remove_file(part);
    let _ = fs::remove_dir_all(tmp);
    result?;
    installed(data, c).map(|_| ()).ok_or_else(|| format!("Isi arsip {} tidak sesuai", c.name))
}

fn download(url: &str, to: &Path, expected: &str, size: u64, mut progress: impl FnMut(u64, u64) -> bool) -> Result<(), String> {
    let mut reader = get(url)?.into_reader();
    let mut file = fs::File::create(to).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 128 * 1024];
    let mut done = 0;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("Unduhan terputus: {e}"))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| format!("Gagal menulis (disk penuh?): {e}"))?;
        done += n as u64;
        if !progress(done, size) {
            return Err("Unduhan dibatalkan".into());
        }
    }
    let actual: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if actual == expected { Ok(()) } else { Err("Checksum tidak cocok, coba unduh ulang".into()) }
}

fn unpack(archive: &Path, to: &Path, gzip: bool) -> Result<(), String> {
    let file = fs::File::open(archive).map_err(|e| e.to_string())?;
    let reader: Box<dyn Read> = if gzip { Box::new(flate2::read::GzDecoder::new(file)) } else { Box::new(file) };
    tar::Archive::new(reader).unpack(to).map_err(|e| format!("Gagal ekstrak: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::BufRead, net::TcpListener, thread};

    /// Server palsu pengganti GitHub: satu respons rilis, satu file.
    fn serve(archive: Vec<u8>, digest: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let json = format!(
            r#"{{"assets":[{{"name":"umu-launcher-9-zipapp.tar","size":{},"digest":"sha256:{digest}","browser_download_url":"{base}/file"}}]}}"#,
            archive.len()
        );
        thread::spawn(move || {
            for mut s in listener.incoming().take(2).flatten() {
                let mut reader = std::io::BufReader::new(s.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap() > 2 {
                    line.clear();
                }
                let body = if first.contains("/file") { &archive[..] } else { json.as_bytes() };
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(body);
            }
        });
        base
    }

    #[test]
    fn download_verifies_checksum() {
        let data = std::env::temp_dir().join(format!("lentera-setup-{}", std::process::id()));
        // Lebih dari 10 MB untuk memastikan tidak ada batas ukuran unduhan.
        let content = vec![7u8; 12 << 20];
        let mut tar = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o755);
        tar.append_data(&mut header, "umu/umu-run", &content[..]).unwrap();
        let archive = tar.into_inner().unwrap();
        let good: String = Sha256::digest(&archive).iter().map(|b| format!("{b:02x}")).collect();

        let bad = serve(archive.clone(), "0".repeat(64));
        assert!(install(&data, &UMU, &bad, |_, _| true).unwrap_err().contains("Checksum"));
        assert!(installed(&data, &UMU).is_none());

        install(&data, &UMU, &serve(archive, good), |_, _| true).unwrap();
        assert!(installed(&data, &UMU).unwrap().join("umu-run").is_file());
        fs::remove_dir_all(data).unwrap();
    }
}
