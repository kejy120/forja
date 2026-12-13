//! Más hercios para el monitor: modos, modelines CVT-RB, prueba con retorno, EDID, VRR y fotogramas extra.

// Los comentarios de doc son la ayuda de clap (sin backticks); los cálculos de
// temporización usan nombres cortos de la norma y conversiones acotadas a mano.
#![allow(
    clippy::doc_markdown,
    clippy::many_single_char_names,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

mod barrido;
mod cvt;
mod edid;
mod enlace;
mod modos;
mod sistema;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use std::{io::Write, path::PathBuf, sync::mpsc, time::Duration};

/// Advertencia que se muestra antes de forzar frecuencias.
pub const AVISO: &str = "Aviso: forzar más hercios de los que anuncia el monitor puede dejar la pantalla en negro, \
mostrar saltos de fotogramas o artefactos. Muchos paneles no lo aguantan. Puede dañar el panel. Hazlo bajo tu \
responsabilidad, sube de 5 en 5 Hz y comprueba saltos con https://www.testufo.com/frameskipping.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
/// Mecanismo para cambiar el modo de pantalla.
pub enum Backend {
    /// Compositores wlroots (`wlr-randr`).
    Wlr,
    /// KDE Plasma (`kscreen-doctor`).
    Kde,
    /// X11 (`xrandr`).
    Xrandr,
    Hyprland,
    Niri,
    Gnome,
    Cosmic,
    Kernel,
}

#[derive(Parser)]
#[command(about = "Overclock de monitor: más Hz, VRR y fotogramas extra")]
struct Cli {
    #[arg(long, global = true, default_value = "/")]
    raiz: PathBuf,
    #[command(flatten)]
    enlace: enlace::Enlace,
    /// Muestra lo que haría sin cambiar nada.
    #[arg(long, global = true)]
    simular: bool,
    /// Backend de pantalla. Por defecto se detecta.
    #[arg(long, global = true)]
    backend: Option<Backend>,
    #[command(subcommand)]
    orden: Orden,
}

#[derive(clap::Args, Clone, Copy)]
struct Res {
    ancho: u32,
    alto: u32,
    hz: f64,
}

#[derive(Subcommand)]
enum Orden {
    /// Salidas y modos actuales, y rango declarado en el EDID.
    Listar {
        #[arg(long)]
        json: bool,
    },
    /// Calcula la modeline CVT-RB (como `cvt -r`).
    Modeline {
        #[command(flatten)]
        res: Res,
    },
    /// Prueba un modo y vuelve al anterior si no se confirma a tiempo.
    #[command(visible_alias = "overclock")]
    Probar {
        salida: String,
        #[command(flatten)]
        res: Res,
        #[arg(long, default_value_t = 15,value_parser=clap::value_parser!(u64).range(1..=60))]
        segundos: u64,
    },
    /// Sube por pasos, confirma en 15 s y guarda el máximo confirmado.
    BuscarMaximo(barrido::Barrido),
    /// Guarda un EDID con el modo nuevo en /usr/lib/firmware/edid y lo activa con `drm.edid_firmware`.
    Edid {
        conector: String,
        ancho: Option<u32>,
        alto: Option<u32>,
        hz: Option<f64>,
        /// EDID de partida (por defecto, /sys/class/drm/*-CONECTOR/edid).
        #[arg(long)]
        edid: Option<PathBuf>,
        /// Elimina el EDID personalizado y el parámetro del kernel.
        #[arg(long, conflicts_with = "ancho")]
        quitar: bool,
    },
    /// Activa la frecuencia variable (VRR, FreeSync, G-Sync compatible).
    Vrr {
        #[arg(long)]
        hogar: Option<PathBuf>,
    },
    /// Fotogramas extra por software: gamescope (FSR), lsfg-vk y límite de MangoHud.
    Frames {
        #[arg(long)]
        hz: u32,
        #[arg(long, default_value_t = 1920)]
        ancho: u32,
        #[arg(long, default_value_t = 1080)]
        alto: u32,
        /// Escribe el límite de fotogramas en la configuración de MangoHud.
        #[arg(long)]
        aplicar: bool,
        #[arg(long)]
        hogar: Option<PathBuf>,
    },
}

