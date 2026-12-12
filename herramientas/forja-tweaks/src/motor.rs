use crate::catalogo::{Ajuste, Edicion, CATALOGO};
use anyhow::{anyhow, bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{self as unix, MetadataExt, PermissionsExt},
    },
    path::{Component, Path, PathBuf},
};

const ESTADO: &str = "var/lib/forja-tweaks";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
enum Copia {
    Ausente,
    Archivo {
        bytes: Vec<u8>,
        modo: u32,
        uid: u32,
        gid: u32,
    },
    Enlace {
        destino: Vec<u8>,
        uid: u32,
        gid: u32,
    },
}

impl Copia {
    fn leer(ruta: &Path) -> Result<Self> {
        let Some(meta) = metadatos(ruta)? else {
            return Ok(Self::Ausente);
        };
        let (uid, gid) = (meta.uid(), meta.gid());
        if meta.is_file() {
            Ok(Self::Archivo {
                bytes: fs::read(ruta)?,
                modo: meta.mode() & 0o7777,
                uid,
                gid,
            })
        } else if meta.is_symlink() {
            Ok(Self::Enlace {
                destino: fs::read_link(ruta)?.as_os_str().as_bytes().to_vec(),
                uid,
                gid,
            })
        } else {
            bail!("{} no es un archivo regular ni un enlace", ruta.display())
        }
    }

    fn aplicar(&self, ruta: &Path) -> Result<()> {
        if *self == Self::Ausente {
            return fs::remove_file(ruta)
                .with_context(|| format!("No se pudo eliminar {}", ruta.display()));
        }
        let padre = ruta.parent().context("Ruta sin directorio padre")?;
        fs::create_dir_all(padre)?;
        match self {
            Self::Ausente => unreachable!(),
            Self::Archivo {
                bytes,
                modo,
                uid,
                gid,
            } => {
                let mut temporal = tempfile::NamedTempFile::new_in(padre)?;
                temporal.write_all(bytes)?;
                propietarios(temporal.path(), *uid, *gid)?;
                temporal
                    .as_file()
                    .set_permissions(fs::Permissions::from_mode(*modo))?;
                temporal.as_file().sync_all()?;
                temporal.persist(ruta)?;
            }
            Self::Enlace { destino, uid, gid } => {
                let temporal = tempfile::tempdir_in(padre)?;
                let enlace = temporal.path().join("enlace");
                unix::symlink(OsStr::from_bytes(destino), &enlace)?;
                propietarios(&enlace, *uid, *gid)?;
                fs::rename(enlace, ruta)?;
            }
        }
        Ok(())
    }
}

fn propietarios(ruta: &Path, uid: u32, gid: u32) -> Result<()> {
    let actual = fs::symlink_metadata(ruta)?;
    let uid = (uid != actual.uid()).then_some(uid);
    let gid = (gid != actual.gid()).then_some(gid);
    if uid.is_some() || gid.is_some() {
        unix::lchown(ruta, uid, gid)?;
    }
    Ok(())
}

