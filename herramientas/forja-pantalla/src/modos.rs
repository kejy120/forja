//! Órdenes por backend, lectura del modo actual y prueba con retorno automático.

use crate::{cvt::Modo, Backend};
use anyhow::{Context, Result};
use std::io::Write;

/// Ejecuta órdenes externas; las pruebas usan uno falso.
pub trait Ejecutor {
    fn verificar(&self) -> bool {
        false
    }

    /// # Errors
    ///
    /// Si la orden no se puede lanzar o termina con error.
    fn correr(&mut self, orden: &[String]) -> Result<String>;
    /// Orden de solo lectura: se ejecuta incluso al simular.
    ///
    /// # Errors
    ///
    /// Igual que `correr`.
    fn leer(&mut self, orden: &[String]) -> Result<String>;
}

fn v(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|x| (*x).to_owned()).collect()
}

#[must_use]
pub fn orden_listar(b: Backend) -> Vec<String> {
    match b {
        Backend::Hyprland => v(&["hyprctl", "-j", "monitors"]),
        Backend::Niri => v(&["niri", "msg", "--json", "outputs"]),
        Backend::Cosmic => v(&["cosmic-randr", "list"]),
        Backend::Gnome => v(&["python3", "-I", "-c", include_str!("mutter.py")]),
        Backend::Kernel => vec![],
        Backend::Wlr => v(&["wlr-randr"]),
        Backend::Kde => v(&["kscreen-doctor", "-o"]),
        Backend::Xrandr => v(&["xrandr", "--query"]),
    }
}

/// Órdenes para fijar `m` en `salida`.
#[must_use]
pub fn ordenes_aplicar(b: Backend, salida: &str, m: &Modo) -> Vec<Vec<String>> {
    let (w, h) = (m.h[0], m.v[0]);
    match b {
        Backend::Wlr => vec![v(&[
            "wlr-randr",
            "--output",
            salida,
            "--custom-mode",
            &format!("{w}x{h}@{:.3}Hz", m.hz),
        ])],
        Backend::Kernel => vec![],
        Backend::Hyprland => vec![v(&[
            "hyprctl",
            "keyword",
            "monitor",
            &format!(
                "{salida},modeline {},auto,auto",
                m.to_string().split_once(' ').unwrap().1
            ),
        ])],
        Backend::Niri => vec![v(&[
            "niri",
            "msg",
            "output",
            salida,
            "custom-mode",
            &format!("{w}x{h}@{:.3}", m.hz),
        ])],
        Backend::Gnome | Backend::Cosmic => vec![orden_volver(
            b,
            salida,
            &(w.into(), h.into(), m.hz.to_string()),
        )],
        Backend::Kde => vec![
            v(&[
                "kscreen-doctor",
                &format!(
                    "output.{salida}.addCustomMode.{w}.{h}.{:.0}.reduced",
                    m.hz * 1000.
                ),
            ]),
            v(&[
                "kscreen-doctor",
                &format!("output.{salida}.mode.{w}x{h}@{:.0}", m.hz),
            ]),
        ],
        Backend::Xrandr => {
            let linea = m.to_string();
            let mut nuevo = v(&["xrandr", "--newmode"]);
            nuevo.extend(
                linea
                    .split_whitespace()
                    .map(|x| x.trim_matches('"').to_owned()),
            );
            vec![
                nuevo,
                v(&["xrandr", "--addmode", salida, &m.nombre()]),
                v(&["xrandr", "--output", salida, "--mode", &m.nombre()]),
            ]
        }
    }
}

/// Quita las secuencias de color ANSI que imprime kscreen-doctor.
#[must_use]
pub fn sin_ansi(texto: &str) -> String {
    let mut r = String::new();
    let mut esc = false;
    for c in texto.chars() {
        if c == '\x1b' {
            esc = true;
        } else if esc {
            esc = !c.is_ascii_alphabetic();
        } else {
            r.push(c);
        }
    }
    r
}

