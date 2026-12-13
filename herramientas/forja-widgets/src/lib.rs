//! Tienda de widgets de escritorio para eww (Wayland y X11).
//!
//! Cada widget es un TOML con su código yuck. Instalar escribe
//! `<eww>/forja/<id>.yuck` y regenera `<eww>/forja/index.yuck`, que se incluye
//! una sola vez desde `eww.yuck`.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Catálogo propio, embebido en el binario.
pub const PROPIOS: [&str; 11] = [
    include_str!("../widgets/reloj.toml"),
    include_str!("../widgets/clima.toml"),
    include_str!("../widgets/cpu-ram.toml"),
    include_str!("../widgets/red.toml"),
    include_str!("../widgets/bateria.toml"),
    include_str!("../widgets/musica.toml"),
    include_str!("../widgets/calendario.toml"),
    include_str!("../widgets/notas.toml"),
    include_str!("../widgets/sistema-forja.toml"),
    include_str!("../widgets/gpu.toml"),
    include_str!("../widgets/disco.toml"),
];

const INCLUDE: &str = "(include \"./forja/index.yuck\")";
const IMPORT: &str = "@import \"forja/index\";";

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
/// Widget del catálogo.
pub struct Widget {
    /// Identificador único (minúsculas, cifras y guiones).
    pub id: String,
    /// Nombre visible.
    pub nombre: String,
    /// Descripción breve.
    pub descripcion: String,
    #[serde(default)]
    /// Etiquetas de búsqueda.
    pub etiquetas: Vec<String>,
    #[serde(default)]
    /// Paquetes que necesita.
    pub dependencias: Vec<String>,
    /// Consulta un servicio externo. Exige permiso explícito al instalar.
    #[serde(default)]
    pub red: bool,
    /// Definición eww en yuck.
    pub yuck: String,
    /// Estilos SCSS opcionales.
    #[serde(default)]
    pub scss: String,
}

/// Archivo remoto: `[[widget]]` repetido.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Remoto {
    #[serde(default)]
    widget: Vec<Widget>,
}

/// Configuración opcional de la fuente remota (`~/.config/forja/widgets.toml`).
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fuente {
    /// URL git del repositorio.
    pub git: String,
    /// SHA-256 esperado de `catalogo.toml` en ese repositorio.
    pub sha256: String,
    /// Rama a clonar.
    #[serde(default = "rama")]
    pub rama: String,
}
fn rama() -> String {
    "main".into()
}

fn id_valido(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn validar(w: &Widget) -> Result<()> {
    if !id_valido(&w.id) {
        bail!("id de widget inválido: {:?}", w.id);
    }
    if !w.yuck.contains(&format!("(defwidget forja-{} ", w.id)) {
        bail!("{}: debe definir (defwidget forja-{} ...)", w.id, w.id);
    }
    Ok(())
}

/// Lee el catálogo propio más, si existe, el remoto verificado en caché.
///
/// # Errors
///
/// Falla si algún TOML es inválido o hay ids repetidos.
pub fn catalogo(cache_remoto: Option<&Path>) -> Result<BTreeMap<String, Widget>> {
    let mut todos = BTreeMap::new();
    let mut agregar = |w: Widget| -> Result<()> {
        validar(&w)?;
        if todos.insert(w.id.clone(), w).is_some() {
            bail!("id de widget repetido");
        }
        Ok(())
    };
    for texto in PROPIOS {
        agregar(toml::from_str(texto)?)?;
    }
    if let Some(ruta) = cache_remoto.filter(|r| r.exists()) {
        let r: Remoto = toml::from_str(&fs::read_to_string(ruta)?)
            .with_context(|| format!("catálogo remoto {}", ruta.display()))?;
        for w in r.widget {
            agregar(w)?;
        }
    }
    Ok(todos)
}

/// Busca por id, nombre, descripción o etiqueta, sin distinguir mayúsculas.
#[must_use]
pub fn buscar<'a>(cat: &'a BTreeMap<String, Widget>, consulta: &str) -> Vec<&'a Widget> {
    let q = consulta.to_lowercase();
    cat.values()
        .filter(|w| {
            [&w.id, &w.nombre, &w.descripcion]
                .into_iter()
                .chain(&w.etiquetas)
                .any(|s| s.to_lowercase().contains(&q))
        })
        .collect()
}

/// Ids instalados en `eww`.
///
/// # Errors
///
/// Falla si el directorio existe pero no se puede leer.
pub fn instalados(eww: &Path) -> Result<Vec<String>> {
    let dir = eww.join("forja");
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut ids: Vec<String> = fs::read_dir(dir)?
        .filter_map(|e| {
            let p = e.ok()?.path();
            let id = p.file_stem()?.to_str()?.to_owned();
            (p.extension()? == "yuck" && id != "index").then_some(id)
        })
        .collect();
    ids.sort();
    Ok(ids)
}

