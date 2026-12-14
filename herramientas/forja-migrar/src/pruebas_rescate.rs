use super::*;
use std::{cell::RefCell, collections::BTreeMap};

struct Falso {
    discos: BTreeMap<String, PathBuf>,
    lsblk: String,
    montados: RefCell<Vec<String>>,
}
impl Entorno for Falso {
    fn ejecutar(&self, args: &[&str]) -> Result<String> {
        ensure!(args[0] == "lsblk", "Orden inesperada {args:?}");
        Ok(self.lsblk.clone())
    }
    fn montar(&self, d: &str, _: &str) -> Result<PathBuf> {
        self.montados.borrow_mut().push(d.into());
        self.discos.get(d).cloned().context("Sin disco")
    }
    fn desmontar(&self, _: &Path) -> Result<()> {
        self.montados.borrow_mut().pop();
        Ok(())
    }
}
fn escribir(base: &Path, p: &str, d: &str) {
    let r = base.join(p);
    fs::create_dir_all(r.parent().unwrap()).unwrap();
    fs::write(r, d).unwrap();
}
fn entorno(t: &Path) -> Falso {
    let (lin, home, win, mac) = (
        t.join("linux"),
        t.join("home"),
        t.join("win"),
        t.join("mac"),
    );
    escribir(
        &lin,
        "etc/os-release",
        "ID=ubuntu\nPRETTY_NAME=\"Ubuntu 24.04\"\n",
    );
    escribir(&lin, "etc/fstab", "# x\nUUID=h1 /home ext4 defaults 0 2\n");
    escribir(&lin, "var/lib/dpkg/status", "Package: vlc\nStatus: install ok installed\n\nPackage: libfoo\nStatus: install ok installed\n\nPackage: app-x\nStatus: install ok installed\n\nPackage: amd64-microcode\nStatus: install ok installed\n");
    escribir(
        &lin,
        "var/lib/apt/extended_states",
        "Package: libfoo\nAuto-Installed: 1\n",
    );
    escribir(&home, "ana/.bashrc", "alias x=y");
    escribir(&home, "ana/Documentos/tesis.odt", "tesis");
    escribir(&home, "ana/.cache/basura", "x");
    escribir(&home, "ana/p/node_modules/a", "x");
    escribir(&win, "Windows/System32/ntoskrnl.exe", "");
    escribir(&win, "Users/Pepe Pérez/Documents/carta.docx", "carta");
    escribir(&win, "Users/Pepe Pérez/Desktop/nota.txt", "nota");
    escribir(
        &win,
        "Users/Pepe Pérez/AppData/Roaming/Microsoft/Windows/Themes/TranscodedWallpaper",
        "fondo",
    );
    escribir(
        &win,
        "Users/Pepe Pérez/AppData/Local/Google/Chrome/User Data/Default/Bookmarks",
        "{}",
    );
    escribir(
        &win,
        "Users/Pepe Pérez/AppData/Local/Google/Chrome/User Data/Default/Cache/x",
        "x",
    );
    escribir(&win, "Users/Public/Documents/x", "x");
    escribir(&win, "Program Files/VideoLAN/VLC/vlc.exe", "");
    escribir(&win, "Program Files/Raro Pro/x.exe", "");
    escribir(
        &win,
        "ProgramData/Microsoft/Windows/Start Menu/Programs/Spotify.lnk",
        "",
    );
    escribir(&win, "Program Files/NVIDIA Corporation/x", "");
    escribir(&mac, "System/Library/CoreServices/SystemVersion.plist", "");
    let fila = |p: &str, u: &str, f: &str, m: &str| {
        format!("PATH=\"{p}\" UUID=\"{u}\" FSTYPE=\"{f}\" SIZE=\"1000\" FSAVAIL=\"\" MOUNTPOINT=\"{m}\" TYPE=\"part\"\n")
    };
    Falso {
        discos: [
            ("/dev/sda2", lin),
            ("/dev/sda3", home),
            ("/dev/sdb1", win),
            ("/dev/sdc1", mac),
        ]
        .into_iter()
        .map(|(a, b)| (a.into(), b))
        .collect(),
        montados: RefCell::default(),
        lsblk: [
            fila("/dev/sda2", "l1", "ext4", ""),
            fila("/dev/sda3", "h1", "ext4", ""),
            fila("/dev/sdb1", "w1", "ntfs", ""),
            fila("/dev/sdc1", "m1", "apfs", ""),
            fila("/dev/sdd1", "u1", "ext4", "/run/media/usb"),
        ]
        .concat(),
    }
}
#[test]
fn detecta_linux_con_home_y_windows_pero_no_macos() -> Result<()> {
    let t = tempfile::tempdir()?;
    let e = entorno(t.path());
    let v = detectar_en(&e)?;
    assert_eq!(v.len(), 2, "{v:?}");
    let j: Vec<_> = v.iter().map(Sistema::json).collect();
    assert_eq!(j[0]["nombre"], "Ubuntu 24.04");
    assert_eq!(j[0]["home_separado"], "/dev/sda3");
    assert_eq!(j[0]["usuarios"], serde_json::json!(["ana"]));
    assert_eq!(j[0]["tipo"], "linux");
    assert_eq!(j[1]["tipo"], "windows");
    assert_eq!(j[1]["usuarios"], serde_json::json!(["Pepe Pérez"]));
    assert!(j[1]["tam_datos_bytes"].as_u64().unwrap() > 0);
    assert_eq!(j[1]["fs"], "ntfs");
    assert!(e.montados.borrow().is_empty());
    Ok(())
}
#[test]
fn rescata_linux_verifica_y_bloquea_formateo_si_cambia() -> Result<()> {
    let t = tempfile::tempdir()?;
    let e = entorno(t.path());
    let dst = t.path().join("rescate");
    let simulado = rescatar_en(&e, "/dev/sda2", &dst, true)?;
    assert!(!dst.exists() && !simulado.verificado());
    let mut i = rescatar_en(&e, "/dev/sda2", &dst, false)?;
    assert!(i.verificado());
    assert_eq!(
        fs::read_to_string(dst.join("home/ana/Documentos/tesis.odt"))?,
        "tesis"
    );
    assert!(
        !dst.join("home/ana/.cache").exists() && dst.join("home/ana/p/node_modules/a").exists()
    );
    assert_eq!(i.programas.arch, BTreeSet::from(["vlc".into()]));
    assert_eq!(i.programas.forja_app, BTreeSet::from(["app-x".into()]));
    assert!(fs::read_to_string(dst.join("rescate.json"))?.contains("/dev/sda3"));
    assert!(verificar_directorio(&dst)? >= 4);
    assert!(rescatar_en(&e, "/dev/sda2", &dst, false)
        .unwrap_err()
        .to_string()
        .contains("vacío"));
    assert!(autorizar_formateo(&mut i, "/dev/sda1").is_err());
    assert!(autorizar_formateo(&mut i, "/dev/sda2").is_ok());
    fs::write(dst.join("home/ana/.bashrc"), "corrupto")?;
    assert!(verificar_directorio(&dst).is_err());
    assert!(autorizar_formateo(&mut i, "/dev/sda2").is_err());
    assert!(!i.verificado() && autorizar_formateo(&mut i, "/dev/sda2").is_err());
    Ok(())
}
#[test]
fn rescata_windows_y_traduce_programas() -> Result<()> {
    let t = tempfile::tempdir()?;
    let e = entorno(t.path());
    let dst = t.path().join("r");
    let i = rescatar_en(&e, "w1", &dst, false)?;
    let u = dst.join("windows/Pepe Pérez");
    assert_eq!(
        fs::read_to_string(u.join("Documentos/carta.docx"))?,
        "carta"
    );
    assert!(u.join("Escritorio/nota.txt").exists());
    assert!(u.join("Fondos/TranscodedWallpaper").exists());
    assert!(u.join("Navegadores/Chrome/Default/Bookmarks").exists());
    assert!(!u.join("Navegadores/Chrome/Default/Cache").exists());
    assert!(!dst.join("windows/Public").exists());
    assert!(i.programas.arch.contains("vlc"));
    assert!(i.programas.flatpak.contains("com.spotify.Client"));
    assert!(i.programas.sin_equivalente.contains("Raro Pro"));
    assert!(!i
        .programas
        .sin_equivalente
        .iter()
        .any(|p| p.contains("NVIDIA")));
    for mal in ["/dev/sdc1", "/dev/sdd1", "/dev/zz"] {
        assert!(rescatar_en(&e, mal, &t.path().join("x"), false).is_err());
    }
    Ok(())
}
#[test]
fn estrategias_en_orden() {
    let p = Particion {
        dispositivo: "/dev/a".into(),
        uuid: String::new(),
        sistema_archivos: "ext4".into(),
        tamaño: 0,
        libre: None,
        montada: false,
    };
    let s = Sistema {
        particion: p.clone(),
        tipo: Tipo::Windows { usuarios: vec![] },
        nombre: "Windows".into(),
        home_separado: None,
        datos: 1 << 30,
        usuarios: vec![],
    };
    assert!(matches!(
        planificar(&s, Some(&p), 0, None),
        Estrategia::ConservarHome { .. }
    ));
    assert!(matches!(
        planificar(&s, None, 2 << 30, None),
        Estrategia::EncogerYCopiar { .. }
    ));
    assert!(matches!(
        planificar(&s, None, 0, Some((Path::new("/u"), 2 << 30))),
        Estrategia::Usb { .. }
    ));
    assert_eq!(
        planificar(&s, None, 1 << 30, Some((Path::new("/u"), 1 << 20))),
        Estrategia::InstalarAlLado
    );
}

