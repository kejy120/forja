//! Catálogo de motores compartido con `forja-motor`.

use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashSet},
    sync::LazyLock,
};

#[derive(Clone, Debug, Deserialize)]
pub struct Motor {
    pub paquetes: Vec<String>,
    pub sesion: String,
    pub ram_mb: u32,
    pub descripcion: String,
}

pub static CATALOGO: LazyLock<BTreeMap<String, Motor>> = LazyLock::new(|| {
    toml::from_str(include_str!("../../herramientas/forja-motor/motores.toml"))
        .expect("catálogo de motores integrado")
});

#[must_use]
pub fn etiqueta(id: &str, motor: &Motor, memoria_baja: bool) -> String {
    let aviso = if memoria_baja && motor.ram_mb > 500 {
        " · supera 500 MB con memoria-baja"
    } else {
        ""
    };
    format!("{id} · ~{} MB · {}{aviso}", motor.ram_mb, motor.descripcion)
}

pub(crate) fn validar(principal: &str, extras: &[String]) -> Result<(), &'static str> {
    if principal != "ninguno" && !CATALOGO.contains_key(principal) {
        return Err("Motor principal desconocido");
    }
    if principal == "ninguno" && !extras.is_empty() {
        return Err("Solo consola no admite motores extra");
    }
    let mut vistos = HashSet::new();
    if extras
        .iter()
        .any(|m| m == principal || !CATALOGO.contains_key(m) || !vistos.insert(m))
    {
        return Err("Motor extra desconocido o repetido");
    }
    Ok(())
}
