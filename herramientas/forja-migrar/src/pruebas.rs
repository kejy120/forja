use super::*;
use std::{
    cell::RefCell,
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
        excluir: vec![glob::Pattern::new("*.bak")?],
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
        assert!(!lista.contains(omitido))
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
