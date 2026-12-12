//! Selección e instalación simulada de motores de escritorio.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use forja_tema::{actual, aplicar, guardar};
use std::path::PathBuf;
#[derive(Parser)]
struct Cli {
    #[arg(long, env = "FORJA_HOME", global = true)]
    raiz: Option<PathBuf>,
    #[command(subcommand)]
    accion: Accion,
}
#[derive(Subcommand)]
enum Accion {
    Listar,
    /// Solo muestra la orden de instalación. No modifica el sistema.
    Instalar {
        motor: String,
        #[arg(long, default_value_t = true)]
        dry_run: bool,
    },
    Cambiar {
        motor: String,
    },
}
fn main() -> Result<()> {
    let cli = Cli::parse();
    let catalogo =
        std::fs::read_to_string(forja_tema::datos::ruta("motores.toml"))?.parse::<toml::Table>()?;
    let buscar = |nombre: &str| {
        catalogo
            .get(nombre)
            .with_context(|| format!("Motor desconocido: {nombre}"))
    };
    match cli.accion {
        Accion::Listar => {
            for nombre in catalogo.keys() {
                println!("{nombre}");
            }
        }
        Accion::Instalar { motor, .. } => {
            let paquetes = buscar(&motor)?["paquetes"]
                .as_array()
                .context("Sin paquetes")?
                .iter()
                .map(|v| v.as_str().context("Paquete inválido"))
                .collect::<Result<Vec<_>>>()?;
            println!(
                "pacman -S --needed greetd greetd-tuigreet {}",
                paquetes.join(" ")
            );
        }
        Accion::Cambiar { motor } => {
            let sesion = buscar(&motor)?["sesion"].as_str().context("Sin sesión")?;
            let raiz = cli.raiz.context("Indica --raiz o FORJA_HOME")?;
            let tema = actual(&raiz)?.unwrap_or_else(|| "forja".into());
            aplicar(&raiz, &tema)?;
            guardar(&raiz,"etc/greetd/config.toml",&format!("[terminal]\nvt = 1\n\n[default_session]\ncommand = \"tuigreet --cmd '{sesion}'\"\nuser = \"greeter\"\n"))?;
            println!("Motor: {motor}, tema: {tema}");
        }
    }
    Ok(())
}
