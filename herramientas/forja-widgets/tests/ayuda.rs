//! Contrato de la interfaz pública.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_forja-widgets");

#[test]
fn cada_subcomando_tiene_ayuda_y_rechaza_opciones_desconocidas() {
    let ayuda = Command::new(BIN).arg("--help").output().unwrap();
    assert!(ayuda.status.success());
    let texto = String::from_utf8(ayuda.stdout).unwrap();
    for orden in ["listar", "buscar", "instalar", "quitar", "actualizar"] {
        assert!(texto.contains(orden), "{orden} no anunciado");
        let o = Command::new(BIN).args([orden, "--help"]).output().unwrap();
        assert!(o.status.success(), "{orden} --help");
        let o = Command::new(BIN)
            .args([orden, "--opcion-inexistente"])
            .output()
            .unwrap();
        assert!(!o.status.success(), "{orden} aceptó una opción desconocida");
    }
    assert!(!Command::new(BIN)
        .arg("--opcion-inexistente")
        .output()
        .unwrap()
        .status
        .success());
}

#[test]
fn flujo_cli_instala_lista_y_quita() {
    let d = tempfile::tempdir().unwrap();
    let eww = d.path().join("eww");
    let correr = |args: &[&str]| {
        Command::new(BIN)
            .arg("--eww")
            .arg(&eww)
            .args(args)
            .env("XDG_CONFIG_HOME", d.path())
            .output()
            .unwrap()
    };
    assert!(correr(&["instalar", "bateria"]).status.success());
    assert!(eww.join("forja/bateria.yuck").exists());
    let lista = String::from_utf8(correr(&["listar"]).stdout).unwrap();
    assert!(lista.contains("bateria"), "{lista}");
    assert!(correr(&["buscar", "batería"]).status.success());
    assert!(!correr(&["instalar", "clima"]).status.success());
    assert!(correr(&["quitar", "bateria"]).status.success());
    assert!(!eww.join("forja/bateria.yuck").exists());
    assert!(!correr(&["quitar", "bateria"]).status.success());
    assert!(!correr(&["actualizar"]).status.success());
}