#[test]
fn manifiesto_privado_y_sin_redirecciones() -> Result<()> {
    use std::os::unix::fs::symlink;
    let t = tempfile::tempdir()?;
    let e = entorno(t.path());
    let dst = t.path().join("rescate");
    let mut i = rescatar_en(&e, "/dev/sda2", &dst, false)?;
    let ruta = dst.join(MANIFIESTO);
    assert_eq!(fs::metadata(&ruta)?.permissions().mode() & 0o777, 0o600);
    let otro = t.path().join("otro");
    fs::rename(&ruta, &otro)?;
    symlink(&otro, &ruta)?;
    assert!(verificar_directorio(&dst).is_err());
    fs::write(&otro, "intacto")?;
    assert!(autorizar_formateo(&mut i, "/dev/sda2").is_err());
    assert_eq!(fs::read_to_string(otro)?, "intacto");
    Ok(())
}

#[test]
fn no_rescata_archivos_externos_por_enlaces() -> Result<()> {
    let t = tempfile::tempdir()?;
    let e = entorno(t.path());
    let externo = t.path().join("externo");
    fs::write(&externo, "privado")?;
    let ruta = e.discos["/dev/sda2"].join("etc/locale.gen");
    std::os::unix::fs::symlink(externo, ruta)?;
    let dst = t.path().join("rescate");
    let i = rescatar_en(&e, "/dev/sda2", &dst, false)?;
    assert!(!dst.join("sistema/locale.gen").exists());
    assert!(i.omitidos.iter().any(|o| o.contains("etc/locale.gen")));
    Ok(())
}

