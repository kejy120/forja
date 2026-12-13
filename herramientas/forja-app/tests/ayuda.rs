//! Contrato de ayuda y rechazo de argumentos de la interfaz pública.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_forja-app");

#[test]
fn anuncia_las_acciones_y_rechaza_opciones_desconocidas() {
    let ayuda = Command::new(BIN).arg("--help").output().unwrap();
    assert!(ayuda.status.success());
    let ayuda = String::from_utf8(ayuda.stdout).unwrap();
    for accion in [
        "buscar",
        "instalar",
        "listar",
        "quitar",
        "catalogo",
        "tienda",
        "comprobar",
    ] {
        assert!(ayuda.contains(accion), "No se anuncia {accion}: {ayuda}");
        let ficha = Command::new(BIN).args([accion, "--help"]).output().unwrap();
        assert!(ficha.status.success(), "{accion}: {:?}", ficha.stderr);
        assert!(String::from_utf8(ficha.stdout).unwrap().contains(accion));
    }
    let error = Command::new(BIN)
        .arg("--opcion-inexistente")
        .output()
        .unwrap();
    assert!(!error.status.success());
    assert_ne!(error.stderr, b"");
}

#[test]
#[cfg(unix)]
fn el_filtro_consulta_la_ficha_exacta_y_no_instala() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let ruta = tempfile::tempdir().unwrap();
    let pacman = ruta.path().join("pacman");
    fs::write(
        &pacman,
        r#"#!/bin/sh
case "$1:$5" in
    -Ss:editor) printf 'extra/editor 1\nextra/editor-pro 1\nextra/editor-sin-datos 1\n' ;;
    -Si:editor) printf 'Name : editor\nLicenses : MIT\n' ;;
    -Si:editor-pro) printf 'Name : editor-pro\nLicenses : MIT  LicenseRef-pro\n' ;;
    *) exit 1 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(pacman, fs::Permissions::from_mode(0o755)).unwrap();
    for args in [
        ["buscar", "--libre", "editor"],
        ["buscar", "editor", "--libre"],
    ] {
        let salida = Command::new(BIN)
            .args(args)
            .env("PATH", ruta.path())
            .output()
            .unwrap();
        assert!(salida.status.success());
        assert_eq!(salida.stdout, b"editor\tpacman\n");
    }
    let no_libre = Command::new(BIN)
        .args(["comprobar", "editor", "editor-pro"])
        .env("PATH", ruta.path())
        .output()
        .unwrap();
    assert!(!no_libre.status.success());
}
