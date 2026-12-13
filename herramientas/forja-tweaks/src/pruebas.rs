use crate::{catalogo::CATALOGO, motor::cambiar, Cli, Orden};
use anyhow::Result;
use clap::Parser;
use std::{
    collections::HashSet,
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    path::Path,
};

fn ejecutar(raiz: &Path, ids: &[&str], revertir: bool, simular: bool) -> Result<String> {
    let mut salida = Vec::new();
    cambiar(
        raiz,
        &ids.iter().map(|id| (*id).into()).collect::<Vec<_>>(),
        revertir,
        simular,
        &mut salida,
    )?;
    Ok(String::from_utf8(salida)?)
}

fn escribir(raiz: &Path, ruta: &str, datos: &str) -> Result<()> {
    let ruta = raiz.join(ruta);
    fs::create_dir_all(ruta.parent().unwrap())?;
    fs::write(ruta, datos)?;
    Ok(())
}

#[test]
fn todos_los_presets_tienen_rutas_exclusivas_y_se_pueden_revertir() -> Result<()> {
    let mut ids = HashSet::new();
    let mut rutas = HashSet::new();
    for ajuste in CATALOGO {
        assert!(ids.insert(ajuste.id), "ID repetido: {}", ajuste.id);
        for (ruta, _) in ajuste.cambios {
            assert!(rutas.insert(ruta), "Ruta repetida: {ruta}");
        }
        let temporal = tempfile::tempdir()?;
        let raiz = temporal.path();
        escribir(raiz, "etc/kernel/cmdline", "root=UUID=123 rw\n")?;
        ejecutar(raiz, &[ajuste.id], false, false)?;
        for (ruta, edicion) in ajuste.cambios {
            if edicion.arranque() && *ruta != "etc/kernel/cmdline" {
                continue;
            }
            assert!(
                fs::symlink_metadata(raiz.join(ruta)).is_ok(),
                "Falta {ruta}"
            );
        }
        ejecutar(raiz, &[ajuste.id], true, false)?;
        for (ruta, _) in ajuste.cambios {
            if *ruta == "etc/kernel/cmdline" {
                assert_eq!(fs::read_to_string(raiz.join(ruta))?, "root=UUID=123 rw\n");
            } else {
                assert!(
                    !raiz.join(ruta).is_symlink() && !raiz.join(ruta).exists(),
                    "No se eliminó {ruta}"
                );
            }
        }
    }
    assert_eq!(ids.len(), CATALOGO.len());
    assert!(ids.contains("touchpad-gestos"));
    Ok(())
}

#[test]
fn simulacion_no_crea_ni_cambia_archivos() -> Result<()> {
    let temporal = tempfile::tempdir()?;
    let raiz = temporal.path();
    let plan = ejecutar(raiz, &["zram", "paccache"], false, true)?;
    assert!(
        plan.contains("zram-generator.conf.d/90-forja.conf") && plan.contains("paccache.timer")
    );
    assert_eq!(fs::read_dir(raiz)?.count(), 0);
    ejecutar(raiz, &["zram"], false, false)?;
    let plan = ejecutar(raiz, &["zram"], true, true)?;
    assert!(plan.contains("eliminar"));
    assert!(raiz
        .join("etc/systemd/zram-generator.conf.d/90-forja.conf")
        .exists());
    assert!(raiz.join("var/lib/forja-tweaks/zram.toml").exists());
    Ok(())
}

#[test]
fn pacman_preserva_repositorios_y_restauracion_es_idempotente() -> Result<()> {
    let temporal = tempfile::tempdir()?;
    let raiz = temporal.path();
    let previo = "# Cabecera\r\n[options] # comentario\r\nParallelDownloads = 2\r\nColor\r\nILoveCandy\r\n# Color\r\n[core]\r\nInclude = /etc/pacman.d/mirrorlist\r\n";
    escribir(raiz, "etc/pacman.conf", previo)?;
    let ruta = raiz.join("etc/pacman.conf");
    fs::set_permissions(&ruta, fs::Permissions::from_mode(0o640))?;
    ejecutar(raiz, &["pacman"], false, false)?;
    let texto = fs::read_to_string(&ruta)?;
    assert_eq!(texto.matches("\nColor\n").count(), 1);
    assert!(texto.contains("ParallelDownloads = 5") && !texto.contains("ParallelDownloads = 2"));
    assert!(texto.contains("[core]\nInclude = /etc/pacman.d/mirrorlist\n"));
    assert!(ejecutar(raiz, &["pacman"], false, false)?.contains("sin cambios"));
    ejecutar(raiz, &["pacman"], true, false)?;
    assert_eq!(fs::read(&ruta)?, previo.as_bytes());
    assert_eq!(fs::metadata(&ruta)?.permissions().mode() & 0o777, 0o640);
    assert!(ejecutar(raiz, &["pacman"], true, false)?.contains("no aplicado"));
    Ok(())
}

#[test]
fn restaura_enlace_dns_sin_seguirlo() -> Result<()> {
    let temporal = tempfile::tempdir()?;
    let raiz = temporal.path();
    escribir(raiz, "etc/dns-original", "original\n")?;
    let ruta = raiz.join("etc/resolv.conf");
    symlink("dns-original", &ruta)?;
    ejecutar(raiz, &["dns-dot"], false, false)?;
    assert_eq!(
        fs::read_link(&ruta)?,
        Path::new("../run/systemd/resolve/stub-resolv.conf")
    );
    assert_eq!(
        fs::read_to_string(raiz.join("etc/dns-original"))?,
        "original\n"
    );
    ejecutar(raiz, &["dns-dot"], true, false)?;
    assert_eq!(fs::read_link(&ruta)?, Path::new("dns-original"));
    Ok(())
}

