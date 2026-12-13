//! Gestiona perfiles de touchpad de la sesión del usuario, sin privilegios.
mod archivos;
mod motores;
use anyhow::{bail, ensure, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, env, fs, path::PathBuf, process::Command};

#[derive(Parser)]
#[command(
    about = "Configura el touchpad de la sesión. Reinicia la sesión para aplicar los cambios."
)]
struct Cli {
    #[command(subcommand)]
    orden: Orden,
}
#[derive(Subcommand)]
enum Orden {
    Detectar,
    Activar {
        #[arg(long)]
        motor: Option<String>,
        #[arg(long)]
        perfil: Option<Perfil>,
    },
    /// tap, scroll-natural, deshabilitar-al-escribir, velocidad (-1..1), aceleracion (flat/adaptive)
    Configurar {
        opcion: String,
        #[arg(allow_hyphen_values = true)]
        valor: String,
    },
    /// izquierda, derecha, arriba, abajo, juntar o separar. Consulta las acciones con listar.
    Gesto {
        dedos: u8,
        direccion: String,
        accion: String,
    },
    Listar,
    Desactivar,
    #[command(hide = true)]
    Sesion,
}
#[derive(Debug, Clone, Copy, ValueEnum, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Perfil {
    Macos,
    Windows,
    Minimo,
}
#[derive(Serialize, Deserialize)]
struct Config {
    motor: String,
    perfil: Perfil,
    tap: bool,
    natural: bool,
    dwt: bool,
    velocidad: f64,
    aceleracion: String,
    gestos: BTreeMap<String, String>,
}
impl Config {
    fn nueva(perfil: Perfil, motor: String) -> Self {
        let mut c = Self {
            perfil,
            motor,
            tap: true,
            natural: perfil == Perfil::Macos,
            dwt: true,
            velocidad: 0.,
            aceleracion: "adaptive".into(),
            gestos: BTreeMap::new(),
        };
        if perfil != Perfil::Minimo {
            let (d, b) = if perfil == Perfil::Windows {
                (4, 3)
            } else {
                (3, 4)
            };
            for (n, dir, a) in [
                (d, "izquierda", "siguiente"),
                (d, "derecha", "anterior"),
                (3, "arriba", "vista-general"),
                (3, "abajo", "mostrar-escritorio"),
                (b, "izquierda", "volver"),
                (b, "derecha", "adelante"),
                (4, "arriba", "volumen-subir"),
                (4, "abajo", "volumen-bajar"),
                (3, "juntar", "zoom-menos"),
                (3, "separar", "zoom-mas"),
            ] {
                c.gestos.insert(format!("{n}-{dir}"), a.into());
            }
        }
        c
    }
    fn configurar(&mut self, k: &str, v: &str) -> Result<()> {
        let booleano = || match v {
            "true" | "si" | "on" | "1" => Ok(true),
            "false" | "no" | "off" | "0" => Ok(false),
            _ => bail!("Usa si o no"),
        };
        match k {
            "tap" | "tap-to-click" => self.tap = booleano()?,
            "scroll-natural" | "natural-scroll" => self.natural = booleano()?,
            "deshabilitar-al-escribir" | "dwt" => self.dwt = booleano()?,
            "velocidad" => self.velocidad = v.parse()?,
            "aceleracion" => self.aceleracion = v.into(),
            _ => bail!("Opción desconocida: {k}"),
        }
        Ok(())
    }
    fn validar(&self) -> Result<()> {
        ensure!(
            (-1.0..=1.0).contains(&self.velocidad),
            "Velocidad fuera de -1..1"
        );
        ensure!(
            matches!(self.aceleracion.as_str(), "adaptive" | "flat"),
            "Usa flat o adaptive"
        );
        for (k, a) in &self.gestos {
            motores::gesto(k, a, &self.motor)?;
        }
        Ok(())
    }
}
fn motor(nombre: &str) -> String {
    let n = nombre.to_ascii_lowercase();
    for m in [
        "hyprland", "sway", "niri", "plasma", "kde", "gnome", "cosmic",
    ] {
        if n.contains(m) {
            return if m == "kde" { "plasma" } else { m }.into();
        }
    }
    match n.as_str() {
        "" | "auto" => "auto",
        "wayland" | "river" | "labwc" | "wayfire" => "wayland",
        _ => "x11",
    }
    .into()
}
fn sesion() -> String {
    for k in [
        "XDG_CURRENT_DESKTOP",
        "XDG_SESSION_DESKTOP",
        "DESKTOP_SESSION",
        "XDG_SESSION_TYPE",
    ] {
        if let Ok(n) = env::var(k) {
            if !n.is_empty() && n != "tty" {
                let m = motor(&n);
                if m == "x11" && env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland") {
                    return "wayland".into();
                }
                return m;
            }
        }
    }
    "auto".into()
}
fn detectar(texto: &str) -> Vec<&str> {
    texto
        .split("\n\n")
        .filter_map(|bloque| {
            let nombre = bloque
                .lines()
                .find_map(|l| {
                    l.strip_prefix("N: Name=")
                        .or_else(|| l.strip_prefix("Device:"))
                })?
                .trim()
                .trim_matches('"');
            let n = nombre.to_lowercase();
            (n.contains("touchpad")
                || n.contains("trackpad")
                || n.contains("glidepoint")
                || bloque
                    .lines()
                    .any(|l| l.starts_with("Tap-to-click:") && !l.ends_with("n/a")))
            .then_some(nombre)
        })
        .collect()
}
fn main() -> Result<()> {
    let orden = Cli::parse().orden;
    if matches!(orden, Orden::Detectar) {
        let mut datos = fs::read_to_string("/proc/bus/input/devices").unwrap_or_default();
        if detectar(&datos).is_empty() {
            if let Ok(o) = Command::new("libinput").arg("list-devices").output() {
                datos = String::from_utf8_lossy(&o.stdout).into_owned();
            }
        }
        println!("Motor: {}", sesion());
        let nombres = detectar(&datos);
        if nombres.is_empty() {
            println!("Sin touchpad detectable");
        }
        for n in nombres {
            println!("Touchpad: {n}");
        }
        return Ok(());
    }
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .context("Falta HOME")?;
    let ruta = base.join("forja/gestos/perfil.toml");
    archivos::validar_ruta(&base, &ruta)?;
    let mut c: Config = if ruta.try_exists()? {
        toml::from_str(&fs::read_to_string(&ruta)?)?
    } else {
        Config::nueva(Perfil::Macos, sesion())
    };
    match orden {
        Orden::Activar { motor: n, perfil } => {
            let m = n.as_deref().map_or_else(sesion, motor);
            if let Some(p) = perfil {
                c = Config::nueva(p, m);
            } else if m != "auto" {
                c.motor = m;
            }
        }
        Orden::Configurar { opcion, valor } => c.configurar(&opcion, &valor)?,
        Orden::Gesto {
            dedos,
            direccion,
            accion,
        } => {
            c.gestos.insert(format!("{dedos}-{direccion}"), accion);
        }
        Orden::Sesion => {
            ensure!(ruta.exists(), "Perfil inactivo");
            c.validar()?;
            return archivos::sesion(&base, &c);
        }
        Orden::Listar => {
            println!(
                "Activo: {}\n{}\nAcciones: {}",
                ruta.exists(),
                toml::to_string_pretty(&c)?,
                motores::ACCIONES
            );
            return Ok(());
        }
        Orden::Desactivar => {
            archivos::aplicar(&base, None)?;
            println!("Perfil desactivado. Reinicia la sesión.");
            return Ok(());
        }
        Orden::Detectar => unreachable!(),
    }
    c.validar()?;
    archivos::aplicar(&base, Some(&c))?;
    println!("Perfil preparado para {}. Reinicia la sesión.", c.motor);
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    fn identifica() {
        assert_eq!(
            super::detectar("N: Name=\"USB Mouse\"\n\nN: Name=\"ELAN Touchpad\"\n"),
            ["ELAN Touchpad"]
        );
        assert_eq!(
            super::detectar(
                "Device: ALPS\nTap-to-click: disabled\n\nDevice: Mouse\nTap-to-click: n/a"
            ),
            ["ALPS"]
        );
    }
}
