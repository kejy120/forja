use super::{
    clasificar, con_montaje, home_de, particiones, rutas_datos, seguro, usuarios, Entorno, Real,
    Tipo, NO_USUARIOS,
};
use anyhow::{ensure, Context, Result};
use glob::Pattern;
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fmt, fs,
    path::{Component, Path, PathBuf},
};

/// Bytes de una categoría, antes de comprimir.
#[derive(Default, Debug, Serialize, Clone, PartialEq, Eq)]
pub struct Categoria {
    pub incluidos: u64,
    pub excluidos: u64,
}
/// Tamaño lógico de los datos. No cuenta enlaces ni metadatos generados.
#[derive(Default, Debug, Serialize, Clone, PartialEq, Eq)]
pub struct Plan {
    pub incluidos: u64,
    pub excluidos: u64,
    pub categorias: BTreeMap<String, Categoria>,
}
impl Plan {
    /// Suma las raíces excluidas del sistema sin abrir sus archivos ni seguir enlaces.
    pub fn medir_descartados_linux(&mut self, raiz: &Path) {
        self.medir_descartados(
            raiz,
            &[
                "var/log",
                "var/cache",
                "var/tmp",
                "var/lib/systemd/coredump",
                "swapfile",
                "tmp",
            ],
        );
    }
    fn medir_descartados(&mut self, raiz: &Path, rutas: &[&str]) {
        for ruta in rutas {
            let rel = Path::new(ruta);
            if let Ok(p) = seguro(raiz, rel) {
                let bytes = super::tamaño(&p);
                if bytes > 0 {
                    self.sumar(rel, bytes, false);
                }
            }
        }
    }
    /// Acumula el tamaño lógico de un archivo regular.
    pub fn sumar(&mut self, p: &Path, n: u64, incluir: bool) {
        let c = self.categorias.entry(categoria(p).into()).or_default();
        if incluir {
            self.incluidos += n;
            c.incluidos += n;
        } else {
            self.excluidos += n;
            c.excluidos += n;
        }
    }
}
impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Categoría\tIncluidos (bytes)\tExcluidos (bytes)")?;
        for (nombre, c) in &self.categorias {
            writeln!(f, "{nombre}\t{}\t{}", c.incluidos, c.excluidos)?;
        }
        write!(f, "Total\t{}\t{}", self.incluidos, self.excluidos)
    }
}
fn categoria(p: &Path) -> &'static str {
    let s = p.to_string_lossy().to_lowercase();
    for (nombre, claves) in [
        ("Claves", &[".ssh", ".gnupg"][..]),
        (
            "Navegadores",
            &["firefox", "chrome", "chromium", "brave", "edge", "mozilla"],
        ),
        (
            "Partidas",
            &["steam", "saved games", "juegos guardados", "partidas"],
        ),
        (
            "Contenedores y máquinas virtuales",
            &["containers", "docker", "libvirt", "virtualbox", ".qcow2"],
        ),
        ("Fuentes y temas", &["fonts", "themes", "icons", "fondos"]),
        ("Red e impresión", &["networkmanager", "iwd/", "cups/"]),
        ("Configuración", &[".config", "appdata", "etc/", "cron"]),
    ] {
        if claves.iter().any(|k| s.contains(k)) {
            return nombre;
        }
    }
    match p.iter().next().and_then(|x| x.to_str()) {
        Some("srv" | "opt" | "usr" | "var" | "sistema") => "Sistema",
        _ => "Archivos personales",
    }
}

