//! Lectura del hardware desde /sys, /proc o la salida de `lspci -n`.

use serde::Serialize;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fabricante {
    Nvidia,
    Amd,
    Intel,
    Otro,
}

impl Fabricante {
    fn desde_id(vendor: u16) -> Self {
        match vendor {
            0x10de => Self::Nvidia,
            0x1002 | 0x1022 => Self::Amd,
            0x8086 => Self::Intel,
            _ => Self::Otro,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Gpu {
    pub ranura: String,
    pub fabricante: Fabricante,
    pub vendor: u16,
    pub device: u16,
}

#[derive(Clone, Debug, Serialize)]
pub struct Hardware {
    pub gpus: Vec<Gpu>,
    pub cpu: Fabricante,
    pub portatil: bool,
    pub virtual_: bool,
    /// Kernels instalados (pkgbase), para elegir las cabeceras de DKMS.
    pub kernels: Vec<String>,
}

fn hex(s: &str) -> Option<u16> {
    u16::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok()
}

/// Clases PCI de pantalla: 0x0300 VGA, 0x0302 3D, 0x0380 otra.
fn es_pantalla(clase: u32) -> bool {
    clase >> 16 == 0x03
}

/// Interpreta líneas de `lspci -n`: `01:00.0 0300: 10de:2484 (rev a1)`.
pub fn analizar_lspci(texto: &str) -> Vec<Gpu> {
    texto
        .lines()
        .filter_map(|l| {
            let mut partes = l.split_whitespace();
            let ranura = partes.next()?;
            let clase = u32::from(hex(partes.next()?.trim_end_matches(':'))?) << 8;
            let (v, d) = partes.next()?.split_once(':')?;
            let (vendor, device) = (hex(v)?, hex(d)?);
            es_pantalla(clase).then(|| Gpu {
                ranura: ranura.into(),
                fabricante: Fabricante::desde_id(vendor),
                vendor,
                device,
            })
        })
        .collect()
}

fn gpus_sys(raiz: &Path) -> Vec<Gpu> {
    let Ok(dir) = std::fs::read_dir(raiz.join("sys/bus/pci/devices")) else {
        return Vec::new();
    };
    let mut gpus: Vec<Gpu> = dir
        .flatten()
        .filter_map(|e| {
            let leer = |n: &str| std::fs::read_to_string(e.path().join(n)).ok();
            let clase =
                u32::from_str_radix(leer("class")?.trim().trim_start_matches("0x"), 16).ok()?;
            let vendor = hex(&leer("vendor")?)?;
            let device = hex(&leer("device")?)?;
            es_pantalla(clase).then(|| Gpu {
                ranura: e.file_name().to_string_lossy().into(),
                fabricante: Fabricante::desde_id(vendor),
                vendor,
                device,
            })
        })
        .collect();
    gpus.sort_by(|a, b| a.ranura.cmp(&b.ranura));
    gpus
}

fn cpu(raiz: &Path) -> Fabricante {
    let texto = std::fs::read_to_string(raiz.join("proc/cpuinfo")).unwrap_or_default();
    texto
        .lines()
        .find_map(|l| l.strip_prefix("vendor_id"))
        .map_or(Fabricante::Otro, |v| {
            match v.trim_start_matches([' ', '\t', ':']).trim() {
                "GenuineIntel" => Fabricante::Intel,
                "AuthenticAMD" => Fabricante::Amd,
                _ => Fabricante::Otro,
            }
        })
}

fn portatil(raiz: &Path) -> bool {
    std::fs::read_dir(raiz.join("sys/class/power_supply")).is_ok_and(|d| {
        d.flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("BAT"))
    })
}

fn kernels(raiz: &Path) -> Vec<String> {
    let mut k: Vec<String> = std::fs::read_dir(raiz.join("usr/lib/modules"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.path().join("pkgbase")).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    k.sort();
    k.dedup();
    k
}

/// Reúne el hardware. Con `lspci` usa ese texto en lugar de /sys. Si la raíz
/// destino no monta /sys (p. ej. /mnt en la instalación) se lee el de la máquina.
pub fn hardware(raiz: &Path, lspci: Option<&str>) -> Hardware {
    let fuente = if raiz.join("sys/bus/pci/devices").is_dir() {
        raiz
    } else {
        Path::new("/")
    };
    let gpus = lspci.map_or_else(|| gpus_sys(fuente), analizar_lspci);
    let virtual_ = gpus
        .iter()
        .any(|g| matches!(g.vendor, 0x1af4 | 0x15ad | 0x1234 | 0x80ee | 0x1b36));
    Hardware {
        gpus,
        cpu: cpu(fuente),
        portatil: portatil(fuente),
        virtual_,
        kernels: kernels(raiz),
    }
}
