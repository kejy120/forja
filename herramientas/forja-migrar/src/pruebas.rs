use super::*;
use std::{
    cell::RefCell,
    fmt::Write as _,
    os::unix::fs::{symlink, MetadataExt, PermissionsExt},
};

fn raiz(base: &Path) -> Rutas {
    let hogar = base.join("home/ana");
    for p in ["home/ana", "home/luis", "etc", "proc"] {
        fs::create_dir_all(base.join(p)).unwrap();
    }
    Rutas {
        sistema: base.into(),
        forja: hogar.clone(),
        hogar,
    }
}
fn archivo(base: &Path, p: &str, datos: &str) {
    let ruta = base.join(p);
    fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    fs::write(ruta, datos).unwrap();
}
#[expect(
    clippy::unnecessary_wraps,
    reason = "el doble respeta la firma falible de Ejecutar"
)]
fn origen(args: &[&str]) -> Result<String> {
    Ok(match args{
 ["pacman","-Qqen"]=>"vim\nintel-ucode\nnvidia-utils\n",
 ["pacman","-Qqem"]=>"mi-aur\n",
 ["pacman","-Qii"]=>"Backup Files :\n MODIFIED\t/etc/prueba.conf\n UNMODIFIED /etc/otro\n MODIFIED /etc/fstab\n",
 ["systemctl",..]=>"cups.service enabled enabled\n",
 ["distrobox",..]=>"ID | NAME | STATUS | IMAGE\n234 | dev | Up | docker.io/library/debian:12",
 ["flatpak",..]=>"org.gimp.GIMP",
 ["forja-app","listar"]=>"editor\teditor\tforja-fedora",
 _=>panic!("Consulta no esperada: {args:?}")}.into())
}
#[test]
fn viaje_multiusuario_y_simulacion() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let r = raiz(&tmp.path().join("antes"));
    let d = raiz(&tmp.path().join("despues"));
    for p in [
        "home/ana/.config/forja/tema",
        "home/ana/.ssh/id_ed25519",
        "home/ana/.gnupg/private-keys-v1.d/a",
        "home/ana/.local/share/keyrings/login.keyring",
        "home/ana/.mozilla/firefox/perfil",
        "home/ana/Imágenes/niño.png",
        "home/ana/.bashrc",
        "home/luis/proyecto/.git/config",
        "var/lib/forja/perfiles.toml",
        "etc/prueba.conf",
        "etc/otro",
        "etc/fstab",
        "home/luis/no.bak",
        "home/ana/.cache/a",
        "home/ana/proyecto/target/a",
        "home/ana/.local/share/Trash/a",
    ] {
        archivo(&r.sistema, p, "muestra");
    }
    fs::set_permissions(
        r.hogar.join(".ssh/id_ed25519"),
        fs::Permissions::from_mode(0o600),
    )?;
    archivo(&d.sistema, "proc/cpuinfo", "vendor_id : AuthenticAMD");
    let copia = tmp.path().join("copia.tar.zst");
    let o = Opciones {
        reglas: Reglas {
            sin_regenerables: true,
            excluir: vec![glob::Pattern::new("*.bak")?],
            ..Default::default()
        },
        ..Default::default()
    };
    exportar(&r, &origen, &copia, &o, false)?;
    assert!(exportar(&r, &origen, &copia, &o, false).is_err());
    let ordenes = RefCell::new(Vec::new());
    let run = |args: &[&str]| {
        if args[0] == "lspci" {
            return Ok("VGA compatible controller: Radeon AMD [1002:1234]".into());
        }
        ordenes.borrow_mut().push(args.join(" "));
        Ok(String::new())
    };
    restaurar::importar(&d, &run, Some(&copia), true)?;
    assert!(ordenes.borrow().is_empty());
    assert!(!d.hogar.join(".ssh").exists());
    restaurar::importar(&d, &run, Some(&copia), false)?;
    let lista = ordenes.borrow().join("\n");
    for esperado in [
        "-- vim",
        "amd-ucode",
        "vulkan-radeon",
        "mi-aur",
        "editor --distro fedora",
        "org.gimp.GIMP",
        "cups.service",
        "distrobox create",
        "etc/prueba.conf",
        "perfiles.toml",
    ] {
        assert!(lista.contains(esperado), "{lista}");
    }
    for omitido in ["nvidia", "intel-ucode", "fstab", "etc/otro"] {
        assert!(!lista.contains(omitido));
    }
    for p in [
        "home/ana/.config/forja/tema",
        "home/ana/.ssh/id_ed25519",
        "home/ana/.gnupg/private-keys-v1.d/a",
        "home/ana/.local/share/keyrings/login.keyring",
        "home/ana/.mozilla/firefox/perfil",
        "home/ana/Imágenes/niño.png",
        "home/luis/proyecto/.git/config",
    ] {
        assert_eq!(fs::read_to_string(d.sistema.join(p))?, "muestra");
    }
    let meta = d.hogar.join(".ssh/id_ed25519").metadata()?;
    assert_eq!(meta.mode() & 0o777, 0o600);
    assert_eq!(meta.uid(), d.hogar.metadata()?.uid());
    for p in [
        "home/luis/no.bak",
        "home/ana/.cache",
        "home/ana/proyecto/target",
        "home/ana/.local/share/Trash",
    ] {
        assert!(!d.sistema.join(p).exists());
    }
    Ok(())
}
#[test]
fn configuracion_y_exclusiones() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let r = raiz(tmp.path());
    for p in [
        ".config/forja/tema",
        ".config/chromium/a",
        ".bashrc",
        ".ssh/a",
        "Documentos/a",
        "var/lib/forja/perfiles.toml",
    ] {
        archivo(&r.hogar, p, "x");
    }
    for solo_config in [true, false] {
        let o = Opciones {
            solo_config,
            sin_datos: !solo_config,
            ..Default::default()
        };
        let (i, a) = inventario::recoger(&r, &origen, &o)?;
        assert_eq!(i.solo_config, solo_config);
        for p in [
            ".config/forja/tema",
            ".bashrc",
            "var/lib/forja/perfiles.toml",
        ] {
            assert!(a.contains_key(&Path::new("home/ana").join(p)), "{a:?}");
        }
        for p in [".config/chromium/a", ".ssh/a", "Documentos/a"] {
            assert!(!a.contains_key(&Path::new("home/ana").join(p)));
        }
    }
    Ok(())
}
#[test]
fn solo_archivos_conserva_documentos_sin_consultar_gestores() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let antes = raiz(&tmp.path().join("origen"));
    let despues = raiz(&tmp.path().join("destino"));
    archivo(&antes.hogar, "Documentos/testigo.txt", "prueba");
    let copia = tmp.path().join("archivos.tar.zst");
    let sin_ordenes = |args: &[&str]| panic!("orden inesperada: {args:?}");
    let opciones = Opciones {
        solo_archivos: true,
        ..Default::default()
    };
    exportar(&antes, &sin_ordenes, &copia, &opciones, false)?;
    restaurar::importar(&despues, &sin_ordenes, Some(&copia), false)?;
    assert_eq!(
        fs::read_to_string(despues.hogar.join("Documentos/testigo.txt"))?,
        "prueba"
    );
    Ok(())
}
#[test]
fn solo_config_sin_indice_de_paquetes() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let r = raiz(tmp.path());
    archivo(&r.hogar, ".bashrc", "archivo ficticio");
    let sin_indices = |_: &[&str]| anyhow::bail!("índice de paquetes no disponible");
    let opciones = Opciones {
        solo_config: true,
        ..Default::default()
    };
    let (inventario, archivos) = inventario::recoger(&r, &sin_indices, &opciones)?;
    assert!(inventario.solo_config);
    assert!(inventario.arch.is_empty());
    assert!(archivos.contains_key(Path::new("home/ana/.bashrc")));
    assert!(inventario::recoger(&r, &sin_indices, &Opciones::default()).is_err());
    Ok(())
}
#[test]
fn traducciones() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let r = raiz(tmp.path());
    for (gestor, lista, paquete, distro) in [
        (
            "apt-mark",
            "python3:amd64\napp-x\namd64-microcode",
            "python",
            "ubuntu",
        ),
        ("dnf", "gcc-c++\napp-x", "base-devel", "fedora"),
        (
            "zypper",
            "i+ | repo | MozillaFirefox | 1 | x86_64\ni+ | repo | app-x | 2 | x86_64",
            "firefox",
            "ubuntu",
        ),
    ] {
        let run = |args: &[&str]| {
            ensure!(args[0] == gestor, "No instalado");
            Ok(lista.into())
        };
        let (i, _) = inventario::recoger(&r, &run, &Opciones::default())?;
        assert_eq!(i.arch, Set::from([paquete.into()]));
        assert_eq!(i.apps, Set::from([("app-x".into(), distro.into())]));
    }
    Ok(())
}
#[test]
fn aborta_antes_de_mutar_si_hay_enlaces_o_corrupcion() -> Result<()> {
    let t = tempfile::tempdir()?;
    let r = raiz(&t.path().join("origen"));
    let d = raiz(&t.path().join("destino"));
    archivo(&r.hogar, "datos/a", "dato-irrepetible");
    let mut bytes = vec![];
    flujo::empaquetar(&r, &origen, &Opciones::default(), &mut bytes, None)?;
    let n = bytes
        .windows(16)
        .position(|b| b == b"dato-irrepetible")
        .unwrap();
    bytes[n] ^= 1;
    let staging = tempfile::tempdir()?;
    assert!(restaurar::verificar(&d, &bytes[..], staging.path())
        .unwrap_err()
        .to_string()
        .contains("SHA256"));
    let salida = t.path().join("copia");
    exportar(&r, &origen, &salida, &Opciones::default(), false)?;
    symlink(&r.hogar, d.hogar.join("datos"))?;
    assert!(restaurar::importar(
        &d,
        &|_| panic!("No debe ejecutar nada"),
        Some(&salida),
        false
    )
    .is_err());
    Ok(())
}
#[test]
fn importa_rescate_windows_con_dueño_y_respaldo() -> Result<()> {
    let t = tempfile::tempdir()?;
    let dir = t.path().join("rescate");
    for (p, d) in [
        ("windows/Pepe Pérez/Documentos/carta.docx", "carta"),
        ("windows/Pepe Pérez/Fondos/f", "fondo"),
        ("home/ana/.bashrc", "nuevo"),
        ("home/nadie/x", "x"),
        ("sistema/fstab", "x"),
    ] {
        archivo(&dir, p, d);
    }
    archivo(
        &dir,
        "programas.tsv",
        "arch\tvlc\nflatpak\tcom.spotify.Client\nsin-equivalente\tRaro\n",
    );
    let mut m = String::new();
    for p in [
        "windows/Pepe Pérez/Documentos/carta.docx",
        "windows/Pepe Pérez/Fondos/f",
        "home/ana/.bashrc",
        "home/nadie/x",
        "sistema/fstab",
        "programas.tsv",
    ] {
        writeln!(m, "{}  {p}", forja_migrar_hash(&dir.join(p)))?;
    }
    fs::write(dir.join(forja_migrar::MANIFIESTO), m)?;
    let d = raiz(&t.path().join("nuevo"));
    archivo(&d.hogar, ".bashrc", "skel");
    let ordenes = RefCell::new(vec![]);
    let run = |a: &[&str]| {
        ordenes.borrow_mut().push(a.join(" "));
        Ok(String::new())
    };
    restaurar::importar_rescate(&d, &run, &dir, true)?;
    assert!(!d.hogar.join("Documentos").exists());
    restaurar::importar_rescate(&d, &run, &dir, false)?;
    assert_eq!(
        fs::read_to_string(d.hogar.join("Documentos/carta.docx"))?,
        "carta"
    );
    assert!(d.hogar.join("Imágenes/Fondos/f").exists());
    assert_eq!(fs::read_to_string(d.hogar.join(".bashrc"))?, "nuevo");
    assert_eq!(
        fs::read_to_string(d.hogar.join(".bashrc.forja-anterior"))?,
        "skel"
    );
    assert_eq!(d.hogar.join("Documentos").metadata()?.mode() & 0o777, 0o700);
    assert!(!d.sistema.join("home/nadie").exists());
    assert!(ordenes.borrow().join("\n").contains("-- vlc"));
    fs::write(dir.join("home/ana/.bashrc"), "malo")?;
    assert!(restaurar::importar_rescate(&d, &|_| panic!(), &dir, false).is_err());
    Ok(())
}
fn forja_migrar_hash(p: &Path) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(fs::read(p).unwrap()).iter().fold(
        String::with_capacity(64),
        |mut texto, byte| {
            write!(texto, "{byte:02x}").unwrap();
            texto
        },
    )
}

