//! Detección y rescate verificable de sistemas instalados, sin montar los orígenes en escritura.

//! API de rescate para migrar en el mismo equipo durante la instalación.
//!
//! Nunca formatea: el instalador solo puede pedir [`autorizar_formateo`], que exige una copia verificada.
mod paquetes;
mod plan;
use anyhow::{bail, ensure, Context, Result};
pub use plan::{analizar, analizar_con, permitido, Categoria, Plan, Reglas};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fmt::Write as _,
    fs,
    io::{Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Component, Path, PathBuf},
};

/// Acceso al sistema real, sustituible en pruebas.
/// Operaciones de disco sustituibles para detectar y rescatar sin acoplarse al sistema anfitrión.
pub trait Entorno {
    /// Ejecuta una consulta y devuelve su salida de texto.
    ///
    /// # Errors
    ///
    /// Si falla la consulta o la salida no es UTF-8.
    fn ejecutar(&self, args: &[&str]) -> Result<String>;
    /// Monta `dispositivo` en solo lectura y devuelve el punto de montaje.
    /// Monta temporalmente una partición en solo lectura.
    ///
    /// # Errors
    ///
    /// Si el dispositivo no puede montarse con las restricciones de rescate.
    fn montar(&self, dispositivo: &str, tipo: &str) -> Result<PathBuf>;
    /// Libera un montaje establecido para el rescate.
    ///
    /// # Errors
    ///
    /// Si el sistema no puede desmontar la ruta.
    fn desmontar(&self, punto: &Path) -> Result<()>;
}