fn regenerar(eww: &Path) -> Result<()> {
    let dir = eww.join("forja");
    fs::create_dir_all(&dir)?;
    let ids = instalados(eww)?;
    let mut yuck = String::from(";; Generado por forja-widgets. No editar.\n");
    let mut scss = String::from("// Generado por forja-widgets. No editar.\n");
    for id in &ids {
        let _ = writeln!(yuck, "(include \"./forja/{id}.yuck\")");
        if dir.join(format!("_{id}.scss")).exists() {
            let _ = writeln!(scss, "@import \"{id}\";");
        }
    }
    escribir_atomico(&dir.join("index.yuck"), yuck.as_bytes())?;
    escribir_atomico(&dir.join("_index.scss"), scss.as_bytes())?;
    for (archivo, linea) in [("eww.yuck", INCLUDE), ("eww.scss", IMPORT)] {
        let ruta = eww.join(archivo);
        let actual = fs::read_to_string(&ruta).unwrap_or_default();
        if !actual.lines().any(|l| l.trim() == linea) {
            escribir_atomico(&ruta, format!("{linea}\n{actual}").as_bytes())?;
        }
    }
    Ok(())
}

/// Instala un widget en el directorio de eww.
///
/// # Errors
///
/// Falla si el widget usa la red sin `permitir_red` o no se puede escribir.
pub fn instalar(eww: &Path, w: &Widget, permitir_red: bool) -> Result<()> {
    validar(w)?;
    if w.red && !permitir_red {
        bail!(
            "{} consulta un servicio externo. Repite con --permitir-red si lo aceptas",
            w.id
        );
    }
    let dir = eww.join("forja");
    fs::create_dir_all(&dir)?;
    escribir_atomico(&dir.join(format!("{}.yuck", w.id)), w.yuck.as_bytes())?;
    let scss = dir.join(format!("_{}.scss", w.id));
    if w.scss.is_empty() {
        let _ = fs::remove_file(scss);
    } else {
        escribir_atomico(&scss, w.scss.as_bytes())?;
    }
    regenerar(eww)
}

/// Quita un widget instalado.
///
/// # Errors
///
/// Falla si no estaba instalado.
pub fn quitar(eww: &Path, id: &str) -> Result<()> {
    if !id_valido(id) {
        bail!("id inválido");
    }
    let dir = eww.join("forja");
    fs::remove_file(dir.join(format!("{id}.yuck")))
        .with_context(|| format!("{id} no está instalado"))?;
    let _ = fs::remove_file(dir.join(format!("_{id}.scss")));
    regenerar(eww)
}

/// Escritura atómica con temporal exclusivo. Rechaza destinos que sean enlaces simbólicos.
fn escribir_atomico(ruta: &Path, datos: &[u8]) -> Result<()> {
    if fs::symlink_metadata(ruta).is_ok_and(|m| m.file_type().is_symlink()) {
        bail!(
            "{} es un enlace simbólico; no se escribe a través de él",
            ruta.display()
        );
    }
    let padre = ruta
        .parent()
        .with_context(|| format!("{} no tiene directorio padre", ruta.display()))?;
    fs::create_dir_all(padre)?;
    let mut tmp = tempfile::NamedTempFile::new_in(padre)?;
    std::io::Write::write_all(&mut tmp, datos)?;
    tmp.persist(ruta)
        .with_context(|| format!("No se puede reemplazar {}", ruta.display()))?;
    Ok(())
}

/// SHA-256 en hexadecimal.
#[must_use]
pub fn sha256(datos: &[u8]) -> String {
    Sha256::digest(datos)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// Verifica `catalogo.toml` de un repositorio ya clonado y lo copia a la caché.
///
/// # Errors
///
/// Falla si el hash no coincide o el catálogo es inválido. La caché previa no se toca.
pub fn verificar_y_guardar(repo: &Path, esperado: &str, cache: &Path) -> Result<usize> {
    let datos = fs::read(repo.join("catalogo.toml")).context("falta catalogo.toml")?;
    let real = sha256(&datos);
    if !real.eq_ignore_ascii_case(esperado.trim()) {
        bail!("hash del catálogo remoto incorrecto: esperado {esperado}, obtenido {real}");
    }
    let r: Remoto = toml::from_str(std::str::from_utf8(&datos)?)?;
    for w in &r.widget {
        validar(w)?;
    }
    if let Some(p) = cache.parent() {
        fs::create_dir_all(p)?;
    }
    escribir_atomico(cache, &datos)?;
    Ok(r.widget.len())
}

/// Clona la fuente remota y actualiza la caché si el hash coincide.
///
/// # Errors
///
/// Falla si git falla o la verificación no pasa.
pub fn actualizar(f: &Fuente, cache: &Path) -> Result<usize> {
    if !f.git.starts_with("https://") && !f.git.starts_with("file://") {
        bail!("la fuente remota debe usar https:// o file://");
    }
    let tmp = tempfile::tempdir()?;
    let destino: PathBuf = tmp.path().join("repo");
    let ok = Command::new("git")
        .args([
            "clone", "--quiet", "--depth", "1", "--branch", &f.rama, "--",
        ])
        .arg(&f.git)
        .arg(&destino)
        .env("GIT_TERMINAL_PROMPT", "0")
        .status()
        .context("no se pudo ejecutar git")?
        .success();
    if !ok {
        bail!("git clone falló");
    }
    verificar_y_guardar(&destino, &f.sha256, cache)
}
