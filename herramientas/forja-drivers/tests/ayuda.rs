//! Contrato de la interfaz pública.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_forja-drivers");

#[test]
fn detectar_json_con_fixture_lspci() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("lspci");
    std::fs::write(&f, "01:00.0 0300: 1002:744c (rev c8)\n").unwrap();
    let o = Command::new(BIN)
        .arg("--lspci")
        .arg(&f)
        .args(["detectar", "--json"])
        .output()
        .unwrap();
    assert!(o.status.success());
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["hardware"]["gpus"][0]["fabricante"], "amd");
    assert!(v["plan"]["paquetes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p == "vulkan-radeon"));
    for orden in ["detectar", "aplicar", "simular"] {
        assert!(Command::new(BIN)
            .args([orden, "--help"])
            .output()
            .unwrap()
            .status
            .success());
    }
}

#[test]
fn cada_subcomando_tiene_ayuda_y_rechaza_opciones_desconocidas() {
    let ayuda = Command::new(BIN).arg("--help").output().unwrap();
    assert!(ayuda.status.success());
    let texto = String::from_utf8(ayuda.stdout).unwrap();
    for orden in ["detectar", "aplicar", "simular"] {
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