/// Entorno real: `lsblk`, `mount -o ro,nosuid,nodev,noexec` y `umount`.
/// Implementación respaldada por las herramientas de disco del sistema.
pub struct Real;
impl Entorno for Real {
    fn ejecutar(&self, args: &[&str]) -> Result<String> {
        let r = std::process::Command::new(args[0])
            .args(&args[1..])
            .env("LC_ALL", "C")
            .output()
            .with_context(|| args[0].to_owned())?;
        ensure!(
            r.status.success(),
            "{}: {}",
            args[0],
            String::from_utf8_lossy(&r.stderr).trim()
        );
        Ok(String::from_utf8(r.stdout)?)
    }
    fn montar(&self, dispositivo: &str, tipo: &str) -> Result<PathBuf> {
        let punto = tempfile::Builder::new()
            .prefix("forja-rescate-")
            .tempdir()?
            .keep();
        let opciones = if tipo == "ntfs" {
            "ro,nosuid,nodev,noexec"
        } else {
            "ro,nosuid,nodev,noexec,noload"
        };
        let r = self.ejecutar(&[
            "mount",
            "-o",
            opciones,
            "--",
            dispositivo,
            punto.to_str().context("Ruta")?,
        ]);
        let r = if r.is_err() && !matches!(tipo, "ntfs" | "ext3" | "ext4") {
            self.ejecutar(&[
                "mount",
                "-o",
                "ro,nosuid,nodev,noexec",
                "--",
                dispositivo,
                punto.to_str().context("Ruta")?,
            ])
        } else {
            r
        };
        if let Err(e) = r {
            let _ = fs::remove_dir(&punto);
            return Err(e);
        }
        Ok(punto)
    }
    fn desmontar(&self, punto: &Path) -> Result<()> {
        self.ejecutar(&["umount", "--", punto.to_str().context("Ruta")?])?;
        fs::remove_dir(punto)?;
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// Familia del sistema detectado en una partición.
pub enum Tipo {
    /// Instalación Linux con su distribución y gestor de paquetes.
    Linux {
        /// Identificador de la distribución.
        distro: String,
        /// Gestor de paquetes detectado.
        gestor: String,
    },
    /// Instalación Windows con cuentas de usuario.
    Windows {
        /// Perfiles de usuario encontrados.
        usuarios: Vec<String>,
    },
    /// Partición que solo contiene hogares Linux.
    HomeLinux {
        /// Directorios de usuario encontrados.
        usuarios: Vec<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// Metadatos de una partición de disco observada durante el inventario.
pub struct Particion {
    /// Ruta del dispositivo de bloque.
    pub dispositivo: String,
    /// UUID del sistema de archivos.
    pub uuid: String,
    /// Tipo de sistema de archivos.
    pub sistema_archivos: String,
    /// Tamaño total en bytes.
    pub tamaño: u64,
    /// Espacio libre en bytes, si se conoce.
    pub libre: Option<u64>,
    /// Indica si ya estaba montada.
    pub montada: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// Sistema instalado y particiones asociadas a sus datos de usuario.
pub struct Sistema {
    /// Partición raíz del sistema.
    pub particion: Particion,
    /// Familia del sistema detectado.
    pub tipo: Tipo,
    /// Nombre legible del sistema.
    pub nombre: String,
    /// Partición de hogares independiente, si existe.
    pub home_separado: Option<Particion>,
    /// Bytes de datos de usuario estimados.
    pub datos: u64,
    /// Usuarios con datos detectados.
    pub usuarios: Vec<String>,
}
impl Sistema {
    /// Formato del contrato `detectar --json`.
    #[must_use]
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({"dispositivo": self.particion.dispositivo, "uuid": self.particion.uuid, "tipo": if matches!(self.tipo, Tipo::Windows { .. }) { "windows" } else { "linux" },
            "nombre": self.nombre, "fs": self.particion.sistema_archivos, "home_separado": self.home_separado.as_ref().map(|h| &h.dispositivo), "tam_datos_bytes": self.datos, "usuarios": self.usuarios})
    }
}
fn nombre_os(raiz: &Path, tipo: &Tipo) -> String {
    match tipo {
        Tipo::Windows { .. } => "Windows".into(),
        _ => fs::read_to_string(raiz.join("etc/os-release"))
            .or_else(|_| fs::read_to_string(raiz.join("usr/lib/os-release")))
            .unwrap_or_default()
            .lines()
            .find_map(|l| l.strip_prefix("PRETTY_NAME="))
            .unwrap_or("Linux")
            .trim_matches('"')
            .into(),
    }
}
/// Partición montada en /home según el fstab del sistema viejo.
fn home_de(raiz: &Path, todas: &[Particion]) -> Option<Particion> {
    let fstab = fs::read_to_string(raiz.join("etc/fstab")).ok()?;
    let fuente = fstab.lines().map(str::split_whitespace).find_map(|mut c| {
        let f = c.next()?;
        (!f.starts_with('#') && c.next()? == "/home").then_some(f.to_owned())
    })?;
    todas
        .iter()
        .find(|particion| {
            fuente
                .strip_prefix("UUID=")
                .map_or(fuente == particion.dispositivo, |uuid| {
                    uuid == particion.uuid
                })
        })
        .cloned()
}

fn particiones(e: &dyn Entorno) -> Result<Vec<Particion>> {
    let salida = e.ejecutar(&[
        "lsblk",
        "-P",
        "-b",
        "-o",
        "PATH,UUID,FSTYPE,SIZE,FSAVAIL,MOUNTPOINT,TYPE",
    ])?;
    let mut v = vec![];
    for l in salida.lines() {
        let mut campos = std::collections::BTreeMap::new();
        let mut resto = l.trim();
        while let Some((k, r)) = resto.split_once("=\"") {
            let (valor, r) = r.split_once('"').context("lsblk inválido")?;
            campos.insert(k.trim(), valor.replace("\\x20", " "));
            resto = r;
        }
        let campo = |k| campos.get(k).cloned().unwrap_or_default();
        let fs = campo("FSTYPE");
        if !matches!(campo("TYPE").as_str(), "part" | "lvm" | "crypt" | "md")
            || !matches!(
                fs.as_str(),
                "ext4" | "ext3" | "ext2" | "btrfs" | "xfs" | "f2fs" | "ntfs" | "ntfs3"
            )
        {
            continue;
        }
        v.push(Particion {
            dispositivo: campo("PATH"),
            uuid: campo("UUID"),
            sistema_archivos: if fs == "ntfs3" { "ntfs".into() } else { fs },
            tamaño: campo("SIZE").parse().unwrap_or(0),
            libre: campo("FSAVAIL").parse().ok(),
            montada: !campo("MOUNTPOINT").is_empty(),
        });
    }
    Ok(v)
}
fn nombre_valido(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && !s.contains('/') && !s.contains('\0')
}
fn usuarios(dir: &Path, excluir: &[&str]) -> Vec<String> {
    let mut v: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| nombre_valido(n) && !excluir.iter().any(|x| x.eq_ignore_ascii_case(n)))
        .collect();
    v.sort();
    v
}
const NO_USUARIOS: &[&str] = &[
    "Public",
    "Default",
    "Default User",
    "All Users",
    "defaultuser0",
    "WDAGUtilityAccount",
    "lost+found",
];
fn hijo(base: &Path, nombre: &str) -> Option<PathBuf> {
    fs::read_dir(base)
        .ok()?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(nombre))
        .map(|e| e.path())
}
fn clasificar(raiz: &Path) -> Option<Tipo> {
    let os = fs::read_to_string(raiz.join("etc/os-release"))
        .or_else(|_| fs::read_to_string(raiz.join("usr/lib/os-release")));
    if let Ok(os) = os {
        let distro = os
            .lines()
            .find_map(|l| l.strip_prefix("ID="))
            .unwrap_or("linux")
            .trim_matches('"')
            .to_owned();
        let gestor = [
            ("var/lib/pacman/local", "pacman"),
            ("var/lib/dpkg/status", "apt"),
            ("var/lib/rpm", "rpm"),
        ]
        .iter()
        .find(|(p, _)| raiz.join(p).exists())
        .map_or("desconocido", |g| g.1)
        .into();
        return Some(Tipo::Linux { distro, gestor });
    }
    if hijo(raiz, "Windows")
        .and_then(|w| hijo(&w, "System32"))
        .is_some()
    {
        return Some(Tipo::Windows {
            usuarios: hijo(raiz, "Users")
                .or_else(|| hijo(raiz, "Usuarios"))
                .map(|u| usuarios(&u, NO_USUARIOS))
                .unwrap_or_default(),
        });
    }
    if raiz.join("System/Library/CoreServices").exists() {
        return None;
    }
    let us = usuarios(raiz, NO_USUARIOS);
    (!us.is_empty()
        && us.iter().all(|u| {
            raiz.join(u).join(".bashrc").exists()
                || raiz.join(u).join(".config").is_dir()
                || raiz.join(u).join(".profile").exists()
        }))
    .then_some(Tipo::HomeLinux { usuarios: us })
}
fn con_montaje<T>(
    entorno: &dyn Entorno,
    particion: &Particion,
    operacion: impl FnOnce(&Path) -> Result<T>,
) -> Result<T> {
    let punto = entorno.montar(&particion.dispositivo, &particion.sistema_archivos)?;
    let resultado = operacion(&punto);
    let desmontaje = entorno.desmontar(&punto);
    let valor = resultado?;
    desmontaje?;
    Ok(valor)
}
fn tamaño(p: &Path) -> u64 {
    let Ok(m) = p.symlink_metadata() else {
        return 0;
    };
    if m.is_dir() {
        fs::read_dir(p)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| tamaño(&e.path()))
            .sum()
    } else if m.is_file() {
        m.len()
    } else {
        0
    }
}

/// Busca sistemas Linux y Windows con su /home separado. macOS y particiones sueltas se ignoran.
/// Detecta instalaciones Linux y Windows con el entorno indicado.
///
/// # Errors
///
/// Si no puede consultarse o interpretarse el inventario de dispositivos.
pub fn detectar_en(e: &dyn Entorno) -> Result<Vec<Sistema>> {
    let todas = particiones(e)?;
    let mut v = vec![];
    for p in todas.iter().filter(|p| !p.montada) {
        let encontrado = con_montaje(e, p, |raiz| {
            Ok(match clasificar(raiz) {
                Some(Tipo::HomeLinux { .. }) | None => None,
                Some(tipo) => {
                    let home = home_de(raiz, &todas);
                    let datos: u64 = rutas_datos(raiz, &tipo)
                        .iter()
                        .map(|(o, _)| tamaño(o))
                        .sum();
                    Some((nombre_os(raiz, &tipo), home, tipo, datos))
                }
            })
        });
        match encontrado {
            Ok(Some((nombre, home, tipo, mut datos))) => {
                let mut usuarios = match &tipo {
                    Tipo::Windows { usuarios } => usuarios.clone(),
                    _ => vec![],
                };
                if let Some(h) = home.as_ref().filter(|h| !h.montada) {
                    if let Ok((us, d)) =
                        con_montaje(e, h, |r| Ok((self::usuarios(r, NO_USUARIOS), tamaño(r))))
                    {
                        usuarios = us;
                        datos += d;
                    }
                } else if matches!(tipo, Tipo::Linux { .. }) {
                    usuarios =
                        con_montaje(e, p, |r| Ok(self::usuarios(&r.join("home"), NO_USUARIOS)))?;
                }
                v.push(Sistema {
                    particion: p.clone(),
                    tipo,
                    nombre,
                    home_separado: home,
                    datos,
                    usuarios,
                });
            }
            Ok(None) => {}
            Err(err) => eprintln!("Omitido {}: {err:#}", p.dispositivo),
        }
    }
    Ok(v)
}
/// Imprime los sistemas detectados, en JSON si se solicita.
///
/// # Errors
///
/// Si el inventario de dispositivos no se puede consultar o interpretar.
pub fn detectar(json: bool) -> Result<()> {
    let v = detectar_en(&Real)?;
    if json {
        println!(
            "{}",
            serde_json::Value::Array(v.iter().map(Sistema::json).collect())
        );
        return Ok(());
    }
    for s in v {
        println!(
            "{}\t{}\t{}\t{} MiB de datos\t/home: {}",
            s.particion.dispositivo,
            s.particion.sistema_archivos,
            s.nombre,
            s.datos >> 20,
            s.home_separado.map_or("-".into(), |h| h.dispositivo)
        );
    }
    Ok(())
}

const WINDOWS: &[(&str, &str)] = &[
    ("Documentos", "Documentos"),
    ("Imágenes", "Imágenes"),
    ("Escritorio", "Escritorio"),
    ("Saved Games", "Partidas"),
    ("Juegos guardados", "Partidas"),
    ("AppData/Roaming", "AppData/Roaming"),
    ("Documents", "Documentos"),
    ("Pictures", "Imágenes"),
    ("Desktop", "Escritorio"),
    ("Downloads", "Descargas"),
    ("Music", "Música"),
    ("Videos", "Vídeos"),
    ("Favorites", "Favoritos"),
    (
        "AppData/Roaming/Mozilla/Firefox/Profiles",
        "Navegadores/Firefox",
    ),
    (
        "AppData/Local/Google/Chrome/User Data",
        "Navegadores/Chrome",
    ),
    ("AppData/Local/Microsoft/Edge/User Data", "Navegadores/Edge"),
    (
        "AppData/Local/BraveSoftware/Brave-Browser/User Data",
        "Navegadores/Brave",
    ),
    ("AppData/Roaming/Microsoft/Windows/Themes", "Fondos"),
];
fn rutas_datos(raiz: &Path, tipo: &Tipo) -> Vec<(PathBuf, PathBuf)> {
    match tipo {
        Tipo::Windows { usuarios } => usuarios
            .iter()
            .flat_map(|u| {
                WINDOWS.iter().filter_map(move |(o, d)| {
                    let mut ruta = hijo(raiz, "Users")
                        .or_else(|| hijo(raiz, "Usuarios"))?
                        .join(u);
                    for parte in o.split('/') {
                        ruta = hijo(&ruta, parte)?;
                    }
                    Some((ruta, Path::new("windows").join(u).join(d)))
                })
            })
            .collect(),
        Tipo::HomeLinux { usuarios } => usuarios
            .iter()
            .map(|u| (raiz.join(u), Path::new("home").join(u)))
            .collect(),
        Tipo::Linux { .. } => usuarios(&raiz.join("home"), &["lost+found"])
            .into_iter()
            .map(|u| (raiz.join("home").join(&u), Path::new("home").join(u)))
            .chain(
                ["root", "srv", "opt", "usr/local", "var/spool/cron", "etc"]
                    .into_iter()
                    .map(|p| {
                        (
                            raiz.join(p),
                            PathBuf::from(if p == "etc" { "sistema" } else { p }),
                        )
                    }),
            )
            .collect(),
    }
}
/// Paquetes o programas del sistema viejo con su equivalente Linux.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Programas {
    /// Paquetes de los repositorios de Arch.
    pub arch: BTreeSet<String>,
    /// Identificadores de Flatpak.
    pub flatpak: BTreeSet<String>,
    /// Aplicaciones que instalará forja-app.
    pub forja_app: BTreeSet<String>,
    /// Programas sin equivalente conocido.
    pub sin_equivalente: BTreeSet<String>,
}
const EQUIVALENCIAS: &[(&str, &str, &str)] = &[
    ("firefox", "arch", "firefox"),
    ("chrome", "flatpak", "com.google.Chrome"),
    ("edge", "flatpak", "com.microsoft.Edge"),
    ("brave", "flatpak", "com.brave.Browser"),
    ("vlc", "arch", "vlc"),
    ("videolan", "arch", "vlc"),
    ("gimp", "arch", "gimp"),
    ("inkscape", "arch", "inkscape"),
    ("libreoffice", "arch", "libreoffice-fresh"),
    (
        "microsoft office",
        "flatpak",
        "org.onlyoffice.desktopeditors",
    ),
    ("word", "flatpak", "org.onlyoffice.desktopeditors"),
    ("excel", "flatpak", "org.onlyoffice.desktopeditors"),
    ("thunderbird", "arch", "thunderbird"),
    ("outlook", "arch", "thunderbird"),
    ("7-zip", "arch", "7zip"),
    ("winrar", "arch", "7zip"),
    ("notepad++", "arch", "kate"),
    ("visual studio code", "flatpak", "com.visualstudio.code"),
    ("git", "arch", "git"),
    ("python", "arch", "python"),
    ("steam", "arch", "steam"),
    ("discord", "flatpak", "com.discordapp.Discord"),
    ("spotify", "flatpak", "com.spotify.Client"),
    ("zoom", "flatpak", "us.zoom.Zoom"),
    (
        "teams",
        "flatpak",
        "com.github.IsmaelMartinez.teams_for_linux",
    ),
    ("slack", "flatpak", "com.slack.Slack"),
    ("telegram", "flatpak", "org.telegram.desktop"),
    ("obs studio", "arch", "obs-studio"),
    ("audacity", "arch", "audacity"),
    ("blender", "arch", "blender"),
    ("krita", "arch", "krita"),
    ("putty", "arch", "openssh"),
    ("filezilla", "arch", "filezilla"),
    ("keepass", "arch", "keepassxc"),
    ("bitwarden", "flatpak", "com.bitwarden.desktop"),
    ("adobe acrobat", "arch", "okular"),
    ("anydesk", "flatpak", "com.anydesk.Anydesk"),
];
const RUIDO: &[&str] = &[
    "Common Files",
    "Windows Defender",
    "Windows NT",
    "WindowsApps",
    "Microsoft.NET",
    "Internet Explorer",
    "Uninstall",
    "Windows Mail",
    "Windows Media Player",
    "Windows Photo Viewer",
    "ModifiableWindowsApps",
    "Reference Assemblies",
    "MSBuild",
    "Microsoft Update Health Tools",
    "Windows Sidebar",
    "Windows Portable Devices",
    "Windows Security",
    "PackageManagement",
    "WindowsPowerShell",
    "Intel",
    "NVIDIA Corporation",
    "AMD",
    "Realtek",
    "Dell",
];
/// Clasifica un programa de Windows según los equivalentes conocidos en Forja.
pub fn traducir_windows(nombre: &str, p: &mut Programas) {
    let bajo = nombre.to_lowercase();
    if RUIDO.iter().any(|r| bajo.contains(&r.to_lowercase()))
        || bajo.contains("driver")
        || bajo.contains("redistributable")
        || bajo.contains("runtime")
    {
        return;
    }
    match EQUIVALENCIAS.iter().find(|(k, _, _)| bajo.contains(k)) {
        Some((_, "arch", v)) => {
            p.arch.insert((*v).into());
        }
        Some((_, _, v)) => {
            p.flatpak.insert((*v).into());
        }
        None => {
            p.sin_equivalente.insert(nombre.into());
        }
    }
}
fn flatpaks(raiz: &Path, tipo: &Tipo, destino: &mut BTreeSet<String>) {
    let mut bases = match tipo {
        Tipo::Linux { .. } => vec![PathBuf::from("var/lib/flatpak/app")],
        Tipo::HomeLinux { .. } => Vec::new(),
        Tipo::Windows { .. } => return,
    };
    for (src, id) in rutas_datos(raiz, tipo) {
        if id.starts_with("home") || id == Path::new("root") {
            if let Ok(hogar) = src.strip_prefix(raiz) {
                bases.push(hogar.join(".local/share/flatpak/app"));
            }
        }
    }
    for ruta in bases {
        if let Ok(dir) = seguro(raiz, &ruta) {
            destino.extend(usuarios_todos(&dir).into_iter().filter(|id| {
                id.contains('.')
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            }));
        }
    }
}
fn programas(raiz: &Path, tipo: &Tipo) -> Programas {
    let mut p = Programas::default();
    flatpaks(raiz, tipo, &mut p.flatpak);
    match tipo {
        Tipo::Windows { usuarios } => {
            let mut nombres = BTreeSet::new();
            for carpeta in ["Program Files", "Program Files (x86)"] {
                if let Some(d) = hijo(raiz, carpeta) {
                    nombres.extend(usuarios_todos(&d));
                }
            }
            let menus = std::iter::once(
                [
                    "ProgramData",
                    "Microsoft",
                    "Windows",
                    "Start Menu",
                    "Programs",
                ]
                .to_vec(),
            )
            .chain(usuarios.iter().map(|u| {
                vec![
                    "Users",
                    u.as_str(),
                    "AppData",
                    "Roaming",
                    "Microsoft",
                    "Windows",
                    "Start Menu",
                    "Programs",
                ]
            }));
            for partes in menus {
                let mut d = Some(raiz.to_owned());
                for x in partes {
                    d = d.and_then(|d| hijo(&d, x));
                }
                if let Some(d) = d {
                    accesos(&d, &mut nombres, 0);
                }
            }
            for n in nombres {
                traducir_windows(&n, &mut p);
            }
        }
        Tipo::Linux { gestor, distro } => {
            let explicitos = match gestor.as_str() {
                "pacman" => pacman(raiz),
                "apt" => apt(raiz),
                _ => {
                    p.sin_equivalente.insert(format!("Paquetes {gestor} de {distro}: usa forja-migrar exportar en el sistema viejo"));
                    vec![]
                }
            };
            for n in explicitos {
                if n.contains("ucode")
                    || n.contains("microcode")
                    || n.contains("nvidia")
                    || n.starts_with("linux")
                    || n.starts_with("firmware")
                {
                    continue;
                }
                if gestor == "pacman" {
                    p.arch.insert(n);
                } else if let Some((_, _, v)) = EQUIVALENCIAS
                    .iter()
                    .find(|(k, t, _)| *t == "arch" && *k == n)
                {
                    p.arch.insert((*v).into());
                } else {
                    p.forja_app.insert(n);
                }
            }
        }
        Tipo::HomeLinux { .. } => {}
    }
    p
}
fn usuarios_todos(d: &Path) -> Vec<String> {
    usuarios(d, &[])
}
fn accesos(d: &Path, v: &mut BTreeSet<String>, nivel: u8) {
    if nivel > 3 {
        return;
    }
    for e in fs::read_dir(d).into_iter().flatten().flatten() {
        let ruta = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            accesos(&ruta, v, nivel + 1);
        } else if ruta
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("lnk"))
        {
            if let Some(s) = ruta.file_stem().and_then(|s| s.to_str()) {
                v.insert(s.into());
            }
        }
    }
}
fn pacman(raiz: &Path) -> Vec<String> {
    let mut v = vec![];
    for e in fs::read_dir(raiz.join("var/lib/pacman/local"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let Ok(desc) = fs::read_to_string(e.path().join("desc")) else {
            continue;
        };
        let mut lineas = desc.lines();
        let (mut nombre, mut dependencia) = (None, false);
        while let Some(l) = lineas.next() {
            match l {
                "%NAME%" => nombre = lineas.next(),
                "%REASON%" => dependencia = lineas.next() == Some("1"),
                _ => {}
            }
        }
        if let Some(n) = nombre.filter(|_| !dependencia) {
            v.push(n.to_owned());
        }
    }
    v.sort();
    v
}
fn apt(raiz: &Path) -> Vec<String> {
    let automaticos: BTreeSet<String> =
        fs::read_to_string(raiz.join("var/lib/apt/extended_states"))
            .unwrap_or_default()
            .split("\n\n")
            .filter(|b| b.contains("Auto-Installed: 1"))
            .filter_map(|b| b.lines().find_map(|l| l.strip_prefix("Package: ")))
            .map(String::from)
            .collect();
    let mut v: Vec<String> = fs::read_to_string(raiz.join("var/lib/dpkg/status"))
        .unwrap_or_default()
        .split("\n\n")
        .filter(|b| {
            b.contains("Status: install ok installed")
                && !b.contains("Priority: required")
                && !b.contains("Priority: important")
        })
        .filter_map(|b| b.lines().find_map(|l| l.strip_prefix("Package: ")))
        .filter(|p| !automaticos.contains(*p))
        .map(String::from)
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Dónde guardar los datos mientras se instala.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Estrategia {
    /// Reutiliza la partición de hogares existente.
    ConservarHome {
        /// Dispositivo de la partición de hogares.
        particion: String,
    },
    /// Libera espacio y copia los datos en el mismo disco.
    EncogerYCopiar {
        /// Bytes que deben copiarse.
        bytes: u64,
    },
    /// Copia los datos a un dispositivo externo.
    Usb {
        /// Punto de montaje del dispositivo externo.
        destino: PathBuf,
    },
    /// Conserva el sistema anterior e instala en otro espacio.
    InstalarAlLado,
}
/// Elige en orden: /home separado, espacio liberable, USB y, si nada cabe, instalación paralela.
#[must_use]
pub fn planificar(
    sistema: &Sistema,
    home_separado: Option<&Particion>,
    liberable: u64,
    usb: Option<(&Path, u64)>,
) -> Estrategia {
    let necesario = sistema.datos + sistema.datos / 10 + (64 << 20);
    if let Some(h) = home_separado {
        return Estrategia::ConservarHome {
            particion: h.dispositivo.clone(),
        };
    }
    if liberable >= necesario {
        return Estrategia::EncogerYCopiar { bytes: necesario };
    }
    match usb {
        Some((p, libre)) if libre >= necesario => Estrategia::Usb {
            destino: p.to_owned(),
        },
        _ => Estrategia::InstalarAlLado,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// Archivo del rescate descrito por ruta relativa, tamaño y huella.
pub struct Entrada {
    /// Ruta relativa al directorio de rescate.
    pub ruta: PathBuf,
    /// Huella SHA-256 del contenido.
    pub sha256: [u8; 32],
    /// Tamaño en bytes.
    pub bytes: u64,
}
/// Resultado de un rescate. Solo [`verificar`] lo marca como verificado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Informe {
    /// Estimación previa al rescate.
    pub plan: Plan,
    /// Sistema de origen.
    pub sistema: Tipo,
    /// Directorio que contiene la copia.
    pub destino: PathBuf,
    /// Archivos copiados.
    pub entradas: Vec<Entrada>,
    /// Programas inventariados.
    pub programas: Programas,
    /// Elementos no copiados y su motivo.
    pub omitidos: Vec<String>,
    origen: String,
    verificado: bool,
}
impl Informe {
    #[must_use]
    /// Indica si se verificó el contenido copiado.
    pub fn verificado(&self) -> bool {
        self.verificado
    }
    #[must_use]
    /// Suma los tamaños de los archivos copiados.
    pub fn bytes(&self) -> u64 {
        self.entradas.iter().map(|e| e.bytes).sum()
    }
}

fn seguro(base: &Path, rel: &Path) -> Result<PathBuf> {
    ensure!(
        !base.ancestors().any(Path::is_symlink),
        "Enlace en ruta base"
    );
    let mut r = base.to_owned();
    for c in rel.components() {
        ensure!(
            matches!(c, Component::Normal(_)),
            "Ruta inválida {}",
            rel.display()
        );
        r.push(c);
        ensure!(!r.is_symlink(), "Enlace en destino {}", r.display());
    }
    Ok(r)
}
fn copiar_arbol(
    origen: &Path,
    destino: &Path,
    rel: &Path,
    informe: &mut Informe,
    reglas: &Reglas,
    prefijo: &Path,
    originales: &paquetes::Originales,
) -> Result<()> {
    let actual = origen.join(rel);
    let entradas = match fs::read_dir(&actual) {
        Ok(e) => e,
        Err(e) => {
            informe.omitidos.push(format!("{}: {e}", actual.display()));
            return Ok(());
        }
    };
    let dir = seguro(destino, rel)?;
    fs::create_dir_all(&dir)?;
    let modo = actual
        .metadata()
        .map_or(0o700, |m| m.permissions().mode() & 0o777)
        | 0o700;
    fs::set_permissions(&dir, fs::Permissions::from_mode(modo))?;
    let mut lista: Vec<_> = entradas.collect::<std::io::Result<_>>()?;
    lista.sort_by_key(std::fs::DirEntry::file_name);
    for e in lista {
        let r = rel.join(e.file_name());
        if !reglas.seleccionar(prefijo, &r, &e.path(), originales)
            && (reglas.incluir.is_empty() || !e.file_type()?.is_dir())
        {
            continue;
        }
        let tipo = e.file_type()?;
        if tipo.is_dir() {
            copiar_arbol(origen, destino, &r, informe, reglas, prefijo, originales)?;
            continue;
        }
        if !tipo.is_file() {
            informe
                .omitidos
                .push(format!("No regular: {}", e.path().display()));
            continue;
        }
        let mut f = match fs::OpenOptions::new()
            .read(true)
            .custom_flags(0o400_000)
            .open(e.path())
        {
            Ok(f) => f,
            Err(err) => {
                informe
                    .omitidos
                    .push(format!("{}: {err}", e.path().display()));
                continue;
            }
        };
        let modo = f.metadata()?.permissions().mode() & 0o777;
        let ruta = seguro(destino, &r)?;
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&ruta)
            .with_context(|| format!("Ya existe {}", ruta.display()))?;
        let mut hash = Sha256::new();
        let mut buf = vec![0; 1 << 20];
        let mut bytes = 0;
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
            out.write_all(&buf[..n])?;
            bytes += n as u64;
        }
        out.sync_all()?;
        fs::set_permissions(&ruta, fs::Permissions::from_mode(modo))?;
        informe.entradas.push(Entrada {
            ruta: ruta.strip_prefix(&informe.destino)?.to_owned(),
            sha256: hash.finalize().into(),
            bytes,
        });
    }
    Ok(())
}
fn hash(p: &Path) -> Result<[u8; 32]> {
    let mut f = fs::File::open(p)?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h)?;
    Ok(h.finalize().into())
}
fn hex(suma: &[u8; 32]) -> String {
    suma.iter()
        .fold(String::with_capacity(64), |mut texto, byte| {
            write!(texto, "{byte:02x}").expect("escribir en String no falla");
            texto
        })
}

