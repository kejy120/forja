//! Interfaz para buscar, instalar y quitar aplicaciones desde varias fuentes.

mod catalogo;
mod comandos;
mod fuentes;
mod libres;
mod tienda;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use comandos::{Ejecutor, Sistema};
use fuentes::{nombre_valido, Distro, Fuente};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Parser)]
#[command(about = "Busca y gestiona aplicaciones en Forja")]
struct Cli {
    #[command(subcommand)]
    accion: Accion,
}

#[derive(Subcommand)]
enum Accion {
    /// Consulta repositorios, AUR y Flatpak.
    Buscar {
        /// Exige metadatos de licencia libre y verificación en Flathub.
        #[arg(long)]
        libre: bool,
        #[arg(value_parser = validar)]
        nombre: String,
    },
    /// Selecciona varias aplicaciones libres por nombre o categoría en la terminal.
    Tienda {
        #[arg(long)]
        simular: bool,
    },
    /// Lista las aplicaciones libres incluidas en la selección local.
    Catalogo { categoria: Option<String> },
    /// Comprueba la licencia de paquetes oficiales antes de instalar.
    Comprobar {
        /// Descarga bases nuevas en un directorio temporal, sin actualizar las del anfitrión.
        #[arg(long)]
        sincronizar: bool,
        #[arg(required=true,value_parser=validar)]
        paquetes: Vec<String>,
    },
    /// Instala desde la primera fuente exacta disponible.
    Instalar {
        #[arg(value_parser = validar)]
        nombre: String,
        /// Distribución del contenedor si no se encuentra la aplicación en el anfitrión.
        #[arg(long, value_enum, default_value = "ubuntu")]
        distro: Distro,
        /// Muestra las órdenes sin instalar ni modificar el registro de Forja.
        #[arg(long)]
        simular: bool,
    },
    /// Lista las aplicaciones registradas por forja-app para el usuario actual.
    Listar,
    /// Elimina una aplicación registrada sin borrar su contenedor.
    Quitar {
        #[arg(value_parser = validar)]
        nombre: String,
    },
}

fn validar(nombre: &str) -> std::result::Result<String, String> {
    nombre_valido(nombre)
        .then(|| nombre.into())
        .ok_or_else(|| "Nombre de paquete o ID inválido".into())
}

fn lanzador_valido(ruta: &str) -> bool {
    let ruta = Path::new(ruta);
    ruta.parent().and_then(Path::to_str).is_some_and(|dir| {
        matches!(
            dir,
            "/usr/share/applications" | "/usr/local/share/applications"
        )
    }) && ruta.extension().is_some_and(|ext| ext == "desktop")
        && ruta
            .file_name()
            .and_then(|archivo| archivo.to_str())
            .is_some_and(nombre_valido)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Aplicacion {
    nombre: String,
    id: String,
    fuente: Fuente,
    exportada: bool,
    lanzadores: Vec<String>,
}

struct Registro(PathBuf);

impl Registro {
    fn del_usuario() -> Result<Self> {
        let base = env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|ruta| ruta.is_absolute())
            .or_else(|| {
                env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|ruta| ruta.is_absolute())
                    .map(|ruta| ruta.join(".local/state"))
            })
            .context("No se encontró un directorio de estado: define HOME o XDG_STATE_HOME")?;
        Ok(Self(base.join("forja-app")))
    }

    fn ruta(&self, nombre: &str) -> PathBuf {
        self.0.join(format!("{nombre}.toml"))
    }

    fn leer(ruta: &Path) -> Result<Aplicacion> {
        let app: Aplicacion = toml::from_str(&fs::read_to_string(ruta)?)
            .with_context(|| format!("Registro inválido: {}", ruta.display()))?;
        if !nombre_valido(&app.nombre)
            || !nombre_valido(&app.id)
            || app.lanzadores.iter().any(|ruta| !lanzador_valido(ruta))
            || ruta.file_stem().and_then(|s| s.to_str()) != Some(&app.nombre)
        {
            bail!("Entrada inválida: {}", ruta.display());
        }
        Ok(app)
    }

    fn listar(&self) -> Result<Vec<Aplicacion>> {
        let entradas = match fs::read_dir(&self.0) {
            Ok(entradas) => entradas,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let mut apps = Vec::new();
        for entrada in entradas {
            let ruta = entrada?.path();
            if ruta.extension().is_some_and(|ext| ext == "toml") {
                apps.push(Self::leer(&ruta)?);
            }
        }
        apps.sort_by(|a, b| a.nombre.cmp(&b.nombre));
        Ok(apps)
    }

    fn guardar(&self, app: &Aplicacion) -> Result<()> {
        fs::create_dir_all(&self.0)?;
        let mut archivo = tempfile::NamedTempFile::new_in(&self.0)?;
        archivo.write_all(toml::to_string(app)?.as_bytes())?;
        archivo.persist(self.ruta(&app.nombre))?;
        Ok(())
    }

    fn quitar(&self, nombre: &str) -> Result<()> {
        fs::remove_file(self.ruta(nombre))?;
        Ok(())
    }
}

