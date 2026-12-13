use std::{fs, path::Path, process::Command};
fn ejecutar(dir: &Path, args: &[&str], ok: bool) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_forja-gestos"))
        .env_clear()
        .env("XDG_CONFIG_HOME", dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        out.status.success(),
        ok,
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
#[test]
fn motores_reversibles() {
    for (motor, archivo, antes, esperado) in [
        (
            "hyprland",
            "hypr/hyprland.conf",
            "$mod = SUPER",
            "gesture = 3, left, dispatcher, exec, hyprctl dispatch workspace +1",
        ),
        (
            "sway",
            "sway/config",
            "set $mod Mod4\n",
            "bindgesture pinch:3:inward",
        ),
        (
            "niri",
            "niri/config.kdl",
            "input { keyboard { } }\n",
            "include \"forja-gestos.kdl\"",
        ),
        (
            "kde",
            "kcminputrc",
            "[Mouse]\nLeftHanded=true\n",
            "[Libinput][Defaults][Touchpad]",
        ),
        (
            "cosmic",
            "cosmic/com.system76.CosmicComp/v1/input_touchpad",
            "(state: Enabled)",
            "natural_scroll: Some(true)",
        ),
        (
            "gnome",
            "autostart/forja-gestos.desktop",
            "[Desktop Entry]\nHidden=true",
            "Exec=forja-gestos sesion",
        ),
        (
            "xfce",
            "touchegg/touchegg.conf",
            "<touchégg/>",
            "xdotool key alt+Left",
        ),
        (
            "wayland",
            "libinput-gestures.conf",
            "# usuario",
            "gesture swipe up 4 wpctl",
        ),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        let r = base.join(archivo);
        fs::create_dir_all(r.parent().unwrap()).unwrap();
        fs::write(&r, antes).unwrap();
        let args = ["activar", "--motor", motor, "--perfil", "macos"];
        ejecutar(base, &args, true);
        ejecutar(base, &args, true);
        let texto = fs::read_to_string(&r).unwrap();
        assert_eq!(texto.matches(esperado).count(), 1, "{texto}");
        if motor == "niri" {
            assert!(fs::read_to_string(base.join("niri/forja-gestos.kdl"))
                .unwrap()
                .contains("natural-scroll"));
        }
        ejecutar(base, &["configurar", "velocidad", "-0.3"], true);
        ejecutar(base, &["gesto", "4", "arriba", "brillo-subir"], true);
        assert!(ejecutar(base, &["listar"], true).contains("brillo-subir"));
        ejecutar(base, &["desactivar"], true);
        assert_eq!(fs::read_to_string(r).unwrap(), antes);
        assert!(!base.join("forja/gestos/respaldo.toml").exists());
    }
}
#[test]
fn rechaza_sin_escribir() {
    let tmp = tempfile::tempdir().unwrap();
    for args in [
        &["configurar", "velocidad", "NaN"][..],
        &["gesto", "5", "arriba", "volver"],
        &["gesto", "4", "abajo", "exec foo"],
        &["configurar", "aceleracion", "flat\nfoo"],
        &["gesto", "3", "abajo\nexec", "anterior"],
    ] {
        ejecutar(tmp.path(), args, false);
    }
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
}
#[test]
fn perfiles_y_conflicto() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let r = d.join("sway/config");
    ejecutar(
        d,
        &["activar", "--motor", "sway", "--perfil", "windows"],
        true,
    );
    assert!(fs::read_to_string(&r)
        .unwrap()
        .contains("swipe:4:left exec swaymsg workspace next"));
    ejecutar(
        d,
        &["activar", "--motor", "sway", "--perfil", "minimo"],
        true,
    );
    assert!(!fs::read_to_string(&r).unwrap().contains("bindgesture"));
    fs::write(&r, "edición manual").unwrap();
    ejecutar(d, &["desactivar"], false);
    assert_eq!(fs::read_to_string(&r).unwrap(), "edición manual");
}

#[test]
fn no_escribe_fuera_del_perfil() {
    let tmp = tempfile::tempdir().unwrap();
    let otro = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(otro.path(), tmp.path().join("sway")).unwrap();
    ejecutar(tmp.path(), &["activar", "--motor", "sway"], false);
    assert!(!otro.path().join("config").exists());
    assert!(!tmp.path().join("forja").exists());
}

#[test]
fn cambio_motor_y_autoinicio() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    ejecutar(d, &["activar"], true);
    let inicio = d.join("autostart/forja-gestos.desktop");
    assert!(fs::read_to_string(&inicio)
        .unwrap()
        .contains("Exec=forja-gestos activar"));
    ejecutar(d, &["activar", "--motor", "sway"], true);
    assert!(!inicio.exists());
    ejecutar(d, &["activar", "--motor", "plasma"], true);
    assert!(!d.join("sway/config").exists());
    assert!(d.join("kcminputrc").exists());
    ejecutar(d, &["desactivar"], true);
    assert!(!d.join("kcminputrc").exists());
}
