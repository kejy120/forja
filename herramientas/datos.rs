//! Carga datos empaquetados de Forja y admite una ruta alternativa para pruebas.

use std::path::{Path, PathBuf};

/// Localiza un recurso en el directorio indicado, instalado o del repositorio.
#[must_use]
pub fn ruta(nombre: &str) -> PathBuf {
    if let Some(base) = std::env::var_os("FORJA_DATOS") {
        return PathBuf::from(base).join(nombre);
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let local = match nombre {
        "motores.toml" => repo.join("herramientas/forja-motor/motores.toml"),
        _ => repo.join(nombre),
    };
    if local.exists() {
        local
    } else {
        Path::new("/usr/share/forja").join(nombre)
    }
}
