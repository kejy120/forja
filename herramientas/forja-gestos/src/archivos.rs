use crate::{motores, Config};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::Write, path::Path, process::Command};

fn guardar(r: &Path, texto: &str) -> Result<()> {
    let dir = r.parent().context("Ruta sin directorio")?;
    fs::create_dir_all(dir)?;
    let mut f = tempfile::NamedTempFile::new_in(dir)?;
    f.write_all(texto.as_bytes())?;
    if r.exists() {
        f.as_file()
            .set_permissions(fs::metadata(r)?.permissions())?;
    }
    f.persist(r)?;
    Ok(())
}
#[derive(Serialize, Deserialize)]
struct Copia {
    original: Option<String>,
    instalado: String,
}
type Copias = BTreeMap<String, Copia>;
const RUTAS: &[&str] = &[
    "sway/config",
    "hypr/hyprland.conf",
    "kcminputrc",
    "cosmic/com.system76.CosmicComp/v1/input_touchpad",
    "niri/config.kdl",
    "niri/forja-gestos.kdl",
    "touchegg/touchegg.conf",
    "libinput-gestures.conf",
    "autostart/forja-gestos.desktop",
    "autostart/forja-libinput-gestures.desktop",
];
pub fn validar_ruta(base: &Path, destino: &Path) -> Result<()> {
    for componente in destino.ancestors().take_while(|r| *r != base) {
        ensure!(
            !componente.is_symlink(),
            "No se sigue un enlace: {}",
            componente.display()
        );
    }
    Ok(())
}
fn leer(r: &Path) -> Result<Option<String>> {
    ensure!(
        !r.is_symlink(),
        "No se sustituye un enlace: {}",
        r.display()
    );
    if r.try_exists()? {
        Ok(Some(fs::read_to_string(r)?))
    } else {
        Ok(None)
    }
}
fn quitar(r: &Path) -> Result<()> {
    if r.try_exists()? {
        fs::remove_file(r)?;
    }
    Ok(())
}
pub fn aplicar(base: &Path, c: Option<&Config>) -> Result<()> {
    let dir = base.join("forja/gestos");
    let respaldo = dir.join("respaldo.toml");
    let perfil = dir.join("perfil.toml");
    let mut copias: Copias = leer(&respaldo)?
        .map(|s| toml::from_str(&s))
        .transpose()?
        .unwrap_or_default();
    let plan = c.map(motores::generar).transpose()?.unwrap_or_default();
    let mut cambios = BTreeMap::new();
    for &ruta in RUTAS {
        if !plan.contains_key(ruta) && !copias.contains_key(ruta) {
            continue;
        }
        let r = base.join(ruta);
        validar_ruta(base, &r)?;
        let actual = leer(&r)?;
        let original = if let Some(pre) = copias.get(ruta) {
            ensure!(
                actual.as_ref() == Some(&pre.instalado) || actual == pre.original,
                "Cambios externos en {ruta}. Revisa {} antes de continuar",
                respaldo.display()
            );
            pre.original.clone()
        } else {
            actual
        };
        if let Some(datos) = plan.get(ruta) {
            let instalado = match ruta {
                "sway/config" | "hypr/hyprland.conf" | "kcminputrc" | "niri/config.kdl" => {
                    let defecto = match ruta {
                        "sway/config" => "include /etc/sway/config\n",
                        "hypr/hyprland.conf"
                            if Path::new("/usr/share/hypr/hyprland.conf").exists() =>
                        {
                            "source = /usr/share/hypr/hyprland.conf\n"
                        }
                        _ => "",
                    };
                    format!("{}\n{datos}", original.as_deref().unwrap_or(defecto))
                }
                _ => datos.clone(),
            };
            cambios.insert(r, Some(instalado.clone()));
            copias.insert(
                ruta.into(),
                Copia {
                    original,
                    instalado,
                },
            );
        } else {
            cambios.insert(r, original);
        }
    }
    if c.is_none_or(|p| p.motor != "gnome") {
        gnome(&dir, None)?;
    }
    if !copias.is_empty() {
        guardar(&respaldo, &toml::to_string(&copias)?)?;
    }
    for (r, datos) in cambios {
        if let Some(s) = datos {
            guardar(&r, &s)?;
        } else {
            quitar(&r)?;
        }
    }
    if let Some(cfg) = c {
        copias.retain(|r, _| plan.contains_key(r.as_str()));
        guardar(&respaldo, &toml::to_string(&copias)?)?;
        guardar(&perfil, &toml::to_string(cfg)?)?;
    } else {
        quitar(&perfil)?;
        quitar(&respaldo)?;
    }
    Ok(())
}
fn gnome(dir: &Path, c: Option<&Config>) -> Result<()> {
    let esquema = "org.gnome.desktop.peripherals.touchpad";
    let ruta = dir.join("gnome.toml");
    let mut copia: BTreeMap<String, String> = leer(&ruta)?
        .map(|s| toml::from_str(&s))
        .transpose()?
        .unwrap_or_default();
    let valores = if let Some(p) = c {
        let ajustes = [
            ("tap-to-click", p.tap.to_string()),
            ("natural-scroll", p.natural.to_string()),
            ("disable-while-typing", p.dwt.to_string()),
            ("speed", p.velocidad.to_string()),
            ("accel-profile", p.aceleracion.clone()),
        ];
        for (k, _) in &ajustes {
            if !copia.contains_key(*k) {
                let o = Command::new("gsettings")
                    .args(["get", esquema, k])
                    .output()?;
                ensure!(o.status.success(), "No se pudo leer {k}");
                copia.insert((*k).into(), String::from_utf8(o.stdout)?.trim().into());
            }
        }
        guardar(&ruta, &toml::to_string(&copia)?)?;
        ajustes
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect()
    } else {
        copia
    };
    for (k, v) in valores {
        ensure!(
            Command::new("gsettings")
                .args(["set", esquema, &k, &v])
                .status()?
                .success(),
            "No se pudo configurar {k}"
        );
    }
    if c.is_none() {
        quitar(&ruta)?;
    }
    Ok(())
}
pub fn sesion(base: &Path, c: &Config) -> Result<()> {
    if c.motor == "gnome" {
        gnome(&base.join("forja/gestos"), Some(c))?;
    }
    if c.motor == "x11" {
        let o = Command::new("xinput")
            .args(["list", "--id-only"])
            .output()?;
        for id in String::from_utf8(o.stdout)?.lines() {
            let props = Command::new("xinput").args(["list-props", id]).output()?;
            if !String::from_utf8_lossy(&props.stdout).contains("libinput Tapping Enabled") {
                continue;
            }
            let bit = |b| if b { "1" } else { "0" };
            let flat = c.aceleracion == "flat";
            for (k, v) in [
                ("libinput Tapping Enabled", bit(c.tap)),
                ("libinput Natural Scrolling Enabled", bit(c.natural)),
                ("libinput Disable While Typing Enabled", bit(c.dwt)),
                ("libinput Accel Speed", &c.velocidad.to_string()),
                (
                    "libinput Accel Profile Enabled",
                    if flat { "0 1 0" } else { "1 0 0" },
                ),
            ] {
                ensure!(
                    Command::new("xinput")
                        .args(["set-prop", id, k])
                        .args(v.split_whitespace())
                        .status()?
                        .success(),
                    "xinput: {k}"
                );
            }
        }
    }
    Ok(())
}
