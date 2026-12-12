//! Instalación en el mismo PC: sistemas detectados por `forja-migrar detectar --json`
//! y estrategias que conservan datos.
use crate::Config;
use serde::Deserialize;

pub const ESTRATEGIAS: &[(&str, &str)] = &[
    ("borrar", "Borrar el disco (exige rescate verificado si hay un sistema)"),
    ("reutilizar_home", "Reutilizar el /home existente sin formatearlo"),
    ("espacio_libre", "Instalar en el espacio libre (opcionalmente tras encoger)"),
    ("al_lado", "Instalar al lado y migrar en el primer arranque"),
];

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Detectado {
    pub dispositivo: String,
    #[serde(default)]
    pub nombre: String,
    #[serde(default)]
    pub tipo: String,
    #[serde(default)]
    pub fs: String,
    #[serde(default)]
    pub home_separado: Option<String>,
    #[serde(default)]
    pub usuarios: Vec<String>,
}

impl Detectado {
    pub fn etiqueta(&self) -> String {
        let usuarios = if self.usuarios.is_empty() { "sin usuarios".into() } else { self.usuarios.join(", ") };
        let home = self.home_separado.as_deref().map(|h| format!(" · /home en {h}")).unwrap_or_default();
        format!("{} · {} ({}){home} · {usuarios}", self.dispositivo, self.nombre, self.tipo)
    }
}

pub fn parsear(json: &str) -> Result<Vec<Detectado>, String> {
    serde_json::from_str(json).map_err(|e| format!("Salida de forja-migrar detectar inválida: {e}"))
}

/// Ejecuta `forja-migrar detectar --json`. Sin la herramienta devuelve lista vacía.
pub fn detectar() -> Vec<Detectado> {
    std::process::Command::new("forja-migrar")
        .args(["detectar", "--json"])
        .output()
        .ok()
        .filter(|s| s.status.success())
        .and_then(|s| parsear(&String::from_utf8_lossy(&s.stdout)).ok())
        .unwrap_or_default()
}

/// Rellena la configuración desde el sistema elegido, sin que el usuario teclee particiones.
pub fn aplicar(c: &mut Config, s: &Detectado, estrategia: &str) -> Result<(), &'static str> {
    c.estrategia = estrategia.into();
    c.sistema_previo = s.dispositivo.clone();
    c.home_existente.clear();
    c.encoger.clear();
    c.rescatar_origen.clear();
    match estrategia {
        "borrar" => c.rescatar_origen = s.dispositivo.clone(),
        "reutilizar_home" => {
            c.home_existente = s.home_separado.clone().ok_or("Ese sistema no tiene un /home separado")?;
        }
        "espacio_libre" => {
            if matches!(s.fs.as_str(), "ntfs" | "ext4") {
                c.encoger = s.dispositivo.clone();
            }
        }
        "al_lado" => {}
        _ => return Err("estrategia desconocida"),
    }
    Ok(())
}

fn particion(s: &str) -> bool {
    s.strip_prefix("/dev/").is_some_and(|x| {
        !x.is_empty() && !x.contains("..") && x.bytes().all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b))
    })
}

pub fn validar(c: &Config) -> Result<(), &'static str> {
    let previo = !c.sistema_previo.is_empty();
    if previo && !particion(&c.sistema_previo) {
        return Err("sistema previo inválido");
    }
    match c.estrategia.as_str() {
        "borrar" => {
            if previo && !c.rescata() {
                return Err("No se formatea un disco con un sistema sin rescate verificado");
            }
        }
        "reutilizar_home" => {
            if !particion(&c.home_existente) {
                return Err("reutilizar_home necesita la partición /home existente");
            }
        }
        "espacio_libre" => {}
        "al_lado" => {
            if !previo {
                return Err("al_lado necesita el sistema previo a migrar");
            }
        }
        _ => return Err("estrategia: borrar, reutilizar_home, espacio_libre o al_lado"),
    }
    if !c.encoger.is_empty() {
        if c.estrategia != "espacio_libre" || !particion(&c.encoger) || c.encoger_gib == 0 {
            return Err("encoger solo con espacio_libre, una partición y un tamaño en GiB");
        }
        if !c.rescata() {
            return Err("Encoger una partición exige rescate verificado");
        }
    }
    if c.estrategia != "borrar" && c.luks {
        return Err("LUKS solo está disponible al borrar el disco");
    }
    Ok(())
}

