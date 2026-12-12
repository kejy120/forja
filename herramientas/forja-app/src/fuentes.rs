use crate::comandos::{Ejecutor, Orden};
use anyhow::{bail, Result};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, ValueEnum, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Distro {
    #[default]
    Ubuntu,
    Fedora,
    Debian,
    Arch,
}

impl Distro {
    pub fn nombre(self) -> &'static str {
        match self {
            Self::Ubuntu => "ubuntu",
            Self::Fedora => "fedora",
            Self::Debian => "debian",
            Self::Arch => "arch",
        }
    }

    fn imagen(self) -> &'static str {
        match self {
            Self::Ubuntu => "docker.io/library/ubuntu:24.04",
            Self::Fedora => "registry.fedoraproject.org/fedora:latest",
            Self::Debian => "docker.io/library/debian:stable",
            Self::Arch => "docker.io/library/archlinux:latest",
        }
    }

    fn caja(self) -> String {
        format!("forja-{}", self.nombre())
    }

    fn instalar(self, ejecutor: &mut impl Ejecutor, id: &str) -> Result<Vec<Orden>> {
        let caja = self.caja();
        let lista = ejecutor
            .consultar(Orden::nueva("distrobox", &["list", "--no-color"]), false)?
            .ok_or_else(|| anyhow::anyhow!("Distrobox no está instalado"))?;
        let mut pasos = Vec::new();
        if !lista.lines().any(|linea| {
            linea
                .split('|')
                .nth(1)
                .is_some_and(|nombre| nombre.trim() == caja)
        }) {
            pasos.push(Orden::nueva(
                "distrobox",
                &["create", "--name", &caja, "--image", self.imagen(), "--yes"],
            ));
        }
        match self {
            Self::Ubuntu | Self::Debian => {
                let exacto = format!("?exact-name({id})");
                pasos.push(Orden::dentro(&caja, &["sudo", "apt-get", "update"]));
                pasos.push(Orden::dentro(
                    &caja,
                    &["sudo", "apt-get", "install", "-y", "--", &exacto],
                ));
            }
            Self::Fedora => pasos.push(Orden::dentro(
                &caja,
                &["sudo", "dnf", "install", "-y", "--", id],
            )),
            Self::Arch => pasos.push(Orden::dentro(
                &caja,
                &[
                    "sudo",
                    "pacman",
                    "-Syu",
                    "--needed",
                    "--noconfirm",
                    "--",
                    id,
                ],
            )),
        }
        Ok(pasos)
    }

    fn quitar(self, id: &str) -> Orden {
        let caja = self.caja();
        let exacto = format!("?exact-name({id})");
        let args: &[&str] = match self {
            Self::Ubuntu | Self::Debian => &["sudo", "apt-get", "remove", "-y", "--", &exacto],
            Self::Fedora => &["sudo", "dnf", "remove", "-y", "--", id],
            Self::Arch => &["sudo", "pacman", "-R", "--noconfirm", "--", id],
        };
        Orden::dentro(&caja, args)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Ayudante {
    Paru,
    Yay,
}

impl Ayudante {
    fn programa(self) -> &'static str {
        match self {
            Self::Paru => "paru",
            Self::Yay => "yay",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Fuente {
    Pacman,
    Aur { ayudante: Ayudante },
    Flatpak { remoto: String },
    Contenedor { distro: Distro },
}

impl Fuente {
    pub fn etiqueta(&self) -> String {
        match self {
            Self::Pacman => "pacman".into(),
            Self::Aur { ayudante } => format!("AUR ({})", ayudante.programa()),
            Self::Flatpak { remoto } => format!("Flatpak ({remoto})"),
            Self::Contenedor { distro } => distro.caja(),
        }
    }

    pub fn instalar(&self, ejecutor: &mut impl Ejecutor, id: &str) -> Result<Vec<Orden>> {
        Ok(match self {
            Self::Pacman => vec![Orden::nueva(
                "sudo",
                &["pacman", "-S", "--needed", "--", id],
            )],
            Self::Aur { ayudante } => vec![Orden::nueva(
                ayudante.programa(),
                &["-S", "--aur", "--needed", "--", id],
            )],
            Self::Flatpak { remoto } => {
                vec![Orden::nueva(
                    "flatpak",
                    &["install", "--", remoto, &format!("app/{id}")],
                )]
            }
            Self::Contenedor { distro } => distro.instalar(ejecutor, id)?,
        })
    }

    pub fn consultar_lanzadores(&self, id: &str) -> Option<Orden> {
        let Self::Contenedor { distro } = self else {
            return None;
        };
        let args: &[&str] = match distro {
            Distro::Ubuntu | Distro::Debian => &["dpkg-query", "-L", "--", id],
            Distro::Fedora => &["rpm", "-ql", "--", id],
            Distro::Arch => &["pacman", "-Qlq", "--", id],
        };
        Some(Orden::dentro_sin_terminal(&distro.caja(), args))
    }

    pub fn exportar(&self, lanzador: &str, quitar: bool) -> Option<Orden> {
        let Self::Contenedor { distro } = self else {
            return None;
        };
        let mut args = vec!["distrobox-export", "--app", lanzador];
        if quitar {
            args.push("--delete");
        }
        Some(Orden::dentro(&distro.caja(), &args))
    }

    pub fn quitar(&self, id: &str) -> Orden {
        match self {
            Self::Pacman | Self::Aur { .. } => Orden::nueva("sudo", &["pacman", "-R", "--", id]),
            Self::Flatpak { .. } => {
                Orden::nueva("flatpak", &["uninstall", "--", &format!("app/{id}")])
            }
            Self::Contenedor { distro } => distro.quitar(id),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Hallazgo {
    pub fuente: Fuente,
    pub id: String,
    nombre: String,
}

pub fn nombre_valido(nombre: &str) -> bool {
    nombre
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && nombre
            .as_bytes()
            .last()
            .is_some_and(u8::is_ascii_alphanumeric)
        && nombre
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+.-".contains(&b))
}

fn paquetes(salida: &str, fuente: &Fuente, aur: bool) -> Vec<Hallazgo> {
    salida
        .lines()
        .filter_map(|linea| {
            if linea.starts_with(char::is_whitespace) {
                return None;
            }
            let (repo, id) = linea.split_whitespace().next()?.split_once('/')?;
            (aur == (repo == "aur") && nombre_valido(id)).then(|| Hallazgo {
                fuente: fuente.clone(),
                id: id.into(),
                nombre: id.into(),
            })
        })
        .collect()
}

fn pacman(ejecutor: &mut impl Ejecutor, nombre: &str) -> Result<Vec<Hallazgo>> {
    let literal = nombre.replace('.', "\\.").replace('+', "\\+");
    let salida = ejecutor.consultar(
        Orden::nueva("pacman", &["-Ss", "--color", "never", "--", &literal]),
        true,
    )?;
    Ok(paquetes(
        salida.as_deref().unwrap_or_default(),
        &Fuente::Pacman,
        false,
    ))
}

fn aur(ejecutor: &mut impl Ejecutor, nombre: &str) -> Result<Vec<Hallazgo>> {
    for ayudante in [Ayudante::Paru, Ayudante::Yay] {
        if let Some(salida) = ejecutor.consultar(
            Orden::nueva(
                ayudante.programa(),
                &["-Ss", "--aur", "--color", "never", "--", nombre],
            ),
            true,
        )? {
            return Ok(paquetes(&salida, &Fuente::Aur { ayudante }, true));
        }
    }
    Ok(Vec::new())
}

fn flatpak(ejecutor: &mut impl Ejecutor, nombre: &str) -> Result<Vec<Hallazgo>> {
    let salida = ejecutor.consultar(
        Orden::nueva(
            "flatpak",
            &[
                "search",
                "--columns=application:f,name:f,remotes:f",
                "--",
                nombre,
            ],
        ),
        false,
    )?;
    Ok(salida
        .as_deref()
        .unwrap_or_default()
        .lines()
        .filter_map(|linea| {
            let mut campos = linea.split('\t');
            let id = campos.next()?.trim();
            let nombre = campos.next()?.trim();
            let remoto = campos.next()?.split(',').next()?.trim();
            (id.contains('.') && nombre_valido(id) && nombre_valido(remoto)).then(|| Hallazgo {
                fuente: Fuente::Flatpak {
                    remoto: remoto.into(),
                },
                id: id.into(),
                nombre: nombre.into(),
            })
        })
        .collect())
}

pub fn buscar(ejecutor: &mut impl Ejecutor, nombre: &str) -> Result<Vec<Hallazgo>> {
    let mut resultados = Vec::new();
    let mut errores = Vec::new();
    for consulta in [pacman, aur, flatpak] {
        match consulta(ejecutor, nombre) {
            Ok(hallazgos) => resultados.extend(hallazgos),
            Err(error) => errores.push(error.to_string()),
        }
    }
    if !errores.is_empty() {
        for error in errores {
            eprintln!("Aviso: {error}");
        }
        if resultados.is_empty() {
            bail!("No se pudo completar la búsqueda");
        }
    }
    Ok(resultados)
}

pub fn resolver(
    ejecutor: &mut impl Ejecutor,
    nombre: &str,
    distro: Distro,
) -> Result<(Fuente, String)> {
    for consulta in [pacman, aur] {
        if let Some(h) = consulta(ejecutor, nombre)?
            .into_iter()
            .find(|h| h.id == nombre)
        {
            return Ok((h.fuente, h.id));
        }
    }
    let flatpaks = flatpak(ejecutor, nombre)?;
    if let Some(h) = flatpaks.iter().find(|h| h.id.eq_ignore_ascii_case(nombre)) {
        return Ok((h.fuente.clone(), h.id.clone()));
    }
    let mut candidatos = flatpaks.into_iter().filter(|h| {
        h.nombre.eq_ignore_ascii_case(nombre)
            || h.id
                .rsplit('.')
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case(nombre))
    });
    if let Some(h) = candidatos.next() {
        if candidatos.any(|otro| otro.id != h.id) {
            bail!("Hay varios resultados Flatpak para {nombre}. Indica el ID completo.");
        }
        return Ok((h.fuente, h.id));
    }
    Ok((Fuente::Contenedor { distro }, nombre.into()))
}
