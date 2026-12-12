use anyhow::{bail, Context, Result};
use std::{io, process::Command};

#[derive(Debug, PartialEq, Eq)]
pub struct Orden {
    programa: &'static str,
    argumentos: Vec<String>,
}

impl Orden {
    pub fn nueva(programa: &'static str, argumentos: &[&str]) -> Self {
        Self {
            programa,
            argumentos: argumentos.iter().map(|arg| (*arg).into()).collect(),
        }
    }

    pub fn dentro(caja: &str, argumentos: &[&str]) -> Self {
        let mut args = vec!["enter", "--name", caja, "--"];
        args.extend(argumentos);
        Self::nueva("distrobox", &args)
    }

    pub fn dentro_sin_terminal(caja: &str, argumentos: &[&str]) -> Self {
        let mut orden = Self::dentro(caja, argumentos);
        orden.argumentos.insert(1, "--no-tty".into());
        orden
    }

    fn comando(&self) -> Command {
        let mut cmd = Command::new(self.programa);
        cmd.args(&self.argumentos).env("LC_ALL", "C");
        cmd
    }
}

impl std::fmt::Display for Orden {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.programa)?;
        for arg in &self.argumentos {
            if arg
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_+.-/=:,\\".contains(&b))
            {
                write!(f, " {arg}")?;
            } else {
                write!(f, " '{}'", arg.replace('\'', "'\\''"))?;
            }
        }
        Ok(())
    }
}

pub trait Ejecutor {
    fn consultar(&mut self, orden: Orden, sin_resultados: bool) -> Result<Option<String>>;
    fn ejecutar(&mut self, orden: Orden) -> Result<()>;
}

pub struct Sistema;

impl Ejecutor for Sistema {
    fn consultar(&mut self, orden: Orden, sin_resultados: bool) -> Result<Option<String>> {
        let salida = match orden.comando().output() {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            otra => otra.with_context(|| format!("No se pudo ejecutar {orden}"))?,
        };
        if !salida.status.success()
            && !(sin_resultados && salida.status.code() == Some(1) && salida.stderr.is_empty())
        {
            bail!(
                "{orden}: {} ({})",
                String::from_utf8_lossy(&salida.stderr).trim(),
                salida.status
            );
        }
        Ok(Some(String::from_utf8_lossy(&salida.stdout).into_owned()))
    }

    fn ejecutar(&mut self, orden: Orden) -> Result<()> {
        let estado = orden
            .comando()
            .status()
            .with_context(|| format!("No se pudo ejecutar {orden}"))?;
        if !estado.success() {
            bail!("{orden} falló: {estado}");
        }
        Ok(())
    }
}