fn metadatos(ruta: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(ruta) {
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => {
            Err(error).with_context(|| format!("No se pudo inspeccionar {}", ruta.display()))
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Cambio {
    ruta: String,
    antes: Copia,
    despues: Copia,
}

#[derive(Debug, Serialize, Deserialize)]
struct Respaldo {
    cambios: Vec<Cambio>,
}

struct Raiz {
    ruta: PathBuf,
    uid: u32,
    gid: u32,
}

impl Raiz {
    fn abrir(ruta: &Path) -> Result<Self> {
        let ruta = ruta
            .canonicalize()
            .with_context(|| format!("No se encontró la raíz {}", ruta.display()))?;
        let meta = fs::metadata(&ruta)?;
        ensure!(
            meta.is_dir(),
            "La raíz no es un directorio: {}",
            ruta.display()
        );
        Ok(Self {
            ruta,
            uid: meta.uid(),
            gid: meta.gid(),
        })
    }

    fn resolver(&self, relativa: &str) -> Result<PathBuf> {
        let mut ruta = self.ruta.clone();
        let mut partes = Path::new(relativa).components().peekable();
        while let Some(componente) = partes.next() {
            let Component::Normal(nombre) = componente else {
                bail!("Ruta insegura: {relativa}")
            };
            ruta.push(nombre);
            if partes.peek().is_some() {
                if let Some(meta) = metadatos(&ruta)? {
                    ensure!(
                        meta.is_dir(),
                        "No se sigue un enlace o archivo como directorio: {}",
                        ruta.display()
                    );
                }
            }
        }
        Ok(ruta)
    }

    fn respaldo(&self, ajuste: &Ajuste) -> Result<PathBuf> {
        self.resolver(&format!("{ESTADO}/{}.toml", ajuste.id))
    }

    fn cerrar_acceso_concurrente(&self) -> Result<File> {
        let candado = self.resolver(&format!("{ESTADO}/lock"))?;
        if let Some(meta) = metadatos(&candado)? {
            ensure!(meta.is_file(), "El candado no es un archivo regular");
        }
        fs::create_dir_all(candado.parent().context("Ruta de estado inválida")?)?;
        let archivo = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(candado)?;
        archivo.lock()?;
        Ok(archivo)
    }

    fn plan(&self, ajuste: &Ajuste) -> Result<Respaldo> {
        let mut cambios = Vec::new();
        for &(ruta, edicion) in ajuste.cambios {
            let antes = Copia::leer(&self.resolver(ruta)?)?;
            if edicion.arranque() && antes == Copia::Ausente {
                cambios.push(Cambio {
                    ruta: ruta.into(),
                    antes: Copia::Ausente,
                    despues: Copia::Ausente,
                });
                continue;
            }
            let despues = self
                .editar(&antes, edicion)
                .with_context(|| format!("No se pudo planificar {ruta}"))?;
            cambios.push(Cambio {
                ruta: ruta.into(),
                antes,
                despues,
            });
        }
        if ajuste.cambios.iter().any(|(_, edicion)| edicion.arranque()) {
            ensure!(cambios.iter().any(|cambio| cambio.antes != Copia::Ausente),
                "No se encontró configuración de arranque compatible: /etc/kernel/cmdline, systemd-boot forja.conf, /etc/default/grub o limine.conf");
        }
        Ok(Respaldo { cambios })
    }

    fn editar(&self, antes: &Copia, edicion: Edicion) -> Result<Copia> {
        if let Edicion::Enlace(destino) = edicion {
            let (uid, gid) = match antes {
                Copia::Enlace { uid, gid, .. } => (*uid, *gid),
                _ => (self.uid, self.gid),
            };
            return Ok(Copia::Enlace {
                destino: destino.as_bytes().to_vec(),
                uid,
                gid,
            });
        }
        let (modo, uid, gid) = match antes {
            Copia::Ausente => (0o644, self.uid, self.gid),
            Copia::Archivo { modo, uid, gid, .. } => (*modo, *uid, *gid),
            Copia::Enlace { .. } => bail!("No se sobrescribe un archivo de configuración enlazado"),
        };
        let bytes = match edicion {
            Edicion::Texto(texto) => texto.as_bytes().to_vec(),
            Edicion::Enlace(_) => unreachable!(),
            otra => {
                let previo = match antes {
                    Copia::Archivo { bytes, .. } => std::str::from_utf8(bytes)?,
                    _ => "",
                };
                renderizar(previo, otra)?.into_bytes()
            }
        };
        Ok(Copia::Archivo {
            bytes,
            modo,
            uid,
            gid,
        })
    }
}

fn clave(linea: &str) -> &str {
    linea
        .trim_start()
        .split(['=', ' ', '\t'])
        .next()
        .unwrap_or_default()
}

fn anexar(previo: &str, lineas: &str) -> String {
    if previo.is_empty() {
        lineas.to_owned()
    } else {
        format!("{}\n{lineas}", previo.trim_end_matches('\n'))
    }
}

fn variables(previo: &str, nuevos: &[(&str, &str)]) -> String {
    let mut texto = String::new();
    for linea in previo.lines() {
        if !nuevos.iter().any(|(k, _)| clave(linea) == *k) {
            texto.push_str(linea);
            texto.push('\n');
        }
    }
    for (clave, valor) in nuevos {
        texto.push_str(clave);
        texto.push('=');
        texto.push_str(valor);
        texto.push('\n');
    }
    texto
}

fn renderizar(previo: &str, edicion: Edicion) -> Result<String> {
    match edicion {
        Edicion::Pacman => {
            let opciones = "ParallelDownloads = 5\nColor\nILoveCandy\n";
            if previo.is_empty() {
                return Ok(format!("[options]\n{opciones}"));
            }
            let mut texto = String::new();
            let mut en_opciones = false;
            let mut encontro = false;
            for linea in previo.lines() {
                if linea.trim_start().starts_with('[') {
                    en_opciones = linea
                        .trim()
                        .split('#')
                        .next()
                        .is_some_and(|cabecera| cabecera.trim_end() == "[options]");
                    texto.push_str(linea);
                    texto.push('\n');
                    if en_opciones && !encontro {
                        texto.push_str(opciones);
                        encontro = true;
                    }
                } else if !en_opciones
                    || !matches!(clave(linea), "ParallelDownloads" | "Color" | "ILoveCandy")
                {
                    texto.push_str(linea);
                    texto.push('\n');
                }
            }
            ensure!(encontro, "pacman.conf no contiene [options]");
            Ok(texto)
        }
        Edicion::Ufw => Ok(variables(previo, &[("ENABLED", "yes")])),
        Edicion::UfwPolitica => Ok(variables(
            previo,
            &[
                ("DEFAULT_INPUT_POLICY", "\"DROP\""),
                ("DEFAULT_OUTPUT_POLICY", "\"ACCEPT\""),
                ("DEFAULT_FORWARD_POLICY", "\"DROP\""),
            ],
        )),
        Edicion::Nft => {
            const INCLUIR: &str = "include \"/etc/forja-tweaks/firewall.nft\"";
            if previo.lines().any(|linea| linea.trim() == INCLUIR) {
                Ok(previo.to_owned())
            } else {
                Ok(anexar(previo, &format!("{INCLUIR}\n")))
            }
        }
        Edicion::Cmdline => {
            ensure!(
                previo
                    .lines()
                    .filter(|linea| !linea.trim().is_empty())
                    .count()
                    == 1,
                "Se necesita una sola línea de arranque existente en /etc/kernel/cmdline"
            );
            Ok(format!("{}\n", agregar_split_lock(previo.trim())?))
        }
        Edicion::SystemdBoot => editar_lineas(previo, "options", |linea| {
            let (sangria, resto) = linea.split_at(linea.len() - linea.trim_start().len());
            Ok(format!(
                "{sangria}options {}",
                agregar_split_lock(resto["options".len()..].trim())?
            ))
        }),
        Edicion::Limine => editar_lineas(previo, "cmdline:", |linea| {
            let (sangria, resto) = linea.split_at(linea.len() - linea.trim_start().len());
            Ok(format!(
                "{sangria}cmdline: {}",
                agregar_split_lock(resto["cmdline:".len()..].trim())?
            ))
        }),
        Edicion::Grub => editar_lineas(previo, "GRUB_CMDLINE_LINUX=", |linea| {
            let valor = linea.trim()["GRUB_CMDLINE_LINUX=".len()..].trim();
            let interno = valor
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .context("GRUB_CMDLINE_LINUX debe usar comillas dobles")?;
            ensure!(
                !interno.contains(['$', '`', '\\']),
                "No se edita GRUB_CMDLINE_LINUX con expansiones de shell"
            );
            Ok(format!(
                "GRUB_CMDLINE_LINUX=\"{}\"",
                agregar_split_lock(interno)?
            ))
        }),
        _ => unreachable!(),
    }
}

fn agregar_split_lock(linea: &str) -> Result<String> {
    let mut entrecomillado = false;
    let mut argumentos = linea
        .split(|c: char| {
            if c == '"' {
                entrecomillado = !entrecomillado;
            }
            !entrecomillado && c.is_ascii_whitespace()
        })
        .filter(|arg| !arg.is_empty() && !arg.starts_with("split_lock_detect="))
        .collect::<Vec<_>>();
    ensure!(
        !entrecomillado && !argumentos.is_empty(),
        "Línea de arranque vacía o con comillas sin cerrar"
    );
    argumentos.push("split_lock_detect=off");
    Ok(argumentos.join(" "))
}

fn editar_lineas(
    previo: &str,
    prefijo: &str,
    mut editar: impl FnMut(&str) -> Result<String>,
) -> Result<String> {
    let mut cambios = 0;
    let mut texto = previo
        .lines()
        .map(|linea| {
            if linea.trim_start().starts_with(prefijo) {
                cambios += 1;
                editar(linea)
            } else {
                Ok(linea.to_owned())
            }
        })
        .collect::<Result<Vec<_>>>()?
        .join("\n");
    ensure!(
        cambios > 0,
        "No se encontró {prefijo} en la configuración de arranque"
    );
    texto.push('\n');
    Ok(texto)
}

fn cargar(ruta: &Path, ajuste: &Ajuste) -> Result<Option<Respaldo>> {
    let Some(meta) = metadatos(ruta)? else {
        return Ok(None);
    };
    ensure!(
        meta.is_file(),
        "El respaldo no es un archivo regular: {}",
        ruta.display()
    );
    let respaldo: Respaldo = toml::from_str(&fs::read_to_string(ruta)?)?;
    ensure!(
        respaldo
            .cambios
            .iter()
            .map(|c| c.ruta.as_str())
            .eq(ajuste.cambios.iter().map(|(r, _)| *r)),
        "Las rutas del respaldo de {} no coinciden con el catálogo",
        ajuste.id
    );
    Ok(Some(respaldo))
}

fn guardar(ruta: &Path, estado: &Respaldo) -> Result<()> {
    let mut temporal =
        tempfile::NamedTempFile::new_in(ruta.parent().context("Ruta de respaldo inválida")?)?;
    temporal.write_all(toml::to_string(estado)?.as_bytes())?;
    temporal.as_file().sync_all()?;
    temporal.persist_noclobber(ruta)?;
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "las validaciones y reversiones comparten la secuencia de cambios y respaldos"
)]
pub fn cambiar(
    ruta: &Path,
    ids: &[String],
    revertir: bool,
    simular: bool,
    mut salida: impl Write,
) -> Result<()> {
    let mut vistos = HashSet::new();
    let seleccion = ids
        .iter()
        .filter(|id| vistos.insert(id.as_str()))
        .map(|id| {
            CATALOGO
                .iter()
                .find(|ajuste| ajuste.id == id)
                .ok_or_else(|| anyhow!("Ajuste desconocido: {id}. Consulta listar."))
        })
        .collect::<Result<Vec<_>>>()?;
    let raiz = Raiz::abrir(ruta)?;
    if !revertir {
        let mut conflictos = HashSet::new();
        for ajuste in &seleccion {
            if let Some(grupo) = ajuste.conflicto {
                ensure!(
                    conflictos.insert(grupo),
                    "Selecciona solo un ajuste del grupo {grupo}"
                );
            }
        }
    }
    let _candado = if simular {
        None
    } else {
        Some(raiz.cerrar_acceso_concurrente()?)
    };
    let mut planes = Vec::new();
    for ajuste in seleccion {
        if !revertir {
            if let Some(grupo) = ajuste.conflicto {
                for otro in CATALOGO
                    .iter()
                    .filter(|otro| otro.id != ajuste.id && otro.conflicto == Some(grupo))
                {
                    ensure!(
                        metadatos(&raiz.respaldo(otro)?)?.is_none(),
                        "{} está aplicado; reviértelo antes de aplicar {}",
                        otro.id,
                        ajuste.id
                    );
                    for (ruta, edicion) in otro.cambios {
                        if matches!(edicion, Edicion::Enlace(_)) {
                            ensure!(metadatos(&raiz.resolver(ruta)?)?.is_none(), "{} está habilitado fuera de Forja; desactívalo antes de aplicar {}", otro.id, ajuste.id);
                        }
                    }
                }
            }
        }
        let copia = raiz.respaldo(ajuste)?;
        let previo = cargar(&copia, ajuste)?;
        let nuevo = previo.is_none();
        let respaldo = match (revertir, previo) {
            (true, None) => {
                writeln!(salida, "{}: no aplicado", ajuste.id)?;
                continue;
            }
            (_, Some(respaldo)) => respaldo,
            (false, None) => raiz.plan(ajuste)?,
        };
        let mut operaciones = Vec::new();
        for cambio in &respaldo.cambios {
            let ruta = raiz.resolver(&cambio.ruta)?;
            let (origen, destino) = if revertir {
                (&cambio.despues, &cambio.antes)
            } else {
                (&cambio.antes, &cambio.despues)
            };
            let actual = Copia::leer(&ruta)?;
            if actual == *destino {
                continue;
            }
            ensure!(
                actual == *origen,
                "{} cambió fuera de forja-tweaks; no se sobrescribirá. Respaldo: {}",
                ruta.display(),
                copia.display()
            );
            if !revertir
                && !simular
                && raiz.ruta == Path::new("/")
                && cambio.ruta == "etc/resolv.conf"
            {
                ensure!(Path::new("/run/systemd/resolve/stub-resolv.conf").is_file(), "Activa primero systemd-resolved para no interrumpir la resolución DNS de la máquina activa");
            }
            operaciones.push((ruta, destino.clone()));
        }
        planes.push((ajuste.id, copia, nuevo, respaldo, operaciones));
    }
    for (id, copia, nuevo, respaldo, mut operaciones) in planes {
        if !simular && !revertir && nuevo {
            guardar(&copia, &respaldo)?;
        }
        if operaciones.is_empty() {
            writeln!(salida, "{id}: sin cambios de archivos")?;
        }
        if revertir {
            operaciones.reverse();
        }
        for (ruta, destino) in operaciones {
            match &destino {
                Copia::Ausente => writeln!(salida, "{id}: eliminar {}", ruta.display())?,
                Copia::Archivo { .. } => writeln!(salida, "{id}: escribir {}", ruta.display())?,
                Copia::Enlace { destino, .. } => writeln!(
                    salida,
                    "{id}: enlazar {} -> {}",
                    ruta.display(),
                    String::from_utf8_lossy(destino)
                )?,
            }
            if !simular {
                destino.aplicar(&ruta).with_context(|| {
                    format!(
                        "No se completó {id}; conserva {} para reintentar o revertir",
                        copia.display()
                    )
                })?;
            }
        }
        if !simular && revertir {
            fs::remove_file(copia)?;
        }
    }
    Ok(())
}
