//! Reglas de paquetes y configuración de controladores para Arch Linux (2026).

use crate::detectar::{Fabricante, Gpu, Hardware};
use serde::Serialize;
use std::{io::Write, path::Path};

#[derive(Debug, Default, Serialize)]
pub struct Plan {
    pub paquetes: Vec<String>,
    /// Paquetes de AUR que no se instalan solos; se avisan.
    pub aur: Vec<String>,
    pub archivos: Vec<(String, String)>,
    pub servicios: Vec<String>,
    pub multilib: bool,
    pub avisos: Vec<String>,
}

/// Turing (`TU1xx`, `0x1e00`) o posterior admite los módulos abiertos de NVIDIA.
fn nvidia_abierto(g: &Gpu) -> bool {
    g.device >= 0x1e00
}

/// Broadwell (0x16xx) o posterior usa intel-media-driver; Haswell y anteriores el VA-API antiguo.
fn intel_moderno(g: &Gpu) -> bool {
    g.device >= 0x1600 && !matches!(g.device >> 8, 0x0a | 0x0d)
}

pub const NVIDIA_MODPROBE: &str = "/etc/modprobe.d/forja-nvidia.conf";

fn sumar(v: &mut Vec<String>, xs: &[&str]) {
    for x in xs {
        if !v.iter().any(|p| p == x) {
            v.push((*x).to_owned());
        }
    }
}

#[must_use]
pub fn para_arquitectura(hw: &Hardware, arch: &str, compatible: &[u8]) -> Plan {
    if arch == "x86_64" {
        return calcular(hw);
    }
    let apple = compatible
        .split(|b| *b == 0)
        .any(|s| s.starts_with(b"apple,"));
    let mut plan = Plan::default();
    sumar(
        &mut plan.paquetes,
        &[
            if apple { "mesa-asahi" } else { "mesa" },
            "vulkan-icd-loader",
        ],
    );
    plan.avisos.push(
        if apple {
            "Asahi requiere el repositorio asahi-alarm"
        } else {
            "Mesa selecciona Panfrost o Freedreno según la GPU y el kernel"
        }
        .into(),
    );
    plan
}

