//! Administra motores de escritorio y su sesión de inicio.

use anyhow::{bail, ensure, Context, Result};
use clap::{Parser, Subcommand};
use forja_tema::{actual, aplicar, guardar};
use std::{
    collections::BTreeSet,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};
use toml::Table;

const GREETD: &str = "etc/greetd/config.toml";

#[derive(Parser)]
struct Cli {
    /// Raíz del sistema Arch. Las operaciones reales requieren permisos de administrador.
    #[arg(long, env = "FORJA_HOME", global = true, default_value = "/")]
    raiz: PathBuf,
    #[command(subcommand)]
    accion: Accion,
}

#[derive(Subcommand)]
enum Accion {
    /// Muestra el catálogo, la RAM estimada y el estado de instalación.
    Listar,
    /// Instala uno o más motores sin cambiar la sesión predeterminada.
    Instalar {
        #[arg(required = true)]
        motores: Vec<String>,
        #[arg(long, visible_alias = "simular")]
        dry_run: bool,
    },
    /// Instala el motor si falta y lo selecciona para el próximo inicio de sesión.
    Usar { motor: String },
    /// Retira paquetes exclusivos del motor sin quitar dependencias ni el motor activo.
    Quitar { motor: String },
    /// Configura una sesión y reaplica el tema en una raíz de ensayo.
    Cambiar { motor: String },
}

fn texto<'a>(motor: &'a Table, campo: &str) -> Result<&'a str> {
    motor
        .get(campo)
        .and_then(toml::Value::as_str)
        .with_context(|| format!("Sin campo {campo}"))
}

fn paquetes(motor: &Table) -> Result<Vec<&str>> {
    motor
        .get("paquetes")
        .and_then(toml::Value::as_array)
        .context("Sin paquetes")?
        .iter()
        .map(|v| {
            let p = v.as_str().context("Paquete inválido")?;
            ensure!(
                p.starts_with(|c: char| c.is_ascii_alphanumeric())
                    && p.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.+".contains(&b)),
                "Paquete inválido: {p}"
            );
            Ok(p)
        })
        .collect()
}

fn pacman(raiz: &Path) -> Command {
    let mut cmd = Command::new("pacman");
    if raiz != Path::new("/") {
        cmd.arg("--root").arg(raiz);
    }
    cmd
}

fn instalados(raiz: &Path) -> Result<BTreeSet<String>> {
    let salida = pacman(raiz).arg("-Qq").output()?;
    ensure!(
        salida.status.success(),
        "No se pudo consultar la base local de pacman"
    );
    Ok(String::from_utf8(salida.stdout)?
        .lines()
        .map(str::to_owned)
        .collect())
}

fn ejecutar(cmd: &mut Command) -> Result<()> {
    let estado = cmd
        .status()
        .with_context(|| format!("No se pudo ejecutar {cmd:?}"))?;
    ensure!(estado.success(), "Falló {cmd:?}: {estado}");
    Ok(())
}

fn comando(sesion: &str) -> String {
    format!("tuigreet --cmd '{sesion}'")
}

fn configurar(raiz: &Path, sesion: &str) -> Result<()> {
    let contenido = format!(
        "[terminal]\nvt = 1\n\n[default_session]\ncommand = {:?}\nuser = \"greeter\"\n",
        comando(sesion)
    );
    if fs::read_to_string(raiz.join(GREETD)).is_ok_and(|actual| actual == contenido) {
        return Ok(());
    }
    guardar(raiz, GREETD, &contenido)?;
    fs::set_permissions(raiz.join(GREETD), fs::Permissions::from_mode(0o644))?;
    Ok(())
}

