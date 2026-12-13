//! Decide la mejor ruta sin Wine para cada tipo de archivo.

use crate::tipo::{Arquitectura, Tipo};

#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub ruta: &'static str,
    pub ordenes: Vec<Vec<String>>,
    pub limites: &'static str,
}

/// Qué hay disponible en el anfitrión (inyectable para pruebas).
pub trait Entorno {
    fn tiene(&self, bin: &str) -> bool;
    fn arch(&self) -> Arquitectura;
}

fn v(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|s| (*s).to_string()).collect()
}

pub fn decidir(
    tipo: Tipo,
    archivo: &str,
    args: &[String],
    e: &dyn Entorno,
) -> Result<Plan, String> {
    let con = |base: &[&str]| {
        let mut o = v(base);
        o.push(archivo.into());
        o.extend(args.iter().cloned());
        o
    };
    Ok(match tipo {
        Tipo::Elf(a) | Tipo::AppImage(a) if a == e.arch() => Plan {
            ruta: "nativa",
            ordenes: vec![v(&["chmod", "u+x", archivo]), con(&[])],
            limites: "Binario de la misma arquitectura: se ejecuta directamente.",
        },
        Tipo::Elf(a) | Tipo::AppImage(a) => {
            let x86 = matches!(a, Arquitectura::X86_64 | Arquitectura::X86);
            let base: Vec<&str> = if x86 && e.tiene("FEXInterpreter") {
                vec!["FEXInterpreter"]
            } else if a == Arquitectura::X86_64 && e.tiene("box64") {
                vec!["box64"]
            } else {
                let q = a.qemu().ok_or("Arquitectura sin emulador conocido")?;
                if !e.tiene(&format!("qemu-{q}")) && !e.tiene(&format!("qemu-{q}-static")) {
                    return Err(format!(
                        "Falta el emulador: instala qemu-user-static y qemu-user-static-binfmt (qemu-{q})"
                    ));
                }
                return Ok(Plan {
                    ruta: "emulación qemu-user (binfmt)",
                    ordenes: vec![con(&[format!("qemu-{q}").as_str()])],
                    limites: "Emulación de CPU completa: funciona pero es lenta (5-20x). Necesita las bibliotecas de esa arquitectura (QEMU_LD_PREFIX).",
                });
            };
            Plan {
                ruta: "traducción binaria (FEX/box64)",
                ordenes: vec![con(&base)],
                limites: "Traducción dinámica: buen rendimiento, pero no todas las apps funcionan (drivers, JIT propios, anticheat).",
            }
        }
        Tipo::Windows | Tipo::Msi => {
            if !e.tiene("winapps") {
                return Err("Sin Wine, los programas de Windows necesitan una VM Windows: ejecuta «forja-compat preparar-windows» (QEMU/KVM + WinApps, requiere licencia de Windows y ~25 GB). Antes, prueba «forja-compat equivalente <nombre>».".into());
            }
            Plan {
                ruta: "VM Windows ligera (WinApps, RDP RemoteApp)",
                ordenes: vec![con(&["winapps", "manual"])],
                limites: "Ventanas sueltas servidas por una VM real: compatibilidad casi total, pero consume RAM (~4 GB), sin aceleración 3D y sin juegos con anticheat.",
            }
        }
        Tipo::Apk => Plan {
            ruta: "Android (forja-android/Waydroid)",
            ordenes: vec![v(&["forja-android", "instalar", archivo])],
            limites:
                "Waydroid necesita Wayland; apps que exigen Play Integrity estricta pueden fallar.",
        },
        Tipo::Deb | Tipo::Rpm => {
            let distro = if tipo == Tipo::Deb {
                "ubuntu"
            } else {
                "fedora"
            };
            let gestor = if tipo == Tipo::Deb { "apt-get" } else { "dnf" };
            let caja = format!("forja-{distro}");
            Plan {
                ruta: "contenedor Distrobox de otra distro",
                ordenes: vec![
                    v(&["distrobox", "create", "--yes", "--name", &caja, "--image", &format!("{distro}:latest")]),
                    v(&["distrobox", "enter", &caja, "--", "sudo", gestor, "install", "-y", archivo]),
                ],
                limites: "La app vive en un contenedor que comparte tu carpeta personal; exporta su lanzador con distrobox-export. Módulos de kernel no funcionan.",
            }
        }
        Tipo::Desconocido => return Err("Tipo de archivo no reconocido".into()),
    })
}

/// Rutas de equivalencia antes de virtualizar: nativo, Flatpak y web.
pub fn plan_equivalente(nombre: &str) -> Vec<Vec<String>> {
    vec![
        v(&["forja-app", "buscar", nombre]),
        v(&["flatpak", "search", nombre]),
        v(&[
            "xdg-open",
            &format!("https://alternativeto.net/software/{nombre}/?platform=linux"),
        ]),
    ]
}

/// Crea una app web instalable (PWA) con el navegador del sistema.
pub fn plan_web(url: &str, navegador: &str) -> Vec<String> {
    v(&[navegador, &format!("--app={url}")])
}
