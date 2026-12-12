//! Interfaz para listar y aplicar temas de Forja.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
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
    Aplicar { tema: String },
    Actual,
}
fn main() -> Result<()> {
    let cli = Cli::parse();
    let raiz = || cli.raiz.as_deref().context("Indica --raiz o FORJA_HOME");
    match cli.accion {
        Accion::Listar => println!("{}", forja_tema::listar()?.join("\n")),
        Accion::Aplicar { tema } => forja_tema::aplicar(raiz()?, &tema)?,
        Accion::Actual => println!(
            "{}",
            forja_tema::actual(raiz()?)?
                .as_deref()
                .unwrap_or("sin tema")
        ),
    }
    Ok(())
}
