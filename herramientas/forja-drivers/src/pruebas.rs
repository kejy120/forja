use crate::{aplicar, detectar, plan};
use std::fs;
use std::path::Path;

fn hw(lspci: &str) -> detectar::Hardware {
    detectar::hardware(Path::new("/nonexistent"), Some(lspci))
}

#[test]
fn nvidia_turing_usa_modulos_abiertos_y_modeset() {
    let p = plan::calcular(&hw(
        "01:00.0 0300: 10de:2484 (rev a1)\n00:1f.3 0403: 8086:a348\n",
    ));
    for x in [
        "nvidia-open-dkms",
        "nvidia-utils",
        "lib32-nvidia-utils",
        "libva-nvidia-driver",
    ] {
        assert!(p.paquetes.iter().any(|y| y == x), "{x}");
    }
    assert!(p.multilib);
    assert!(p.archivos[0].1.contains("nvidia_drm modeset=1"));
    assert_eq!(p.aur, Vec::<String>::new());
}

#[test]
fn nvidia_pascal_avisa_y_no_instala_el_controlador_moderno() {
    let p = plan::calcular(&hw("01:00.0 0300: 10de:1b80\n"));
    assert!(!p.paquetes.iter().any(|y| y.starts_with("nvidia")));
    assert_eq!(p.aur, ["nvidia-580xx-dkms"]);
}

#[test]
fn amd_e_intel_hibrido() {
    let p = plan::calcular(&hw("00:02.0 0300: 8086:3e9b\n03:00.0 0380: 1002:73df\n"));
    for x in [
        "mesa",
        "lib32-mesa",
        "vulkan-radeon",
        "lib32-vulkan-radeon",
        "vulkan-intel",
        "intel-media-driver",
        "power-profiles-daemon",
    ] {
        assert!(p.paquetes.iter().any(|y| y == x), "{x}");
    }
    let haswell = plan::calcular(&hw("00:02.0 0300: 8086:0416\n"));
    assert!(haswell.paquetes.iter().any(|y| y == "libva-intel-driver"));
}

#[test]
fn lee_sys_proc_y_kernels_desde_fixtures() {
    let tmp = tempfile::tempdir().unwrap();
    let r = tmp.path();
    let d = r.join("sys/bus/pci/devices/0000:01:00.0");
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("class"), "0x030000\n").unwrap();
    fs::write(d.join("vendor"), "0x10de\n").unwrap();
    fs::write(d.join("device"), "0x2684\n").unwrap();
    fs::create_dir_all(r.join("proc")).unwrap();
    fs::write(
        r.join("proc/cpuinfo"),
        "processor\t: 0\nvendor_id\t: AuthenticAMD\n",
    )
    .unwrap();
    fs::create_dir_all(r.join("sys/class/power_supply/BAT0")).unwrap();
    for k in ["6.18.1-arch1-1", "6.12.9-lts"] {
        fs::create_dir_all(r.join("usr/lib/modules").join(k)).unwrap();
    }
    fs::write(r.join("usr/lib/modules/6.18.1-arch1-1/pkgbase"), "linux\n").unwrap();
    fs::write(r.join("usr/lib/modules/6.12.9-lts/pkgbase"), "linux-lts\n").unwrap();
    let h = detectar::hardware(r, None);
    assert_eq!(h.gpus.len(), 1);
    assert!(h.portatil);
    let p = plan::calcular(&h);
    for x in ["amd-ucode", "linux-headers", "linux-lts-headers"] {
        assert!(p.paquetes.iter().any(|y| y == x), "{x}");
    }
}

#[test]
fn multilib_se_activa_una_sola_vez() {
    let base = "[core]\nInclude = /etc/pacman.d/mirrorlist\n\n#[multilib]\n#Include = /etc/pacman.d/mirrorlist\n";
    let una = plan::activar_multilib(base).unwrap();
    assert!(una.contains("\n[multilib]\nInclude = /etc/pacman.d/mirrorlist\n"));
    assert!(plan::activar_multilib(&una).is_none());
    assert!(plan::activar_multilib("[core]\n")
        .unwrap()
        .ends_with("[multilib]\nInclude = /etc/pacman.d/mirrorlist\n"));
}