#[test]
fn no_instala_programas_fuera_del_manifiesto() -> Result<()> {
    let t = tempfile::tempdir()?;
    let dir = t.path().join("rescate");
    archivo(&dir, "sistema/fstab", "datos");
    archivo(&dir, "programas.tsv", "arch\tvlc\n");
    let hash = forja_migrar_hash(&dir.join("sistema/fstab"));
    archivo(
        &dir,
        forja_migrar::MANIFIESTO,
        &format!("{hash}  sistema/fstab\n"),
    );
    let destino = raiz(&t.path().join("nuevo"));
    let run = |_: &[&str]| panic!("Orden basada en un inventario no verificado");
    assert!(restaurar::importar_rescate(&destino, &run, &dir, false).is_err());
    Ok(())
}

#[test]
fn cambio_durante_importacion_no_sustituye_el_original() -> Result<()> {
    let t = tempfile::tempdir()?;
    let dir = t.path().join("rescate");
    archivo(&dir, "home/ana/dato", "verificado");
    archivo(&dir, "programas.tsv", "arch\tvlc\n");
    let mut manifiesto = String::new();
    for p in ["home/ana/dato", "programas.tsv"] {
        writeln!(manifiesto, "{}  {p}", forja_migrar_hash(&dir.join(p)))?;
    }
    archivo(&dir, forja_migrar::MANIFIESTO, &manifiesto);
    let destino = raiz(&t.path().join("nuevo"));
    archivo(&destino.hogar, "dato", "original");
    let run = |_: &[&str]| {
        archivo(&dir, "home/ana/dato", "cambiado");
        Ok(String::new())
    };
    assert!(restaurar::importar_rescate(&destino, &run, &dir, false).is_err());
    assert_eq!(fs::read_to_string(destino.hogar.join("dato"))?, "original");
    Ok(())
}