#[must_use]
pub fn calcular(hw: &Hardware) -> Plan {
    let mut p = Plan::default();
    let mut pk = Vec::new();
    match hw.cpu {
        Fabricante::Intel => sumar(&mut pk, &["intel-ucode"]),
        Fabricante::Amd => sumar(&mut pk, &["amd-ucode"]),
        _ => {}
    }
    let tiene = |f| hw.gpus.iter().any(|g| g.fabricante == f);
    if tiene(Fabricante::Amd)
        || tiene(Fabricante::Intel)
        || tiene(Fabricante::Otro)
        || hw.gpus.is_empty()
    {
        sumar(
            &mut pk,
            &[
                "mesa",
                "lib32-mesa",
                "vulkan-icd-loader",
                "lib32-vulkan-icd-loader",
            ],
        );
    }
    if tiene(Fabricante::Amd) {
        sumar(&mut pk, &["vulkan-radeon", "lib32-vulkan-radeon"]);
    }
    for g in hw.gpus.iter().filter(|g| g.fabricante == Fabricante::Intel) {
        sumar(&mut pk, &["vulkan-intel", "lib32-vulkan-intel"]);
        if intel_moderno(g) {
            sumar(&mut pk, &["intel-media-driver"]);
        } else {
            sumar(&mut pk, &["libva-intel-driver"]);
        }
    }
    let nvidias: Vec<&Gpu> = hw
        .gpus
        .iter()
        .filter(|g| g.fabricante == Fabricante::Nvidia)
        .collect();
    if nvidias.iter().any(|g| nvidia_abierto(g)) {
        // nvidia-open-dkms sirve para linux, linux-lts y linux-zen a la vez.
        sumar(
            &mut pk,
            &[
                "nvidia-open-dkms",
                "nvidia-utils",
                "lib32-nvidia-utils",
                "nvidia-settings",
                "libva-nvidia-driver",
                "vulkan-icd-loader",
                "lib32-vulkan-icd-loader",
            ],
        );
        let cabeceras: Vec<String> = if hw.kernels.is_empty() {
            vec!["linux-headers".into()]
        } else {
            hw.kernels.iter().map(|k| format!("{k}-headers")).collect()
        };
        sumar(
            &mut pk,
            &cabeceras.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        p.archivos.push((NVIDIA_MODPROBE.into(), "# Generado por forja-drivers\noptions nvidia_drm modeset=1 fbdev=1\noptions nvidia NVreg_PreserveVideoMemoryAllocations=1\n".into()));
        p.servicios.extend(
            [
                "nvidia-suspend.service",
                "nvidia-hibernate.service",
                "nvidia-resume.service",
            ]
            .map(String::from),
        );
        if hw.gpus.len() > 1 {
            sumar(&mut pk, &["nvidia-prime"]);
            p.avisos
                .push("Gráfica híbrida: usa `prime-run programa` para lanzar en la NVIDIA.".into());
        }
    } else if !nvidias.is_empty() {
        sumar(&mut pk, &["mesa", "lib32-mesa"]);
        p.aur.push("nvidia-580xx-dkms".into());
        p.avisos.push("NVIDIA anterior a Turing: el controlador actual ya no la admite. Se queda nouveau (mesa); para rendimiento instala nvidia-580xx-dkms desde AUR.".into());
    }
    if hw.virtual_ {
        p.avisos
            .push("Máquina virtual detectada: se usan los controladores de mesa.".into());
    }
    sumar(&mut pk, &["power-profiles-daemon"]);
    p.servicios.push("power-profiles-daemon.service".into());
    if hw.portatil {
        p.avisos.push("Portátil: cambia de perfil con `powerprofilesctl set power-saver|balanced|performance`.".into());
    }
    p.multilib = pk.iter().any(|x| x.starts_with("lib32-"));
    p.paquetes = pk;
    p
}

/// Descomenta la sección `[multilib]`. Devuelve `None` si ya está activa.
#[must_use]
pub fn activar_multilib(texto: &str) -> Option<String> {
    if texto.lines().any(|l| l.trim() == "[multilib]") {
        return None;
    }
    let mut dentro = false;
    let mut cambiado = false;
    let lineas: Vec<String> = texto
        .lines()
        .map(|l| {
            let t = l.trim();
            if t == "#[multilib]" {
                dentro = true;
                cambiado = true;
                return "[multilib]".into();
            }
            if dentro && t.starts_with("#Include") {
                dentro = false;
                return t.trim_start_matches('#').into();
            }
            if t.starts_with('[') {
                dentro = false;
            }
            l.into()
        })
        .collect();
    let mut s = lineas.join("\n");
    if !cambiado {
        s.push_str("\n[multilib]\nInclude = /etc/pacman.d/mirrorlist");
    }
    s.push('\n');
    Some(s)
}

/// Órdenes a ejecutar; dentro de `arch-chroot` si la raíz no es `/`.
#[must_use]
pub fn ordenes(plan: &Plan, raiz: &Path) -> Vec<Vec<String>> {
    let prefijo: Vec<String> = if raiz == Path::new("/") {
        Vec::new()
    } else {
        vec!["arch-chroot".into(), raiz.display().to_string()]
    };
    let con = |xs: Vec<String>| prefijo.iter().cloned().chain(xs).collect::<Vec<_>>();
    let mut o = Vec::new();
    if !plan.paquetes.is_empty() {
        let mut c: Vec<String> = ["pacman", "-S", "--needed", "--noconfirm"]
            .map(String::from)
            .into();
        c.extend(plan.paquetes.iter().cloned());
        o.push(con(c));
    }
    if !plan.servicios.is_empty() {
        let mut c: Vec<String> = ["systemctl", "enable"].map(String::from).into();
        c.extend(plan.servicios.iter().cloned());
        o.push(con(c));
    }
    o
}

/// Resumen legible.
///
/// # Errors
///
/// Errores de escritura.
pub fn mostrar(hw: &Hardware, plan: &Plan, s: &mut impl Write) -> std::io::Result<()> {
    writeln!(
        s,
        "CPU: {:?}{}",
        hw.cpu,
        if hw.portatil { " (portátil)" } else { "" }
    )?;
    if hw.gpus.is_empty() {
        writeln!(s, "GPU: ninguna detectada")?;
    }
    for g in &hw.gpus {
        writeln!(
            s,
            "GPU {}: {:?} {:04x}:{:04x}",
            g.ranura, g.fabricante, g.vendor, g.device
        )?;
    }
    writeln!(s, "Paquetes: {}", plan.paquetes.join(" "))?;
    if !plan.aur.is_empty() {
        writeln!(s, "AUR (manual): {}", plan.aur.join(" "))?;
    }
    for a in &plan.avisos {
        writeln!(s, "Aviso: {a}")?;
    }
    Ok(())
}
