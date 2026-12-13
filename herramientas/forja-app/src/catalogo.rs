//! Catálogo local y política común de licencias para la tienda y el instalador.
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Deserialize)]
pub struct App {
    pub id: String,
    pub nombre: String,
    pub descripcion: String,
    pub categoria: String,
    pub origen: String,
    pub licencias: Vec<String>,
}

#[derive(Deserialize)]
struct Catalogo {
    app: Vec<App>,
}

fn datos() -> Vec<App> {
    toml::from_str::<Catalogo>(include_str!("../../../catalogo/apps.toml"))
        .expect("catálogo integrado inválido")
        .app
}

pub static APPS: LazyLock<Vec<App>> = LazyLock::new(|| {
    datos()
        .into_iter()
        .filter(|a| {
            a.origen == "pacman" && !a.licencias.is_empty() && a.licencias.iter().all(|s| libre(s))
        })
        .collect()
});

pub fn libre(texto: &str) -> bool {
    // Nombres históricos de Arch, anteriores al uso de SPDX.
    let licencia = match texto.trim() {
        "GPL" | "GPL2" => "GPL-2.0-or-later",
        "GPL3" => "GPL-3.0-or-later",
        "LGPL" | "LGPL2.1" => "LGPL-2.1-or-later",
        "LGPL3" => "LGPL-3.0-or-later",
        otro => otro,
    };
    let modo = spdx::ParseMode {
        allow_postfix_plus_on_gpl: true,
        allow_deprecated: true,
        ..spdx::ParseMode::STRICT
    };
    spdx::Expression::parse_mode(licencia, modo).is_ok_and(|e| {
        e.evaluate(|r| {
            r.license
                .id()
                .is_some_and(|id| id.is_osi_approved() || id.is_fsf_free_libre())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seleccion_curada() {
        let rechazadas: Vec<_> = datos()
            .into_iter()
            .filter(|a| !APPS.iter().any(|b| a.id == b.id))
            .map(|a| a.id)
            .collect();
        assert!(rechazadas.is_empty(), "{rechazadas:?}");
        let mut ids = std::collections::HashSet::new();
        let mut categorias = std::collections::HashSet::new();
        for a in APPS.iter() {
            assert!(ids.insert(&a.id) && !a.nombre.is_empty() && !a.descripcion.is_empty());
            categorias.insert(&a.categoria);
        }
        assert!(ids.len() >= 150 && categorias.len() == 10);
    }
}
