//! Pruebas de integración de la interfaz pública.

use std::{fs, path::Path, process::Command};
use tempfile::tempdir;
const BIN: &str = env!("CARGO_BIN_EXE_forja-perfil");
const ESTADO: &str = "var/lib/forja/perfiles.toml";
fn ejecutar(raiz: &Path, args: &[&str]) -> String {
    let salida = Command::new(BIN)
        .args(args)
        .env("PATH", "")
        .env("FORJA_HOME", raiz)
        .output()
        .unwrap();
    assert!(
        salida.status.success(),
        "{}",
        String::from_utf8_lossy(&salida.stderr)
    );
    String::from_utf8(salida.stdout).unwrap()
}
#[test]
fn ciclo_idempotente() {
    let d = tempdir().unwrap();
    let raiz = d.path();
    let listado = ejecutar(raiz, &["listar"]);
    let mut esperados: Vec<String> =
        std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../perfiles"))
            .unwrap()
            .filter_map(|e| {
                let p = e.unwrap().path();
                (p.extension()? == "toml").then(|| p.file_stem()?.to_str().map(String::from))?
            })
            .collect();
    esperados.sort();
    assert_eq!(listado.lines().collect::<Vec<_>>(), esperados);
    for nombre in listado.lines() {
        assert_ne!(ejecutar(raiz, &["mostrar", nombre]), "");
        for accion in ["añadir", "quitar"] {
            let salida = ejecutar(raiz, &[accion, nombre]);
            assert!(salida.contains("pacman"));
            let datos = fs::read_to_string(raiz.join(ESTADO)).unwrap();
            assert_eq!(datos.contains(nombre), accion == "añadir");
            assert_eq!(
                ejecutar(raiz, &[accion, nombre, "--simular"]),
                "Sin cambios\n"
            );
            assert_eq!(datos, fs::read_to_string(raiz.join(ESTADO)).unwrap());
        }
    }
}
#[test]
fn conserva_compartidos_y_base() {
    let d = tempdir().unwrap();
    let raiz = d.path();
    let ruta = raiz.join(ESTADO);
    fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    fs::write(&ruta, "activos = []\nbase = ['wine']\n").unwrap();
    let alta = ejecutar(raiz, &["añadir", "enterprise"]);
    assert!(alta.contains("paru -S --needed onlyoffice-bin"));
    assert!(alta.contains("flatpak install flathub"));
    let juego = ejecutar(raiz, &["añadir", "gaming"]);
    assert!(!juego.contains("flatpak"));
    let baja = ejecutar(raiz, &["quitar", "gaming"]);
    assert!(baja.contains("steam"));
    assert!(!baja.contains("flatpak"));
    assert!(!baja.contains("wine"));
    assert!(ejecutar(raiz, &["quitar", "enterprise"])
        .lines()
        .any(|l| l.starts_with("pacman -R") && l.contains("flatpak")));
}
#[test]
fn error_no_pisa_estado() {
    let d = tempdir().unwrap();
    let ruta = d.path().join(ESTADO);
    fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    fs::write(&ruta, "activos = [").unwrap();
    let out = Command::new(BIN)
        .args(["añadir", "dev", "--raiz"])
        .arg(d.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert_eq!(fs::read_to_string(ruta).unwrap(), "activos = [");
}
