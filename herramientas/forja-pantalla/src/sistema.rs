//! Efectos sobre el sistema: órdenes reales, EDID en firmware, parámetros del kernel, VRR y fotogramas extra.

use crate::{cvt::Modo, edid, modos, Backend};
use anyhow::{bail, Context, Result};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

pub struct Real {
    pub simular: bool,
}

fn lanzar(orden: &[String]) -> Result<String> {
    let o = Command::new(&orden[0])
        .args(&orden[1..])
        .output()
        .with_context(|| format!("No se puede ejecutar {}", orden[0]))?;
    if !o.status.success() {
        bail!(
            "{} falló: {}",
            orden[0],
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

impl modos::Ejecutor for Real {
    fn verificar(&self) -> bool {
        !self.simular
    }
    fn correr(&mut self, orden: &[String]) -> Result<String> {
        if self.simular {
            return Ok(String::new());
        }
        lanzar(orden)
    }
    fn leer(&mut self, orden: &[String]) -> Result<String> {
        lanzar(orden)
    }
}

/// Elige el backend a partir del entorno de la sesión.
pub fn detectar_backend(env: impl Fn(&str) -> Option<String>) -> Option<Backend> {
    let escritorio = env("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_uppercase();
    if env("WAYLAND_DISPLAY").is_some() {
        Some(
            if escritorio.contains("HYPRLAND") || env("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
                Backend::Hyprland
            } else if escritorio.contains("NIRI") || env("NIRI_SOCKET").is_some() {
                Backend::Niri
            } else if escritorio.contains("COSMIC") {
                Backend::Cosmic
            } else if escritorio.contains("GNOME") {
                Backend::Gnome
            } else if escritorio.contains("KDE") {
                Backend::Kde
            } else {
                Backend::Wlr
            },
        )
    } else if env("DISPLAY").is_some() {
        Some(Backend::Xrandr)
    } else {
        None
    }
}

#[must_use]
pub fn conector_valido(c: &str) -> bool {
    c.starts_with(|x: char| x.is_ascii_alphabetic())
        && c.len() < 32
        && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Conectores DRM con EDID: (nombre, ruta del edid).
pub fn conectores(raiz: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = std::fs::read_dir(raiz.join("sys/class/drm"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let (_, con) = n.split_once('-').filter(|(c, _)| c.starts_with("card"))?;
            let ruta = e.path().join("edid");
            std::fs::metadata(&ruta)
                .is_ok_and(|m| m.len() > 0 || ruta.exists())
                .then(|| (con.to_owned(), ruta))
        })
        .collect();
    v.sort();
    v
}

/// # Errors
///
/// Errores de escritura o JSON.
pub fn listar(
    raiz: &Path,
    b: Option<Backend>,
    ej: &mut impl modos::Ejecutor,
    json: bool,
    s: &mut impl Write,
) -> Result<()> {
    let mut edids = Vec::new();
    for (con, ruta) in conectores(raiz) {
        if let Ok(info) = std::fs::read(&ruta)
            .map_err(anyhow::Error::from)
            .and_then(|e| edid::leer(&e))
        {
            edids.push((con, info));
        }
    }
    let modos = b.filter(|b| *b != Backend::Kernel).map(|b| {
        ej.leer(&modos::orden_listar(b))
            .unwrap_or_else(|e| format!("({e})"))
    });
    if json {
        serde_json::to_writer_pretty(
            &mut *s,
            &serde_json::json!({"backend": b.map(|b| format!("{b:?}").to_lowercase()), "edid": edids, "modos": modos}),
        )?;
        writeln!(s)?;
        return Ok(());
    }
    for (con, i) in &edids {
        let rango = i
            .rango_hz
            .map_or("sin rango declarado".into(), |(a, b)| format!("{a}-{b} Hz"));
        writeln!(
            s,
            "{con}: {} {} ({rango}, reloj máx. {} MHz)",
            i.fabricante,
            i.nombre,
            i.reloj_max_mhz.unwrap_or(0)
        )?;
        for (w, h, hz) in &i.modos {
            writeln!(s, "  {w}x{h}@{hz}")?;
        }
    }
    match modos {
        Some(m) => write!(s, "{m}")?,
        None => writeln!(s, "Sin sesión gráfica: solo se muestra el EDID.")?,
    }
    Ok(())
}

fn param(con: &str) -> String {
    format!("drm.edid_firmware={con}:edid/forja-{con}.bin")
}

// Conserva los mapas de firmware de los demás conectores en una sola opción DRM.
fn con_param(linea: &str, con: &str, nuevo: Option<&str>) -> String {
    if nuevo.is_none() && !linea.contains(&format!("{con}:edid/forja-{con}.bin")) {
        return linea.to_owned();
    }
    let mut partes = Vec::new();
    let mut mapas = Vec::new();
    let video = format!("video={con}:");
    let propio = format!("{con}:edid/forja-{con}.bin");
    for x in linea.split_whitespace() {
        if let Some(resto) = x.strip_prefix("drm.edid_firmware=") {
            mapas.extend(resto.split(',').filter(|m| *m != propio));
        } else if !x.starts_with(&video) {
            partes.push(x);
        }
    }
    let mut resultado = partes.join(" ");
    if let Some(modo) = nuevo {
        mapas.push(&propio);
        resultado.push(' ');
        resultado.push_str(&video);
        resultado.push_str(modo);
    }
    if !mapas.is_empty() {
        resultado.push_str(" drm.edid_firmware=");
        resultado.push_str(&mapas.join(","));
    }
    resultado.trim().into()
}

fn editar_cmdline(texto: &str, ruta: &str, con: &str, nuevo: Option<&str>) -> String {
    let mut fuera: Vec<String> = Vec::new();
    for l in texto.lines() {
        let t = l.trim_start();
        let r = if ruta.ends_with("kernel/cmdline") {
            con_param(l, con, nuevo)
        } else if let Some(resto) = t
            .strip_prefix("options ")
            .filter(|_| ruta.contains("loader/entries"))
        {
            format!("options {}", con_param(resto, con, nuevo))
        } else if let Some((clave, resto)) = ["cmdline:", "kernel_cmdline:"]
            .iter()
            .find_map(|k| t.strip_prefix(k).map(|r| (*k, r)))
            .filter(|_| ruta.ends_with("limine.conf"))
        {
            let sangria = &l[..l.len() - t.len()];
            format!("{sangria}{clave} {}", con_param(resto, con, nuevo))
        } else if let Some(resto) = t.strip_prefix("GRUB_CMDLINE_LINUX_DEFAULT=") {
            format!(
                "GRUB_CMDLINE_LINUX_DEFAULT=\"{}\"",
                con_param(resto.trim_matches(['"', '\'']), con, nuevo)
            )
        } else {
            l.to_owned()
        };
        fuera.push(r);
    }
    fuera.join("\n") + "\n"
}

fn archivos_cmdline(raiz: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<PathBuf> = [
        "etc/kernel/cmdline",
        "etc/default/grub",
        "boot/limine.conf",
        "boot/limine/limine.conf",
    ]
    .iter()
    .map(|r| raiz.join(r))
    .collect();
    if let Ok(d) = std::fs::read_dir(raiz.join("boot/loader/entries")) {
        v.extend(
            d.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "conf")),
        );
    }
    v.into_iter()
        .filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_file()))
        .map(|p| (p.display().to_string(), p))
        .collect()
}

/// Rechaza destinos que sean enlaces simbólicos.
fn no_es_enlace(ruta: &Path) -> Result<()> {
    if std::fs::symlink_metadata(ruta).is_ok_and(|m| m.file_type().is_symlink()) {
        bail!(
            "{} es un enlace simbólico; no se escribe a través de él",
            ruta.display()
        );
    }
    Ok(())
}

/// Escritura atómica: temporal exclusivo en el mismo directorio, permisos del original y renombrado.
pub(crate) fn escribir_atomico(ruta: &Path, datos: &[u8]) -> Result<()> {
    no_es_enlace(ruta)?;
    let padre = ruta
        .parent()
        .with_context(|| format!("{} no tiene directorio padre", ruta.display()))?;
    std::fs::create_dir_all(padre)?;
    let mut tmp = tempfile::NamedTempFile::new_in(padre)?;
    tmp.write_all(datos)?;
    let permisos = std::fs::metadata(ruta).map_or_else(
        |_| std::os::unix::fs::PermissionsExt::from_mode(0o644),
        |m| m.permissions(),
    );
    tmp.as_file().set_permissions(permisos)?;
    tmp.as_file().sync_all()?;
    tmp.persist(ruta)
        .with_context(|| format!("No se puede reemplazar {}", ruta.display()))?;
    Ok(())
}

/// Copia de seguridad del cargador antes de la primera edición. No sobrescribe una copia previa.
fn respaldar(ruta: &Path, s: &mut impl Write) -> Result<()> {
    let mut nombre = ruta.as_os_str().to_owned();
    nombre.push(".forja-respaldo");
    let copia = PathBuf::from(nombre);
    no_es_enlace(&copia)?;
    if copia.exists() {
        anyhow::ensure!(copia.is_file(), "Respaldo no válido: {}", copia.display());
        return Ok(());
    }
    let mut f =
        tempfile::NamedTempFile::new_in(ruta.parent().context("Ruta de cargador inválida")?)?;
    f.write_all(&std::fs::read(ruta)?)?;
    f.as_file()
        .set_permissions(std::fs::metadata(ruta)?.permissions())?;
    f.as_file().sync_all()?;
    f.persist_noclobber(&copia)
        .with_context(|| format!("No se puede crear {}", copia.display()))?;
    writeln!(s, "Copia de seguridad: {}", copia.display())?;
    Ok(())
}

fn escribir(ruta: &Path, datos: &[u8], simular: bool, s: &mut impl Write) -> Result<()> {
    no_es_enlace(ruta)?;
    if std::fs::read(ruta).is_ok_and(|a| a == datos) {
        writeln!(s, "Sin cambios: {}", ruta.display())?;
        return Ok(());
    }
    writeln!(s, "Escribe {}", ruta.display())?;
    if !simular {
        escribir_atomico(ruta, datos)?;
    }
    Ok(())
}

fn ajustar_cmdlines(
    raiz: &Path,
    con: &str,
    nuevo: Option<&str>,
    simular: bool,
    s: &mut impl Write,
) -> Result<usize> {
    let mut n = 0;
    let mut pendientes = Vec::new();
    for (nombre, ruta) in archivos_cmdline(raiz) {
        let texto = std::fs::read_to_string(&ruta)?;
        if nuevo.is_some() {
            for linea in texto.lines() {
                let ajeno = linea.contains(&format!("video={con}:"))
                    && !linea.contains(&format!("{con}:edid/forja-{con}.bin"));
                anyhow::ensure!(!ajeno, "{nombre}: ya existe video={con}: ajeno a Forja");
            }
        }
        let editado = editar_cmdline(&texto, &nombre, con, nuevo);
        if editado != texto {
            if !simular {
                respaldar(&ruta, s)?;
            }
            pendientes.push((ruta, editado));
        }
        n += 1;
    }
    for (ruta, editado) in pendientes {
        escribir(&ruta, editado.as_bytes(), simular, s)?;
    }
    Ok(n)
}

fn rutas_edid(raiz: &Path, con: &str) -> (PathBuf, PathBuf) {
    (
        raiz.join(format!("usr/lib/firmware/edid/forja-{con}.bin")),
        raiz.join(format!("etc/mkinitcpio.conf.d/forja-edid-{con}.conf")),
    )
}

/// # Errors
///
/// Si no hay EDID de partida o no se puede escribir.
pub fn instalar_edid(
    raiz: &Path,
    con: &str,
    origen: Option<&Path>,
    m: &Modo,
    simular: bool,
    s: &mut impl Write,
) -> Result<()> {
    let origen = match origen {
        Some(o) => o.to_path_buf(),
        None => conectores(raiz)
            .into_iter()
            .find(|(c, _)| c == con)
            .map(|x| x.1)
            .with_context(|| format!("No hay EDID para {con} en /sys/class/drm; usa --edid"))?,
    };
    let base =
        std::fs::read(&origen).with_context(|| format!("No se puede leer {}", origen.display()))?;
    let nuevo = edid::con_modo(&base, m)?;
    writeln!(s, "Modo nuevo: Modeline {m}")?;
    let (bin, mk) = rutas_edid(raiz, con);
    escribir(&bin, &nuevo, simular, s)?;
    let firmware = format!("/usr/lib/firmware/edid/forja-{con}.bin");
    escribir(&mk, format!("# Generado por forja-pantalla: EDID disponible en el arranque temprano.\nFILES+=({firmware})\n").as_bytes(), simular, s)?;
    let modo = format!("{}x{}@{:.0}", m.h[0], m.v[0], m.hz);
    let p = format!("video={con}:{modo} {}", param(con));
    writeln!(s, "Kernel: {p}")?;
    let n = ajustar_cmdlines(raiz, con, Some(&modo), simular, s)?;
    escribir(
        &raiz.join(format!("etc/forja/pantalla-{con}.cmdline")),
        format!("{p}\n").as_bytes(),
        simular,
        s,
    )?;
    if n == 0 {
        writeln!(s, "Añade a mano este parámetro del kernel: {p}")?;
    }
    writeln!(s, "Siguiente paso: sudo mkinitcpio -P (y grub-mkconfig -o /boot/grub/grub.cfg si usas GRUB). Reinicia.")?;
    writeln!(s, "Si la pantalla queda en negro, en el arranque quita el parámetro {p} o usa `forja-pantalla edid {con} --quitar`.")?;
    Ok(())
}

/// # Errors
///
/// Errores de E/S.
pub fn quitar_edid(raiz: &Path, con: &str, simular: bool, s: &mut impl Write) -> Result<()> {
    let (bin, mk) = rutas_edid(raiz, con);
    ajustar_cmdlines(raiz, con, None, simular, s)?;
    for r in [
        bin,
        mk,
        raiz.join(format!("etc/forja/pantalla-{con}.cmdline")),
    ] {
        if r.exists() {
            writeln!(s, "Elimina {}", r.display())?;
            if !simular {
                std::fs::remove_file(&r)?;
            }
        }
    }

    writeln!(s, "Ejecuta sudo mkinitcpio -P y reinicia.")?;
    Ok(())
}

/// # Errors
///
/// Errores de E/S o de órdenes.
pub fn vrr(
    raiz: &Path,
    hogar: &Path,
    b: Option<Backend>,
    ej: &mut impl modos::Ejecutor,
    simular: bool,
    s: &mut impl Write,
) -> Result<()> {
    let escritorio = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_lowercase();
    match b {
        Some(Backend::Kde) => {
            let salida = modos::sin_ansi(
                &ej.leer(&modos::orden_listar(Backend::Kde))
                    .unwrap_or_default(),
            );
            for nombre in salida.lines().filter_map(|l| {
                l.trim()
                    .strip_prefix("Output:")?
                    .split_whitespace()
                    .nth(1)
                    .map(str::to_owned)
            }) {
                let o = vec![
                    "kscreen-doctor".to_owned(),
                    format!("output.{nombre}.vrrpolicy.automatic"),
                ];
                writeln!(s, "$ {}", o.join(" "))?;
                ej.correr(&o)?;
            }
        }
        Some(Backend::Hyprland) => {
            escribir(&hogar.join(".config/hypr/forja-vrr.conf"), b"# forja-pantalla: VRR solo a pantalla completa (juegos)\nmisc {\n    vrr = 2\n}\n", simular, s)?;
            writeln!(
                s,
                "Añade `source = ~/.config/hypr/forja-vrr.conf` a hyprland.conf si no lo incluye."
            )?;
        }
        Some(Backend::Wlr) => {
            escribir(
                &hogar.join(".config/sway/config.d/forja-vrr"),
                b"# forja-pantalla: frecuencia variable\noutput * adaptive_sync on\n",
                simular,
                s,
            )?;
            writeln!(s, "La config de sway debe tener `include ~/.config/sway/config.d/*`. Recarga con swaymsg reload.")?;
        }
        Some(Backend::Gnome | Backend::Cosmic | Backend::Niri | Backend::Kernel) => writeln!(
            s,
            "Configura VRR desde los ajustes de pantalla de {escritorio}."
        )?,
        Some(Backend::Xrandr) | None => {
            escribir(
                &raiz.join("etc/X11/xorg.conf.d/20-forja-vrr.conf"),
                b"# forja-pantalla: FreeSync en X11 (AMD)\nSection \"Device\"\n    Identifier \"AMD\"\n    Driver \"amdgpu\"\n    Option \"VariableRefresh\" \"true\"\nEndSection\n",
                simular,
                s,
            )?;
        }
    }
    writeln!(s, "NVIDIA: activa G-Sync con `nvidia-settings` (Allow G-SYNC / G-SYNC Compatible) en X11; en Wayland lo gestiona el compositor.")?;
    writeln!(s, "Comprueba que el menú del monitor tiene FreeSync/Adaptive-Sync activado y usa DisplayPort si puedes.")?;
    Ok(())
}

/// Opción de lanzamiento de Steam con gamescope + FSR y MangoHud.
#[must_use]
pub fn opcion_gamescope(hz: u32, ancho: u32, alto: u32) -> String {
    // FSR escala desde ~77 % (calidad) de la resolución nativa.
    let (w, h) = (ancho * 10 / 13, alto * 10 / 13);
    format!("gamescope -W {ancho} -H {alto} -w {w} -h {h} -r {hz} -F fsr --adaptive-sync -f -- mangohud %command%")
}

/// # Errors
///
/// Errores de E/S.
pub fn frames(
    hz: u32,
    ancho: u32,
    alto: u32,
    aplicar: bool,
    hogar: &Path,
    s: &mut impl Write,
) -> Result<()> {
    writeln!(
        s,
        "Fotogramas extra por software (no suben los Hz reales del monitor):"
    )?;
    writeln!(
        s,
        "1. Paquetes: sudo pacman -S --needed gamescope mangohud lib32-mangohud"
    )?;
    writeln!(
        s,
        "2. Steam, opciones de lanzamiento:\n   {}",
        opcion_gamescope(hz, ancho, alto)
    )?;
    writeln!(s, "3. Generación de fotogramas: lsfg-vk (AUR, `paru -S lsfg-vk`) duplica o triplica FPS en juegos Vulkan. Requiere Lossless Scaling comprado en Steam y añade latencia.")?;
    writeln!(
        s,
        "   Límite recomendado con generación x2: {} FPS reales para {hz} Hz.",
        hz / 2
    )?;
    let conf = hogar.join(".config/MangoHud/MangoHud.conf");
    if aplicar {
        let mut texto = std::fs::read_to_string(&conf).unwrap_or_default();
        let lineas: Vec<&str> = texto
            .lines()
            .filter(|l| !l.trim_start().starts_with("fps_limit"))
            .collect();
        let mut nuevo = lineas.join("\n");
        if !nuevo.is_empty() {
            nuevo.push('\n');
        }
        nuevo += "fps_limit=";
        nuevo += &hz.to_string();
        nuevo.push('\n');
        texto = nuevo;
        escribir(&conf, texto.as_bytes(), false, s)?;
    } else {
        writeln!(
            s,
            "Con --aplicar se fija fps_limit={hz} en {}.",
            conf.display()
        )?;
    }
    Ok(())
}
