use crate::sistema::{datos, hogar, Entorno, Orden};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub const CFG: &str = "/var/lib/waydroid/waydroid.cfg";
pub const BASE_PROP: &str = "/var/lib/waydroid/waydroid_base.prop";
const PAQUETES: &[&str] = &[
    "waydroid",
    "python-pyclip",
    "wl-clipboard",
    "android-tools",
    "unzip",
    "cage",
];
const PROPIEDADES: &[(&str, &str)] = &[
    ("persist.waydroid.multi_windows", "true"),
    ("persist.waydroid.cursor_on_subsurface", "true"),
];
const MIMES: &[&str] = &[
    "application/vnd.android.package-archive",
    "application/x-xapk",
    "application/x-apks",
];

fn priv_orden(e: &impl Entorno, partes: &[&str]) -> Orden {
    let mut v = Vec::new();
    if !e.es_root() {
        v.extend(["sudo", "-n"]);
    }
    v.extend_from_slice(partes);
    Orden::de(&v)
}

fn existe(e: &mut impl Entorno, programa: &str) -> bool {
    e.consultar(&Orden::de(&[
        "sh",
        "-c",
        "command -v \"$1\"",
        "sh",
        programa,
    ]))
    .is_some()
}

pub fn traduccion_para(cpuinfo: &str) -> Option<&'static str> {
    let vendor = cpuinfo
        .lines()
        .find(|l| l.starts_with("vendor_id"))?
        .split(':')
        .nth(1)?
        .trim();
    match vendor {
        "GenuineIntel" => Some("libhoudini"),
        "AuthenticAMD" => Some("libndk"),
        _ => None,
    }
}

/// Inserta o actualiza claves en la sección [properties] de waydroid.cfg.
pub fn fijar_propiedades(cfg: &str, props: &[(&str, &str)]) -> String {
    let mut lineas: Vec<String> = cfg.lines().map(str::to_owned).collect();
    let inicio = if let Some(i) = lineas.iter().position(|l| l.trim() == "[properties]") {
        i
    } else {
        if lineas.last().is_some_and(|l| !l.trim().is_empty()) {
            lineas.push(String::new());
        }
        lineas.push("[properties]".into());
        lineas.len() - 1
    };
    for (clave, valor) in props {
        let fin = lineas[inicio + 1..]
            .iter()
            .position(|l| l.trim_start().starts_with('['))
            .map_or(lineas.len(), |p| inicio + 1 + p);
        let nueva = format!("{clave} = {valor}");
        match (inicio + 1..fin).find(|&i| {
            lineas[i]
                .split('=')
                .next()
                .is_some_and(|k| k.trim() == *clave)
        }) {
            Some(i) => lineas[i] = nueva,
            None => lineas.insert(fin, nueva),
        }
    }
    let mut s = lineas.join("\n");
    s.push('\n');
    s
}

fn tipo_sistema(cfg: &str) -> Option<String> {
    cfg.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "system_type").then(|| v.trim().to_owned())
    })
}

pub fn preparar(e: &mut impl Entorno, google_play: bool) -> Result<()> {
    if !existe(e, "waydroid") {
        let mut orden = vec!["pacman", "-S", "--needed", "--noconfirm"];
        orden.extend_from_slice(PAQUETES);
        let pacman = priv_orden(e, &orden);
        if e.ejecutar(&pacman).is_err() {
            if e.es_root() {
                bail!("Falló pacman: no se ejecutan ayudantes de AUR como root");
            }
            let aur = ["paru", "yay"]
                .into_iter()
                .find(|a| existe(e, a))
                .context("waydroid no está en los repositorios y no hay paru ni yay")?;
            let mut v = vec![aur, "-S", "--needed"];
            v.extend_from_slice(PAQUETES);
            e.ejecutar(&Orden::de(&v))?;
        }
    }

    let objetivo = if google_play { "GAPPS" } else { "VANILLA" };
    let cfg = e.leer(CFG);
    let reiniciar = match cfg.as_deref().and_then(tipo_sistema) {
        None => Some(false),
        Some(t) if google_play && !t.eq_ignore_ascii_case("GAPPS") => Some(true),
        Some(_) => None,
    };
    if let Some(forzar) = reiniciar {
        let mut v = vec!["waydroid", "init", "-s", objetivo];
        if forzar {
            v.push("-f");
        }
        e.ejecutar(&priv_orden(e, &v))?;
    }

    let cfg = e.leer(CFG).unwrap_or_default();
    let nuevo = fijar_propiedades(&cfg, PROPIEDADES);
    if nuevo != cfg {
        e.escribir_sistema(CFG, &nuevo)?;
        e.ejecutar(&priv_orden(e, &["waydroid", "upgrade", "--offline"]))?;
    }

    let ya = e.leer(BASE_PROP).is_some_and(|p| {
        p.lines()
            .any(|l| l.starts_with("ro.dalvik.vm.native.bridge=") && !l.ends_with("=0"))
    });
    if !ya {
        match e.leer("/proc/cpuinfo").as_deref().and_then(traduccion_para) {
            None => eprintln!("CPU desconocida: se omite la traducción ARM"),
            Some(lib) => {
                asegurar_extras(e)?;
                e.ejecutar(&priv_orden(e, &["waydroid-extras", "install", lib]))?;
            }
        }
    }

    if !e.es_root() {
        if e.var("WAYLAND_DISPLAY").is_none() {
            eprintln!("Aviso: no hay sesión Wayland. `forja-android abrir` usará cage en X11.");
        }
        registrar_mime(e)?;
    }
    println!("Android listo ({objetivo}).");
    Ok(())
}

