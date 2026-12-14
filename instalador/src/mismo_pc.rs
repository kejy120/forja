//! Instalación en el mismo PC: sistemas detectados por `forja-migrar detectar --json`
//! y estrategias que conservan datos.
use crate::Config;
use serde::Deserialize;

pub const ESTRATEGIAS: &[(&str, &str)] = &[
    (
        "borrar",
        "Borrar el disco (exige rescate verificado si hay un sistema)",
    ),
    (
        "reutilizar_home",
        "Reutilizar el /home existente sin formatearlo",
    ),
    ("espacio_libre", "Instalar en espacio libre ya disponible"),
    ("al_lado", "Instalar al lado y migrar en el primer arranque"),
];

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Detectado {
    pub dispositivo: String,
    pub uuid: String,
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
    #[must_use]
    pub fn etiqueta(&self) -> String {
        let usuarios = if self.usuarios.is_empty() {
            "sin usuarios".into()
        } else {
            self.usuarios.join(", ")
        };
        let home = self
            .home_separado
            .as_deref()
            .map(|h| format!(" · /home en {h}"))
            .unwrap_or_default();
        format!(
            "{} · {} ({}){home} · {usuarios}",
            self.dispositivo, self.nombre, self.tipo
        )
        .chars()
        .filter(|x| !x.is_control())
        .collect()
    }
}

/// Interpreta la salida de `forja-migrar detectar --json`.
///
/// # Errors
///
/// Falla si el JSON no tiene el formato esperado.
pub fn parsear(json: &str) -> Result<Vec<Detectado>, String> {
    serde_json::from_str(json).map_err(|e| format!("Salida de forja-migrar detectar inválida: {e}"))
}

/// Ejecuta `forja-migrar detectar --json` sin confundir un fallo con una lista vacía.
///
/// # Errors
///
/// Falla si `forja-migrar` no se puede ejecutar, termina con error o emite JSON inválido.
pub fn detectar() -> Result<Vec<Detectado>, String> {
    let salida = comando_detectar()
        .output()
        .map_err(|e| format!("No se pudo iniciar forja-migrar: {e}"))?;
    if !salida.status.success() {
        return Err(format!(
            "No se pudieron detectar sistemas: {}",
            String::from_utf8_lossy(&salida.stderr).trim()
        ));
    }
    parsear(&String::from_utf8_lossy(&salida.stdout))
}

fn comando_detectar() -> std::process::Command {
    let mut comando = std::process::Command::new("/usr/local/bin/forja-migrar");
    comando
        .env_clear()
        .env("PATH", "/usr/bin")
        .args(["detectar", "--json"]);
    comando
}

/// Rellena la configuración desde el sistema elegido, sin que el usuario teclee particiones.
///
/// # Errors
///
/// Falla si la estrategia no existe o el sistema no la admite.
pub fn aplicar(c: &mut Config, s: &Detectado, estrategia: &str) -> Result<(), &'static str> {
    let home = match estrategia {
        "reutilizar_home" => s
            .home_separado
            .as_deref()
            .ok_or("Ese sistema no tiene un /home separado")?,
        "borrar" | "espacio_libre" | "al_lado" => "",
        _ => return Err("estrategia desconocida"),
    };
    if !particion(&s.dispositivo)
        || (!home.is_empty() && (!particion(home) || home == s.dispositivo))
    {
        return Err("Particiones detectadas inválidas");
    }
    c.estrategia = estrategia.into();
    c.sistema_previo.clone_from(&s.dispositivo);
    c.sistema_uuid.clone_from(&s.uuid);
    c.home_existente = home.into();
    c.encoger.clear();
    c.encoger_gib = 0;
    c.rescatar_origen = if estrategia == "borrar" {
        s.dispositivo.clone()
    } else {
        String::new()
    };
    if c.rescatar_origen.is_empty() {
        c.rescatar_destino.clear();
    }
    Ok(())
}