fn instalar(
    ejecutor: &mut impl Ejecutor,
    registro: &Registro,
    nombre: String,
    distro: Distro,
    simular: bool,
    salida: &mut impl Write,
) -> Result<()> {
    let apps = registro.listar()?;
    let existente = apps.iter().find(|app| app.nombre == nombre);
    let (mut app, pasos) = if let Some(app) = existente {
        if !matches!(app.fuente, Fuente::Contenedor { .. }) || app.exportada {
            bail!("{nombre} ya está registrado");
        }
        (app.clone(), Vec::new())
    } else {
        let (fuente, id) = fuentes::resolver(ejecutor, &nombre, distro)?;
        if let Some(otra) = apps.iter().find(|app| app.id == id && app.fuente == fuente) {
            bail!("{id} ya está registrado como {}", otra.nombre);
        }
        let pasos = fuente.instalar(ejecutor, &id)?;
        (
            Aplicacion {
                nombre,
                id,
                fuente,
                exportada: false,
                lanzadores: Vec::new(),
            },
            pasos,
        )
    };
    let consulta = app.fuente.consultar_lanzadores(&app.id);
    if simular {
        writeln!(salida, "Plan: {} [{}]", app.id, app.fuente.etiqueta())?;
        for orden in pasos.into_iter().chain(consulta) {
            writeln!(salida, "  {orden}")?;
        }
        if let Some(orden) = app.fuente.exportar("<lanzador.desktop>", false) {
            writeln!(salida, "  {orden} (por cada lanzador del paquete)")?;
        }
        return Ok(());
    }
    for orden in pasos {
        ejecutor.ejecutar(orden)?;
    }
    registro.guardar(&app)?;
    if let Some(consulta) = consulta {
        let ayuda = || {
            format!("{} quedó instalado pero no se pudo exportar. Reintenta con instalar o elimínalo con quitar.", app.nombre)
        };
        let archivos = ejecutor
            .consultar(consulta, false)
            .with_context(ayuda)?
            .with_context(ayuda)?;
        let mut lanzadores = archivos
            .lines()
            .map(str::trim)
            .filter(|ruta| lanzador_valido(ruta))
            .collect::<Vec<_>>();
        lanzadores.sort_unstable();
        lanzadores.dedup();
        if lanzadores.is_empty() {
            bail!("{} no contiene lanzadores .desktop para exportar. El paquete quedó instalado y puedes eliminarlo con quitar.", app.nombre);
        }
        for lanzador in lanzadores {
            if !app.lanzadores.iter().any(|ruta| ruta == lanzador) {
                if let Some(orden) = app.fuente.exportar(lanzador, false) {
                    ejecutor.ejecutar(orden).with_context(ayuda)?;
                }
                app.lanzadores.push(lanzador.into());
                registro.guardar(&app)?;
            }
        }
        app.exportada = true;
        registro.guardar(&app)?;
    }
    writeln!(
        salida,
        "{} instalado [{}]",
        app.nombre,
        app.fuente.etiqueta()
    )?;
    Ok(())
}