/// No ejecuta código de un repositorio flotante con privilegios del sistema.
pub fn asegurar_extras(e: &mut impl Entorno) -> Result<()> {
    if existe(e, "waydroid-extras") {
        return Ok(());
    }
    if !e.es_root() {
        if let Some(aur) = ["paru", "yay"].into_iter().find(|a| existe(e, a)) {
            return e.ejecutar(&Orden::de(&[aur, "-S", "--needed", "waydroid-script-git"]));
        }
    }
    bail!("Instala waydroid-extras desde una fuente de confianza para activar la traducción ARM")
}

pub fn registrar_mime(e: &mut impl Entorno) -> Result<()> {
    let base = datos(e)?;
    let xml = base.join("mime/packages/forja-android.xml");
    let contenido = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<mime-info xmlns=\"http://www.freedesktop.org/standards/shared-mime-info\">\n\
  <mime-type type=\"application/x-xapk\"><comment>Paquete XAPK</comment><glob pattern=\"*.xapk\"/></mime-type>\n\
  <mime-type type=\"application/x-apks\"><comment>Paquete APKS</comment><glob pattern=\"*.apks\"/></mime-type>\n\
</mime-info>\n";
    let desktop = base.join("applications/forja-android-instalador.desktop");
    let entrada = format!(
        "[Desktop Entry]\nType=Application\nName=Instalar app Android\nExec=forja-android instalar %f\n\
Icon=android\nNoDisplay=true\nMimeType={};\n",
        MIMES.join(";")
    );
    escribir_si_cambia(&xml, contenido)?;
    escribir_si_cambia(&desktop, &entrada)?;
    let mime_dir = base.join("mime");
    let _ = e.consultar(&Orden::de(&[
        "update-mime-database",
        &mime_dir.to_string_lossy(),
    ]));
    let mut v = vec!["xdg-mime", "default", "forja-android-instalador.desktop"];
    v.extend_from_slice(MIMES);
    let _ = e.consultar(&Orden::de(&v));
    Ok(())
}

