use serde::Deserialize;
use std::{collections::BTreeMap, fs, path::Path, process::Command};
type Resultado<T> = Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Debug, Deserialize)]
pub struct Tema {
    pub paleta: BTreeMap<String, String>,
}
use forja_install::perfiles::{self, Perfiles};
#[derive(Clone, Debug)]
pub struct Catalogo {
    pub temas: BTreeMap<String, Tema>,
    pub perfiles: Perfiles,
}
impl Catalogo {
    pub fn leer(base: &Path) -> Resultado<Self> {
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
        let cat = Self { temas, perfiles };
        if cat.temas.is_empty() {
            return Err("No hay temas".into());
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
    #[serde(deserialize_with = "tamano")]
    pub size: u64,
    pub fstype: Option<String>,
    pub label: Option<String>,
    pub start: Option<u64>,
    pub uuid: Option<String>,
    pub pttype: Option<String>,
    #[serde(rename = "type")]
    tipo: String,
    ro: bool,
    mountpoints: Vec<Option<String>>,
    #[serde(default)]
    pub children: Vec<Disco>,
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
            "--bytes",
            "--output",
            "PATH,MODEL,SIZE,TYPE,RO,MOUNTPOINTS,FSTYPE,LABEL,START,UUID,PTTYPE",
        ])
        .output()?;
    if !salida.status.success() {
        return Err("No se pudo leer el inventario de discos".into());
    }
    analizar(&salida.stdout)
}

fn tamano<'de, D: serde::Deserializer<'de>>(de: D) -> Result<u64, D::Error> {
    let v = serde_json::Value::deserialize(de)?;
    if let Some(n) = v.as_u64() {
        return Ok(n);
    }
    let s = v.as_str().unwrap_or_default();
    let (n, escala) = s.strip_suffix('G').map_or((s, 1), |n| (n, 1 << 30));
    n.parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(escala))
        .ok_or_else(|| serde::de::Error::custom("Tamaño de disco inválido"))
}