#[test]
fn enlace_legitimo_en_origen_no_aborta() -> Result<()> {
    // Ubuntu: /etc/vconsole.conf -> default/keyboard
    let t = tempfile::tempdir()?;
    let e = entorno(t.path());
    let etc = e.discos["/dev/sda2"].join("etc");
    fs::create_dir_all(etc.join("default"))?;
    fs::write(etc.join("default/keyboard"), "XKBLAYOUT=es")?;
    let _ = fs::remove_file(etc.join("vconsole.conf"));
    std::os::unix::fs::symlink("default/keyboard", etc.join("vconsole.conf"))?;
    let dst = t.path().join("rescate");
    let mut i = rescatar_en(&e, "/dev/sda2", &dst, false)?;
    assert!(!dst.join("sistema/vconsole.conf").exists());
    assert!(i.omitidos.iter().any(|o| o.contains("vconsole.conf")));
    verificar(&mut i)?;
    Ok(())
}

#[test]
fn rescate_privado_rechaza_enlaces_y_nombres_ambiguos() -> Result<()> {
    let t = tempfile::tempdir()?;
    let e = entorno(t.path());
    let dst = t.path().join("real");
    fs::create_dir(&dst)?;
    let enlace = t.path().join("enlace");
    std::os::unix::fs::symlink(&dst, &enlace)?;
    assert!(rescatar_en(&e, "/dev/sda2", &enlace, false).is_err());
    assert!(fs::read_dir(&dst)?.next().is_none());
    fs::write(e.discos["/dev/sda3"].join("ana/dos\nlíneas"), "x")?;
    assert!(rescatar_en(&e, "/dev/sda2", &dst, false).is_err());
    assert_eq!(fs::metadata(&dst)?.permissions().mode() & 0o777, 0o700);
    assert!(!dst.join(MANIFIESTO).exists());
    Ok(())
}