fn escribir_si_cambia(ruta: &Path, contenido: &str) -> Result<()> {
    use std::io::Write;
    if fs::read_to_string(ruta).ok().as_deref() == Some(contenido) {
        return Ok(());
    }
    let dir = ruta.parent().context("ruta sin padre")?;
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(contenido.as_bytes())?;
    tmp.persist(ruta)?;
    Ok(())
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Registro {
    #[serde(default)]
    pub apps: BTreeMap<String, App>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct App {
    pub nombre: String,
    pub origen: String,
}

fn ruta_registro(e: &impl Entorno) -> Result<PathBuf> {
    Ok(datos(e)?.join("forja-android/apps.toml"))
}

pub fn cargar(e: &impl Entorno) -> Result<Registro> {
    match fs::read_to_string(ruta_registro(e)?) {
        Ok(t) => toml::from_str(&t).context("registro de forja-android corrupto"),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Registro::default()),
        Err(err) => Err(err.into()),
    }
}

fn guardar(e: &impl Entorno, r: &Registro) -> Result<()> {
    escribir_si_cambia(&ruta_registro(e)?, &toml::to_string(r)?)
}

fn paquetes_android(e: &mut impl Entorno, destino: &str) -> Vec<String> {
    e.consultar(&Orden::de(&[
        "adb", "-s", destino, "shell", "pm", "list", "packages",
    ]))
    .unwrap_or_default()
    .lines()
    .filter_map(|l| l.trim().strip_prefix("package:").map(str::to_owned))
    .collect()
}

fn ip_waydroid(e: &mut impl Entorno) -> Result<String> {
    let estado = e
        .consultar(&Orden::de(&["waydroid", "status"]))
        .unwrap_or_default();
    if !estado
        .lines()
        .any(|l| l.starts_with("Session:") && l.contains("RUNNING"))
    {
        e.ejecutar(&Orden::de(&[
            "sh",
            "-c",
            "waydroid session start >/dev/null 2>&1 &",
        ]))?;
        e.ejecutar(&Orden::de(&["sh", "-c",
            "for i in $(seq 60); do waydroid status | grep -q 'Session:.*RUNNING' && exit 0; sleep 1; done; exit 1"]))?;
    }
    let estado = e
        .consultar(&Orden::de(&["waydroid", "status"]))
        .unwrap_or_default();
    estado
        .lines()
        .find_map(|l| l.strip_prefix("IP address:").map(|ip| ip.trim().to_owned()))
        .filter(|ip| !ip.is_empty() && ip != "UNKNOWN")
        .context("Waydroid no informa de una IP; ¿se ejecutó `forja-android preparar`?")
}

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "aapt reporta rutas de miembros ZIP sensibles a mayúsculas"
)]
fn badging(e: &mut impl Entorno, apk: &str) -> (Option<String>, Option<String>, Option<String>) {
    let Some(salida) = e.consultar(&Orden::de(&["aapt", "dump", "badging", apk])) else {
        return (None, None, None);
    };
    let entre = |l: &str, pre: &str| {
        l.strip_prefix(pre)
            .and_then(|r| r.split('\'').next())
            .map(str::to_owned)
    };
    let pkg = salida.lines().find_map(|l| entre(l, "package: name='"));
    let nombre = salida.lines().find_map(|l| entre(l, "application-label:'"));
    let icono = salida
        .lines()
        .filter(|l| l.starts_with("application-icon-"))
        .filter_map(|l| {
            l.split_once(":'")
                .and_then(|(_, r)| r.strip_suffix('\''))
                .map(str::to_owned)
        })
        .rfind(|r| r.ends_with(".png"));
    (pkg, nombre, icono)
}

fn validar_paquete(pkg: &str) -> Result<()> {
    if !pkg.split('.').all(|parte| {
        parte.starts_with(|c: char| c.is_ascii_alphabetic())
            && parte
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    }) {
        bail!("Identificador de paquete Android inválido");
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "mantiene juntas la validación del paquete, la extracción y el registro del lanzador"
)]
pub fn instalar(e: &mut impl Entorno, archivo: &Path) -> Result<String> {
    let archivo =
        fs::canonicalize(archivo).with_context(|| format!("No existe {}", archivo.display()))?;
    let ext = archivo
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let tmp = tempfile::tempdir()?;
    let ruta = archivo.to_string_lossy().into_owned();
    let apks: Vec<String> = match ext.as_str() {
        "apk" => vec![ruta.clone()],
        "xapk" | "apks" => {
            e.ejecutar(&Orden::de(&[
                "unzip",
                "-qo",
                &ruta,
                "*.apk",
                "-d",
                &tmp.path().to_string_lossy(),
            ]))?;
            let mut v: Vec<String> = fs::read_dir(tmp.path())?
                .filter_map(std::result::Result::ok)
                .map(|d| d.path())
                .filter(|p| {
                    p.extension().is_some_and(|x| x == "apk")
                        && p.symlink_metadata().is_ok_and(|m| m.is_file())
                })
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            v.sort_by_key(|p| (!p.contains("base"), p.clone()));
            if v.is_empty() {
                bail!("{} no contiene ningún .apk", archivo.display());
            }
            v
        }
        _ => bail!("Formato no soportado: usa .apk, .xapk o .apks"),
    };
    let (pkg_aapt, nombre_aapt, icono_apk) = badging(e, &apks[0]);

    if let Some(pkg) = &pkg_aapt {
        validar_paquete(pkg)?;
    }
    let ip: std::net::Ipv4Addr = ip_waydroid(e)?.parse()?;
    let destino = format!("{ip}:5555");
    let _ = e.consultar(&Orden::de(&["adb", "connect", &destino]));
    let antes = paquetes_android(e, &destino);
    let mut orden = vec!["adb", "-s", &destino, "install-multiple", "-r"];
    orden.extend(apks.iter().map(String::as_str));
    if apks.len() == 1 {
        orden[3] = "install";
    }
    e.ejecutar(&Orden::de(&orden))?;
    let pkg = match pkg_aapt {
        Some(p) => p,
        None => paquetes_android(e, &destino)
            .into_iter()
            .find(|p| !antes.contains(p))
            .context("No se pudo averiguar el paquete instalado")?,
    };
    validar_paquete(&pkg)?;
    let nombre = nombre_aapt.unwrap_or_else(|| {
        archivo
            .file_stem()
            .map_or(pkg.clone(), |s| s.to_string_lossy().into_owned())
    });

    let nombre = nombre.replace(char::is_control, " ");
    let base = datos(e)?;
    let icono_dir = base.join("icons/hicolor/192x192/apps");
    let icono = format!("forja-android-{pkg}");
    let icono_valor = if let Some(dentro) = icono_apk {
        let dir = tmp.path().join("icono");
        e.ejecutar(&Orden::de(&[
            "unzip",
            "-qoj",
            &apks[0],
            &dentro,
            "-d",
            &dir.to_string_lossy(),
        ]))?;
        let png = dir.join(Path::new(&dentro).file_name().context("icono sin nombre")?);
        fs::create_dir_all(&icono_dir)?;
        if !png.symlink_metadata()?.is_file() {
            bail!("Icono no regular");
        }
        let mut tmp = tempfile::NamedTempFile::new_in(&icono_dir)?;
        std::io::copy(&mut fs::File::open(png)?, &mut tmp)?;
        tmp.persist(icono_dir.join(format!("{icono}.png")))?;
        icono.clone()
    } else {
        let propio = base.join(format!("waydroid/data/icons/{pkg}.png"));
        if propio.exists() {
            propio.to_string_lossy().into_owned()
        } else {
            "android".into()
        }
    };
    let desktop = base.join(format!("applications/forja-android-{pkg}.desktop"));
    escribir_si_cambia(&desktop, &format!(
        "[Desktop Entry]\nType=Application\nName={nombre}\nExec=forja-android abrir {pkg}\nIcon={icono_valor}\n\
Categories=X-Android;\nStartupWMClass={pkg}\n"
    ))?;
    registrar_mime(e)?;
    let mut r = cargar(e)?;
    r.apps.insert(
        pkg.clone(),
        App {
            nombre,
            origen: ruta,
        },
    );
    guardar(e, &r)?;
    println!("Instalada {pkg}");
    Ok(pkg)
}

