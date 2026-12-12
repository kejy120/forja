//! Aplicación y reversión de ajustes del sistema.

mod catalogo;
mod motor;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::{io::Write, path::PathBuf};

#[derive(Parser)]
#[command(about = "Ajustes persistentes y reversibles de Forja")]
struct Cli {
    #[arg(long, global = true, default_value = "/")]
    raiz: PathBuf,
    #[arg(long, global = true)]
    simular: bool,
    #[command(subcommand)]
    orden: Orden,
}

#[derive(Subcommand)]
enum Orden {
    /// Muestra todos los ajustes disponibles.
    Listar,
    /// Escribe la configuración de los ajustes y guarda sus respaldos.
    Aplicar {
        #[arg(required = true, value_delimiter = ',')]
        ids: Vec<String>,
    },
    /// Restaura la configuración guardada para los ajustes indicados.
    Revertir {
        #[arg(required = true, value_delimiter = ',')]
        ids: Vec<String>,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut salida = std::io::stdout().lock();
    match cli.orden {
        Orden::Listar => {
            for ajuste in catalogo::CATALOGO {
                writeln!(salida, "{}\t{}", ajuste.id, ajuste.descripcion)?;
            }
            Ok(())
        }
        Orden::Aplicar { ids } => motor::cambiar(&cli.raiz, &ids, false, cli.simular, salida),
        Orden::Revertir { ids } => motor::cambiar(&cli.raiz, &ids, true, cli.simular, salida),
    }
}

#[cfg(test)]
mod pruebas;