#[test]
fn plan_linux_coincide_con_rescate_y_compara_paquetes() -> Result<()> {
    let t = tempfile::tempdir()?;
    let e = entorno(t.path());
    let lin = &e.discos["/dev/sda2"];
    let home = &e.discos["/dev/sda3"];
    fs::create_dir_all(lin.join("var/lib/flatpak/app/org.example.Sistema"))?;
    fs::create_dir_all(home.join("ana/.local/share/flatpak/app/org.example.Usuario"))?;
    for ruta in [
        "srv/web/index",
        "opt/app/datos",
        "usr/local/bin/app",
        "var/spool/cron/ana",
        "etc/cups/printers.conf",
        "etc/NetworkManager/system-connections/casa",
        "etc/cambio",
    ] {
        escribir(lin, ruta, "xx");
    }
    escribir(lin, "etc/original", "abc");
    escribir(lin,"var/lib/pacman/local/app-1/files","%BACKUP%\netc/original\t900150983cd24fb0d6963f7d28e17f72\netc/cambio\t900150983cd24fb0d6963f7d28e17f72\n");
    for ruta in [
        "ana/.ssh/id",
        "ana/.gnupg/key",
        "ana/.local/share/containers/datos",
        "ana/.var/app/juego/partida",
        "ana/.local/share/libvirt/vm.qcow2",
        "ana/.cache/conservar.log",
    ] {
        escribir(home, ruta, "x");
    }
    for ruta in ["var/log/journal/a", "var/cache/a", "swapfile"] {
        escribir(lin, ruta, "xx");
    }
    let reglas = Reglas {
        sin_regenerables: true,
        incluir: vec![glob::Pattern::new("conservar.log")?],
        ..Default::default()
    };
    let dst = t.path().join("salida");
    let i = rescatar_con(&e, "/dev/sda2", &dst, false, &reglas, true)?;
    assert_eq!(i.plan.excluidos, 11);
    assert!(i.programas.flatpak.contains("org.example.Usuario"));
    assert!(i.programas.flatpak.contains("org.example.Sistema"));
    assert_eq!(i.plan.categorias["Claves"].incluidos, 2);
    assert_eq!(
        i.plan.incluidos,
        i.entradas
            .iter()
            .filter(|x| x.ruta != Path::new("programas.tsv") && x.ruta != Path::new("rescate.json"))
            .map(|x| x.bytes)
            .sum::<u64>()
    );
    assert!(!dst.join("sistema/original").exists());
    assert!(!dst.join("home/ana/p/node_modules/a").exists());
    assert!(dst.join("home/ana/.cache/conservar.log").is_file());
    assert!(dst.join("sistema/cambio").is_file());
    Ok(())
}