pub fn quitar(e: &mut impl Entorno, pkg: &str) -> Result<()> {
    validar_paquete(pkg)?;
    let mut r = cargar(e)?;
    if r.apps.remove(pkg).is_none() {
        bail!("{pkg} no fue instalada con forja-android");
    }
    e.ejecutar(&Orden::de(&["waydroid", "app", "remove", pkg]))?;
    let base = datos(e)?;
    for f in [
        base.join(format!("applications/forja-android-{pkg}.desktop")),
        base.join(format!(
            "icons/hicolor/192x192/apps/forja-android-{pkg}.png"
        )),
    ] {
        match fs::remove_file(&f) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
            _ => {}
        }
    }
    guardar(e, &r)?;
    println!("Quitada {pkg}");
    Ok(())
}

fn compartir_descargas(e: &mut impl Entorno) {
    let Ok(home) = hogar(e) else { return };
    let host = ["Descargas", "Downloads"]
        .iter()
        .map(|d| home.join(d))
        .find(|p| p.is_dir());
    let Some(host) = host else { return };
    let dentro = datos(e).map(|d| d.join("waydroid/data/media/0/Download"));
    let Ok(dentro) = dentro else { return };
    let dentro_s = dentro.to_string_lossy().into_owned();
    let montado = e.leer("/proc/mounts").is_some_and(|m| {
        m.lines()
            .any(|l| l.split(' ').nth(1) == Some(dentro_s.as_str()))
    });
    if montado || !dentro.is_dir() {
        return;
    }
    let orden = priv_orden(e, &["mount", "--bind", &host.to_string_lossy(), &dentro_s]);
    if e.ejecutar(&orden).is_err() {
        eprintln!("Aviso: no se pudo compartir {} con Android", host.display());
    }
}

pub fn abrir(e: &mut impl Entorno, pkg: Option<&str>) -> Result<()> {
    if let Some(p) = pkg {
        validar_paquete(p)?;
    }
    compartir_descargas(e);
    let mut app = vec!["waydroid"];
    match pkg {
        Some(p) => app.extend(["app", "launch", p]),
        None => app.push("show-full-ui"),
    }
    if e.var("WAYLAND_DISPLAY").is_some() {
        return e.ejecutar(&Orden::de(&app));
    }
    eprintln!("Aviso: no hay sesión Wayland, se usa cage como compositor anidado.");
    if !existe(e, "cage") {
        bail!("Sin Wayland y sin cage: instala cage o entra en una sesión Wayland");
    }
    let mut v = vec!["cage", "--"];
    v.extend(app);
    e.ejecutar(&Orden::de(&v))
}
