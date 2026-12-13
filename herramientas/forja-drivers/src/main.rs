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
    let plan = plan::calcular(&hw);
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
                        std::fs::write(&conf, nuevo)?;
                    }
                }
            }
            Err(e) => writeln!(salida, "Aviso: no se pudo leer {}: {e}", conf.display())?,
        }
    }
    for (ruta, contenido) in &plan.archivos {
        let destino = raiz.join(ruta.trim_start_matches('/'));
        if std::fs::read_to_string(&destino).is_ok_and(|a| &a == contenido) {
            writeln!(salida, "Sin cambios: {ruta}")?;
            continue;
        }
        writeln!(salida, "Escribe {ruta}")?;
        if !simular {
            if let Some(padre) = destino.parent() {
                std::fs::create_dir_all(padre)?;
            }
            std::fs::write(&destino, contenido)?;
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

#[cfg(test)]
mod pruebas;
