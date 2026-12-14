//! Interfaz de exportación, rescate e importación de sistemas.

use anyhow::{ensure, Context, Result};
use clap::{Parser, Subcommand};
use forja_migrar::{permitido, Plan, Reglas};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet as Set,
    env, fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    process::Command,
};
mod flujo;
mod inventario;
use flujo::{enviar, exportar};
#[cfg(test)]
mod pruebas;
mod restaurar;

#[derive(Parser)]
#[command(
    about = "Migra ajustes y aplicaciones. Protege el archivo: puede contener secretos. Importa solo copias de confianza."
)]
struct Cli {
    #[command(subcommand)]
    accion: Accion,
}
#[derive(Subcommand)]
enum Accion {
    /// Muestra los bytes que se guardarían sin escribir la copia.
    Analizar {
        /// Raíz, dispositivo o UUID. Sin origen se analiza la exportación local.
        #[arg(long)]
        origen: Option<String>,
        #[command(flatten)]
        opciones: Opciones,
    },
    Exportar {
        #[arg(long, default_value = "forja.tar.zst")]
        salida: PathBuf,
        /// Protege con una contraseña solicitada por GPG.
        #[arg(long)]
        cifrar: bool,
        #[command(flatten)]
        opciones: Opciones,
    },
    /// Transmite directamente al receptor por SSH.
    Enviar {
        destino: String,
        #[command(flatten)]
        opciones: Opciones,
        #[arg(long)]
        simular: bool,
    },
    /// Consume la copia zstd desde la entrada estándar.
    Recibir {
        #[arg(long)]
        simular: bool,
    },
    /// Lista sistemas Linux y Windows en los discos.
    Detectar {
        #[arg(long)]
        json: bool,
    },
    /// Monta solo lectura, copia datos y verifica hashes. Distinto de 0 = no particionar.
    Rescatar {
        #[command(flatten)]
        reglas: Reglas,
        #[arg(long)]
        origen: String,
        #[arg(long)]
        destino: PathBuf,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        simular: bool,
    },
    /// Comprueba MANIFIESTO.sha256 de un rescate.
    Verificar { ruta: PathBuf },
    /// Restaura un archivo exportado o un directorio rescatado.
    Importar {
        archivo: PathBuf,
        #[arg(long)]
        simular: bool,
    },
}
#[derive(Default, clap::Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "banderas independientes de la línea de órdenes"
)]
struct Opciones {
    /// Conserva dotfiles sin documentos, perfiles privados ni claves.
    #[arg(long)]
    sin_datos: bool,
    /// Solo ajustes, sin reinstalar paquetes ni habilitar servicios.
    #[arg(long)]
    solo_config: bool,
    /// Copia archivos de usuario sin consultar paquetes ni activar servicios del sistema.
    #[arg(long, conflicts_with_all = ["solo_config", "sin_datos"])]
    solo_archivos: bool,
    #[command(flatten)]
    reglas: Reglas,
    /// Imprime el plan en JSON.
    #[arg(long)]
    json: bool,
}
#[derive(Default, Serialize, Deserialize, Debug)]
struct Inventario {
    #[serde(skip)]
    plan: Plan,
    version: u8,
    solo_config: bool,
    origen: String,
    arch: Set<String>,
    aur: Set<String>,
    flatpak: Set<String>,
    apps: Set<(String, String)>,
    cajas: Set<(String, String)>,
    servicios: Set<String>,
    omitidos: Vec<String>,
}
struct Rutas {
    sistema: PathBuf,
    hogar: PathBuf,
    forja: PathBuf,
}
type Ejecutar<'a> = dyn Fn(&[&str]) -> Result<String> + 'a;
fn sistema(args: &[&str]) -> Result<String> {
    let r = Command::new(args[0])
        .args(&args[1..])
        .env("LC_ALL", "C")
        .output()
        .with_context(|| args[0].to_owned())?;
    ensure!(
        r.status.success(),
        "{}: {}",
        args[0],
        String::from_utf8_lossy(&r.stderr)
    );
    Ok(String::from_utf8(r.stdout)?)
}
fn nombre(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with(['-', '.'])
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+@-".contains(&b))
}
fn etc(p: &Path) -> bool {
    permitido(p)
        && p.starts_with("etc")
        && p.components().count() > 1
        && !matches!(
            p.iter().nth(1).and_then(|s| s.to_str()),
            Some(
                "fstab"
                    | "crypttab"
                    | "machine-id"
                    | "hostname"
                    | "passwd"
                    | "shadow"
                    | "group"
                    | "gshadow"
                    | "sudoers"
                    | "sudoers.d"
                    | "ssh"
                    | "ssl"
                    | "NetworkManager"
                    | "mkinitcpio.conf"
                    | "modprobe.d"
                    | "X11"
                    | "pacman.d"
            )
        )
}
fn seguro(base: &Path, p: &Path) -> Result<PathBuf> {
    ensure!(
        !base.ancestors().any(Path::is_symlink),
        "Enlace en ruta base"
    );
    let mut ruta = base.to_owned();
    for c in p.components() {
        ensure!(matches!(c, Component::Normal(_)), "Ruta inválida");
        ruta.push(c);
        ensure!(!ruta.is_symlink(), "Enlace: {}", ruta.display());
    }
    Ok(ruta)
}
fn main() -> Result<()> {
    let mut cli = Cli::parse();
    match &mut cli.accion {
        Accion::Analizar { opciones, .. }
        | Accion::Exportar { opciones, .. }
        | Accion::Enviar { opciones, .. } => opciones.reglas.cargar()?,
        Accion::Rescatar { reglas, .. } => reglas.cargar()?,
        _ => {}
    }
    let hogar = PathBuf::from(env::var_os("HOME").context("Falta HOME")?);
    let r = Rutas {
        sistema: "/".into(),
        forja: env::var_os("FORJA_HOME").map_or_else(|| hogar.clone(), PathBuf::from),
        hogar,
    };
    match cli.accion {
        Accion::Analizar { origen, opciones } => {
            let plan = if let Some(origen) = origen {
                forja_migrar::analizar_con(&origen, &opciones.reglas)?
            } else {
                inventario::recoger(&r, &sistema, &opciones)?.0.plan
            };
            mostrar(&plan, opciones.json)
        }
        Accion::Exportar {
            salida,
            cifrar,
            opciones,
        } => exportar(&r, &sistema, &salida, &opciones, cifrar),
        Accion::Enviar {
            destino,
            opciones,
            simular,
        } => enviar(&r, &sistema, &destino, &opciones, simular),
        Accion::Recibir { simular } => restaurar::importar(&r, &sistema, None, simular),
        Accion::Detectar { json } => forja_migrar::detectar(json),
        Accion::Rescatar {
            reglas,
            origen,
            destino,
            json,
            simular,
        } => forja_migrar::rescatar_reglas(&origen, &destino, json, simular, &reglas),
        Accion::Verificar { ruta } => {
            println!(
                "{} archivos verificados",
                forja_migrar::verificar_directorio(&ruta)?
            );
            Ok(())
        }
        Accion::Importar { archivo, simular } if archivo.is_dir() => {
            restaurar::importar_rescate(&r, &sistema, &archivo, simular)
        }
        Accion::Importar { archivo, simular } => {
            restaurar::importar(&r, &sistema, Some(&archivo), simular)
        }
    }
}

fn mostrar(plan: &Plan, json: bool) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string(plan)?);
    } else {
        println!("{plan}");
    }
    Ok(())
}
