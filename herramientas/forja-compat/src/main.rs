//! Ejecuta programas de otros sistemas en Forja por la mejor ruta posible sin Wine.

#[cfg(test)]
mod pruebas;
mod ruta;
mod tipo;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use ruta::{decidir, plan_equivalente, plan_web, Entorno};
use std::{env, fs::File, io::Read, path::PathBuf, process::Command};
use tipo::{detectar, Arquitectura};

#[derive(Parser)]
#[command(
    name = "forja-compat",
    about = "Compatibilidad sin Wine: elige la mejor ruta para cada programa"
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
    /// Detecta el tipo de archivo y lo ejecuta por la ruta adecuada.
    Ejecutar {
        archivo: PathBuf,
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    /// Solo informa de la ruta elegida y sus límites.
    Analizar { archivo: PathBuf },
    /// Busca un equivalente nativo, Flatpak o web antes de emular.
    Equivalente { nombre: String },
    /// Abre una aplicación web como ventana propia (PWA).
    Web { url: String },
    /// Prepara la VM Windows ligera (`QEMU`/`KVM` + `WinApps`).
    PrepararWindows,
    /// Activa binfmt para binarios de otras arquitecturas.
    PrepararArquitecturas,
}

struct Real;

fn en_path(bin: &str) -> bool {
    env::var_os("PATH").is_some_and(|ps| env::split_paths(&ps).any(|d| d.join(bin).is_file()))
}

impl Entorno for Real {
    fn tiene(&self, bin: &str) -> bool {
        en_path(bin)
    }
    fn arch(&self) -> Arquitectura {
        Arquitectura::anfitrion()
    }
}

fn nombre_valido(n: &str) -> bool {
    !n.is_empty()
        && !n.starts_with('-')
        && n.len() <= 64
        && n.chars().all(|c| c.is_alphanumeric() || " -_.".contains(c))
}

fn ejecutar(o: &[String], simular: bool) -> Result<()> {
    println!("$ {}", o.join(" "));
    if simular {
        return Ok(());
    }
    if !Command::new(&o[0]).args(&o[1..]).status()?.success() {
        bail!("Falló: {}", o.join(" "));
    }
    Ok(())
}

fn plan(archivo: &PathBuf, args: &[String]) -> Result<ruta::Plan> {
    let mut cab = [0u8; 64];
    let n = File::open(archivo)
        .with_context(|| format!("No se puede abrir {}", archivo.display()))?
        .read(&mut cab)?;
    let t = detectar(&cab[..n], archivo);
    // Ruta absoluta: evita que un nombre suelto se busque en PATH o se lea como opción.
    let absoluta = std::path::absolute(archivo)?;
    let ruta = absoluta.to_str().context("Ruta no UTF-8")?;
    decidir(t, ruta, args, &Real).map_err(anyhow::Error::msg)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let s = cli.simular;
    let todas = |os: Vec<Vec<String>>| os.iter().try_for_each(|o| ejecutar(o, s));
    match cli.accion {
        Accion::Ejecutar { archivo, args } => {
            let p = plan(&archivo, &args)?;
            eprintln!("Ruta: {} ({})", p.ruta, p.limites);
            todas(p.ordenes)?;
        }
        Accion::Analizar { archivo } => {
            let p = plan(&archivo, &[])?;
            println!("Ruta: {}\nLímites: {}", p.ruta, p.limites);
        }
        Accion::Equivalente { nombre } => {
            if !nombre_valido(&nombre) {
                bail!("Nombre inválido: usa letras, números, espacios, «-», «_» o «.» sin empezar por «-»");
            }
            for o in plan_equivalente(&nombre) {
                let _ = ejecutar(&o, s);
            }
        }
        Accion::Web { url } => {
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                bail!("La URL debe empezar por http:// o https://");
            }
            let nav = ["chromium", "brave", "google-chrome-stable", "microsoft-edge-stable"]
                .into_iter()
                .find(|b| en_path(b))
                .unwrap_or("chromium");
            ejecutar(&plan_web(&url, nav), s)?;
        }
        Accion::PrepararWindows => todas(vec![
            "sudo pacman -S --needed --noconfirm qemu-full libvirt virt-install freerdp dialog".split(' ').map(String::from).collect(),
            "sudo systemctl enable --now libvirtd.socket".split(' ').map(String::from).collect(),
            "git clone --depth 1 https://github.com/winapps-org/winapps.git ~/.local/share/winapps".split(' ').map(String::from).collect(),
        ])
        .map(|()| println!("Crea la VM Windows (ver docs/compatibilidad.md) y ejecuta ~/.local/share/winapps/setup.sh"))?,
        Accion::PrepararArquitecturas => todas(vec![
            "sudo pacman -S --needed --noconfirm qemu-user-static qemu-user-static-binfmt".split(' ').map(String::from).collect(),
            "sudo systemctl restart systemd-binfmt.service".split(' ').map(String::from).collect(),
        ])?,
    }
    Ok(())
}
