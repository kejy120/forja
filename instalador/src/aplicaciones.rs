//! Selección local sin conexión y ampliación con paquetes oficiales de Arch.
#[path = "../../herramientas/forja-app/src/catalogo.rs"]
mod catalogo;
use catalogo::{libre, APPS};
use std::{
    process::Command,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};

#[derive(Clone, Debug, Default)]
pub struct Busqueda {
    pub filtro: String,
    pub remotas: Vec<String>,
    generacion: Arc<AtomicUsize>,
}

impl Busqueda {
    /// Devuelve trabajo para otro hilo. Se descartan pulsaciones intermedias y respuestas antiguas.
    pub fn cambiar(
        &mut self,
        filtro: String,
    ) -> Option<impl FnOnce() -> (String, Vec<String>) + Send + 'static> {
        self.remotas.clear();
        self.filtro.clone_from(&filtro);
        let contador = self.generacion.clone();
        let generacion = contador.fetch_add(1, Ordering::Relaxed) + 1;
        if !(3..=64).contains(&filtro.len()) || !super::paquete(&filtro) {
            return None;
        }
        Some(move || {
            std::thread::sleep(Duration::from_millis(350));
            let remotas = if contador.load(Ordering::Relaxed) == generacion {
                buscar(&filtro)
            } else {
                vec![]
            };
            (filtro, remotas)
        })
    }
    pub fn recibir(&mut self, filtro: &str, apps: Vec<String>) {
        if self.filtro == filtro {
            self.remotas = apps;
        }
    }
    #[must_use]
    pub fn filas<'a>(&'a self, seleccion: &'a [String]) -> Vec<(&'a str, &'a str, String)> {
        let filtro = self.filtro.to_lowercase();
        let mut filas = Vec::new();
        for a in APPS.iter() {
            if [&a.id, &a.nombre, &a.categoria, &a.descripcion]
                .iter()
                .any(|s| s.to_lowercase().contains(&filtro))
            {
                filas.push((
                    a.categoria.as_str(),
                    a.id.as_str(),
                    format!("{} · {}", a.nombre, a.descripcion),
                ));
            }
        }
        for id in seleccion.iter().chain(&self.remotas) {
            if id.to_lowercase().contains(&filtro) && !filas.iter().any(|(_, i, _)| *i == id) {
                filas.push(("Repositorios de Arch", id.as_str(), id.clone()));
            }
        }
        filas
    }
}
fn buscar(filtro: &str) -> Vec<String> {
    let Ok(salida) = Command::new("curl")
        .args([
            "-q",
            "-fsS",
            "--max-time",
            "5",
            "--max-filesize",
            "4194304",
            "-G",
            "--data-urlencode",
            &format!("q={filtro}"),
            "https://archlinux.org/packages/search/json/",
        ])
        .output()
    else {
        return vec![];
    };
    if !salida.status.success() {
        return vec![];
    }
    analizar(&salida.stdout)
}
fn analizar(datos: &[u8]) -> Vec<String> {
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(datos) else {
        return vec![];
    };
    json["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let id = p["pkgname"].as_str()?;
            let ls = p["licenses"].as_array()?;
            (super::paquete(id)
                && matches!(p["repo"].as_str(), Some("extra" | "core"))
                && !ls.is_empty()
                && ls.iter().all(|l| l.as_str().is_some_and(libre)))
            .then(|| id.to_owned())
        })
        .collect()
}
pub fn marcar(lista: &mut Vec<String>, id: &str, activo: bool) {
    lista.retain(|v| v != id);
    if activo {
        lista.push(id.to_owned());
    }
}
#[test]
fn busqueda_sin_red_y_con_respuestas_fuera_de_orden() {
    let mut b = Busqueda::default();
    drop(b.cambiar("krita".into()));
    assert!(b.filas(&[]).iter().any(|(_, id, _)| *id == "krita"));
    let datos=br#"{"results":[{"repo":"extra","pkgname":"krita-extra","licenses":["MIT"]},{"repo":"extra","pkgname":"krita-pro","licenses":["MIT","custom"]},{"repo":"extra","pkgname":"krita-x","licenses":[]}]}"#;
    assert_eq!(analizar(datos), ["krita-extra"]);
    b.recibir("anterior", analizar(datos));
    assert_eq!(b.remotas, [] as [String; 0]);
    b.recibir("krita", analizar(datos));
    assert!(b.filas(&[]).iter().any(|(_, id, _)| *id == "krita-extra"));
}