/// Modo actual (ancho, alto, Hz) de `salida` a partir de la salida de listar.
#[must_use]
pub fn modo_actual(b: Backend, salida: &str, texto: &str) -> Option<(u32, u32, String)> {
    if matches!(b, Backend::Gnome | Backend::Hyprland | Backend::Niri) {
        let j: serde_json::Value = serde_json::from_str(texto).ok()?;
        let (w, h, hz) = match b {
            Backend::Hyprland => {
                let m = j.as_array()?.iter().find(|x| x["name"] == salida)?;
                (&m["width"], &m["height"], m["refreshRate"].as_f64()?)
            }
            Backend::Niri => {
                let o = &j[salida];
                let m = &o["modes"][usize::try_from(o["current_mode"].as_u64()?).ok()?];
                (
                    &m["width"],
                    &m["height"],
                    m["refresh_rate"].as_f64()? / 1000.,
                )
            }
            _ => {
                let m = &j[salida];
                (&m[1], &m[2], m[3].as_f64()?)
            }
        };
        return Some((
            w.as_u64()?.try_into().ok()?,
            h.as_u64()?.try_into().ok()?,
            hz.to_string(),
        ));
    }
    let limpio = sin_ansi(texto);
    let res = |s: &str| {
        let (a, b) = s.split_once('x')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    };
    let mut dentro = false;
    for l in limpio.lines() {
        let es_cabecera = !l.starts_with([' ', '\t']);
        match b {
            Backend::Kernel | Backend::Niri | Backend::Hyprland | Backend::Gnome => return None,
            Backend::Cosmic => {
                if es_cabecera {
                    dentro = l.split_whitespace().next() == Some(salida);
                } else if dentro && l.contains("(current)") {
                    let mut p = l.split_whitespace();
                    let (w, h) = res(p.next()?)?;
                    return Some((w, h, p.nth(1)?.into()));
                }
            }
            Backend::Wlr => {
                if es_cabecera {
                    dentro = l.split_whitespace().next() == Some(salida);
                } else if dentro && l.contains("current") {
                    let mut p = l.split_whitespace();
                    let (w, h) = res(p.next()?)?;
                    let hz = l.split(", ").nth(1)?.split_whitespace().next()?;
                    return Some((w, h, hz.to_owned()));
                }
            }
            Backend::Xrandr => {
                if es_cabecera {
                    dentro = l.split_whitespace().next() == Some(salida);
                } else if dentro {
                    let mut p = l.split_whitespace();
                    let Some((w, h)) = p.next().and_then(|n| res(n.split('_').next()?)) else {
                        continue;
                    };
                    if let Some(hz) = p.find(|x| x.contains('*')) {
                        return Some((w, h, hz.trim_end_matches(['*', '+']).to_owned()));
                    }
                }
            }
            Backend::Kde => {
                let t = l.trim();
                if let Some(r) = t.strip_prefix("Output:") {
                    dentro = r.split_whitespace().nth(1) == Some(salida);
                } else if dentro {
                    if let Some(modos) = t.strip_prefix("Modes:") {
                        let m = modos.split_whitespace().find(|x| x.contains('*'))?;
                        let m = m
                            .split_once(':')
                            .map_or(m, |x| x.1)
                            .trim_end_matches(['*', '!']);
                        let (r, hz) = m.split_once('@')?;
                        let (w, h) = res(r)?;
                        return Some((w, h, hz.to_owned()));
                    }
                }
            }
        }
    }
    None
}

fn orden_volver(b: Backend, salida: &str, (w, h, hz): &(u32, u32, String)) -> Vec<String> {
    match b {
        Backend::Kernel => vec![],
        Backend::Hyprland => v(&[
            "hyprctl",
            "keyword",
            "monitor",
            &format!("{salida},{w}x{h}@{hz},auto,auto"),
        ]),
        Backend::Niri => v(&[
            "niri",
            "msg",
            "output",
            salida,
            "mode",
            &format!("{w}x{h}@{hz}"),
        ]),
        Backend::Gnome => {
            let mut cmd = orden_listar(b);
            cmd.extend([salida.to_owned(), w.to_string(), h.to_string(), hz.clone()]);
            cmd
        }
        Backend::Cosmic => v(&[
            "cosmic-randr",
            "mode",
            salida,
            &w.to_string(),
            &h.to_string(),
            "--refresh",
            hz,
        ]),
        Backend::Wlr => v(&[
            "wlr-randr",
            "--output",
            salida,
            "--mode",
            &format!("{w}x{h}@{hz}Hz"),
        ]),
        Backend::Kde => v(&[
            "kscreen-doctor",
            &format!("output.{salida}.mode.{w}x{h}@{hz}"),
        ]),
        Backend::Xrandr => v(&[
            "xrandr",
            "--output",
            salida,
            "--mode",
            &format!("{w}x{h}"),
            "--rate",
            hz,
        ]),
    }
}