/// Órdenes de particionado. Devuelve (órdenes, arranque, raíz).
/// Fuera de "borrar" solo se crean particiones nuevas en espacio libre.
pub fn particionado(c: &Config, layout: &str, boot: &str, part: &str) -> (Vec<String>, String, String) {
    let d = &c.disco;
    if c.estrategia == "borrar" {
        return (
            vec![format!("sgdisk --zap-all {d}"), format!("sgdisk {layout} {d}"), format!("partprobe {d}"), "udevadm settle".into()],
            boot.into(),
            part.into(),
        );
    }
    let mut p = Vec::new();
    if !c.encoger.is_empty() {
        let e = &c.encoger;
        let n = c.encoger_gib;
        p.push(format!("forja_numero=$(lsblk -no PARTN {e})\n[[ $(lsblk -no PKNAME {e}) == $(basename {d}) ]] || {{ echo 'La partición a encoger no está en {d}' >&2; exit 1; }}"));
        p.push(format!("case $(lsblk -no FSTYPE {e}) in\n  ntfs) ntfsresize -f -s {n}G {e} ;;\n  ext4) e2fsck -fy {e} && resize2fs {e} {n}G ;;\n  *) echo 'Solo se encoge NTFS o ext4' >&2; exit 1 ;;\nesac || {{ echo 'No se pudo encoger. No se ha tocado la tabla.' >&2; exit 1; }}"));
        p.push(format!("echo ',{n}G' | sfdisk --no-reread -N \"$forja_numero\" {d}"));
    }
    let nuevo = if c.firmware == "uefi" { "-n0:0:+1G -t0:ef00 -n0:0:0 -t0:8300" } else { "-n0:0:+1G -t0:8300 -n0:0:0 -t0:8300" };
    p.push(format!("forja_antes=$(lsblk -nrpo NAME {d})"));
    p.push(format!("sgdisk {nuevo} {d}"));
    p.push(format!("partprobe {d}"));
    p.push("udevadm settle".into());
    p.push(format!("mapfile -t forja_nuevas < <(comm -13 <(sort <<<\"$forja_antes\") <(lsblk -nrpo NAME {d} | sort))\n[[ ${{#forja_nuevas[@]}} -eq 2 ]] || {{ echo 'No hay espacio libre suficiente en {d}' >&2; exit 1; }}\nforja_boot=${{forja_nuevas[0]}}\nforja_raiz=${{forja_nuevas[1]}}"));
    (p, "$forja_boot".into(), "$forja_raiz".into())
}

/// Órdenes tras montar la raíz y antes de genfstab.
pub fn montajes(c: &Config) -> Vec<String> {
    if c.estrategia != "reutilizar_home" {
        return Vec::new();
    }
    vec![format!("mount --mkdir {} /mnt/home", c.home_existente)]
}