/// Glob sobre rutas relativas o nombres. Las exclusiones explícitas tienen prioridad.
#[derive(Default, Clone, Debug, clap::Args)]
pub struct Reglas {
    /// Omite `node_modules`, `target` y `.venv`.
    #[arg(long)]
    pub sin_regenerables: bool,
    /// Recupera coincidencias descartadas por defecto. Repetible.
    #[arg(long)]
    pub incluir: Vec<Pattern>,
    /// Omite coincidencias. Repetible.
    #[arg(long)]
    pub excluir: Vec<Pattern>,
    /// Una regla + patrón o - patrón por línea. # inicia comentarios.
    #[arg(long, alias = "archivo-reglas")]
    pub reglas: Option<PathBuf>,
}
impl Reglas {
    /// # Errors
    /// Archivo ilegible, signo ausente o patrón inválido.
    pub fn cargar(&mut self) -> Result<()> {
        if let Some(p) = self.reglas.take() {
            for (i, linea) in fs::read_to_string(&p)?.lines().map(str::trim).enumerate() {
                if linea.is_empty() || linea.starts_with('#') {
                    continue;
                }
                let (lista, patron) = if let Some(s) = linea.strip_prefix('+') {
                    (&mut self.incluir, s)
                } else if let Some(s) = linea.strip_prefix('-') {
                    (&mut self.excluir, s)
                } else {
                    anyhow::bail!("{}:{}: falta + o -", p.display(), i + 1)
                };
                ensure!(!patron.trim().is_empty(), "Patrón vacío");
                lista.push(Pattern::new(patron.trim())?);
            }
        }
        Ok(())
    }
    pub(crate) fn seleccionar(
        &self,
        id: &Path,
        rel: &Path,
        src: &Path,
        originales: &super::paquetes::Originales,
    ) -> bool {
        if id.ends_with("AppData/Roaming")
            && (rel.starts_with("Mozilla/Firefox/Profiles")
                || rel.starts_with("Microsoft/Windows/Themes"))
        {
            return false;
        }
        let ruta = if id == Path::new("sistema") {
            Path::new("etc").join(rel)
        } else {
            id.join(rel)
        };
        self.acepta(&ruta, rel, src) && !originales.intacto(&ruta, src)
    }
    /// Decide sobre una ruta lógica, su nombre relativo al hogar y su ruta de origen.
    #[must_use]
    pub fn acepta(&self, id: &Path, rel: &Path, src: &Path) -> bool {
        if !permitido(id) || !permitido(rel) {
            return false;
        }
        let coincide = |g: &Pattern| {
            [id, rel, src].iter().any(|p| {
                p.ancestors()
                    .filter(|a| !a.as_os_str().is_empty())
                    .any(|a| {
                        g.matches_path(a)
                            || a.file_name().is_some_and(|n| g.matches_path(Path::new(n)))
                    })
            })
        };
        !self.excluir.iter().any(coincide)
            && (self.incluir.iter().any(coincide)
                || !(descartar(rel, self.sin_regenerables)
                    || (rel.ends_with("core")
                        && src.symlink_metadata().is_ok_and(|m| m.is_file()))))
    }
}
/// La restauración valida las rutas independientemente de las preferencias de copia.
#[must_use]
pub fn permitido(p: &Path) -> bool {
    p.components().all(|c| matches!(c, Component::Normal(_)))
}
fn descartar(p: &Path, regenerables: bool) -> bool {
    p.iter().any(|c| {
        let s = c.to_string_lossy().to_ascii_lowercase();
        matches!(
            s.as_str(),
            ".cache"
                | "cache"
                | "cache2"
                | "code cache"
                | "gpucache"
                | "shadercache"
                | "__pycache__"
                | ".pytest_cache"
                | ".mypy_cache"
                | ".gradle-cache"
                | ".trash"
                | "$recycle.bin"
                | "temp"
                | "tmp"
                | ".tmp"
                | "inetcache"
                | "lost+found"
                | "thumbnails"
                | ".thumbnails"
                | "coredump"
                | "swapfile"
                | "hiberfil.sys"
                | "pagefile.sys"
                | "swapfile.sys"
                | "_cacache"
        ) || s.starts_with(".trash-")
            || s.strip_prefix("core.")
                .is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
            || (regenerables && matches!(s.as_str(), "node_modules" | "target" | ".venv"))
            || [
                ".log",
                ".tmp",
                ".pyc",
                ".part",
                ".partial",
                ".crdownload",
                ".download",
                ".journal",
                ".journal~",
                ".dmp",
            ]
            .iter()
            .any(|e| s.ends_with(e))
    }) || [
        ".local/share/Trash",
        ".local/share/flatpak/runtime",
        ".cargo/registry",
        ".local/state/log",
        "var/log",
        "var/cache",
        "var/tmp",
        "var/lib/systemd/coredump",
    ]
    .iter()
    .any(|s| p.starts_with(s))
}

