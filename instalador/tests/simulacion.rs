//! Flujo real del binario sin terminal, red ni dispositivos de disco.
use std::{fs, process::Command};

use forja_install::{mismo_pc, Config};

fn instalador() -> Command {
    Command::new(env!("CARGO_BIN_EXE_forja-install"))
}

#[test]
fn conserva_el_sistema_anterior_en_la_simulacion_de_extremo_a_extremo() {
    let dir = tempfile::tempdir().unwrap();
    let mut c: Config = toml::from_str(include_str!("../forja.ejemplo.toml")).unwrap();
    c.perfiles.clear();
    let detectados = mismo_pc::parsear(
        r#"[{"dispositivo":"/dev/vda2","uuid":"fe12","tipo":"linux","nombre":"Forja de prueba"}]"#,
    )
    .unwrap();
    mismo_pc::aplicar(&mut c, &detectados[0], "al_lado").unwrap();
    let respuestas = toml::to_string(&c).unwrap();
    fs::write(dir.path().join("entrada.toml"), &respuestas).unwrap();
    let salida = instalador()
        .current_dir(dir.path())
        .args(["--respuestas", "entrada.toml", "--simular"])
        .output()
        .unwrap();
    assert!(
        salida.status.success(),
        "{}",
        String::from_utf8_lossy(&salida.stderr)
    );
    let plan = String::from_utf8(salida.stdout).unwrap();
    assert!(plan.starts_with("# Simulación"));
    assert!(!plan.contains("--zap-all"));
    assert!(plan.contains("systemctl enable forja-migrar-inicial.service"));
    assert!(plan.contains("[[ $(blkid -s UUID -o value /dev/vda2) == 'fe12' ]]"));
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    assert_eq!(
        fs::read_to_string(dir.path().join("entrada.toml")).unwrap(),
        respuestas
    );
}

#[test]
fn documenta_los_modos_y_no_acepta_confirmacion_omitida() {
    let salida = instalador().arg("--help").output().unwrap();
    assert!(salida.status.success());
    assert!(String::from_utf8(salida.stdout)
        .unwrap()
        .contains("--simular | --ejecutar"));

    let salida = instalador().args(["--ejecutar", "--si"]).output().unwrap();
    assert!(!salida.status.success());
    assert_eq!(salida.stdout, [] as [u8; 0]);
    assert!(String::from_utf8(salida.stderr)
        .unwrap()
        .contains("--respuestas"));

    let salida = instalador()
        .args([
            "--ejecutar",
            "--respuestas",
            concat!(env!("CARGO_MANIFEST_DIR"), "/forja.ejemplo.toml"),
        ])
        .output()
        .unwrap();
    assert!(!salida.status.success());
    assert!(String::from_utf8(salida.stderr)
        .unwrap()
        .contains("Confirmación interactiva obligatoria"));
}