/// Nombre del inventario de hashes dentro del directorio de rescate.
pub const MANIFIESTO: &str = "MANIFIESTO.sha256";
/// Relee el destino y comprueba cada SHA-256. Sin esto no se autoriza formatear.
/// Comprueba los archivos y registra sus huellas en el manifiesto.
///
/// # Errors
///
/// Si falta un archivo, su hash no coincide o no se puede guardar el manifiesto.
pub fn verificar(informe: &mut Informe) -> Result<()> {
    informe.verificado = false;
    for e in &informe.entradas {
        ensure!(
            hash(&seguro(&informe.destino, &e.ruta)?)? == e.sha256,
            "Hash distinto en {}",
            e.ruta.display()
        );
    }
    let mut manifiesto = String::new();
    for e in &informe.entradas {
        let nombre = e
            .ruta
            .to_str()
            .context("Nombre no representable en el manifiesto")?;
        ensure!(
            !nombre.contains(['\r', '\n']),
            "Salto de línea en nombre de archivo"
        );
        writeln!(manifiesto, "{}  {nombre}", hex(&e.sha256))?;
    }
    let ruta = seguro(&informe.destino, Path::new(MANIFIESTO))?;
    let mut tmp = tempfile::NamedTempFile::new_in(&informe.destino)?;
    tmp.write_all(manifiesto.as_bytes())?;
    tmp.as_file().sync_all()?;
    tmp.persist(ruta)?;
    informe.verificado = true;
    Ok(())
}

