use crate::{cvt, edid, modos, sistema, Backend};
use anyhow::Result;
use std::fs;

pub fn edid_base() -> Vec<u8> {
    let mut e = vec![0u8; 128];
    e[..8].copy_from_slice(&[0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0]);
    e[8..10].copy_from_slice(&0x10acu16.to_be_bytes());
    e[54..72].copy_from_slice(&[
        0x02, 0x3a, 0x80, 0x18, 0x71, 0x38, 0x2d, 0x40, 0x58, 0x2c, 0x45, 0x00, 0x09, 0x25, 0x21,
        0x00, 0x00, 0x1e,
    ]);
    e[72..90].copy_from_slice(&[
        0, 0, 0, 0xfd, 0, 0x38, 0x4b, 0x1e, 0x53, 0x0f, 0, 0x0a, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20,
    ]);
    let mut nombre = [0x20u8; 18];
    nombre[..5].copy_from_slice(&[0, 0, 0, 0xfc, 0]);
    nombre[5..10].copy_from_slice(b"TEST\n");
    e[90..108].copy_from_slice(&nombre);
    e[108..111].copy_from_slice(&[0, 0, 0]);
    e[111] = 0x10;
    let suma = e[..127].iter().fold(0u8, |a, b| a.wrapping_add(*b));
    e[127] = 0u8.wrapping_sub(suma);
    e
}

#[test]
fn cvt_rb_coincide_con_cvt_r() {
    // cvt -r 1920 1080 60: 138.50 1920 1968 2000 2080 1080 1083 1088 1111
    let m = cvt::cvt_rb(1920, 1080, 60.0);
    assert_eq!(m.reloj_khz, 138_500);
    assert_eq!(m.h, [1920, 1968, 2000, 2080]);
    assert_eq!(m.v, [1080, 1083, 1088, 1111]);
    // cvt -r 2560 1440 144: 586.50 2560 2608 2640 2720 1440 1443 1448 1525 (aprox. 141.4 Hz por el paso de 0.25 MHz)
    let q = cvt::cvt_rb(2560, 1440, 144.0);
    assert_eq!(q.h, [2560, 2608, 2640, 2720]);
    assert!(q.to_string().starts_with("\"2560x1440_"));
    assert_eq!(
        cvt::cvt_rb(1280, 1024, 75.0).v[2] - cvt::cvt_rb(1280, 1024, 75.0).v[1],
        7
    );
}

#[test]
fn edid_lee_y_edita_con_suma_valida() {
    let e = edid_base();
    let i = edid::leer(&e).unwrap();
    assert_eq!(i.fabricante, "DEL");
    assert_eq!(i.nombre, "TEST");
    assert_eq!(i.modos, [(1920, 1080, 60.0)]);
    assert_eq!(i.rango_hz, Some((56, 75)));
    let m = cvt::cvt_rb(1920, 1080, 75.0);
    let n = edid::con_modo(&e, &m).unwrap();
    assert_eq!(n[..128].iter().fold(0u8, |a, b| a.wrapping_add(*b)), 0);
    let j = edid::leer(&n).unwrap();
    assert_eq!((j.modos[0].0, j.modos[0].1), (1920, 1080));
    assert!((j.modos[0].2 - m.hz).abs() < 0.1, "{j:?}");
    assert_eq!(j.rango_hz, Some((56, 75)));
    assert!(u32::from(j.reloj_max_mhz.unwrap()) * 1000 >= m.reloj_khz);
    assert!(edid::leer(&[0; 10]).is_err());
}

struct Falso {
    listado: String,
    hechas: Vec<String>,
    falla: bool,
}

impl modos::Ejecutor for Falso {
    fn correr(&mut self, o: &[String]) -> Result<String> {
        self.hechas.push(o.join(" "));
        if self.falla && o.iter().any(|x| x == "--custom-mode") {
            anyhow::bail!("modo rechazado");
        }
        Ok(String::new())
    }
    fn leer(&mut self, _: &[String]) -> Result<String> {
        Ok(self.listado.clone())
    }
}