fn activo(raiz: &Path) -> Result<Option<String>> {
    match fs::read_to_string(raiz.join(GREETD)) {
        Ok(config) => Ok(config
            .parse::<Table>()?
            .get("default_session")
            .and_then(|s| s.get("command"))
            .and_then(toml::Value::as_str)
            .map(str::to_owned)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn quitar(raiz: &Path, catalogo: &Table, motor: &Table, nombre: &str) -> Result<()> {
    let sesion = texto(motor, "sesion")?;
    if activo(raiz)?.is_some_and(|cmd| cmd.contains(sesion)) {
        bail!("No se puede quitar el motor activo: {nombre}");
    }
    let instalados = instalados(raiz)?;
    let mut compartidos = BTreeSet::new();
    for (otro, ficha) in catalogo {
        if otro != nombre {
            compartidos.extend(paquetes(ficha.as_table().context("Motor inválido")?)?);
        }
    }
    let retirar: Vec<_> = paquetes(motor)?
        .into_iter()
        .filter(|p| instalados.contains(*p) && !compartidos.contains(*p))
        .collect();
    if !retirar.is_empty() {
        ejecutar(pacman(raiz).arg("-R").args(retirar))?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let Cli { raiz, accion } = Cli::parse();
    let ruta = forja_tema::datos::ruta("motores.toml");
    let catalogo = match fs::read_to_string(ruta) {
        Ok(s) => s.parse::<Table>()?,
        Err(e)
            if e.kind() == std::io::ErrorKind::NotFound
                && std::env::var_os("FORJA_DATOS").is_none() =>
        {
            include_str!("../motores.toml").parse::<Table>()?
        }
        Err(e) => return Err(e.into()),
    };
    let buscar = |nombre: &str| {
        catalogo
            .get(nombre)
            .and_then(toml::Value::as_table)
            .with_context(|| format!("Motor desconocido: {nombre}"))
    };
    match accion {
        Accion::Listar => {
            let instalados = instalados(&raiz).ok();
            let activa = activo(&raiz).ok().flatten();
            for nombre in catalogo.keys() {
                let ficha = buscar(nombre)?;
                let estado = match &instalados {
                    Some(pkgs) if paquetes(ficha)?.iter().all(|p| pkgs.contains(*p)) => "instalado",
                    Some(_) => "no instalado",
                    None => "instalación no verificable",
                };
                let marca = if activa
                    .as_ref()
                    .is_some_and(|cmd| cmd == &comando(texto(ficha, "sesion").unwrap_or_default()))
                {
                    ", activo"
                } else {
                    ""
                };
                println!(
                    "{nombre}: ~{} MB | {estado}{marca} | {}",
                    ficha["ram_mb"],
                    texto(ficha, "descripcion")?
                );
            }
        }
        Accion::Instalar { motores, dry_run } => {
            let mut pkgs = BTreeSet::new();
            for motor in &motores {
                pkgs.extend(paquetes(buscar(motor)?)?);
            }
            if dry_run {
                println!(
                    "pacman -S --needed {}",
                    pkgs.into_iter().collect::<Vec<_>>().join(" ")
                );
            } else {
                ejecutar(pacman(&raiz).args(["-S", "--needed"]).args(pkgs))?;
            }
        }
        Accion::Usar { motor } => {
            let ficha = buscar(&motor)?;
            let sesion = texto(ficha, "sesion")?;
            let pkgs = instalados(&raiz)?;
            let faltantes: Vec<_> = ["greetd", "greetd-tuigreet"]
                .into_iter()
                .chain(paquetes(ficha)?)
                .filter(|p| !pkgs.contains(*p))
                .collect();
            if !faltantes.is_empty() {
                ejecutar(pacman(&raiz).args(["-S", "--needed"]).args(faltantes))?;
            }
            ejecutar(
                Command::new("systemctl")
                    .arg("--root")
                    .arg(&raiz)
                    .args(["enable", "greetd.service"]),
            )?;
            configurar(&raiz, sesion)?;
            println!("Motor predeterminado: {motor}");
        }
        Accion::Quitar { motor } => quitar(&raiz, &catalogo, buscar(&motor)?, &motor)?,
        Accion::Cambiar { motor } => {
            ensure!(
                raiz != Path::new("/"),
                "Para cambiar la sesión del sistema usa `forja-motor usar`"
            );
            let sesion = texto(buscar(&motor)?, "sesion")?;
            let tema = actual(&raiz)?.unwrap_or_else(|| "forja".into());
            aplicar(&raiz, &tema)?;
            configurar(&raiz, sesion)?;
            println!("Motor: {motor}, tema: {tema}");
        }
    }
    Ok(())
}
