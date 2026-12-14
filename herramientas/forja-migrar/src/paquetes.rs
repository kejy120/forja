//! Compara las huellas históricas de configuración sin ejecutar software del disco rescatado.
use super::seguro;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Default)]
pub(crate) struct Originales(BTreeMap<PathBuf, String>);
impl Originales {
    pub(crate) fn leer(raiz: &Path) -> Self {
        let mut resultado = Self::default();
        let mut leer = |ruta: &Path| {
            let Ok(src) = seguro(raiz, ruta) else { return };
            if !src.is_file() {
                return;
            }
            let Ok(datos) = fs::read_to_string(src) else {
                return;
            };
            for linea in datos.lines() {
                let mut campos = linea.split_whitespace();
                let (Some(p), Some(md5)) = (campos.next(), campos.next()) else {
                    continue;
                };
                let p = Path::new(p.trim_start_matches('/'));
                if p.starts_with("etc")
                    && md5.len() == 32
                    && md5.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    resultado.0.insert(p.into(), md5.into());
                }
            }
        };
        leer(Path::new("var/lib/dpkg/status"));
        let base = Path::new("var/lib/pacman/local");
        if let Ok(dir) = seguro(raiz, base) {
            for entrada in fs::read_dir(dir).into_iter().flatten().flatten() {
                leer(&base.join(entrada.file_name()).join("files"));
            }
        }
        resultado
    }
    pub(crate) fn intacto(&self, ruta: &Path, src: &Path) -> bool {
        let Some(md5) = self.0.get(ruta) else {
            return false;
        };
        if !src.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return false;
        }
        // MD5 solo identifica el valor de fábrica. El manifiesto siempre usa SHA-256.
        let Ok(f) = fs::File::open(src) else {
            return false;
        };
        Command::new("md5sum")
            .stdin(f)
            .output()
            .is_ok_and(|o| o.status.success() && o.stdout.starts_with(md5.as_bytes()))
    }
}