#[test]
fn rechaza_escape_de_raiz_y_ediciones_ajenas() -> Result<()> {
    let temporal = tempfile::tempdir()?;
    let ajeno = tempfile::tempdir()?;
    let raiz = temporal.path();
    symlink(ajeno.path(), raiz.join("etc"))?;
    assert!(ejecutar(raiz, &["zram"], false, false).is_err());
    assert_eq!(fs::read_dir(ajeno.path())?.count(), 0);
    fs::remove_file(raiz.join("etc"))?;
    ejecutar(raiz, &["sysctl"], false, false)?;
    escribir(
        raiz,
        "etc/sysctl.d/90-forja-bbr.conf",
        "# editado por el usuario\n",
    )?;
    assert!(ejecutar(raiz, &["sysctl"], true, false).is_err());
    assert_eq!(
        fs::read_to_string(raiz.join("etc/sysctl.d/90-forja-bbr.conf"))?,
        "# editado por el usuario\n"
    );
    assert!(raiz.join("etc/sysctl.d/90-forja-memoria.conf").is_file());
    assert!(raiz.join("var/lib/forja-tweaks/sysctl.toml").is_file());
    Ok(())
}

#[test]
fn valida_ids_y_conflictos_antes_de_modificar() -> Result<()> {
    let temporal = tempfile::tempdir()?;
    let raiz = temporal.path();
    assert!(ejecutar(raiz, &["zram", "inventado"], false, false).is_err());
    assert!(ejecutar(raiz, &["firewall-ufw", "firewall-nftables"], false, false).is_err());
    assert_eq!(fs::read_dir(raiz)?.count(), 0);
    ejecutar(raiz, &["tuned"], false, false)?;
    assert!(ejecutar(raiz, &["power-profiles"], false, false).is_err());
    ejecutar(raiz, &["tuned"], true, false)?;
    ejecutar(raiz, &["power-profiles"], false, false)?;
    assert!(raiz
        .join("etc/systemd/system/multi-user.target.wants/power-profiles-daemon.service")
        .is_symlink());
    Ok(())
}

#[test]
fn split_lock_no_inventa_el_arranque_y_preserva_argumentos() -> Result<()> {
    let temporal = tempfile::tempdir()?;
    let raiz = temporal.path();
    assert!(ejecutar(raiz, &["gaming-split-lock"], false, true).is_err());
    let previo = "root=UUID=1 rw foo=\"dos  espacios\" split_lock_detect=warn\n";
    escribir(raiz, "etc/kernel/cmdline", previo)?;
    ejecutar(raiz, &["gaming", "gaming-split-lock"], false, false)?;
    assert_eq!(
        fs::read_to_string(raiz.join("etc/kernel/cmdline"))?,
        "root=UUID=1 rw foo=\"dos  espacios\" split_lock_detect=off\n"
    );
    ejecutar(raiz, &["gaming", "gaming-split-lock"], true, false)?;
    assert_eq!(fs::read_to_string(raiz.join("etc/kernel/cmdline"))?, previo);
    Ok(())
}

#[test]
fn split_lock_edita_grub_systemd_boot_y_limine() -> Result<()> {
    let temporal = tempfile::tempdir()?;
    let raiz = temporal.path();
    let grub = "GRUB_TIMEOUT=5\nGRUB_CMDLINE_LINUX=\"root=UUID=1 rw\"\n";
    let sdboot = "title Forja\noptions root=UUID=1 rw\n";
    let limine = "/Forja\n    cmdline: root=UUID=1 rw\n";
    escribir(raiz, "etc/default/grub", grub)?;
    escribir(raiz, "boot/loader/entries/forja.conf", sdboot)?;
    escribir(raiz, "boot/limine.conf", limine)?;
    ejecutar(raiz, &["gaming-split-lock"], false, false)?;
    assert!(fs::read_to_string(raiz.join("etc/default/grub"))?
        .contains("GRUB_CMDLINE_LINUX=\"root=UUID=1 rw split_lock_detect=off\""));
    assert!(
        fs::read_to_string(raiz.join("boot/loader/entries/forja.conf"))?
            .contains("options root=UUID=1 rw split_lock_detect=off")
    );
    assert!(fs::read_to_string(raiz.join("boot/limine.conf"))?
        .contains("    cmdline: root=UUID=1 rw split_lock_detect=off"));
    assert!(!raiz.join("etc/kernel/cmdline").exists());
    ejecutar(raiz, &["gaming-split-lock"], true, false)?;
    assert_eq!(fs::read_to_string(raiz.join("etc/default/grub"))?, grub);
    assert_eq!(fs::read_to_string(raiz.join("boot/limine.conf"))?, limine);
    Ok(())
}

#[test]
fn parser_admite_raiz_global_y_lista_de_ids() -> Result<()> {
    let cli = Cli::try_parse_from([
        "forja-tweaks",
        "aplicar",
        "zram,gaming",
        "sysctl",
        "--raiz",
        "/mnt/forja",
        "--simular",
    ])?;
    assert_eq!(cli.raiz, Path::new("/mnt/forja"));
    assert!(cli.simular);
    assert!(matches!(cli.orden, Orden::Aplicar { ids } if ids == ["zram", "gaming", "sysctl"]));
    assert!(Cli::try_parse_from(["forja-tweaks", "revertir"]).is_err());
    Ok(())
}