fn hogar(h: Option<PathBuf>) -> Result<PathBuf> {
    h.or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .context("Falta HOME")
}

impl Res {
    fn modo(self) -> Result<cvt::Modo> {
        anyhow::ensure!(
            (320..=16384).contains(&self.ancho)
                && (200..=16384).contains(&self.alto)
                && (10.0..=1000.).contains(&self.hz),
            "Resolución o Hz fuera de rango"
        );
        Ok(cvt::cvt_rb(self.ancho, self.alto, self.hz))
    }
}
fn confirmar(segundos: u64) -> bool {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut l = String::new();
        if std::io::stdin().read_line(&mut l).is_ok() {
            let _ = tx.send(l);
        }
    });
    rx.recv_timeout(Duration::from_secs(segundos))
        .is_ok_and(|l| matches!(l.trim().to_lowercase().as_str(), "s" | "si" | "sí"))
}
fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut s = std::io::stdout().lock();
    let backend = cli
        .backend
        .or_else(|| sistema::detectar_backend(|k| std::env::var(k).ok()));
    let mut ej = sistema::Real {
        simular: cli.simular,
    };
    match cli.orden {
        Orden::Listar { json } => sistema::listar(&cli.raiz, backend, &mut ej, json, &mut s),
        Orden::Modeline { res } => {
            let m = res.modo()?;
            writeln!(s, "Modeline {m}")?;
            for (b, nombre) in [
                (Backend::Xrandr, "xrandr"),
                (Backend::Wlr, "wlr"),
                (Backend::Kde, "kde"),
            ] {
                for o in modos::ordenes_aplicar(b, "SALIDA", &m) {
                    writeln!(s, "# {nombre}: {}", o.join(" "))?;
                }
            }
            Ok(())
        }
        Orden::Probar {
            salida,
            res,
            segundos,
        } => {
            let backend = backend.unwrap_or(Backend::Kernel);
            writeln!(s, "{AVISO}")?;
            let m = res.modo()?;
            enlace::comprobar(&m, cli.enlace.limite(&cli.raiz, &salida, None)?)?;
            if backend == Backend::Kernel {
                bail!("Sin prueba temporal en consola. Simula primero: forja-pantalla --simular edid {salida} {} {} {}",res.ancho,res.alto,res.hz);
            }
            modos::probar(
                backend,
                &salida,
                &m,
                &mut ej,
                || !cli.simular && confirmar(segundos),
                &mut s,
                segundos,
            )
            .map(|_| ())
        }
        Orden::BuscarMaximo(plan) => plan.ejecutar(
            backend.unwrap_or(Backend::Kernel),
            cli.enlace.limite(&cli.raiz, plan.salida(), None)?,
            &hogar(None)?,
            &mut ej,
            &mut s,
        ),
        Orden::Edid {
            conector,
            ancho,
            alto,
            hz,
            edid,
            quitar,
        } => {
            if !sistema::conector_valido(&conector) {
                bail!("Conector no válido: {conector}");
            }
            if quitar {
                return sistema::quitar_edid(&cli.raiz, &conector, cli.simular, &mut s);
            }
            let (Some(ancho), Some(alto), Some(hz)) = (ancho, alto, hz) else {
                bail!("Indica ANCHO ALTO HZ");
            };
            writeln!(s, "{AVISO}")?;
            let m = Res { ancho, alto, hz }.modo()?;
            enlace::comprobar(
                &m,
                cli.enlace.limite(&cli.raiz, &conector, edid.as_deref())?,
            )?;
            sistema::instalar_edid(
                &cli.raiz,
                &conector,
                edid.as_deref(),
                &m,
                cli.simular,
                &mut s,
            )
        }
        Orden::Vrr { hogar: h } => {
            sistema::vrr(&cli.raiz, &hogar(h)?, backend, &mut ej, cli.simular, &mut s)
        }
        Orden::Frames {
            hz,
            ancho,
            alto,
            aplicar,
            hogar: h,
        } => sistema::frames(hz, ancho, alto, aplicar && !cli.simular, &hogar(h)?, &mut s),
    }
}

#[cfg(test)]
mod pruebas;
