//! Contrato de la interfaz pública.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_forja-enlace");

#[test]
fn cada_subcomando_tiene_ayuda_y_rechaza_opciones_desconocidas() {
    let ayuda = Command::new(BIN).arg("--help").output().unwrap();
    assert!(ayuda.status.success());
    let texto = String::from_utf8(ayuda.stdout).unwrap();
    for orden in ["activar", "emparejar", "estado", "guia"] {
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
fn guia_se_escribe_y_activar_simula() {
    let d = std::env::temp_dir().join(format!("forja-enlace-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let salida = d.join("guia.html");
    let o = Command::new(BIN)
        .args(["guia", "--formato", "html", "--salida"])
        .arg(&salida)
        .output()
        .unwrap();
    assert!(o.status.success());
    assert!(std::fs::read_to_string(&salida).unwrap().contains('<'));
    let o = Command::new(BIN).args(["guia"]).output().unwrap();
    assert_ne!(o.stdout.len(), 0);
    let o = Command::new(BIN)
        .args(["--simular", "activar"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("$ "));
    assert!(Command::new(BIN)
        .arg("estado")
        .output()
        .unwrap()
        .status
        .success());
    assert!(Command::new(BIN)
        .args(["--simular", "emparejar"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(!Command::new(BIN)
        .args(["activar", "inexistente"])
        .output()
        .unwrap()
        .status
        .success());
    std::fs::remove_dir_all(&d).unwrap();
}
