//! Catálogo, instalación y fuente remota verificada.

use forja_widgets as w;
use std::fs;

#[test]
fn catalogo_propio_tiene_diez_o_mas() {
    let cat = w::catalogo(None).unwrap();
    assert!(cat.len() >= 10);
    for id in [
        "reloj",
        "clima",
        "cpu-ram",
        "red",
        "bateria",
        "musica",
        "calendario",
        "notas",
        "sistema-forja",
        "gpu",
    ] {
        assert!(cat.contains_key(id), "falta {id}");
    }
    assert!(cat["clima"].red && !cat["reloj"].red);
}

#[test]
fn buscar_por_etiqueta() {
    let cat = w::catalogo(None).unwrap();
    let r: Vec<_> = w::buscar(&cat, "RENDIMIENTO")
        .iter()
        .map(|x| x.id.as_str())
        .collect();
    assert_eq!(r, ["cpu-ram", "gpu"]);
}

#[test]
fn instalar_y_quitar() {
    let d = tempfile::tempdir().unwrap();
    let eww = d.path();
    fs::write(eww.join("eww.yuck"), "(defwindow x)\n").unwrap();
    let cat = w::catalogo(None).unwrap();
    w::instalar(eww, &cat["reloj"], false).unwrap();
    w::instalar(eww, &cat["gpu"], false).unwrap();
    assert!(w::instalar(eww, &cat["clima"], false).is_err());
    w::instalar(eww, &cat["clima"], true).unwrap();
    assert_eq!(w::instalados(eww).unwrap(), ["clima", "gpu", "reloj"]);
    let raiz = fs::read_to_string(eww.join("eww.yuck")).unwrap();
    assert_eq!(raiz.matches("forja/index.yuck").count(), 1);
    assert!(raiz.contains("(defwindow x)"));
    assert!(fs::read_to_string(eww.join("forja/_index.scss"))
        .unwrap()
        .contains("@import \"reloj\""));
    w::quitar(eww, "gpu").unwrap();
    assert!(w::quitar(eww, "gpu").is_err());
    let idx = fs::read_to_string(eww.join("forja/index.yuck")).unwrap();
    assert!(idx.contains("reloj") && !idx.contains("gpu"));
    assert!(w::quitar(eww, "../eww").is_err());
}

const REMOTO: &str = r#"[[widget]]
id = "hola"
nombre = "Hola"
descripcion = "Saludo"
yuck = "(defwidget forja-hola [] (label :text \"hola\"))"
"#;

#[test]
fn remoto_verifica_hash() {
    let d = tempfile::tempdir().unwrap();
    let repo = d.path().join("repo");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("catalogo.toml"), REMOTO).unwrap();
    let cache = d.path().join("cache/catalogo.toml");
    assert!(w::verificar_y_guardar(&repo, &"0".repeat(64), &cache).is_err());
    assert!(!cache.exists());
    let hash = w::sha256(REMOTO.as_bytes());
    assert_eq!(w::verificar_y_guardar(&repo, &hash, &cache).unwrap(), 1);
    assert!(w::catalogo(Some(&cache)).unwrap().contains_key("hola"));
}

#[test]
fn remoto_por_git() {
    if std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_err()
    {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let repo = d.path().join("origen");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("catalogo.toml"), REMOTO).unwrap();
    let git = |a: &[&str]| {
        assert!(std::process::Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "init.defaultBranch=main"
            ])
            .args(a)
            .current_dir(&repo)
            .status()
            .unwrap()
            .success());
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&["commit", "-qm", "c"]);
    let f = w::Fuente {
        git: format!("file://{}", repo.display()),
        sha256: w::sha256(REMOTO.as_bytes()),
        rama: "main".into(),
    };
    let cache = d.path().join("c.toml");
    assert_eq!(w::actualizar(&f, &cache).unwrap(), 1);
    let malo = w::Fuente {
        git: "http://x".into(),
        ..f
    };
    assert!(w::actualizar(&malo, &cache).is_err());
}

#[test]
fn cache_enlazada_se_rechaza() {
    let d = tempfile::tempdir().unwrap();
    let repo = d.path().join("repo");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("catalogo.toml"), REMOTO).unwrap();
    let victima = d.path().join("victima");
    fs::write(&victima, "intacto").unwrap();
    let cache = d.path().join("catalogo.toml");
    std::os::unix::fs::symlink(&victima, &cache).unwrap();
    let hash = w::sha256(REMOTO.as_bytes());
    let e = w::verificar_y_guardar(&repo, &hash, &cache).unwrap_err();
    assert!(e.to_string().contains("enlace simbólico"), "{e}");
    assert_eq!(fs::read_to_string(&victima).unwrap(), "intacto");
}
