//! Detección de hardware gráfico y aplicación de los controladores recomendados en Arch.

mod detectar;
mod plan;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Parser)]
#[command(about = "Detecta GPU y CPU y aplica los controladores óptimos de Arch")]
struct Cli {
    /// Raíz del sistema destino (p. ej. /mnt durante la instalación).
    #[arg(long, global = true, default_value = "/")]
    raiz: PathBuf,
    /// Salida de `lspci -n` a usar en lugar de /sys (útil para pruebas).
    #[arg(long, global = true)]
    lspci: Option<PathBuf>,
    #[command(subcommand)]
    orden: Orden,
}

#[derive(Subcommand)]
enum Orden {
    /// Muestra el hardware detectado y los paquetes recomendados.
    Detectar {
        #[arg(long)]
        json: bool,
    },
    /// Escribe la configuración e instala los paquetes (idempotente).
    Aplicar,
    /// Muestra lo que haría `aplicar` sin cambiar nada.
    Simular,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let lspci = cli
        .lspci
        .as_deref()
        .map(std::fs::read_to_string)
        .transpose()
        .context("No se puede leer la salida de lspci")?;
    let hw = detectar::hardware(&cli.raiz, lspci.as_deref());
    let compatible =
        std::fs::read(cli.raiz.join("proc/device-tree/compatible")).unwrap_or_default();
    let plan = plan::para_arquitectura(&hw, std::env::consts::ARCH, &compatible);
    let mut salida = std::io::stdout().lock();
    match cli.orden {
        Orden::Detectar { json } => {
            if json {
                serde_json::to_writer_pretty(
                    &mut salida,
                    &serde_json::json!({"hardware": hw, "plan": plan}),
                )?;
                writeln!(salida)?;
            } else {
                plan::mostrar(&hw, &plan, &mut salida)?;
            }
            Ok(())
        }
        Orden::Simular => aplicar(&cli.raiz, &plan, true, &mut salida),
        Orden::Aplicar => aplicar(&cli.raiz, &plan, false, &mut salida),
    }
}

fn aplicar(raiz: &Path, plan: &plan::Plan, simular: bool, salida: &mut impl Write) -> Result<()> {
    for aviso in &plan.avisos {
        writeln!(salida, "Aviso: {aviso}")?;
    }
    if plan.multilib {
        let conf = raiz.join("etc/pacman.conf");
        match std::fs::read_to_string(&conf) {
            Ok(texto) => {
                if let Some(nuevo) = plan::activar_multilib(&texto) {
                    writeln!(salida, "Activa [multilib] en {}", conf.display())?;
                    if !simular {
                        respaldar(&conf)?;
                        escribir_atomico(&conf, nuevo.as_bytes())?;
                    }
                }
            }
            Err(e) => writeln!(salida, "Aviso: no se pudo leer {}: {e}", conf.display())?,
        }
    }
    for (ruta, contenido) in &plan.archivos {
        let destino = raiz.join(ruta.trim_start_matches('/'));
        no_es_enlace(&destino)?;
        if std::fs::read_to_string(&destino).is_ok_and(|a| &a == contenido) {
            writeln!(salida, "Sin cambios: {ruta}")?;
            continue;
        }
        writeln!(salida, "Escribe {ruta}")?;
        if !simular {
            escribir_atomico(&destino, contenido.as_bytes())?;
        }
    }
    for orden in plan::ordenes(plan, raiz) {
        writeln!(salida, "$ {}", orden.join(" "))?;
        if !simular {
            let estado = Command::new(&orden[0])
                .args(&orden[1..])
                .status()
                .with_context(|| format!("No se puede ejecutar {}", orden[0]))?;
            if !estado.success() {
                bail!("Falló: {}", orden.join(" "));
            }
        }
    }
    Ok(())
}

/// Rechaza destinos que sean enlaces simbólicos.
fn no_es_enlace(ruta: &Path) -> Result<()> {
    if std::fs::symlink_metadata(ruta).is_ok_and(|m| m.file_type().is_symlink()) {
        bail!(
            "{} es un enlace simbólico; no se escribe a través de él",
            ruta.display()
        );
    }
    Ok(())
}

/// Escritura atómica: temporal exclusivo en el mismo directorio, permisos del original y renombrado.
fn escribir_atomico(ruta: &Path, datos: &[u8]) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    no_es_enlace(ruta)?;
    let padre = ruta
        .parent()
        .with_context(|| format!("{} no tiene directorio padre", ruta.display()))?;
    std::fs::create_dir_all(padre)?;
    let mut tmp = tempfile::NamedTempFile::new_in(padre)?;
    tmp.write_all(datos)?;
    let permisos = std::fs::metadata(ruta).map_or_else(
        |_| std::fs::Permissions::from_mode(0o644),
        |m| m.permissions(),
    );
    tmp.as_file().set_permissions(permisos)?;
    tmp.as_file().sync_all()?;
    tmp.persist(ruta)
        .with_context(|| format!("No se puede reemplazar {}", ruta.display()))?;
    Ok(())
}

/// Copia `<ruta>.forja-respaldo` antes de editar, sin sobrescribir una copia previa.
fn respaldar(ruta: &Path) -> Result<()> {
    let mut nombre = ruta.as_os_str().to_owned();
    nombre.push(".forja-respaldo");
    let copia = PathBuf::from(nombre);
    no_es_enlace(&copia)?;
    if copia.exists() {
        return Ok(());
    }
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&copia)
        .with_context(|| format!("No se puede crear {}", copia.display()))?;
    f.write_all(&std::fs::read(ruta)?)?;
    f.set_permissions(std::fs::metadata(ruta)?.permissions())?;
    f.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod pruebas;
