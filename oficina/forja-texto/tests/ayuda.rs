//! Contrato de ayuda y rechazo de argumentos de la interfaz pública.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_forja-texto");

#[test]
fn anuncia_las_acciones_y_rechaza_opciones_desconocidas() {
    let ayuda = Command::new(BIN).arg("--help").output().unwrap();
    assert!(ayuda.status.success());
    let ayuda = String::from_utf8(ayuda.stdout).unwrap();
    for accion in ["ver", "convertir", "editar"] {
        assert!(ayuda.contains(accion), "No se anuncia {accion}: {ayuda}");
    }
    let error = Command::new(BIN)
        .arg("--opcion-inexistente")
        .output()
        .unwrap();
    assert!(!error.status.success());
    assert_ne!(error.stderr, b"");
}
