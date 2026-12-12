use serde::Deserialize;
use std::{collections::BTreeMap, fs, path::Path, process::Command};
type Resultado<T> = Result<T, Box<dyn std::error::Error>>;
#[derive(Debug, Deserialize)]
pub struct Motor {
    pub paquetes: Vec<String>,
    pub sesion: String,
}
#[derive(Debug, Deserialize)]
pub struct Tema {
    pub paleta: BTreeMap<String, String>,
}
#[derive(Debug, Deserialize)]
pub struct Perfil {
    pub paquetes: Vec<Paquete>,
}
#[derive(Debug, Deserialize)]
pub struct Paquete {
    pub nombre: String,
    pub origen: String,
}
#[derive(Debug)]
pub struct Catalogo {
    pub motores: BTreeMap<String, Motor>,
    pub temas: BTreeMap<String, Tema>,
    pub perfiles: BTreeMap<String, Perfil>,
}
impl Catalogo {
    pub fn leer(base: &Path) -> Resultado<Self> {
        let motores = toml::from_str(&fs::read_to_string(
            base.join("herramientas/forja-motor/motores.toml"),
        )?)?;
        let mut temas = BTreeMap::new();
        let mut perfiles = BTreeMap::new();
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
        for archivo in fs::read_dir(base.join("perfiles"))? {
            let path = archivo?.path();
            if path.extension().is_some_and(|e| e == "toml") {
                perfiles.insert(
                    path.file_stem()
                        .ok_or("perfil sin nombre")?
                        .to_string_lossy()
                        .to_string(),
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
#[derive(Debug, Deserialize)]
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
