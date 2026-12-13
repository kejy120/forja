//! Ecosistema entre dispositivos al estilo Apple con piezas libres, sin nube propia ni telemetría.

mod catalogo;
#[cfg(test)]
mod pruebas;

use anyhow::{bail, Context, Result};
use catalogo::{buscar, Pieza, Plataforma, PIEZAS};
use clap::{Parser, Subcommand, ValueEnum};
use std::{env, fmt::Write as _, fs, path::PathBuf, process::Command};

#[derive(Parser)]
#[command(
    name = "forja-enlace",
    about = "Conecta Forja con tus otros dispositivos sin nube propia"
)]
struct Cli {
    /// Muestra las órdenes sin ejecutarlas.
    #[arg(long, global = true)]
    simular: bool,
    #[command(subcommand)]
    accion: Accion,
}

#[derive(Subcommand)]
enum Accion {
    /// Instala y habilita las piezas (todas si no se indica ninguna).
    Activar { piezas: Vec<String> },
    /// Muestra cómo emparejar otro dispositivo (con QR si hay qrencode).
    Emparejar { pieza: Option<String> },
    /// Informa de qué piezas están instaladas y en marcha.
    Estado,
    /// Genera la guía con los enlaces de cliente para los demás sistemas.
    Guia {
        #[arg(long, value_enum, default_value = "texto")]
        formato: Formato,
        /// Archivo de salida (por defecto, salida estándar).
        #[arg(long)]
        salida: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, ValueEnum, PartialEq, Eq, Debug)]
/// Formato de la guía generada.
pub enum Formato {
    /// Texto plano.
    Texto,
    /// Página HTML.
    Html,
}

fn seleccionar(ids: &[String]) -> Result<Vec<&'static Pieza>> {
    if ids.is_empty() {
        return Ok(PIEZAS.iter().collect());
    }
    ids.iter()
        .map(|id| buscar(id).with_context(|| format!("Pieza desconocida: {id}")))
        .collect()
}

/// Órdenes necesarias para activar una pieza en el anfitrión.
pub fn plan_activar(p: &Pieza) -> Vec<Vec<String>> {
    let mut o = vec![vec![
        "sudo".into(),
        "pacman".into(),
        "-S".into(),
        "--needed".into(),
        "--noconfirm".into(),
        p.paquete.into(),
    ]];
    match p.servicio {
        "" => {}
        s if s.starts_with("tailscaled") => o.push(
            ["sudo", "systemctl", "enable", "--now", s]
                .map(String::from)
                .to_vec(),
        ),
        s => o.push(
            ["systemctl", "--user", "enable", "--now", s]
                .map(String::from)
                .to_vec(),
        ),
    }
    o
}

fn en_path(bin: &str) -> bool {
    env::var_os("PATH").is_some_and(|ps| env::split_paths(&ps).any(|d| d.join(bin).is_file()))
}

fn ejecutar(orden: &[String], simular: bool) -> Result<()> {
    println!("$ {}", orden.join(" "));
    if simular {
        return Ok(());
    }
    let st = Command::new(&orden[0]).args(&orden[1..]).status()?;
    if !st.success() {
        bail!("Falló: {}", orden.join(" "));
    }
    Ok(())
}

fn salida(orden: &[&str]) -> Option<String> {
    let o = Command::new(orden[0]).args(&orden[1..]).output().ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Guía con enlaces de cliente por plataforma.
#[must_use]
pub fn guia(formato: Formato) -> String {
    let mut s = String::new();
    if formato == Formato::Html {
        s.push_str("<!doctype html><meta charset=\"utf-8\"><title>Forja Enlace</title><h1>Conecta tus dispositivos con Forja</h1>\n<p>Sin nube propia ni telemetría: todo va punto a punto o por tu red privada.</p>\n");
    } else {
        s.push_str("Conecta tus dispositivos con Forja (sin nube propia ni telemetría)\n\n");
    }
    for p in PIEZAS {
        if formato == Formato::Html {
            let _ = writeln!(s, "<h2>{}</h2><p>{}</p><ul>", esc(p.nombre), esc(p.funcion));
        } else {
            let _ = writeln!(s, "== {} ==\n{}", p.nombre, p.funcion);
        }
        for pl in Plataforma::TODAS {
            match (formato, p.cliente(pl)) {
                (Formato::Html, Some(u)) => {
                    let _ = writeln!(s, "<li>{}: <a href=\"{u}\">{u}</a></li>", pl.nombre());
                }
                (Formato::Html, None) => {
                    let _ = writeln!(s, "<li>{}: sin cliente</li>", pl.nombre());
                }
                (Formato::Texto, u) => {
                    let _ = writeln!(s, "  {:<11} {}", pl.nombre(), u.unwrap_or("sin cliente"));
                }
            }
        }
        if formato == Formato::Html {
            let _ = writeln!(s, "</ul><p><b>Emparejar:</b> {}</p>", esc(p.emparejar));
        } else {
            let _ = writeln!(s, "  Emparejar: {}\n", p.emparejar);
        }
    }
    s
}

fn esc(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn emparejar(p: &Pieza, simular: bool) {
    println!("== {} ==\n{}", p.nombre, p.emparejar);
    let dato = if simular {
        None
    } else {
        match p.id {
            "archivos" => salida(&["syncthing", "--device-id"]),
            "red" => salida(&["tailscale", "ip", "-4"]),
            "continuidad" => salida(&["kdeconnect-cli", "--my-id"]),
            _ => None,
        }
    };
    let dato = dato.or_else(|| p.cliente(Plataforma::Android).map(String::from));
    if let Some(d) = dato {
        println!("Dato: {d}");
        if en_path("qrencode") && !simular {
            let _ = Command::new("qrencode")
                .args(["-t", "ANSIUTF8", &d])
                .status();
        }
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.accion {
        Accion::Activar { piezas } => {
            for p in seleccionar(&piezas)? {
                for o in plan_activar(p) {
                    ejecutar(&o, cli.simular)?;
                }
            }
        }
        Accion::Emparejar { pieza } => {
            for p in seleccionar(&pieza.into_iter().collect::<Vec<_>>())? {
                emparejar(p, cli.simular);
            }
        }
        Accion::Estado => {
            for p in PIEZAS {
                let inst = en_path(p.binario);
                let activo = !p.servicio.is_empty()
                    && (salida(&["systemctl", "--user", "is-active", p.servicio]).is_some()
                        || salida(&["systemctl", "is-active", p.servicio]).is_some());
                println!(
                    "{:<12} {:<40} {}{}",
                    p.id,
                    p.nombre,
                    if inst { "instalado" } else { "no instalado" },
                    if activo { ", en marcha" } else { "" }
                );
            }
        }
        Accion::Guia { formato, salida } => {
            let g = guia(formato);
            match salida {
                Some(r) => fs::write(&r, g)
                    .with_context(|| format!("No se pudo escribir {}", r.display()))?,
                None => print!("{g}"),
            }
        }
    }
    Ok(())
}