/// Servicio de migración del sistema previo en el primer arranque.
pub fn primer_arranque(c: &Config) -> Vec<String> {
    if c.estrategia != "al_lado" {
        return Vec::new();
    }
    let (u, o) = (&c.usuario, &c.sistema_previo);
    vec![
        format!(concat!(
            "cat > /mnt/etc/systemd/system/forja-migrar-inicial.service <<'FORJA_MIGRAR'\n",
            "[Unit]\nDescription=Migrar el sistema anterior a Forja\n",
            "ConditionPathExists=!/var/lib/forja-migrar-inicial/listo\n",
            "[Service]\nType=oneshot\nStateDirectory=forja-migrar-inicial\n",
            "ExecStart=/usr/bin/env forja-migrar rescatar --origen {o} --destino /var/lib/forja-migrar-inicial/copia\n",
            "ExecStart=/usr/bin/env forja-migrar verificar /var/lib/forja-migrar-inicial/copia\n",
            "ExecStart=/usr/bin/chown -R {u} /var/lib/forja-migrar-inicial/copia\n",
            "ExecStart=/usr/bin/runuser -u {u} -- env HOME=/home/{u} forja-migrar importar /var/lib/forja-migrar-inicial/copia\n",
            "ExecStartPost=/usr/bin/touch /var/lib/forja-migrar-inicial/listo\n",
            "[Install]\nWantedBy=multi-user.target\nFORJA_MIGRAR"
        ), o = o, u = u),
        "arch-chroot /mnt systemctl enable forja-migrar-inicial.service".into(),
    ]
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn base() -> Config {
        let mut c: Config = toml::from_str(include_str!("../forja.ejemplo.toml")).unwrap();
        c.perfiles.clear();
        c
    }

    const JSON: &str = r#"[{"dispositivo":"/dev/vda2","uuid":"u","tipo":"linux","nombre":"Fedora","fs":"ext4","home_separado":"/dev/vda3","tam_datos_bytes":5,"usuarios":["ana"]},
        {"dispositivo":"/dev/vda4","uuid":"w","tipo":"windows","nombre":"Windows","fs":"ntfs","home_separado":null,"tam_datos_bytes":9,"usuarios":["Pepe"]}]"#;

    #[test]
    fn parsea_contrato_detectar() {
        let v = parsear(JSON).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].home_separado.as_deref(), Some("/dev/vda3"));
        assert!(v[1].etiqueta().contains("Windows"));
        assert!(parsear("{").is_err());
    }

    #[test]
    fn borrar_con_sistema_exige_rescate() {
        let v = parsear(JSON).unwrap();
        let mut c = base();
        aplicar(&mut c, &v[0], "borrar").unwrap();
        assert_eq!(c.rescatar_origen, "/dev/vda2");
        c.rescatar_origen.clear();
        assert_eq!(c.validar(), Err("No se formatea un disco con un sistema sin rescate verificado"));
    }

    #[test]
    fn reutilizar_home_no_formatea_home() {
        let v = parsear(JSON).unwrap();
        let mut c = base();
        assert!(aplicar(&mut c, &v[1], "reutilizar_home").is_err());
        aplicar(&mut c, &v[0], "reutilizar_home").unwrap();
        let s = crate::plan(&c).unwrap().join("\n");
        assert!(!s.contains("--zap-all"), "{s}");
        assert!(!s.lines().any(|l| l.starts_with("mkfs") && l.contains("/dev/vda3")));
        assert!(s.contains("mount --mkdir /dev/vda3 /mnt/home"));
        let montar = s.find("/mnt/home").unwrap();
        assert!(montar < s.find("genfstab").unwrap());
        assert!(s.contains("mkfs.ext4 -F $forja_raiz"));
    }

    #[test]
    fn espacio_libre_encoge_solo_con_rescate() {
        let v = parsear(JSON).unwrap();
        let mut c = base();
        aplicar(&mut c, &v[1], "espacio_libre").unwrap();
        c.encoger_gib = 100;
        assert_eq!(c.validar(), Err("Encoger una partición exige rescate verificado"));
        c.rescatar_origen = "/dev/vda4".into();
        c.rescatar_destino = "/run/media/usb".into();
        let s = crate::plan(&c).unwrap().join("\n");
        let verificar = s.find("forja-migrar verificar").unwrap();
        assert!(verificar < s.find("ntfsresize -f -s 100G /dev/vda4").unwrap());
        assert!(s.contains("sgdisk -n0:0:+1G -t0:ef00 -n0:0:0 -t0:8300 /dev/vda"));
        assert!(!s.contains("--zap-all"));
    }

    #[test]
    fn al_lado_migra_al_primer_arranque() {
        let v = parsear(JSON).unwrap();
        let mut c = base();
        aplicar(&mut c, &v[0], "al_lado").unwrap();
        let s = crate::plan(&c).unwrap().join("\n");
        assert!(!s.contains("--zap-all"));
        assert!(s.contains("forja-migrar rescatar --origen /dev/vda2 --destino /var/lib/forja-migrar-inicial/copia"));
        assert!(s.contains("systemctl enable forja-migrar-inicial.service"));
        assert!(s.contains("/mnt/usr/local/bin/forja-migrar"));
        c.sistema_previo.clear();
        assert!(c.validar().is_err());
    }

    #[test]
    fn borrado_sin_sistema_sigue_igual() {
        let s = crate::plan(&base()).unwrap().join("\n");
        assert!(s.contains("sgdisk --zap-all /dev/vda"));
        assert!(!s.contains("forja-migrar-inicial"));
    }
}