const WLR: &str = "DP-1 \"Dell Inc. TEST\"\n  Enabled: yes\n  Modes:\n    1920x1080 px, 60.000000 Hz (preferred, current)\n    1280x720 px, 60.000000 Hz\nHDMI-A-1 \"Otro\"\n  Modes:\n    1024x768 px, 75.000000 Hz (current)\n";

#[test]
fn probar_vuelve_solo_si_no_se_confirma() {
    let m = cvt::cvt_rb(1920, 1080, 75.0);
    let mut ej = Falso {
        listado: WLR.into(),
        hechas: vec![],
        falla: false,
    };
    modos::probar(
        Backend::Wlr,
        "DP-1",
        &m,
        &mut ej,
        || false,
        &mut Vec::new(),
        15,
    )
    .unwrap();
    assert_eq!(ej.hechas.len(), 2);
    assert!(ej.hechas[0].contains("--custom-mode 1920x1080@"));
    assert_eq!(
        ej.hechas[1],
        "wlr-randr --output DP-1 --mode 1920x1080@60.000000Hz"
    );
    let mut ej = Falso {
        listado: WLR.into(),
        hechas: vec![],
        falla: false,
    };
    modos::probar(
        Backend::Wlr,
        "DP-1",
        &m,
        &mut ej,
        || true,
        &mut Vec::new(),
        15,
    )
    .unwrap();
    assert_eq!(ej.hechas.len(), 1);
    let mut ej = Falso {
        listado: WLR.into(),
        hechas: vec![],
        falla: true,
    };
    assert!(modos::probar(
        Backend::Wlr,
        "DP-1",
        &m,
        &mut ej,
        || true,
        &mut Vec::new(),
        15
    )
    .is_err());
    assert!(ej.hechas.last().unwrap().contains("--mode 1920x1080@60"));
}

#[test]
fn modo_actual_de_xrandr_y_kde() {
    let x = "Screen 0: minimum 8 x 8\nHDMI-1 connected primary 1920x1080+0+0\n   1920x1080     60.00*+  50.00\n   1280x720      60.00\n\nDP-1 disconnected\n";
    assert_eq!(
        modos::modo_actual(Backend::Xrandr, "HDMI-1", x),
        Some((1920, 1080, "60.00".into()))
    );
    let k =
        "\x1b[01;32mOutput: \x1b[0;0m1 DP-1 enabled\n\tModes: 1:1920x1080@60*! 2:1920x1080@75 \n";
    assert_eq!(
        modos::modo_actual(Backend::Kde, "DP-1", k),
        Some((1920, 1080, "60".into()))
    );
    assert_eq!(
        modos::modo_actual(Backend::Wlr, "HDMI-A-1", WLR),
        Some((1024, 768, "75.000000".into()))
    );
    let m = cvt::cvt_rb(1920, 1080, 75.0);
    let o = modos::ordenes_aplicar(Backend::Xrandr, "HDMI-1", &m);
    assert_eq!(o.len(), 3);
    assert_eq!(o[0][2], m.nombre());
}