/// Aplica `m`, pregunta y vuelve al modo anterior si `confirmar` no devuelve `true`.
///
/// # Errors
///
/// Si no se puede leer el modo actual o falla una orden.
pub fn probar(
    b: Backend,
    salida: &str,
    m: &Modo,
    ej: &mut impl Ejecutor,
    confirmar: impl FnOnce() -> bool,
    s: &mut impl Write,
    segundos: u64,
) -> Result<bool> {
    let listado = ej.leer(&orden_listar(b))?;
    let antes = modo_actual(b, salida, &listado)
        .with_context(|| format!("No se encuentra el modo actual de {salida}"))?;
    writeln!(
        s,
        "Modo actual: {}x{}@{}. Probando {}",
        antes.0,
        antes.1,
        antes.2,
        m.nombre()
    )?;
    let mut volver = orden_volver(b, salida, &antes);
    if b == Backend::Xrandr {
        let mut dentro = false;
        for l in listado.lines() {
            if !l.starts_with([' ', '\t']) {
                dentro = l.split_whitespace().next() == Some(salida);
            } else if dentro && l.contains('*') {
                volver[4] = l
                    .split_whitespace()
                    .next()
                    .context("Modo X11 vacío")?
                    .into();
                break;
            }
        }
    }
    let mut fallo = None;
    let mut aplicar = ordenes_aplicar(b, salida, m);
    if b == Backend::Hyprland {
        let j: serde_json::Value = serde_json::from_str(&listado)?;
        if let Some(o) = j
            .as_array()
            .and_then(|v| v.iter().find(|x| x["name"] == salida))
        {
            if let (Some(x), Some(y), Some(scale)) =
                (o["x"].as_i64(), o["y"].as_i64(), o["scale"].as_f64())
            {
                for cmd in [&mut volver, &mut aplicar[0]] {
                    cmd[3] = cmd[3].replace(",auto,auto", &format!(",{x}x{y},{scale}"));
                }
            }
        }
    }
    for o in aplicar {
        if let Err(e) = writeln!(s, "$ {}", mostrar(&o)) {
            fallo = Some(e.into());
            break;
        }
        if let Err(e) = ej.correr(&o) {
            fallo = Some(e);
            break;
        }
    }
    if fallo.is_none() && ej.verificar() {
        fallo = comprobar_activo(ej, b, salida, (m.h[0].into(), m.v[0].into(), m.hz)).err();
    }
    if fallo.is_none() {
        let aviso = writeln!(
            s,
            "¿Se ve bien? Escribe «s» y pulsa Intro en {segundos} s o se restaurará solo."
        )
        .and_then(|()| s.flush());
        if let Err(e) = aviso {
            fallo = Some(e.into());
        } else if confirmar() {
            writeln!(s, "Modo conservado. Para que sobreviva al reinicio usa `forja-pantalla edid` o la configuración del compositor.")?;
            return Ok(true);
        }
    }
    ej.correr(&volver)
        .context("No se pudo restaurar el modo anterior")?;
    if ej.verificar() {
        comprobar_activo(ej, b, salida, (antes.0, antes.1, antes.2.parse()?))
            .context("El compositor no confirmó la restauración")?;
    }
    writeln!(s, "Restaurado: $ {}", mostrar(&volver))?;
    match fallo {
        Some(e) => Err(e.context("El monitor o el compositor rechazó el modo")),
        None => Ok(false),
    }
}

fn mostrar(orden: &[String]) -> String {
    if orden.first().is_some_and(|x| x == "python3") {
        format!("Mutter ApplyMonitorsConfig {}", orden[4..].join(" "))
    } else {
        orden.join(" ")
    }
}

fn comprobar_activo(
    ej: &mut impl Ejecutor,
    b: Backend,
    salida: &str,
    (ancho, alto, frecuencia): (u32, u32, f64),
) -> Result<()> {
    for _ in 0..5 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let listado = ej.leer(&orden_listar(b))?;
        if let Some((w, h, hz)) = modo_actual(b, salida, &listado) {
            if w == ancho && h == alto && (hz.parse::<f64>()? - frecuencia).abs() < 0.5 {
                return Ok(());
            }
        }
    }
    anyhow::bail!(
        "El compositor no activó el modo solicitado. Para modos no anunciados usa edid --simular"
    )
}