fn quitar(
    ejecutor: &mut impl Ejecutor,
    registro: &Registro,
    nombre: &str,
    salida: &mut impl Write,
) -> Result<()> {
    let mut app = registro
        .listar()?
        .into_iter()
        .find(|app| app.nombre == nombre)
        .with_context(|| format!("{nombre} no está registrado por forja-app"))?;
    while let Some(lanzador) = app.lanzadores.pop() {
        if let Some(orden) = app.fuente.exportar(&lanzador, true) {
            ejecutor.ejecutar(orden)?;
        }
        app.exportada = false;
        registro.guardar(&app)?;
    }
    ejecutor.ejecutar(app.fuente.quitar(&app.id))?;
    registro.quitar(nombre)?;
    writeln!(salida, "{nombre} eliminado")?;
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut salida = std::io::stdout().lock();
    match cli.accion {
        Accion::Tienda { simular } => tienda::abrir(simular, &mut salida),
        Accion::Catalogo { categoria } => {
            for a in catalogo::APPS.iter().filter(|a| {
                categoria
                    .as_ref()
                    .is_none_or(|c| a.categoria.to_lowercase() == c.to_lowercase())
            }) {
                writeln!(
                    salida,
                    "{}\t{}\t{}\t{}\t{}",
                    a.categoria, a.id, a.nombre, a.origen, a.descripcion
                )?;
            }
            Ok(())
        }
        Accion::Comprobar {
            paquetes,
            sincronizar,
        } => {
            let temporal = sincronizar.then(tempfile::tempdir).transpose()?;
            let base = temporal
                .as_ref()
                .map(|dir| dir.path().to_str().context("Ruta temporal inválida"))
                .transpose()?;
            if let Some(ruta) = base {
                Sistema.ejecutar(comandos::Orden::nueva(
                    "pacman",
                    &["-Sy", "--dbpath", ruta, "--logfile", "/dev/null"],
                ))?;
            }
            for id in paquetes {
                if !libres::repo(&mut Sistema, &id, base) {
                    bail!("Licencia libre no comprobada: {id}");
                }
            }
            Ok(())
        }
        Accion::Buscar { nombre, libre } => {
            let mut resultados = fuentes::buscar(&mut Sistema, &nombre)?;
            if libre {
                resultados.retain(|h| libres::permitido(&mut Sistema, h));
            }
            if resultados.is_empty() {
                writeln!(salida, "Sin resultados para {nombre}")?;
            }
            for hallazgo in resultados {
                writeln!(salida, "{}\t{}", hallazgo.id, hallazgo.fuente.etiqueta())?;
            }
            Ok(())
        }
        Accion::Instalar {
            nombre,
            distro,
            simular,
        } => instalar(
            &mut Sistema,
            &Registro::del_usuario()?,
            nombre,
            distro,
            simular,
            &mut salida,
        ),
        Accion::Listar => {
            for app in Registro::del_usuario()?.listar()? {
                let estado = if matches!(app.fuente, Fuente::Contenedor { .. }) && !app.exportada {
                    " (sin exportar)"
                } else {
                    ""
                };
                writeln!(
                    salida,
                    "{}\t{}\t{}{estado}",
                    app.nombre,
                    app.id,
                    app.fuente.etiqueta()
                )?;
            }
            Ok(())
        }
        Accion::Quitar { nombre } => quitar(
            &mut Sistema,
            &Registro::del_usuario()?,
            &nombre,
            &mut salida,
        ),
    }
}

#[cfg(test)]
mod pruebas;