#[must_use]
pub fn impacto(c: &Config) -> String {
    match c.estrategia.as_str() {
        "borrar" => format!("Se borrarán la tabla de particiones y TODO el contenido de {}. El rescate conserva datos de usuario, no una imagen del disco.", c.disco),
        "reutilizar_home" => format!("Solo se formatearán particiones nuevas en {}. {} se montará como /home sin formatear.", c.disco, c.home_existente),
        "al_lado" => format!("Solo se formatearán particiones nuevas en {}. Se conserva {} para migrar al primer arranque.", c.disco, c.sistema_previo),
        _ => format!("Solo se formatearán particiones nuevas en {}. No se encogerán ni formatearán las existentes.", c.disco),
    }
}

fn particion(s: &str) -> bool {
    s.strip_prefix("/dev/").is_some_and(|x| {
        !x.is_empty()
            && !x.contains("..")
            && x.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b))
    })
}

/// Comprueba la coherencia de la migración en el mismo equipo.
///
/// # Errors
///
/// Falla si faltan datos de origen, rescate o UUID para la estrategia elegida.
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
            if !previo || !particion(&c.home_existente) || c.home_existente == c.sistema_previo {
                return Err("reutilizar_home necesita la partición /home existente");
            }
        }
        "espacio_libre" | "manual" => {}
        "reemplazar" => {
            if !previo {
                return Err("reemplazar necesita la partición a sustituir");
            }
        }
        "al_lado" => {
            if !previo {
                return Err("al_lado necesita el sistema previo a migrar");
            }
        }
        _ => {
            return Err(
                "estrategia: borrar, reutilizar_home, espacio_libre, al_lado, reemplazar o manual",
            )
        }
    }
    if crate::particiones::activo(c) {
        return crate::particiones::validar(c);
    }
    crate::particiones::validar(c)?;
    if c.encoger_gib != 0 {
        return Err("encoger_gib necesita encoger");
    }
    if c.estrategia != "borrar" && (c.luks || c.firmware != "uefi" || c.rescata()) {
        return Err(
            "Conservar particiones requiere UEFI, sin LUKS ni rescate previo en el instalador",
        );
    }
    Ok(())
}

