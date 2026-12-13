//! Contrato de la interfaz pública.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_forja-pantalla");

#[test]
fn anuncia_ordenes_y_calcula_modeline() {
    for orden in [
        "listar",
        "modeline",
        "probar",
        "buscar-maximo",
        "edid",
        "vrr",
        "frames",
    ] {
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
    for orden in [
        "listar",
        "modeline",
        "probar",
        "buscar-maximo",
        "edid",
        "vrr",
        "frames",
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
fn barrido_confirma_un_paso_y_restaura_el_siguiente() {
    use std::{fs, io::Write, os::unix::fs::PermissionsExt, process::Stdio};
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("wlr-randr");
    fs::write(
        &bin,
        r#"#!/bin/sh
if [ $# -eq 0 ]; then
    read hz < "$HOME/hz"
    printf 'DP-1\n  1920x1080 px, %s Hz (current)\n' "$hz"
else
    hz=${4#*@}
    echo "${hz%Hz}" > "$HOME/hz"
fi
"#,
    )
    .unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    let hz = dir.path().join("hz");
    fs::write(&hz, "60\n").unwrap();
    let mut cmd = Command::new(BIN);
    cmd.env("HOME", dir.path())
        .env("PATH", dir.path())
        .args([
            "--backend",
            "wlr",
            "buscar-maximo",
            "DP-1",
            "--hasta",
            "70",
            "--frames",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    child.stdin.take().unwrap().write_all(b"s\nn\n").unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    let texto = String::from_utf8(result.stdout).unwrap();
    assert!(
        texto.contains("Restaurado") && texto.contains("lsfg-vk") && texto.contains("gamescope")
    );
    let guardado = dir.path().join(".local/state/forja/pantalla/DP-1.json");
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&guardado).unwrap()).unwrap();
    assert_eq!(json["hz"], 65);
    let antes = fs::read_to_string(&hz).unwrap();
    assert!((antes.trim().parse::<f64>().unwrap() - 65.).abs() < 0.2);
    fs::remove_file(&guardado).unwrap();
    assert!(cmd.arg("--simular").output().unwrap().status.success());
    assert!(!guardado.exists());
    assert_eq!(antes, fs::read_to_string(&hz).unwrap());
}
