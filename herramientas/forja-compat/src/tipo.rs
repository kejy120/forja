//! Detección del tipo de archivo por su contenido (no solo por la extensión).

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arquitectura {
    X86_64,
    X86,
    Aarch64,
    Arm,
    Riscv64,
    Otra(u16),
}

impl Arquitectura {
    fn desde_elf(m: u16) -> Self {
        match m {
            0x3e => Self::X86_64,
            0x03 => Self::X86,
            0xb7 => Self::Aarch64,
            0x28 => Self::Arm,
            0xf3 => Self::Riscv64,
            o => Self::Otra(o),
        }
    }

    pub fn anfitrion() -> Self {
        match std::env::consts::ARCH {
            "x86_64" => Self::X86_64,
            "x86" => Self::X86,
            "aarch64" => Self::Aarch64,
            "arm" => Self::Arm,
            "riscv64" => Self::Riscv64,
            _ => Self::Otra(0),
        }
    }

    /// Nombre usado por qemu-user (`qemu-<nombre>`).
    pub fn qemu(self) -> Option<&'static str> {
        Some(match self {
            Self::X86_64 => "x86_64",
            Self::X86 => "i386",
            Self::Aarch64 => "aarch64",
            Self::Arm => "arm",
            Self::Riscv64 => "riscv64",
            Self::Otra(_) => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Elf(Arquitectura),
    AppImage(Arquitectura),
    Windows,
    Msi,
    Apk,
    Deb,
    Rpm,
    Desconocido,
}

/// Clasifica por cabecera; la extensión solo desempata contenedores ZIP.
pub fn detectar(cab: &[u8], ruta: &Path) -> Tipo {
    let ext = ruta
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if cab.len() >= 20 && cab.starts_with(b"\x7fELF") {
        let m = if cab[5] == 2 {
            u16::from_be_bytes([cab[18], cab[19]])
        } else {
            u16::from_le_bytes([cab[18], cab[19]])
        };
        let a = Arquitectura::desde_elf(m);
        return if &cab[8..11] == b"AI\x02" || &cab[8..11] == b"AI\x01" || ext == "appimage" {
            Tipo::AppImage(a)
        } else {
            Tipo::Elf(a)
        };
    }
    if cab.starts_with(b"MZ") {
        return Tipo::Windows;
    }
    if cab.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]) {
        return Tipo::Msi;
    }
    if cab.starts_with(b"!<arch>\ndebian") {
        return Tipo::Deb;
    }
    if cab.starts_with(&[0xed, 0xab, 0xee, 0xdb]) {
        return Tipo::Rpm;
    }
    if cab.starts_with(b"PK\x03\x04") && matches!(ext.as_str(), "apk" | "xapk" | "apks") {
        return Tipo::Apk;
    }
    Tipo::Desconocido
}
