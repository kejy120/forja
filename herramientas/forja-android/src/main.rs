//! Interfaz de línea de órdenes para gestionar apps Android con Waydroid.

mod android;
#[cfg(test)]
mod pruebas;
mod sistema;

use anyhow::Result;
use clap::{Parser, Subcommand};
use sistema::{Entorno, Orden, Real};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "forja-android",
    about = "Apps Android nativas en Forja con Waydroid"
)]
struct Cli {
    /// Muestra las órdenes que modifican el sistema sin ejecutarlas.
    #[arg(long, global = true)]
    simular: bool,
    #[command(subcommand)]
    orden: Accion,
}

#[derive(Subcommand)]
enum Accion {
    /// Instala e inicializa Waydroid (no interactivo e idempotente).
    Preparar {
        /// Imagen con Google Play (GAPPS).
        #[arg(long, visible_alias = "gapps")]
        google_play: bool,
    },
    /// Instala un .apk, .xapk o .apks y crea su lanzador.
    Instalar { archivo: PathBuf },
    /// Lista las apps instaladas con forja-android.
    Listar,
    /// Desinstala una app por nombre de paquete.
    Quitar { paquete: String },
    /// Abre Android completo o una app concreta.
    Abrir { paquete: Option<String> },
}

/// Envuelve un entorno e imprime en lugar de ejecutar.
struct Simulador<E>(E);

impl<E: Entorno> Entorno for Simulador<E> {
    fn consultar(&mut self, orden: &Orden) -> Option<String> {
        self.0.consultar(orden)
    }
    fn ejecutar(&mut self, orden: &Orden) -> Result<()> {
        println!("[simular] {orden}");
        Ok(())
    }
    fn var(&self, nombre: &str) -> Option<String> {
        self.0.var(nombre)
    }
    fn leer(&self, ruta: &str) -> Option<String> {
        self.0.leer(ruta)
    }
    fn es_root(&self) -> bool {
        self.0.es_root()
    }
    fn escribir_sistema(&mut self, ruta: &str, _contenido: &str) -> Result<()> {
        println!("[simular] escribir {ruta}");
        Ok(())
    }
}

fn correr(e: &mut impl Entorno, accion: Accion) -> Result<()> {
    match accion {
        Accion::Preparar { google_play } => android::preparar(e, google_play),
        Accion::Instalar { archivo } => android::instalar(e, &archivo).map(drop),
        Accion::Listar => {
            for (pkg, app) in android::cargar(e)?.apps {
                println!("{pkg}\t{}", app.nombre);
            }
            Ok(())
        }
        Accion::Quitar { paquete } => android::quitar(e, &paquete),
        Accion::Abrir { paquete } => android::abrir(e, paquete.as_deref()),
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    if cli.simular {
        correr(&mut Simulador(Real), cli.orden)
    } else {
        correr(&mut Real, cli.orden)
    }
}