pub(crate) fn medir(raiz: &Path, tipo: &Tipo, reglas: &Reglas, plan: &mut Plan) -> Result<()> {
    let originales = super::paquetes::Originales::leer(raiz);
    match tipo {
        Tipo::Linux { .. } => plan.medir_descartados_linux(raiz),
        Tipo::Windows { .. } => plan.medir_descartados(
            raiz,
            &[
                "pagefile.sys",
                "hiberfil.sys",
                "swapfile.sys",
                "$Recycle.Bin",
            ],
        ),
        Tipo::HomeLinux { .. } => {}
    }
    for (src, id) in rutas_datos(raiz, tipo) {
        let Ok(base) = seguro(raiz, src.strip_prefix(raiz)?) else {
            continue;
        };
        let mut pila = vec![base.clone()];
        while let Some(p) = pila.pop() {
            let Ok(m) = p.symlink_metadata() else {
                continue;
            };
            if m.is_dir() {
                if let Ok(dir) = fs::read_dir(&p) {
                    pila.extend(dir.flatten().map(|e| e.path()));
                }
            } else if m.is_file() {
                let rel = p.strip_prefix(&base)?;
                if id.ends_with("AppData/Roaming")
                    && (rel.starts_with("Mozilla/Firefox/Profiles")
                        || rel.starts_with("Microsoft/Windows/Themes"))
                {
                    continue;
                }
                let ruta = if id == Path::new("sistema") {
                    Path::new("etc").join(rel)
                } else {
                    id.join(rel)
                };
                plan.sumar(
                    &ruta,
                    m.len(),
                    reglas.seleccionar(&id, rel, &p, &originales),
                );
            }
        }
    }
    Ok(())
}
/// Analiza una raíz local o una partición por nombre o UUID.
/// # Errors
/// Origen desconocido, montado o ilegible.
pub fn analizar(origen: &str) -> Result<Plan> {
    analizar_con(origen, &Reglas::default())
}
/// # Errors
/// Como [`analizar`], aplicando las reglas indicadas.
pub fn analizar_con(origen: &str, reglas: &Reglas) -> Result<Plan> {
    let mut plan = Plan::default();
    let dir = Path::new(origen);
    if dir.is_dir() {
        let raiz = dir.canonicalize()?;
        let tipo = clasificar(&raiz).context("Sistema no reconocido")?;
        medir(&raiz, &tipo, reglas, &mut plan)?;
    } else {
        analizar_disco(&Real, origen, reglas, &mut plan)?;
    }
    Ok(plan)
}
pub(crate) fn analizar_disco(
    e: &dyn Entorno,
    origen: &str,
    reglas: &Reglas,
    plan: &mut Plan,
) -> Result<()> {
    let todas = particiones(e)?;
    let p = todas
        .iter()
        .find(|p| p.dispositivo == origen || (!p.uuid.is_empty() && p.uuid == origen))
        .context("Partición desconocida")?;
    ensure!(!p.montada, "Origen montado");
    let home = con_montaje(e, p, |raiz| {
        let tipo = clasificar(raiz).context("Sistema no reconocido")?;
        medir(raiz, &tipo, reglas, plan)?;
        Ok(home_de(raiz, &todas))
    })?;
    if let Some(h) = home {
        ensure!(!h.montada, "/home montado");
        con_montaje(e, &h, |raiz| {
            medir(
                raiz,
                &Tipo::HomeLinux {
                    usuarios: usuarios(raiz, NO_USUARIOS),
                },
                reglas,
                plan,
            )
        })?;
    }
    Ok(())
}
