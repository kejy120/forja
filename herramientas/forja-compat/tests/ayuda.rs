//! Contrato de la interfaz pública.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_forja-compat");

#[test]
fn cada_subcomando_tiene_ayuda_y_rechaza_opciones_desconocidas() {
    let ayuda = Command::new(BIN).arg("--help").output().unwrap();
    assert!(ayuda.status.success());
    let texto = String::from_utf8(ayuda.stdout).unwrap();
    for orden in [
        "ejecutar",
        "analizar",
        "equivalente",
        "web",
        "preparar-windows",
        "preparar-arquitecturas",
    ] {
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
fn ejecutar_usa_ruta_absoluta_y_equivalente_valida_nombre() {
    let d = tempfile::tempdir().unwrap();
    std::fs::copy("/bin/true", d.path().join("-app")).unwrap();
    let o = Command::new(BIN)
        .current_dir(d.path())
        .args(["--simular", "ejecutar", "--", "-app"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let s = String::from_utf8(o.stdout).unwrap();
    let esperado = d.path().join("-app");
    assert!(s.contains(&format!("$ {}", esperado.display())), "{s}");
    for malo in ["--version", "a/b", ""] {
        let o = Command::new(BIN)
            .args(["--simular", "equivalente", "--", malo])
            .output()
            .unwrap();
        assert!(!o.status.success(), "{malo:?} aceptado");
    }
    assert!(Command::new(BIN)
        .args(["--simular", "equivalente", "gimp"])
        .output()
        .unwrap()
        .status
        .success());
}