/// Órdenes de particionado. Devuelve (órdenes, arranque, raíz).
/// Fuera de "borrar" solo se crean particiones nuevas en espacio libre.
#[must_use]
pub fn particionado(
    c: &Config,
    layout: &str,
    boot: &str,
    part: &str,
) -> (Vec<String>, String, String) {
    let d = &c.disco;
    if c.estrategia == "borrar" {
        return (
            vec![
                format!("sgdisk --zap-all {d}"),
                format!("sgdisk {layout} {d}"),
                format!("partprobe {d}"),
                "udevadm settle".into(),
            ],
            boot.into(),
            part.into(),
        );
    }
    let pref = if d.ends_with(|x: char| x.is_ascii_digit()) {
        format!("{d}p")
    } else {
        d.clone()
    };
    let script = format!(
        r#"export LC_ALL=C
[[ $(lsblk -dno PTTYPE {d}) == gpt ]] || {{ echo 'Se requiere una tabla GPT existente' >&2; exit 1; }}
forja_inicio=$(sgdisk -F {d})
forja_fin=$(sgdisk -E {d})
forja_sector=$(blockdev --getss {d})
[[ $forja_inicio =~ ^[0-9]+$ && $forja_fin =~ ^[0-9]+$ && $forja_sector =~ ^(512|4096)$ ]] || exit 1
forja_raiz_inicio=$((forja_inicio + 1073741824 / forja_sector))
(( forja_inicio > 0 && (forja_fin - forja_raiz_inicio + 1) * forja_sector >= 8589934592 )) || {{ echo 'Se requieren al menos 9 GiB contiguos de espacio libre' >&2; exit 1; }}
forja_lista=$(lsblk -lnro KNAME {d})
declare -A forja_ocupadas=()
while read -r dev; do
    if [[ -r /sys/class/block/$dev/partition ]]; then
        read -r n < "/sys/class/block/$dev/partition"
        forja_ocupadas[$n]=1
    fi
done <<< "$forja_lista"
forja_slots=()
for ((n=1; n<=128; n++)); do
    if [[ ! ${{forja_ocupadas[$n]+x}} ]]; then
        forja_slots+=("$n")
        if (( ${{#forja_slots[@]}} == 2 )); then break; fi
    fi
done
(( ${{#forja_slots[@]}} == 2 )) || {{ echo 'No hay dos entradas GPT disponibles' >&2; exit 1; }}
a=${{forja_slots[0]}} b=${{forja_slots[1]}}
forja_boot={pref}$a forja_raiz={pref}$b
[[ ! -e $forja_boot && ! -e $forja_raiz ]] || exit 1
forja_layout=("-n$a:$forja_inicio:$((forja_raiz_inicio - 1))" "-t$a:ef00" "-n$b:$forja_raiz_inicio:$forja_fin" "-t$b:8300")
sgdisk -P "${{forja_layout[@]}}" {d}
sgdisk "${{forja_layout[@]}}" {d}
partprobe {d}
udevadm settle
[[ -b $forja_boot && -b $forja_raiz ]] || exit 1"#
    );
    (vec![script], "$forja_boot".into(), "$forja_raiz".into())
}

/// Órdenes tras montar la raíz y antes de genfstab.
#[must_use]
pub fn montajes(c: &Config) -> Vec<String> {
    if c.estrategia != "reutilizar_home" {
        return Vec::new();
    }
    vec![format!(
        "mount -o nosuid,nodev --mkdir {} /mnt/home",
        c.home_existente
    )]
}

/// Servicio de migración del sistema previo en el primer arranque.
#[must_use]
pub fn primer_arranque(c: &Config) -> Vec<String> {
    if c.estrategia != "al_lado" {
        return Vec::new();
    }
    let u = &c.usuario;
    vec![
        format!(r#"cat > /mnt/usr/local/bin/forja-migrar-inicial <<'FORJA_GUIÓN'
#!/usr/bin/bash
set -euo pipefail
umask 077
estado=/var/lib/forja-migrar-inicial
migrar=/usr/local/bin/forja-migrar
if [[ ! -d $estado/copia ]]; then
    pendiente=$(mktemp -d "$estado/copia.XXXXXXXX")
    trap 'rm -rf -- "$pendiente"' EXIT
    "$migrar" rescatar --origen "$1" --destino "$pendiente"
    mv -T -- "$pendiente" "$estado/copia"
fi
"$migrar" verificar "$estado/copia"
temporal=$(mktemp -d /var/tmp/forja-importar.XXXXXXXX)
trap 'rm -rf -- "$temporal"' EXIT
cp -a "$estado/copia/." "$temporal"
chown -R {u} "$temporal"
runuser -u {u} -- env HOME=/home/{u} PATH=/usr/local/bin:/usr/bin:/usr/sbin "$migrar" importar "$temporal"
FORJA_GUIÓN
chmod 0755 /mnt/usr/local/bin/forja-migrar-inicial"#),
        concat!(
            "cat > /mnt/etc/systemd/system/forja-migrar-inicial.service <<'FORJA_MIGRAR'\n",
            "[Unit]\nDescription=Migrar el sistema anterior a Forja\nWants=network-online.target\nAfter=network-online.target\n",
            "ConditionPathExists=!/var/lib/forja-migrar-inicial/listo\n",
            "[Service]\nType=oneshot\nStateDirectory=forja-migrar-inicial\nUMask=0077\n",
            "ExecStart=/usr/local/bin/forja-migrar-inicial @ORIGEN@\n",
            "ExecStartPost=/usr/bin/touch /var/lib/forja-migrar-inicial/listo\n",
            "[Install]\nWantedBy=multi-user.target\nFORJA_MIGRAR\n",
            "sed -i \"s/@ORIGEN@/$forja_uuid/\" /mnt/etc/systemd/system/forja-migrar-inicial.service"
        ).into(),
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
    fn el_detector_ignora_el_path_del_usuario() {
        let mut comando = comando_detectar();
        comando.env("PATH", "/ruta/no-confiable");
        assert_eq!(comando.get_program(), "/usr/local/bin/forja-migrar");
        assert_eq!(
            comando.get_args().collect::<Vec<_>>(),
            ["detectar", "--json"]
        );
    }

    #[test]
    fn borrar_con_sistema_exige_rescate() {
        let v = parsear(JSON).unwrap();
        let mut c = base();
        aplicar(&mut c, &v[0], "borrar").unwrap();
        assert_eq!(c.rescatar_origen, "/dev/vda2");
        c.rescatar_origen.clear();
        assert_eq!(
            c.validar(),
            Err("No se formatea un disco con un sistema sin rescate verificado")
        );
    }

    #[test]
    fn reutilizar_home_no_formatea_home() {
        let v = parsear(JSON).unwrap();
        let mut c = base();
        assert!(aplicar(&mut c, &v[1], "reutilizar_home").is_err());
        aplicar(&mut c, &v[0], "reutilizar_home").unwrap();
        let s = crate::plan(&c).unwrap().join("\n");
        assert!(!s.contains("--zap-all"), "{s}");
        assert!(!s
            .lines()
            .any(|l| l.starts_with("mkfs") && l.contains("/dev/vda3")));
        assert!(s.contains("mount -o nosuid,nodev --mkdir /dev/vda3 /mnt/home"));
        let montar = s.find("/mnt/home").unwrap();
        assert!(montar < s.find("genfstab").unwrap());
        assert!(s.contains("mkfs.ext4 -F $forja_raiz"));
        assert!(s.contains("useradd -M -u \"$forja_uid\""));
        assert!(impacto(&c).contains("/dev/vda3 se montará como /home sin formatear"));
    }

    #[test]
    fn espacio_libre_no_encoge_particiones() {
        let v = parsear(JSON).unwrap();
        let mut c = base();
        aplicar(&mut c, &v[1], "espacio_libre").unwrap();
        let s = crate::plan(&c).unwrap().join("\n");
        for prohibido in ["--zap-all", "ntfsresize", "resize2fs", "sfdisk"] {
            assert!(!s.contains(prohibido));
        }
        assert!(
            s.find("9 GiB contiguos").unwrap() < s.find("sgdisk \"${forja_layout[@]}\"").unwrap()
        );
        assert!(s.contains("efibootmgr --create --disk /dev/vda --part \"$a\" --label Forja"));
        c.encoger_gib = 100;
        assert!(c.validar().unwrap_err().contains("necesita encoger"));
    }

    #[test]
    fn al_lado_migra_al_primer_arranque() {
        let v = parsear(JSON).unwrap();
        let mut c = base();
        aplicar(&mut c, &v[0], "al_lado").unwrap();
        let s = crate::plan(&c).unwrap().join("\n");
        assert!(!s.contains("--zap-all"));
        assert!(s.contains("forja_uuid=$(blkid -s UUID -o value /dev/vda2)"));
        assert!(s.contains("ExecStart=/usr/local/bin/forja-migrar-inicial @ORIGEN@"));
        assert!(s.contains("systemctl enable forja-migrar-inicial.service"));
        assert!(s.contains("/mnt/usr/local/bin/forja-migrar"));
        let guion = s
            .split_once("<<'FORJA_GUIÓN'\n")
            .unwrap()
            .1
            .split_once("\nFORJA_GUIÓN")
            .unwrap()
            .0;
        assert!(guion.find("verificar").unwrap() < guion.find(" importar ").unwrap());
        comprobar_bash(guion);
        comprobar_bash(&s);
        c.sistema_previo.clear();
        assert!(c.validar().is_err());
    }

    #[test]
    fn borrado_sin_sistema_sigue_igual() {
        let s = crate::plan(&base()).unwrap().join("\n");
        assert!(s.contains("sgdisk --zap-all /dev/vda"));
        assert!(!s.contains("forja-migrar-inicial"));
    }

    fn comprobar_bash(s: &str) {
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        let mut bash = Command::new("bash")
            .arg("-n")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        bash.stdin.take().unwrap().write_all(s.as_bytes()).unwrap();
        assert!(bash.wait().unwrap().success());
    }
}
