//! Deteksi spesifikasi perangkat dan setelan otomatis yang aman.

use std::{fs, path::Path};

#[derive(Debug, Default, Clone)]
pub struct Hardware {
    pub cpu: String,
    pub threads: usize,
    pub ram_gb: u64,
    pub gpus: Vec<Gpu>,
    /// Vulkan yang cukup untuk DXVK (1.3 ke atas).
    pub vulkan: bool,
    /// Loader Vulkan 32-bit; dibutuhkan game 32-bit (umumnya game DirectX 9).
    pub vulkan32: bool,
    /// Versi Vulkan GPU bila `vulkaninfo` tersedia.
    pub vulkan_version: Option<(u32, u32)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gpu {
    Nvidia,
    Amd,
    Intel,
    Other,
}

pub fn detect() -> Hardware {
    let cpu = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let mem = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let mut gpus = Vec::new();
    for entry in fs::read_dir("/sys/class/drm").into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let vendor = fs::read_to_string(entry.path().join("device/vendor")).unwrap_or_default();
        gpus.push(match vendor.trim() {
            "0x10de" => Gpu::Nvidia,
            "0x1002" => Gpu::Amd,
            "0x8086" => Gpu::Intel,
            _ => Gpu::Other,
        });
    }
    let icd = ["/usr/share/vulkan/icd.d", "/etc/vulkan/icd.d"]
        .iter()
        .any(|d| fs::read_dir(d).is_ok_and(|mut e| e.next().is_some()));
    let loader = ["/usr/lib/x86_64-linux-gnu", "/usr/lib64", "/usr/lib"]
        .iter()
        .any(|d| Path::new(d).join("libvulkan.so.1").exists());
    let vulkan_version = std::process::Command::new("vulkaninfo").arg("--summary").output().ok().and_then(|o| api_version(&String::from_utf8_lossy(&o.stdout)));
    let vulkan32 = ["/usr/lib/i386-linux-gnu", "/usr/lib32", "/usr/lib"].iter().any(|d| is_elf32(&Path::new(d).join("libvulkan.so.1")));
    Hardware {
        cpu: cpu.lines().find_map(|l| l.strip_prefix("model name")).map_or("CPU tidak dikenal".into(), |l| l.trim_start_matches([' ', '\t', ':']).into()),
        threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
        ram_gb: mem
            .lines()
            .find_map(|l| l.strip_prefix("MemTotal:"))
            .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
            .map_or(0, |kb| (kb + (1 << 19)) >> 20),
        gpus,
        vulkan: icd && loader && vulkan_version.is_none_or(|v| v >= (1, 3)),
        vulkan32,
        vulkan_version,
    }
}

/// Versi tertinggi di antara GPU asli (llvmpipe = emulasi CPU, diabaikan).
fn api_version(summary: &str) -> Option<(u32, u32)> {
    summary
        .split("\nGPU")
        .filter(|block| !block.contains("PHYSICAL_DEVICE_TYPE_CPU"))
        .filter_map(|block| {
            let line = block.lines().find(|l| l.trim_start().starts_with("apiVersion"))?;
            let mut parts = line.split_once('=')?.1.trim().split('.');
            Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
        })
        .max()
}

fn is_elf32(path: &Path) -> bool {
    let mut head = [0; 5];
    fs::File::open(path).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head)).is_ok() && head == *b"\x7fELF\x01"
}

impl Hardware {
    /// Environment yang dipasang otomatis; environment milik pengguna menimpanya.
    pub fn tuning(&self) -> Vec<(&'static str, &'static str)> {
        let mut env = Vec::new();
        let nvidia = self.gpus.contains(&Gpu::Nvidia);
        if !self.vulkan {
            env.push(("PROTON_USE_WINED3D", "1"));
        }
        if nvidia {
            env.push(("PROTON_ENABLE_NVAPI", "1"));
            env.push(("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP", "1"));
        } else {
            env.push(("MESA_SHADER_CACHE_MAX_SIZE", "4G"));
        }
        if self.gpus.len() > 1 {
            // Laptop dua GPU: pakai GPU yang kencang.
            if nvidia {
                env.push(("__NV_PRIME_RENDER_OFFLOAD", "1"));
                env.push(("__GLX_VENDOR_LIBRARY_NAME", "nvidia"));
                env.push(("__VK_LAYER_NV_optimus", "NVIDIA_only"));
            } else {
                env.push(("DRI_PRIME", "1"));
            }
        } else if self.gpus == [Gpu::Intel] {
            env.push(("WINE_FULLSCREEN_FSR", "1"));
        }
        env
    }

    pub fn summary(&self) -> String {
        let gpu: Vec<_> = self.gpus.iter().map(|g| format!("{g:?}")).collect();
        format!(
            "{} ({} thread) · RAM {} GB · GPU {} · Vulkan {}",
            self.cpu,
            self.threads,
            self.ram_gb,
            if gpu.is_empty() { "tidak terdeteksi".into() } else { gpu.join(" + ") },
            match (self.vulkan, self.vulkan_version) {
                (_, Some((a, b))) => format!("{a}.{b}"),
                (true, None) => "ada".into(),
                (false, None) => "TIDAK ADA".into(),
            }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vulkan_version_ignores_software_gpu() {
        let text = "Devices:\nGPU0:\n\tapiVersion = 1.2.195\n\tdeviceType = PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU\nGPU1:\n\tapiVersion = 1.3.0\n\tdeviceType = PHYSICAL_DEVICE_TYPE_CPU\n";
        assert_eq!(api_version(text), Some((1, 2)));
        assert_eq!(api_version("tidak ada"), None);
    }

    #[test]
    fn tuning_follows_gpu() {
        let has = |h: &Hardware, k: &str| h.tuning().iter().any(|e| e.0 == k);
        let mut h = Hardware { gpus: vec![Gpu::Intel], vulkan: true, ..Default::default() };
        assert!(has(&h, "WINE_FULLSCREEN_FSR") && !has(&h, "PROTON_USE_WINED3D"));
        h.gpus.push(Gpu::Nvidia);
        assert!(has(&h, "__NV_PRIME_RENDER_OFFLOAD") && !has(&h, "DRI_PRIME"));
        h.vulkan = false;
        assert!(has(&h, "PROTON_USE_WINED3D"));
    }
}
