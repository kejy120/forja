use serde::Deserialize;
use std::{collections::BTreeMap, fs, path::Path, process::Command};
type Resultado<T> = Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Debug, Deserialize)]
pub struct Motor {
    pub paquetes: Vec<String>,
    pub sesion: String,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Tema {
    pub paleta: BTreeMap<String, String>,
}
use forja_install::perfiles::{self, Perfiles};
#[derive(Clone, Debug)]
pub struct Catalogo {
    pub motores: BTreeMap<String, Motor>,
    pub temas: BTreeMap<String, Tema>,
    pub perfiles: Perfiles,
}
impl Catalogo {
    pub fn leer(base: &Path) -> Resultado<Self> {
        let instalado = base.join("motores.toml");
        let motores = toml::from_str(&fs::read_to_string(if instalado.is_file() {
            instalado
        } else {
            base.join("herramientas/forja-motor/motores.toml")
        })?)?;
        let mut temas = BTreeMap::new();
        let perfiles = perfiles::leer(base)?;
        for dir in fs::read_dir(base.join("temas"))? {
            let dir = dir?;
            let path = dir.path().join("tema.toml");
            if path.is_file() {
                temas.insert(
                    dir.file_name().to_string_lossy().to_string(),
                    toml::from_str(&fs::read_to_string(path)?)?,
                );
            }
        }
        let cat = Self {
            motores,
            temas,
            perfiles,
        };
        if cat.motores.is_empty() || cat.temas.is_empty() {
            return Err("No hay motores o temas".into());
        }
        Ok(cat)
    }
}
#[derive(Debug, Deserialize)]
struct Inventario {
    blockdevices: Vec<Disco>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Disco {
    pub path: String,
    pub model: Option<String>,
    pub size: String,
    #[serde(rename = "type")]
    tipo: String,
    ro: bool,
    mountpoints: Vec<Option<String>>,
    #[serde(default)]
    children: Vec<Disco>,
}
impl Disco {
    fn libre(&self) -> bool {
        !self.ro
            && self.mountpoints.iter().all(Option::is_none)
            && self.children.iter().all(|x| x.tipo == "part" && x.libre())
    }
}
pub fn analizar(datos: &[u8]) -> Resultado<Vec<Disco>> {
    let inv: Inventario = serde_json::from_slice(datos)?;
    Ok(inv
        .blockdevices
        .into_iter()
        .filter(|x| x.tipo == "disk" && x.libre())
        .collect())
}
pub fn discos() -> Resultado<Vec<Disco>> {
    let salida = Command::new("/usr/bin/lsblk")
        .args([
            "--json",
            "--tree",
            "--output",
            "PATH,MODEL,SIZE,TYPE,RO,MOUNTPOINTS",
        ])
        .output()?;
    if !salida.status.success() {
        return Err("No se pudo leer el inventario de discos".into());
    }
    analizar(&salida.stdout)
}
