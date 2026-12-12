//! Pruebas de integración de la interfaz pública.

use std::{fs, process::Command};
use tempfile::tempdir;
const BIN: &str = env!("CARGO_BIN_EXE_forja-motor");

#[test]
fn listar_usa_el_catalogo_de_forja_datos() {
    let datos = tempdir().unwrap();
    fs::write(datos.path().join("motores.toml"), "[prueba]\n").unwrap();
    let salida = Command::new(BIN)
        .env("FORJA_DATOS", datos.path())
        .arg("listar")
        .output()
        .unwrap();
    assert!(salida.status.success());
    assert_eq!(salida.stdout, b"prueba\n");
}

#[test]
fn ida_y_vuelta() {
    let d = tempdir().unwrap();
    let raiz = d.path();
    forja_tema::aplicar(raiz, "nord").unwrap();
    let kitty = raiz.join(".config/kitty/kitty.conf");
    for (motor, cmd) in [
        ("hyprland", "Hyprland"),
        ("plasma", "startplasma-wayland"),
        ("hyprland", "Hyprland"),
    ] {
        fs::write(&kitty, "sin tema").unwrap();
        assert!(Command::new(BIN)
            .env("FORJA_HOME", raiz)
            .args(["cambiar", motor])
            .status()
            .unwrap()
            .success());
        let cfg = fs::read_to_string(raiz.join("etc/greetd/config.toml"))
            .unwrap()
            .parse::<toml::Table>()
            .unwrap();
        assert!(cfg["default_session"]["command"]
            .as_str()
            .unwrap()
            .contains(cmd));
        assert_eq!(forja_tema::actual(raiz).unwrap().unwrap(), "nord");
        assert!(fs::read_to_string(&kitty).unwrap().contains("#2e3440"));
    }
}
#[test]
fn simulacion() {
    let d = tempdir().unwrap();
    for extra in [vec![], vec!["--dry-run"]] {
        let out = Command::new(BIN)
            .env("FORJA_HOME", d.path())
            .env("PATH", "")
            .args(["instalar", "plasma"])
            .args(extra)
            .output()
            .unwrap();
        assert!(out.status.success());
        assert!(String::from_utf8(out.stdout)
            .unwrap()
            .contains("plasma-desktop"));
    }
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
}
