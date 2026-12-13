//! CLI de la tienda de widgets de Forja.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use forja_widgets as w;
use std::{env, io::Write, path::PathBuf};

#[derive(Parser)]
#[command(about = "Tienda de widgets de escritorio de Forja (eww)")]
struct Cli {
    /// Directorio de configuración de eww. Por defecto `$XDG_CONFIG_HOME/eww`.
    #[arg(long, global = true, env = "FORJA_WIDGETS_EWW")]
    eww: Option<PathBuf>,
    #[command(subcommand)]
    orden: Orden,
}

#[derive(Subcommand)]
enum Orden {
    /// Lista el catálogo y marca los instalados.
    Listar,
    /// Busca por nombre, descripción o etiqueta.
    Buscar { consulta: String },
    /// Instala uno o varios widgets.
    Instalar {
        #[arg(required = true)]
        ids: Vec<String>,
        /// Acepta widgets que consultan servicios externos (p. ej. clima).
        #[arg(long)]
        permitir_red: bool,
    },
    /// Quita widgets instalados.
    Quitar {
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Descarga la fuente remota configurada en ~/.config/forja/widgets.toml y verifica su hash.
    Actualizar,
}

fn config() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"))
}

fn cache() -> PathBuf {
    env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(|| PathBuf::from(".cache"))
        .join("forja-widgets/catalogo.toml")
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let eww = cli.eww.unwrap_or_else(|| config().join("eww"));
    let cache = cache();
    let mut out = std::io::stdout().lock();
    let cat = w::catalogo(Some(&cache))?;
    match cli.orden {
        Orden::Listar => {
            let inst = w::instalados(&eww)?;
            for x in cat.values() {
                let marca = if inst.contains(&x.id) { "*" } else { " " };
                writeln!(out, "{marca} {}\t{}\t{}", x.id, x.nombre, x.descripcion)?;
            }
        }
        Orden::Buscar { consulta } => {
            for x in w::buscar(&cat, &consulta) {
                writeln!(out, "{}\t{}", x.id, x.descripcion)?;
            }
        }
        Orden::Instalar { ids, permitir_red } => {
            for id in ids {
                let x = cat
                    .get(&id)
                    .with_context(|| format!("widget desconocido: {id}"))?;
                w::instalar(&eww, x, permitir_red)?;
                if !x.dependencias.is_empty() {
                    writeln!(out, "{id}: necesita {}", x.dependencias.join(", "))?;
                }
                writeln!(
                    out,
                    "Instalado {id}. Úsalo como (forja-{id}) en tu ventana de eww."
                )?;
            }
        }
        Orden::Quitar { ids } => {
            for id in ids {
                w::quitar(&eww, &id)?;
                writeln!(out, "Quitado {id}")?;
            }
        }
        Orden::Actualizar => {
            let ruta = config().join("forja/widgets.toml");
            let f: w::Fuente = toml::from_str(
                &std::fs::read_to_string(&ruta)
                    .with_context(|| format!("sin fuente remota en {}", ruta.display()))?,
            )?;
            let n = w::actualizar(&f, &cache)?;
            writeln!(out, "Catálogo remoto verificado: {n} widgets")?;
        }
    }
    Ok(())
}