/// Comprueba un directorio rescatado contra su MANIFIESTO.sha256.
/// Devuelve el número de entradas verificadas en un directorio.
///
/// # Errors
///
/// Si el manifiesto o algún archivo no es válido o no puede leerse.
pub fn verificar_directorio(dir: &Path) -> Result<usize> {
    Ok(entradas_verificadas(dir)?.len())
}

/// Devuelve las entradas comprobadas para no tener que reabrir el manifiesto.
/// Lee el manifiesto y comprueba el hash de cada archivo antes de devolverlo.
///
/// # Errors
///
/// Si una ruta no es segura, el manifiesto es inválido o los hashes no coinciden.
pub fn entradas_verificadas(dir: &Path) -> Result<Vec<Entrada>> {
    let texto = fs::read_to_string(seguro(dir, Path::new(MANIFIESTO))?)
        .with_context(|| format!("Falta {MANIFIESTO}"))?;
    let mut entradas = Vec::new();
    for l in texto.lines() {
        let (suma, ruta) = l.split_once("  ").context("Manifiesto inválido")?;
        ensure!(suma.len() == 64, "Hash inválido");
        let ruta_local = seguro(dir, Path::new(ruta))?;
        let meta = ruta_local.symlink_metadata()?;
        ensure!(meta.is_file(), "Entrada no regular: {ruta}");
        let sha256 = hash(&ruta_local)?;
        let calculado = hex(&sha256);
        ensure!(calculado == suma, "Hash distinto en {ruta}");
        entradas.push(Entrada {
            ruta: ruta.into(),
            sha256,
            bytes: meta.len(),
        });
    }
    ensure!(!entradas.is_empty(), "Manifiesto vacío");
    Ok(entradas)
}
fn copiar_datos(
    raiz: &Path,
    tipo: &Tipo,
    destino: &Path,
    informe: &mut Informe,
    reglas: &Reglas,
) -> Result<()> {
    let originales = paquetes::Originales::leer(raiz);
    for (o, d) in rutas_datos(raiz, tipo) {
        let Ok(o) = seguro(raiz, o.strip_prefix(raiz)?) else {
            informe
                .omitidos
                .push(format!("Enlace en origen: {}", o.display()));
            continue;
        };
        if o.is_dir() {
            let dst = seguro(destino, &d)?;
            ensure!(!dst.exists(), "Destino duplicado {}", d.display());
            copiar_arbol(&o, &dst, Path::new(""), informe, reglas, &d, &originales)?;
        }
    }
    Ok(())
}
fn guardar(destino: &Path, nombre: &str, datos: &[u8], informe: &mut Informe) -> Result<()> {
    let ruta = seguro(destino, Path::new(nombre))?;
    fs::create_dir_all(ruta.parent().context("ruta")?)?;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&ruta)?;
    f.write_all(datos)?;
    f.sync_all()?;
    informe.entradas.push(Entrada {
        ruta: nombre.into(),
        sha256: Sha256::digest(datos).into(),
        bytes: datos.len() as u64,
    });
    Ok(())
}

