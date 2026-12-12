use anyhow::{bail, Context, Result};
use std::{fmt, path::PathBuf, process::Command};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Orden(pub Vec<String>);

impl Orden {
    pub fn de(partes: &[&str]) -> Self {
        Self(partes.iter().map(|p| (*p).to_owned()).collect())
    }
}

impl fmt::Display for Orden {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let partes: Vec<String> = self
            .0
            .iter()
            .map(|a| {
                if !a.is_empty()
                    && a.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_+.-/=:,@".contains(&b))
                {
                    a.clone()
                } else {
                    format!("'{}'", a.replace('\'', "'\\''"))
                }
            })
            .collect();
        f.write_str(&partes.join(" "))
    }
}

/// Acceso al sistema. Las pruebas lo sustituyen por un doble.
pub trait Entorno {
    /// Ejecuta y devuelve la salida estándar, o None si el programa no existe o falla.
    fn consultar(&mut self, orden: &Orden) -> Option<String>;
    fn ejecutar(&mut self, orden: &Orden) -> Result<()>;
    fn var(&self, nombre: &str) -> Option<String>;
    fn leer(&self, ruta: &str) -> Option<String>;
    fn es_root(&self) -> bool;
    /// Escribe un archivo del sistema, con sudo si no somos root.
    fn escribir_sistema(&mut self, ruta: &str, contenido: &str) -> Result<()>;
}

pub struct Real;

impl Entorno for Real {
    fn consultar(&mut self, orden: &Orden) -> Option<String> {
        let salida = Command::new(&orden.0[0])
            .args(&orden.0[1..])
            .env("LC_ALL", "C")
            .output()
            .ok()?;
        salida
            .status
            .success()
            .then(|| String::from_utf8_lossy(&salida.stdout).into_owned())
    }

    fn ejecutar(&mut self, orden: &Orden) -> Result<()> {
        let estado = Command::new(&orden.0[0])
            .args(&orden.0[1..])
            .status()
            .with_context(|| format!("No se pudo ejecutar {orden}"))?;
        if !estado.success() {
            bail!("{orden} falló: {estado}");
        }
        Ok(())
    }

    fn var(&self, nombre: &str) -> Option<String> {
        std::env::var(nombre).ok().filter(|v| !v.is_empty())
    }

    fn leer(&self, ruta: &str) -> Option<String> {
        std::fs::read_to_string(ruta).ok()
    }

    fn escribir_sistema(&mut self, ruta: &str, contenido: &str) -> Result<()> {
        use std::io::Write;
        if self.es_root() {
            let destino = std::path::Path::new(ruta);
            let dir = destino.parent().context("ruta sin padre")?;
            std::fs::create_dir_all(dir)?;
            let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
            tmp.write_all(contenido.as_bytes())?;
            tmp.persist(destino)?;
            return Ok(());
        }
        let mut hijo = Command::new("sudo")
            .args(["tee", ruta])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .context("No se pudo ejecutar sudo tee")?;
        hijo.stdin
            .take()
            .context("sin stdin")?
            .write_all(contenido.as_bytes())?;
        if !hijo.wait()?.success() {
            bail!("sudo tee {ruta} falló");
        }
        Ok(())
    }

    fn es_root(&self) -> bool {
        Command::new("id")
            .arg("-u")
            .output()
            .is_ok_and(|s| String::from_utf8_lossy(&s.stdout).trim() == "0")
    }
}

pub fn hogar(e: &impl Entorno) -> Result<PathBuf> {
    e.var("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .context("HOME no está definido")
}

pub fn datos(e: &impl Entorno) -> Result<PathBuf> {
    match e
        .var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        Some(p) => Ok(p),
        None => Ok(hogar(e)?.join(".local/share")),
    }
}