#[test]
fn edid_se_instala_y_se_quita_de_forma_idempotente() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    let sys = r.join("sys/class/drm/card1-DP-1");
    fs::create_dir_all(&sys).unwrap();
    fs::write(sys.join("edid"), edid_base()).unwrap();
    fs::create_dir_all(r.join("boot/loader/entries")).unwrap();
    fs::write(
        r.join("boot/loader/entries/forja.conf"),
        "title Forja\nlinux /vmlinuz-linux\noptions root=UUID=x rw\n",
    )
    .unwrap();
    fs::create_dir_all(r.join("etc/default")).unwrap();
    fs::write(
        r.join("etc/default/grub"),
        "GRUB_TIMEOUT=5\nGRUB_CMDLINE_LINUX_DEFAULT=\"quiet\"\n",
    )
    .unwrap();
    let m = cvt::cvt_rb(1920, 1080, 75.0);
    let mut s = Vec::new();
    sistema::instalar_edid(r, "DP-1", None, &m, true, &mut s).unwrap();
    assert!(!r.join("usr/lib/firmware/edid").exists());
    for _ in 0..2 {
        sistema::instalar_edid(r, "DP-1", None, &m, false, &mut Vec::new()).unwrap();
    }
    let bin = fs::read(r.join("usr/lib/firmware/edid/forja-DP-1.bin")).unwrap();
    assert_eq!(edid::leer(&bin).unwrap().modos[0].0, 1920);
    let entrada = fs::read_to_string(r.join("boot/loader/entries/forja.conf")).unwrap();
    assert_eq!(
        entrada
            .matches("drm.edid_firmware=DP-1:edid/forja-DP-1.bin")
            .count(),
        1,
        "{entrada}"
    );
    assert!(fs::read_to_string(r.join("etc/default/grub"))
        .unwrap()
        .contains(
            "GRUB_CMDLINE_LINUX_DEFAULT=\"quiet video=DP-1:1920x1080@75 drm.edid_firmware=DP-1:edid/forja-DP-1.bin\""
        ));
    assert!(
        fs::read_to_string(r.join("etc/mkinitcpio.conf.d/forja-edid-DP-1.conf"))
            .unwrap()
            .contains("FILES+=(/usr/lib/firmware/edid/forja-DP-1.bin)")
    );
    sistema::quitar_edid(r, "DP-1", false, &mut Vec::new()).unwrap();
    assert!(!r.join("usr/lib/firmware/edid/forja-DP-1.bin").exists());
    assert_eq!(
        fs::read_to_string(r.join("boot/loader/entries/forja.conf")).unwrap(),
        "title Forja\nlinux /vmlinuz-linux\noptions root=UUID=x rw\n"
    );
    assert!(!sistema::conector_valido("DP-1;rm"));
}

#[test]
fn backend_vrr_y_frames() {
    let env = |w: bool, d: &'static str| {
        move |k: &str| match k {
            "WAYLAND_DISPLAY" if w => Some("wayland-1".to_owned()),
            "DISPLAY" => Some(":0".to_owned()),
            "XDG_CURRENT_DESKTOP" => Some(d.to_owned()),
            _ => None,
        }
    };
    assert_eq!(
        sistema::detectar_backend(env(true, "KDE")),
        Some(Backend::Kde)
    );
    assert_eq!(
        sistema::detectar_backend(env(true, "sway")),
        Some(Backend::Wlr)
    );
    assert_eq!(
        sistema::detectar_backend(env(false, "")),
        Some(Backend::Xrandr)
    );
    let t = tempfile::tempdir().unwrap();
    let mut ej = Falso {
        listado: String::new(),
        hechas: vec![],
        falla: false,
    };
    sistema::vrr(
        t.path(),
        t.path(),
        Some(Backend::Xrandr),
        &mut ej,
        false,
        &mut Vec::new(),
    )
    .unwrap();
    assert!(
        fs::read_to_string(t.path().join("etc/X11/xorg.conf.d/20-forja-vrr.conf"))
            .unwrap()
            .contains("VariableRefresh")
    );
    let mut s = Vec::new();
    fs::create_dir_all(t.path().join(".config/MangoHud")).unwrap();
    fs::write(
        t.path().join(".config/MangoHud/MangoHud.conf"),
        "fps\nfps_limit=60\n",
    )
    .unwrap();
    sistema::frames(144, 2560, 1440, true, t.path(), &mut s).unwrap();
    assert_eq!(
        fs::read_to_string(t.path().join(".config/MangoHud/MangoHud.conf")).unwrap(),
        "fps\nfps_limit=144\n"
    );
    let s = String::from_utf8(s).unwrap();
    assert!(s.contains("-r 144 -F fsr --adaptive-sync") && s.contains("lsfg-vk"));
}