/// Monta `origen` (y su /home separado) en solo lectura, copia y verifica.
/// Error = abortar: no se ha tocado el disco de origen. Con `simular` solo analiza.
/// Copia archivos e inventario sin modificar la partición de origen.
///
/// # Errors
///
/// Si no se reconoce el origen o no se puede copiar o verificar el rescate.
pub fn rescatar_en(
    e: &dyn Entorno,
    origen: &str,
    destino: &Path,
    simular: bool,
) -> Result<Informe> {
    rescatar_con(e, origen, destino, simular, &Reglas::default(), false)
}
#[expect(
    clippy::too_many_lines,
    reason = "mantiene explícito el orden de validación, copia y comprobación del rescate"
)]
fn rescatar_con(
    e: &dyn Entorno,
    origen: &str,
    destino: &Path,
    simular: bool,
    reglas: &Reglas,
    json: bool,
) -> Result<Informe> {
    let todas = particiones(e)?;
    let p = todas
        .iter()
        .find(|p| p.dispositivo == origen || (!p.uuid.is_empty() && p.uuid == origen))
        .with_context(|| format!("No se encontró la partición {origen}"))?
        .clone();
    ensure!(
        !p.montada,
        "{origen} está montada: desmóntala antes del rescate"
    );
    if !simular {
        ensure!(
            !destino.ancestors().any(Path::is_symlink),
            "Enlace en destino"
        );
        fs::create_dir_all(destino)?;
    }
    let destino = if simular {
        destino.to_owned()
    } else {
        destino.canonicalize()?
    };
    if !simular {
        ensure!(
            fs::read_dir(&destino)?.next().is_none(),
            "El destino {} debe estar vacío",
            destino.display()
        );
        fs::set_permissions(&destino, fs::Permissions::from_mode(0o700))?;
    }
    let (tipo, programas, home, nombre) = con_montaje(e, &p, |raiz| {
        ensure!(
            simular || !destino.starts_with(raiz.canonicalize()?),
            "El destino está dentro del origen"
        );
        let Some(tipo @ (Tipo::Linux { .. } | Tipo::Windows { .. })) = clasificar(raiz) else {
            bail!("{origen} no contiene un sistema Linux o Windows");
        };
        Ok((
            tipo.clone(),
            programas(raiz, &tipo),
            home_de(raiz, &todas),
            nombre_os(raiz, &tipo),
        ))
    })?;
    let mut plan = Plan::default();
    plan::analizar_disco(e, origen, reglas, &mut plan)?;
    if !json {
        eprintln!("{plan}");
    }
    let mut informe = Informe {
        plan,
        sistema: tipo.clone(),
        origen: p.dispositivo.clone(),
        destino: destino.clone(),
        entradas: vec![],
        programas,
        omitidos: vec![],
        verificado: false,
    };
    if simular {
        informe.omitidos.push("Simulación: no se copió nada".into());
        return Ok(informe);
    }
    con_montaje(e, &p, |raiz| {
        copiar_datos(raiz, &tipo, &destino, &mut informe, reglas)?;
        Ok(())
    })?;
    if let Some(h) = home.as_ref() {
        ensure!(
            !h.montada,
            "El /home separado {} está montado",
            h.dispositivo
        );
        con_montaje(e, h, |raiz| {
            ensure!(
                !destino.starts_with(raiz.canonicalize()?),
                "El destino está dentro del /home de origen"
            );
            let hogar = Tipo::HomeLinux {
                usuarios: usuarios(raiz, NO_USUARIOS),
            };
            flatpaks(raiz, &hogar, &mut informe.programas.flatpak);
            copiar_datos(raiz, &hogar, &destino, &mut informe, reglas)
        })?;
    }
    let mut texto = String::new();
    for (k, v) in [
        ("arch", &informe.programas.arch),
        ("flatpak", &informe.programas.flatpak),
        ("forja-app", &informe.programas.forja_app),
        ("sin-equivalente", &informe.programas.sin_equivalente),
    ] {
        for n in v {
            writeln!(texto, "{k}\t{n}")?;
        }
    }
    guardar(&destino, "programas.tsv", texto.as_bytes(), &mut informe)?;
    let json = serde_json::json!({"origen": p.dispositivo, "uuid": p.uuid, "nombre": nombre, "tipo": if matches!(tipo, Tipo::Windows { .. }) { "windows" } else { "linux" }, "home_separado": home.map(|h| h.dispositivo),
        "archivos": informe.entradas.len() + 1, "bytes": informe.bytes(), "omitidos": informe.omitidos,
        "programas": {"arch": informe.programas.arch, "flatpak": informe.programas.flatpak, "forja_app": informe.programas.forja_app, "sin_equivalente": informe.programas.sin_equivalente}});
    guardar(
        &destino,
        "rescate.json",
        serde_json::to_string_pretty(&json)?.as_bytes(),
        &mut informe,
    )?;
    verificar(&mut informe)?;
    ensure!(
        verificar_directorio(&destino)? == informe.entradas.len(),
        "Manifiesto incompleto"
    );
    Ok(informe)
}
/// Ejecuta o simula un rescate y muestra el resultado.
///
/// # Errors
///
/// Si el origen no aparece o el rescate no puede completarse y verificarse.
pub fn rescatar(origen: &str, destino: &Path, json: bool, simular: bool) -> Result<()> {
    rescatar_reglas(origen, destino, json, simular, &Reglas::default())
}
/// # Errors
/// Falla si no se puede montar, copiar o verificar el origen.
pub fn rescatar_reglas(
    origen: &str,
    destino: &Path,
    json: bool,
    simular: bool,
    reglas: &Reglas,
) -> Result<()> {
    let i = rescatar_con(&Real, origen, destino, simular, reglas, json)?;
    if json {
        println!(
            "{}",
            serde_json::json!({"plan":i.plan,"verificado": i.verificado(), "simulado": simular, "archivos": i.entradas.len(), "bytes": i.bytes(), "destino": i.destino, "omitidos": i.omitidos})
        );
        return Ok(());
    }
    println!(
        "{} {} archivos ({} MiB) en {}",
        if simular {
            "Se copiarían"
        } else {
            "Copiados y verificados"
        },
        i.entradas.len(),
        i.bytes() >> 20,
        i.destino.display()
    );
    for (k, v) in [
        ("pacman", &i.programas.arch),
        ("flatpak", &i.programas.flatpak),
        ("forja-app", &i.programas.forja_app),
        ("sin equivalente", &i.programas.sin_equivalente),
    ] {
        if !v.is_empty() {
            println!("{k}: {}", v.iter().cloned().collect::<Vec<_>>().join(", "));
        }
    }
    for o in &i.omitidos {
        println!("Omitido: {o}");
    }
    Ok(())
}

/// Prueba de que una copia verificada existe. Solo se obtiene con [`autorizar_formateo`].
#[derive(Debug)]
#[non_exhaustive]
pub struct PermisoFormateo {
    /// Dispositivo autorizado para formatear.
    pub particion: String,
}
/// Regla dura: vuelve a comprobar todos los hashes justo antes de formatear.
/// Valida nuevamente el rescate y confirma que corresponde a la partición pedida.
///
/// # Errors
///
/// Si la partición no coincide o la verificación falla.
pub fn autorizar_formateo(informe: &mut Informe, particion: &str) -> Result<PermisoFormateo> {
    ensure!(
        informe.verificado,
        "Copia sin verificar: no se puede formatear"
    );
    ensure!(
        particion == informe.origen,
        "La copia pertenece a otra partición"
    );
    if let Err(e) = verificar(informe) {
        informe.verificado = false;
        return Err(e.context("Verificación fallida: no se formatea"));
    }
    ensure!(!informe.entradas.is_empty(), "Copia vacía: no se formatea");
    Ok(PermisoFormateo {
        particion: particion.into(),
    })
}

#[cfg(test)]
mod pruebas_rescate;