#[test]
fn exportacion_aplica_reglas_y_no_instala_datos_de_sistema_como_root() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let origen_local = raiz(&tmp.path().join("origen"));
    let destino = raiz(&tmp.path().join("destino"));
    for p in [
        "srv/web/index",
        "etc/cups/printers.conf",
        "etc/NetworkManager/system-connections/casa",
        "home/ana/proyecto/target/dato",
        "home/ana/.cache/guardar.log",
        "home/ana/.cache/otro.log",
    ] {
        archivo(&origen_local.sistema, p, "abc");
    }
    let opciones = Opciones {
        reglas: Reglas {
            incluir: vec![glob::Pattern::new("guardar.log")?],
            ..Default::default()
        },
        ..Default::default()
    };
    let (inv, _) = inventario::recoger(&origen_local, &origen, &opciones)?;
    assert_eq!((inv.plan.incluidos, inv.plan.excluidos), (15, 3));
    let copia = tmp.path().join("rescate.tar.zst");
    exportar(&origen_local, &origen, &copia, &opciones, false)?;
    restaurar::importar(&destino, &|_| Ok(String::new()), Some(&copia), false)?;
    assert!(destino
        .hogar
        .join("Rescate del sistema/srv/web/index")
        .is_file());
    assert!(!destino.sistema.join("srv/web/index").exists());
    assert!(destino.hogar.join("proyecto/target/dato").is_file());
    assert!(destino.hogar.join(".cache/guardar.log").is_file());
    assert!(!destino.hogar.join(".cache/otro.log").exists());
    Ok(())
}
