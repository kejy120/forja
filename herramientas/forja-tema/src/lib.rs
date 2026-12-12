//! Catálogo de paletas y generación de configuración de escritorio para Forja.

#[path = "../../datos.rs"]
/// Acceso a archivos de datos compartidos con las herramientas de Forja.
pub mod datos;
use anyhow::{ensure, Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
};

const ESTADO: &str = ".config/forja/tema";
fn temas() -> PathBuf {
    std::env::var_os("FORJA_TEMAS").map_or_else(|| datos::ruta("temas"), PathBuf::from)
}
/// Enumera los temas disponibles.
///
/// # Errors
///
/// Si no se puede cargar el catálogo.
pub fn listar() -> Result<Vec<String>> {
    let mut nombres = vec![];
    for dir in fs::read_dir(temas())? {
        let dir = dir?;
        if dir.path().join("tema.toml").is_file() {
            nombres.push(
                dir.file_name()
                    .into_string()
                    .map_err(|_| anyhow::anyhow!("Nombre no UTF-8"))?,
            );
        }
    }
    nombres.sort();
    Ok(nombres)
}
/// Lee el tema seleccionado bajo la raíz especificada, si existe.
///
/// # Errors
///
/// Si el archivo de estado no puede leerse.
pub fn actual(raiz: &Path) -> Result<Option<String>> {
    match fs::read_to_string(raiz.join(ESTADO)) {
        Ok(s) => Ok(Some(s.trim().to_owned())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

// No seguir enlaces que redirijan las escrituras fuera de la raíz de ensayo.
/// Guarda un archivo de configuración bajo la raíz.
///
/// # Errors
///
/// Si la ruta escapa de la raíz, contiene enlaces o falla la escritura.
pub fn guardar(raiz: &Path, ruta: &str, texto: &str) -> Result<()> {
    ensure!(!raiz.as_os_str().is_empty(), "Raíz vacía");
    let mut destino = raiz.to_owned();
    for parte in Path::new(ruta).components() {
        ensure!(
            matches!(parte, std::path::Component::Normal(_)),
            "Ruta no válida"
        );
        destino.push(parte);
        ensure!(
            !destino.is_symlink(),
            "Enlace no permitido: {}",
            destino.display()
        );
    }
    let padre = destino.parent().context("Sin directorio padre")?;
    fs::create_dir_all(padre)?;
    let mut tmp = tempfile::NamedTempFile::new_in(padre)?;
    std::io::Write::write_all(&mut tmp, texto.as_bytes())?;
    tmp.persist(destino)?;
    Ok(())
}

/// Genera la configuración de escritorio para la paleta indicada.
///
/// # Errors
///
/// Si el tema no existe, sus datos no son válidos o no pueden escribirse.
pub fn aplicar(raiz: &Path, nombre: &str) -> Result<()> {
    ensure!(
        listar()?.iter().any(|n| n == nombre),
        "Tema desconocido: {nombre}"
    );
    let datos =
        fs::read_to_string(temas().join(nombre).join("tema.toml"))?.parse::<toml::Table>()?;
    let mut vars = std::collections::HashMap::new();
    for campo in ["fuente", "cursor", "iconos", "fondo"] {
        vars.insert(
            campo.to_string(),
            datos
                .get(campo)
                .and_then(|v| v.as_str())
                .context(campo)?
                .to_string(),
        );
    }
    let paleta = datos.get("paleta").context("Falta paleta")?;
    for i in 0..16 {
        let clave = format!("base{i:02X}");
        let color = paleta
            .get(&clave)
            .and_then(|v| v.as_str())
            .with_context(|| clave.clone())?;
        let hex = color.strip_prefix('#').context("Falta #")?;
        ensure!(
            hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
            "Color inválido: {color}"
        );
        let rgb = u32::from_str_radix(hex, 16)?;
        vars.insert(
            format!("{clave}.rgb"),
            format!("{},{},{}", rgb >> 16, (rgb >> 8) & 255, rgb & 255),
        );
        vars.insert(format!("{clave}.hex"), hex.to_owned());
        vars.insert(clave, color.to_owned());
    }
    let plantillas = temas().join("plantillas");
    let destinos = fs::read_to_string(plantillas.join("destinos.toml"))?.parse::<toml::Table>()?;
    ensure!(!destinos.is_empty(), "Sin plantillas");
    let mut archivos = vec![];
    for (archivo, ruta) in &destinos {
        let mut texto = fs::read_to_string(plantillas.join(archivo))?;
        for (k, v) in &vars {
            texto = texto.replace(&format!("{{{{{k}}}}}"), v);
        }
        ensure!(!texto.contains("{{"), "Variable desconocida en {archivo}");
        archivos.push((ruta.as_str().context("Destino inválido")?, texto));
    }
    for (ruta, texto) in archivos {
        guardar(raiz, ruta, &texto)?;
    }
    guardar(raiz, ESTADO, &format!("{nombre}\n"))
}
