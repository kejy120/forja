use anyhow::Result;
use std::{fs, path::Path, process::Command};

fn archivo(base: &Path, ruta: &str) -> Result<()> {
    let p = base.join(ruta);
    fs::create_dir_all(p.parent().unwrap())?;
    fs::write(p, "abc")?;
    Ok(())
}
#[test]
fn windows_espanol_json_y_reglas() -> Result<()> {
    let t = tempfile::tempdir()?;
    let raiz = t.path();
    fs::create_dir_all(raiz.join("Windows/System32"))?;
    let u = raiz.join("Usuarios/Carla");
    for ruta in [
        "Documentos/carta",
        "Escritorio/a",
        "Imágenes/foto",
        "AppData/Roaming/app/perfil",
        "Juegos guardados/save",
        "AppData/Roaming/Mozilla/Firefox/Profiles/p/datos",
        "AppData/Roaming/app/Cache/guardar",
        "Documentos/a.log",
        "Escritorio/p/target/a",
    ] {
        archivo(&u, ruta)?;
    }
    archivo(raiz, "hiberfil.sys")?;
    let plan = forja_migrar::analizar(raiz.to_str().unwrap())?;
    assert_eq!((plan.incluidos, plan.excluidos), (21, 9));
    let reglas = raiz.join("reglas");
    fs::write(&reglas, "# prueba\n+ guardar\n- carta\n")?;
    let cmd = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_forja-migrar"));
        c.args(["analizar", "--origen"])
            .arg(raiz)
            .args(["--sin-regenerables", "--json", "--reglas"])
            .arg(&reglas);
        c
    };
    let salida = cmd().output()?;
    assert!(salida.status.success(), "{:?}", salida.stderr);
    let json: serde_json::Value = serde_json::from_slice(&salida.stdout)?;
    assert_eq!(json["incluidos"], 18);
    assert_eq!(json["excluidos"], 12);
    assert_eq!(json["categorias"]["Navegadores"]["incluidos"], 3);
    fs::write(&reglas, "- [")?;
    assert!(!cmd().output()?.status.success());
    Ok(())
}
