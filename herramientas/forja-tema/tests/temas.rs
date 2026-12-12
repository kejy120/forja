//! Pruebas de integración de la interfaz pública.

use std::{fs, process::Command};
use tempfile::tempdir;
#[test]
fn paletas_y_formatos() {
    let d = tempdir().unwrap();
    let raiz = d.path();
    assert_eq!(forja_tema::listar().unwrap().len(), 5);
    for nombre in forja_tema::listar().unwrap() {
        forja_tema::aplicar(raiz, &nombre).unwrap();
        assert_eq!(forja_tema::actual(raiz).unwrap().unwrap(), nombre);
    }
    assert!(Command::new(env!("CARGO_BIN_EXE_forja-tema"))
        .args(["aplicar", "tokyo-night", "--raiz"])
        .arg(raiz)
        .status()
        .unwrap()
        .success());
    for (ruta, color) in [
        ("hypr/hyprland.conf", "rgb(1a1b26)"),
        ("sway/config", "#1a1b26"),
        ("niri/config.kdl", "#1a1b26"),
        ("kitty/kitty.conf", "#1a1b26"),
        ("alacritty/alacritty.toml", "#1a1b26"),
        ("foot/foot.ini", "background=1a1b26"),
        ("waybar/style.css", "#1a1b26"),
        ("gtk-3.0/gtk.css", "#1a1b26"),
        ("gtk-4.0/gtk.css", "#1a1b26"),
        ("kdeglobals", "26,27,38"),
        ("wezterm/wezterm.lua", "#1a1b26"),
        ("wofi/style.css", "#1a1b26"),
    ] {
        let texto = fs::read_to_string(raiz.join(".config").join(ruta)).unwrap();
        assert!(texto.contains(color), "{ruta}");
        assert!(!texto.contains("{{"));
    }
    assert!(
        fs::read_to_string(raiz.join(".local/share/color-schemes/Forja.colors"))
            .unwrap()
            .contains("26,27,38")
    );
    let salida = Command::new(env!("CARGO_BIN_EXE_forja-tema"))
        .arg("actual")
        .env("FORJA_HOME", raiz)
        .output()
        .unwrap();
    assert_eq!(salida.stdout, b"tokyo-night\n");
}
#[test]
fn rechaza_escape() {
    let d = tempdir().unwrap();
    let fuera = tempdir().unwrap();
    assert!(forja_tema::aplicar(d.path(), "../forja").is_err());
    std::os::unix::fs::symlink(fuera.path(), d.path().join(".config")).unwrap();
    assert!(forja_tema::aplicar(d.path(), "nord").is_err());
    assert_eq!(fs::read_dir(fuera.path()).unwrap().count(), 0);
}
