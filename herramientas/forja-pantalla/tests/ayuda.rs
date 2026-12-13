//! Contrato de la interfaz pública.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_forja-pantalla");

#[test]
fn anuncia_ordenes_y_calcula_modeline() {
    for orden in ["listar", "modeline", "probar", "edid", "vrr", "frames"] {
        let o = Command::new(BIN).args([orden, "--help"]).output().unwrap();
        assert!(o.status.success(), "{orden}");
    }
    let o = Command::new(BIN)
        .args(["modeline", "1920", "1080", "60"])
        .output()
        .unwrap();
    let s = String::from_utf8(o.stdout).unwrap();
    assert!(s.starts_with("Modeline \"1920x1080_59.93\" 138.50 1920 1968 2000 2080 1080 1083 1088 1111 +hsync -vsync"), "{s}");
    assert!(!Command::new(BIN)
        .args(["edid", "DP-1;x", "1920", "1080", "75"])
        .output()
        .unwrap()
        .status
        .success());
}

#[test]
fn cada_subcomando_tiene_ayuda_y_rechaza_opciones_desconocidas() {
    let ayuda = Command::new(BIN).arg("--help").output().unwrap();
    assert!(ayuda.status.success());
    let texto = String::from_utf8(ayuda.stdout).unwrap();
    for orden in ["listar", "modeline", "probar", "edid", "vrr", "frames"] {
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