#[test]
fn edid_respalda_el_cargador_y_no_sigue_enlaces() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    let sys = r.join("sys/class/drm/card1-DP-1");
    fs::create_dir_all(&sys).unwrap();
    fs::write(sys.join("edid"), edid_base()).unwrap();
    fs::create_dir_all(r.join("etc/kernel")).unwrap();
    fs::write(r.join("etc/kernel/cmdline"), "root=UUID=x rw\n").unwrap();
    let m = cvt::cvt_rb(1920, 1080, 75.0);
    sistema::instalar_edid(r, "DP-1", None, &m, false, &mut Vec::new()).unwrap();
    assert_eq!(
        fs::read_to_string(r.join("etc/kernel/cmdline.forja-respaldo")).unwrap(),
        "root=UUID=x rw\n"
    );
    sistema::quitar_edid(r, "DP-1", false, &mut Vec::new()).unwrap();
    assert_eq!(
        fs::read_to_string(r.join("etc/kernel/cmdline")).unwrap(),
        "root=UUID=x rw\n"
    );

    let victima = r.join("victima");
    fs::write(&victima, "intacto").unwrap();
    fs::create_dir_all(r.join("usr/lib/firmware/edid")).unwrap();
    std::os::unix::fs::symlink(&victima, r.join("usr/lib/firmware/edid/forja-DP-1.bin")).unwrap();
    let e = sistema::instalar_edid(r, "DP-1", None, &m, false, &mut Vec::new()).unwrap_err();
    assert!(e.to_string().contains("enlace simbólico"), "{e}");
    assert_eq!(fs::read_to_string(&victima).unwrap(), "intacto");
}

#[test]
fn sesiones_y_modos() {
    for (nombre, b, texto) in [
        (
            "Hyprland",
            Backend::Hyprland,
            r#"[{"name":"DP-1","width":1920,"height":1080,"refreshRate":60}]"#,
        ),
        (
            "niri",
            Backend::Niri,
            r#"{"DP-1":{"current_mode":0,"modes":[{"width":1920,"height":1080,"refresh_rate":60000}]}}"#,
        ),
        ("GNOME", Backend::Gnome, r#"{"DP-1":["id",1920,1080,60]}"#),
        (
            "COSMIC",
            Backend::Cosmic,
            "DP-1 (enabled)\n    1920x1080 @ 60 Hz (current)",
        ),
    ] {
        let detectado = sistema::detectar_backend(|k| match k {
            "WAYLAND_DISPLAY" => Some("wayland-1".into()),
            "XDG_CURRENT_DESKTOP" => Some(nombre.into()),
            _ => None,
        });
        assert_eq!(detectado, Some(b));
        assert_eq!(
            modos::modo_actual(b, "DP-1", texto),
            Some((1920, 1080, "60".into()))
        );
        let mut ej = Falso {
            listado: texto.into(),
            hechas: vec![],
            falla: false,
        };
        assert!(!modos::probar(
            b,
            "DP-1",
            &cvt::cvt_rb(1920, 1080, 75.),
            &mut ej,
            || false,
            &mut Vec::new(),
            15
        )
        .unwrap());
        assert_eq!(ej.hechas.len(), 2);
        assert!(ej.hechas[1].contains("60"));
    }
}

#[test]
fn dos_conectores_no_se_pisan() {
    let tmp = tempfile::tempdir().unwrap();
    let raiz = tmp.path();
    let base = raiz.join("base");
    fs::write(&base, edid_base()).unwrap();
    fs::create_dir_all(raiz.join("etc/kernel")).unwrap();
    let ruta = raiz.join("etc/kernel/cmdline");
    fs::write(&ruta, "quiet drm.edid_firmware=DP-3:edid/otro.bin\n").unwrap();
    for con in ["DP-1", "eDP-1"] {
        sistema::instalar_edid(
            raiz,
            con,
            Some(&base),
            &cvt::cvt_rb(1920, 1080, 75.),
            false,
            &mut Vec::new(),
        )
        .unwrap();
    }
    sistema::quitar_edid(raiz, "DP-1", false, &mut Vec::new()).unwrap();
    let linea = fs::read_to_string(ruta).unwrap();
    assert!(linea.contains("video=eDP-1:1920x1080@75"));
    assert!(linea.contains("DP-3:edid/otro.bin,eDP-1:edid/forja-eDP-1.bin"));
    assert!(!linea.contains("video=DP-1:"));
}
