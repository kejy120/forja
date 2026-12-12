//! Gestión simulada de perfiles de paquetes de Forja.

#[path = "../../datos.rs"]
mod datos;
use anyhow::{ensure, Context, Result};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Parser)]
#[command(
    about = "Simula cambios de paquetes y guarda solo el estado de perfiles en la raíz indicada"
)]
struct Cli {
    #[arg(long, global = true, env = "FORJA_HOME")]
    raiz: Option<PathBuf>,
    /// Modo predeterminado y único: nunca ejecuta gestores de paquetes.
    #[arg(long, global = true, default_value_t = true)]
    simular: bool,
    #[command(subcommand)]
    accion: Accion,
}
#[derive(Subcommand)]
enum Accion {
    Listar,
    Mostrar { perfil: String },
    Añadir { perfil: String },
    Quitar { perfil: String },
}
#[derive(Deserialize)]
struct Perfil {
    paquetes: Vec<Paquete>,
    repositorio_opcional: Option<String>,
}
#[derive(Deserialize)]
struct Paquete {
    nombre: String,
    origen: Origen,
    descripcion: String,
}
#[derive(Deserialize, Clone, Copy, Ord, PartialOrd, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Origen {
    Repo,
    Aur,
    Flatpak,
}
impl Origen {
    fn nombre(self) -> &'static str {
        match self {
            Self::Repo => "repo",
            Self::Aur => "aur",
            Self::Flatpak => "flatpak",
        }
    }
    fn orden(self, alta: bool) -> &'static str {
        match (self, alta) {
            (Self::Repo, true) => "pacman -S --needed",
            (Self::Aur, true) => "paru -S --needed",
            (Self::Flatpak, true) => "flatpak install flathub",
            (Self::Repo, false) => "pacman -R",
            (Self::Aur, false) => "paru -R",
            (Self::Flatpak, false) => "flatpak uninstall",
        }
    }
}
#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Estado {
    activos: BTreeSet<String>,
    #[serde(default)]
    base: BTreeSet<String>,
}

type Catalogo = BTreeMap<String, Perfil>;
fn catalogo() -> Result<Catalogo> {
    let mut perfiles = Catalogo::new();
    for entrada in fs::read_dir(datos::ruta("perfiles"))? {
        let ruta = entrada?.path();
        if ruta.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let nombre = ruta
            .file_stem()
            .and_then(|n| n.to_str())
            .context("Perfil no UTF-8")?;
        let perfil = toml::from_str(&fs::read_to_string(&ruta)?)
            .with_context(|| format!("Perfil inválido: {}", ruta.display()))?;
        perfiles.insert(nombre.to_owned(), perfil);
    }
    Ok(perfiles)
}
fn leer(ruta: &Path) -> Result<Estado> {
    match fs::read_to_string(ruta) {
        Ok(datos) => Ok(toml::from_str(&datos)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Estado::default()),
        Err(e) => Err(e.into()),
    }
}
fn cambiar(raiz: &Path, catalogo: &Catalogo, nombre: &str, alta: bool) -> Result<()> {
    ensure!(!raiz.as_os_str().is_empty(), "Raíz vacía");
    let mut dir = raiz.to_owned();
    for parte in ["var", "lib", "forja"] {
        dir.push(parte);
        ensure!(!dir.is_symlink(), "Enlace no permitido: {}", dir.display());
    }
    let ruta = dir.join("perfiles.toml");
    ensure!(!ruta.is_symlink(), "Estado enlazado");
    let mut estado = leer(&ruta)?;
    if estado.activos.contains(nombre) == alta {
        println!("Sin cambios");
        return Ok(());
    }
    // El instalador puede declarar paquetes adicionales en el campo base del estado.
    let mut protegidos = estado.base.clone();
    protegidos.extend(
        [
            "base",
            "linux",
            "linux-firmware",
            "systemd",
            "pacman",
            "networkmanager",
        ]
        .map(String::from),
    );
    for otro in &estado.activos {
        if otro != nombre {
            let perfil = catalogo
                .get(otro.as_str())
                .with_context(|| format!("Perfil activo desconocido: {otro}"))?;
            protegidos.extend(perfil.paquetes.iter().map(|p| p.nombre.clone()));
        }
    }
    let mut grupos = BTreeMap::<Origen, Vec<&str>>::new();
    for p in &catalogo[nombre].paquetes {
        if !protegidos.contains(&p.nombre) {
            grupos.entry(p.origen).or_default().push(&p.nombre);
        }
    }
    if alta {
        estado.activos.insert(nombre.to_owned());
    } else {
        estado.activos.remove(nombre);
    }
    fs::create_dir_all(&dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(toml::to_string(&estado)?.as_bytes())?;
    tmp.persist(ruta)?;
    let mut ordenes: Vec<_> = grupos.into_iter().collect();
    if !alta {
        ordenes.reverse();
    }
    for (origen, paquetes) in ordenes {
        println!("{} {}", origen.orden(alta), paquetes.join(" "));
    }
    Ok(())
}
fn main() -> Result<()> {
    let cli = Cli::parse();
    let perfiles = catalogo()?;
    let nombre = match &cli.accion {
        Accion::Listar => {
            for n in perfiles.keys() {
                println!("{n}");
            }
            return Ok(());
        }
        Accion::Mostrar { perfil } | Accion::Añadir { perfil } | Accion::Quitar { perfil } => {
            perfil
        }
    };
    let perfil = perfiles
        .get(nombre.as_str())
        .with_context(|| format!("Perfil desconocido: {nombre}"))?;
    if matches!(cli.accion, Accion::Mostrar { .. }) {
        if let Some(repo) = &perfil.repositorio_opcional {
            println!("Repositorio opcional: {repo} (inactivo)");
        }
        for p in &perfil.paquetes {
            println!("{} [{}]: {}", p.nombre, p.origen.nombre(), p.descripcion);
        }
        return Ok(());
    }
    cambiar(
        &cli.raiz.context("Indica --raiz o FORJA_HOME")?,
        &perfiles,
        nombre,
        matches!(cli.accion, Accion::Añadir { .. }),
    )
}