#[test]
fn simular_no_toca_nada_y_aplicar_archivos_es_idempotente() {
    let t = tempfile::tempdir().unwrap();
    fs::create_dir_all(t.path().join("etc")).unwrap();
    fs::write(
        t.path().join("etc/pacman.conf"),
        "#[multilib]\n#Include = x\n",
    )
    .unwrap();
    let mut p = plan::calcular(&hw("01:00.0 0300: 10de:2484\n"));
    let mut s = Vec::new();
    aplicar(t.path(), &p, true, &mut s).unwrap();
    let s = String::from_utf8(s).unwrap();
    assert!(
        s.contains(&format!(
            "$ arch-chroot {} pacman -S --needed --noconfirm",
            t.path().display()
        )),
        "{s}"
    );
    assert!(!t.path().join("etc/modprobe.d").exists());
    // Sin órdenes externas para probar solo los archivos.
    p.paquetes.clear();
    p.servicios.clear();
    for _ in 0..2 {
        aplicar(t.path(), &p, false, &mut Vec::new()).unwrap();
    }
    assert_eq!(
        fs::read_to_string(t.path().join("etc/pacman.conf")).unwrap(),
        "[multilib]\nInclude = x\n"
    );
    let mut s = Vec::new();
    aplicar(t.path(), &p, false, &mut s).unwrap();
    assert!(String::from_utf8(s)
        .unwrap()
        .contains("Sin cambios: /etc/modprobe.d/forja-nvidia.conf"));
}

#[test]
fn rechaza_destino_enlazado_y_respalda_pacman_conf() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    fs::create_dir_all(r.join("etc/modprobe.d")).unwrap();
    let victima = r.join("victima");
    fs::write(&victima, "intacto").unwrap();
    std::os::unix::fs::symlink(&victima, r.join("etc/modprobe.d/forja.conf")).unwrap();
    let p = plan::Plan {
        archivos: vec![("/etc/modprobe.d/forja.conf".into(), "x\n".into())],
        ..plan::Plan::default()
    };
    let e = aplicar(r, &p, false, &mut Vec::new()).unwrap_err();
    assert!(e.to_string().contains("enlace simbólico"), "{e}");
    assert_eq!(fs::read_to_string(&victima).unwrap(), "intacto");

    let original = "[options]\n#[multilib]\n#Include = /etc/pacman.d/mirrorlist\n";
    fs::write(r.join("etc/pacman.conf"), original).unwrap();
    let p = plan::Plan {
        multilib: true,
        ..plan::Plan::default()
    };
    aplicar(r, &p, false, &mut Vec::new()).unwrap();
    assert_eq!(
        fs::read_to_string(r.join("etc/pacman.conf.forja-respaldo")).unwrap(),
        original
    );
    assert_ne!(
        fs::read_to_string(r.join("etc/pacman.conf")).unwrap(),
        original
    );
    let restos: Vec<_> = fs::read_dir(r.join("etc"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".tmp"))
        .collect();
    assert!(restos.is_empty(), "temporales sin limpiar");
}

#[test]
fn arm_no_hereda_paquetes_x86() {
    let mut h = hw("01:00.0 0300: 10de:2484\n");
    h.cpu = detectar::Fabricante::Intel;
    for (dt, mesa) in [
        (b"qcom,sm8250".as_slice(), "mesa"),
        (b"board\0apple,t8103", "mesa-asahi"),
    ] {
        let p = plan::para_arquitectura(&h, "aarch64", dt);
        assert_eq!(p.paquetes, [mesa, "vulkan-icd-loader"]);
        assert!(!p.multilib && p.archivos.is_empty());
    }
    assert!(plan::para_arquitectura(&h, "x86_64", b"").multilib);
}
