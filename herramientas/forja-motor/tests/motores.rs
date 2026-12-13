//! Pruebas de integración de la interfaz pública.

use std::{fs, process::Command};
use tempfile::tempdir;
const BIN: &str = env!("CARGO_BIN_EXE_forja-motor");

#[test]
fn listar_usa_el_catalogo_de_forja_datos() {
    let datos = tempdir().unwrap();
    fs::write(datos.path().join("motores.toml"), "[prueba]\nram_mb = 123\ndescripcion = \"Motor de prueba\"\nsesion = \"prueba\"\npaquetes = [\"prueba\"]\n").unwrap();
    let salida = Command::new(BIN)
        .env("FORJA_DATOS", datos.path())
        .arg("listar")
        .output()
        .unwrap();
    assert!(salida.status.success());
    let texto = String::from_utf8(salida.stdout).unwrap();
    assert!(texto.contains("prueba: ~123 MB"));
    assert!(texto.contains("Motor de prueba"));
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
    for extra in [vec!["--simular"], vec!["--dry-run"]] {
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

#[test]
fn operaciones_respetan_el_motor_activo_y_paquetes_compartidos() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempdir().unwrap();
    let raiz = d.path();
    let bin = raiz.join("bin");
    fs::create_dir(&bin).unwrap();
    for (nombre, codigo) in [
        (
            "pacman",
            r#"#!/bin/sh
while [ "$1" = --root ]; do shift 2; done
case $1 in
  -Qq) /bin/cat "$ESTADO" ;;
  -S) shift 2; printf 'instala %s\n' "$*" >> "$LOG"; printf '%s\n' "$@" >> "$ESTADO" ;;
  -R) shift; printf 'quita %s\n' "$*" >> "$LOG"; for pkg in "$@"; do /bin/sed -i "/^$pkg\$/d" "$ESTADO"; done ;;
  *) exit 9 ;;
esac
"#,
        ),
        (
            "systemctl",
            "#!/bin/sh\n[ \"$3 $4\" = 'enable greetd.service' ]\n",
        ),
    ] {
        let ruta = bin.join(nombre);
        fs::write(&ruta, codigo).unwrap();
        fs::set_permissions(ruta, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let log = raiz.join("transacciones");
    let registro = raiz.join("instalados");
    fs::write(&registro, "").unwrap();
    let correr = |args: &[&str]| {
        Command::new(BIN)
            .env("PATH", &bin)
            .env("FORJA_HOME", raiz)
            .env("ESTADO", &registro)
            .env("LOG", &log)
            .args(args)
            .output()
            .unwrap()
    };
    let cfg = raiz.join("etc/greetd/config.toml");
    assert!(correr(&["instalar", "sway", "niri"]).status.success());
    assert!(!cfg.exists());
    let transacciones = fs::read_to_string(&log).unwrap();
    assert_eq!(transacciones.lines().count(), 1);
    assert_eq!(
        transacciones
            .split_whitespace()
            .filter(|p| *p == "kitty")
            .count(),
        1
    );
    assert!(correr(&["usar", "sway"]).status.success());
    assert!(correr(&["usar", "sway"]).status.success());
    assert!(fs::read_to_string(&cfg).unwrap().contains("--cmd 'sway'"));
    let listado = String::from_utf8(correr(&["listar"]).stdout).unwrap();
    assert!(listado.contains("sway: ~300 MB | instalado, activo"));
    assert!(!correr(&["quitar", "sway"]).status.success());
    assert!(correr(&["quitar", "niri"]).status.success());
    assert!(correr(&["quitar", "niri"]).status.success());
    let finalizado = fs::read_to_string(&log).unwrap();
    assert_eq!(finalizado.lines().count(), 3);
    assert!(finalizado.ends_with("quita niri\n"));
}
