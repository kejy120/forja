use serde::Deserialize;
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};

pub const RECOMENDADO: &str = "rust-moderno";
pub type Perfiles = BTreeMap<String, Perfil>;

#[derive(Clone, Debug, Deserialize)]
pub struct Perfil {
    pub paquetes: Vec<Paquete>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Paquete {
    pub nombre: String,
    pub origen: String,
}

pub fn raiz() -> PathBuf {
    env::var_os("FORJA_RAIZ").map_or_else(
        || {
            let instalada = PathBuf::from("/usr/share/forja");
            if instalada.join("perfiles").is_dir() {
                instalada
            } else {
                Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
            }
        },
        PathBuf::from,
    )
}

/// Lee el catálogo de perfiles desde `base`.
///
/// # Errors
///
/// Falla si el archivo no existe o no es TOML válido.
pub fn leer(base: &Path) -> Result<Perfiles, Box<dyn std::error::Error>> {
    let mut perfiles = BTreeMap::new();
    for archivo in fs::read_dir(base.join("perfiles"))? {
        let path = archivo?.path();
        if !path.is_file() || path.extension().is_none_or(|e| e != "toml") {
            continue;
        }
        let nombre = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| super::paquete(s))
            .ok_or("Nombre de perfil inválido")?;
        let perfil: Perfil = toml::from_str(&fs::read_to_string(&path)?)?;
        if !perfil.paquetes.iter().all(|p| {
            super::paquete(&p.nombre) && matches!(p.origen.as_str(), "repo" | "aur" | "flatpak")
        }) {
            return Err(format!("Paquete u origen inválido en {}", path.display()).into());
        }
        perfiles.insert(nombre.into(), perfil);
    }
    Ok(perfiles)
}
