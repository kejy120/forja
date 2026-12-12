//! Pruebas de integración de la interfaz pública.

use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
const BIN: &str = env!("CARGO_BIN_EXE_forja-texto");
#[test]
fn editar_ver_convertir() {
    let dir = tempfile::tempdir().unwrap();
    let cmd = || {
        let mut c = Command::new(BIN);
        c.current_dir(dir.path());
        c
    };
    let mut hijo = cmd()
        .args(["editar", "a.docx"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    hijo.stdin.take().unwrap().write_all(":titulo Viaje\nerror\n:editar 2 Río & sol\n:lista pan\n:borrar 3\n:lista té\n:guardar\n:salir\n".as_bytes()).unwrap();
    assert!(hijo.wait().unwrap().success());
    let vista = cmd().args(["ver", "a.docx"]).output().unwrap();
    assert!(vista.status.success());
    assert_eq!(vista.stdout, "Viaje\nRío & sol\n• té".as_bytes());
    for ruta in ["a.txt", "a.odt"] {
        assert!(cmd()
            .args(["convertir", "a.docx", ruta])
            .status()
            .unwrap()
            .success());
    }
    assert_eq!(fs::read(dir.path().join("a.txt")).unwrap(), vista.stdout);
    assert!(fs::read(dir.path().join("a.odt"))
        .unwrap()
        .starts_with(b"PK"));
}
#[test]
fn error_no_pisa_salida() {
    let dir = tempfile::tempdir().unwrap();
    let ruta = dir.path().join("a.txt");
    fs::write(&ruta, "original").unwrap();
    fs::write(dir.path().join("roto.docx"), "no zip").unwrap();
    assert!(!Command::new(BIN)
        .current_dir(dir.path())
        .args(["convertir", "roto.docx", "a.txt"])
        .output()
        .unwrap()
        .status
        .success());
    assert_eq!(fs::read_to_string(ruta).unwrap(), "original");
}
