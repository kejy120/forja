//! Motor de particionado sobre discos con datos: reducir, reemplazar y tabla manual.
//!
//! El guion se divide en dos fases. La primera solo lee: comprueba UUID, montajes,
//! hibernación, `BitLocker`, espacio mínimo de cada sistema de archivos y simula la
//! tabla final con `sgdisk -P`. Si algo falla, termina sin escribir. La segunda
//! reduce primero el sistema de archivos, después la partición (sfdisk conserva
//! GUID, tipo y atributos), verifica el volumen y escribe la tabla nueva en una
//! sola llamada a sgdisk.
use crate::Config;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

const GIB: u64 = 1 << 30;
const MIB: u64 = 1 << 20;
/// Holgura que se deja sobre el mínimo que exige cada sistema de archivos.
const HOLGURA: u64 = 256 * MIB;

/// Fila de la tabla manual. `ruta` vacía crea una partición nueva.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Parte {
    #[serde(default)]
    pub ruta: String,
    /// UUID detectado. Vacío exige que la partición no tenga sistema de archivos.
    #[serde(default)]
    pub uuid: String,
    /// Tamaño en GiB. En particiones existentes, 0 conserva el tamaño actual.
    #[serde(default)]
    pub gib: u32,
    #[serde(default)]
    pub montaje: String,
    #[serde(default)]
    pub formato: bool,
    #[serde(default)]
    pub fs: String,
    #[serde(default)]
    pub luks: bool,
    #[serde(default)]
    pub quitar: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tam {
    Mantener,
    Fijo(u32),
    Liberar(u32),
    Resto,
}

struct Op {
    ruta: String,
    uuid: String,
    tam: Tam,
    montaje: String,
    formato: bool,
    fs: String,
    quitar: bool,
}

impl Op {
    fn nueva(montaje: &str, fs: &str, tam: Tam) -> Self {
        Self {
            ruta: String::new(),
            uuid: String::new(),
            tam,
            montaje: montaje.into(),
            formato: true,
            fs: fs.into(),
            quitar: false,
        }
    }
    fn existente(&self) -> bool {
        !self.ruta.is_empty()
    }
    fn reduce(&self) -> bool {
        self.existente() && matches!(self.tam, Tam::Fijo(_) | Tam::Liberar(_))
    }
    fn toca(&self) -> bool {
        self.existente() && (self.quitar || self.formato || self.reduce())
    }
}

/// Indica si la configuración usa este motor en lugar del particionado simple.
#[must_use]
pub fn activo(c: &Config) -> bool {
    !c.encoger.is_empty() || matches!(c.estrategia.as_str(), "reemplazar" | "manual")
}

fn operaciones(c: &Config) -> Vec<Op> {
    let mut v = Vec::new();
    match c.estrategia.as_str() {
        "manual" => {
            for p in &c.manual {
                v.push(Op {
                    ruta: p.ruta.clone(),
                    uuid: p.uuid.clone(),
                    tam: match (p.ruta.is_empty(), p.gib) {
                        (true, 0) => Tam::Resto,
                        (false, 0) => Tam::Mantener,
                        (_, g) => Tam::Fijo(g),
                    },
                    montaje: p.montaje.clone(),
                    formato: p.formato || p.ruta.is_empty(),
                    fs: p.fs.clone(),
                    quitar: p.quitar,
                });
            }
            return v;
        }
        "reemplazar" => v.push(Op {
            ruta: c.sistema_previo.clone(),
            uuid: c.sistema_uuid.clone(),
            tam: Tam::Mantener,
            montaje: String::new(),
            formato: false,
            fs: String::new(),
            quitar: true,
        }),
        _ => v.push(Op {
            ruta: c.encoger.clone(),
            uuid: c.sistema_uuid.clone(),
            tam: Tam::Liberar(c.encoger_gib),
            montaje: String::new(),
            formato: false,
            fs: String::new(),
            quitar: false,
        }),
    }
    v.push(Op::nueva("/boot", "vfat", Tam::Fijo(1)));
    v.push(Op::nueva("/", &c.esquema, Tam::Resto));
    v
}

fn prefijo(d: &str) -> String {
    if d.ends_with(|x: char| x.is_ascii_digit()) {
        format!("{d}p")
    } else {
        d.into()
    }
}

/// Particiones existentes con datos que el plan modifica. Todas deben estar
/// cubiertas por un rescate verificado.
#[must_use]
pub fn tocadas_con_datos(c: &Config) -> Vec<String> {
    if !activo(c) {
        return Vec::new();
    }
    operaciones(c)
        .into_iter()
        .filter(|o| o.toca() && !o.uuid.is_empty())
        .map(|o| o.ruta)
        .collect()
}

/// # Errors
///
/// Devuelve el primer problema de la tabla o de la estrategia.
#[allow(clippy::too_many_lines)] // Reglas de seguridad en un único sitio auditable.
pub fn validar(c: &Config) -> Result<(), &'static str> {
    if !activo(c) {
        return if c.manual.is_empty() {
            Ok(())
        } else {
            Err("manual solo se usa con estrategia = \"manual\"")
        };
    }
    if c.firmware != "uefi" {
        return Err("Modificar particiones existentes requiere UEFI y GPT");
    }
    let pref = prefijo(&c.disco);
    let propia = |r: &str| {
        r.strip_prefix(&pref)
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    let uuid_ok = |u: &str| u.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    if !c.encoger.is_empty() {
        if !matches!(c.estrategia.as_str(), "espacio_libre" | "al_lado")
            || c.encoger != c.sistema_previo
            || c.sistema_uuid.is_empty()
            || !(10..=65536).contains(&c.encoger_gib)
        {
            return Err("encoger: elige el sistema detectado y libera entre 10 GiB y 64 TiB");
        }
    } else if c.encoger_gib != 0 {
        return Err("encoger_gib necesita encoger");
    }
    if c.estrategia == "reemplazar" && c.sistema_previo.is_empty() {
        return Err("reemplazar necesita sistema_previo con la partición a sustituir");
    }
    if c.estrategia != "manual" && !c.manual.is_empty() {
        return Err("manual solo se usa con estrategia = \"manual\"");
    }
    let ops = operaciones(c);
    let mut sitios = std::collections::HashSet::new();
    let mut rutas = std::collections::HashSet::new();
    let mut restos = 0;
    for o in &ops {
        if o.existente() && (!propia(&o.ruta) || !rutas.insert(o.ruta.as_str())) {
            return Err("Cada partición debe pertenecer al disco elegido y aparecer una vez");
        }
        if !uuid_ok(&o.uuid) || (!o.existente() && !o.uuid.is_empty()) {
            return Err("UUID de partición inválido");
        }
        if o.tam == Tam::Resto {
            restos += 1;
        }
        if o.quitar {
            if !o.montaje.is_empty() || o.formato || o.tam != Tam::Mantener {
                return Err("Una partición que se elimina no se monta, formatea ni reduce");
            }
            continue;
        }
        if o.tam == Tam::Fijo(0) || (o.reduce() && o.formato) {
            return Err("Reduce particiones sin formatearlas y usa tamaños positivos");
        }
        if o.formato && !matches!(o.fs.as_str(), "btrfs" | "ext4" | "xfs" | "vfat") {
            return Err("Formatos admitidos: btrfs, ext4, xfs o vfat");
        }
        let m = o.montaje.as_str();
        if m.is_empty() {
            if o.formato && !o.existente() {
                return Err("Las particiones nuevas necesitan punto de montaje");
            }
            continue;
        }
        if !matches!(m, "/" | "/boot" | "/home" | "/var" | "/srv") || !sitios.insert(m) {
            return Err("Usa puntos de montaje únicos: /, /boot, /home, /var o /srv");
        }
        match m {
            "/" if !o.formato || o.fs != c.esquema => {
                return Err("La raíz se formatea con el esquema elegido");
            }
            "/boot" if o.fs != "vfat" => {
                return Err("/boot es una partición EFI FAT32");
            }
            "/" | "/boot" => {}
            _ if o.fs == "vfat" => return Err("vfat solo se admite en /boot"),
            _ => {}
        }
        if o.reduce() {
            return Err("No se reduce una partición que se va a montar");
        }
    }
    if restos > 1 {
        return Err("Solo una partición nueva puede ocupar el resto del espacio");
    }
    if !sitios.contains("/") || !sitios.contains("/boot") {
        return Err("Asigna / y /boot");
    }
    if c.estrategia == "manual" && c.manual.iter().any(|p| p.luks && p.montaje != "/") {
        return Err("LUKS solo se aplica a la raíz");
    }
    if c.estrategia == "manual"
        && c.manual
            .iter()
            .any(|p| p.montaje == "/" && p.luks != c.luks)
    {
        return Err("El cifrado de la raíz debe coincidir con luks");
    }
    let datos = tocadas_con_datos(c);
    if datos.is_empty() {
        if c.rescata() {
            return Err("El rescate solo se usa si se modifican datos existentes");
        }
    } else if !c.rescata() {
        return Err("Hace falta un rescate verificado antes de modificar particiones con datos");
    }
    Ok(())
}

/// Resultado del particionado: órdenes, dispositivos de arranque y raíz, y si
/// /boot debe formatearse.
pub struct Plan {
    pub ordenes: Vec<String>,
    pub boot: String,
    pub raiz: String,
    pub formatear_boot: bool,
}

fn codigo(fs: &str, montaje: &str) -> &'static str {
    match (fs, montaje) {
        ("vfat", "/boot") => "ef00",
        (_, "/home") => "8302",
        (_, "/srv") => "8306",
        (_, "/var") => "4d21",
        _ => "8300",
    }
}

fn mkfs(fs: &str, dev: &str) -> String {
    match fs {
        "vfat" => format!("mkfs.fat -F 32 {dev}"),
        "ext4" => format!("mkfs.ext4 -F {dev}"),
        x => format!("mkfs.{x} -f {dev}"),
    }
}

const AYUDAS: &str = r#"export LC_ALL=C
forja_falla() { echo "$1. No se modificó el disco." >&2; exit 1; }
forja_d=@DISCO@
[[ $(lsblk -dno PTTYPE "$forja_d") == gpt ]] || forja_falla 'Se requiere una tabla GPT'
for forja_h in sgdisk sfdisk blkid blockdev partprobe udevadm @HERRAMIENTAS@; do
    command -v "$forja_h" >/dev/null || forja_falla "Falta $forja_h en el medio live"
done
forja_sector=$(blockdev --getss "$forja_d")
[[ $forja_sector =~ ^(512|4096)$ ]] || forja_falla 'Tamaño de sector no admitido'
forja_numero() {
    local b=${1##*/}
    [[ -b $1 && $(lsblk -dno PKNAME "$1") == "${forja_d##*/}" && -r /sys/class/block/$b/partition ]] || forja_falla "$1 no es una partición de $forja_d"
    [[ -z $(lsblk -nro MOUNTPOINTS "$1" | tr -d '[:space:]') && -z $(ls -A "/sys/class/block/$b/holders") ]] || forja_falla "$1 está montada o en uso"
    cat "/sys/class/block/$b/partition"
}
forja_identidad() {
    local tipo
    tipo=$(blkid -p -s TYPE -o value "$1" || true)
    [[ $tipo != BitLocker ]] || forja_falla "$1 está cifrada con BitLocker. Suspéndelo o descífrala en Windows"
    if [[ -n $2 ]]; then
        [[ $(blkid -p -s UUID -o value "$1") == "$2" ]] || forja_falla "$1 cambió desde la detección"
    else
        [[ -z $tipo ]] || forja_falla "$1 contiene $tipo sin copia verificada"
    fi
}
forja_comprobar() {
    local r=0 m min bloques tb
    case $2 in
        ntfs)
            ntfsfix --no-action "$1" >/dev/null 2>&1 || forja_falla "El NTFS de $1 tiene errores. Ejecuta chkdsk /f en Windows"
            ntfs-3g.probe --readwrite "$1" >/dev/null 2>&1 || r=$?
            case $r in
                0) ;;
                14) forja_falla "Windows está hibernado o con inicio rápido. Apágalo por completo" ;;
                *) forja_falla "No se puede escribir en el NTFS de $1 (código $r)" ;;
            esac
            ntfsresize --no-action --size "$3" "$1" </dev/null >/dev/null 2>&1 || forja_falla "Los datos de $1 no caben en el tamaño pedido"
            ;;
        ext2|ext3|ext4)
            e2fsck -fn "$1" >/dev/null 2>&1 || forja_falla "El sistema de archivos de $1 tiene errores"
            bloques=$(resize2fs -P "$1" 2>/dev/null | sed -n 's/.*: *\([0-9]\+\)$/\1/p')
            tb=$(dumpe2fs -h "$1" 2>/dev/null | sed -n 's/^Block size: *\([0-9]\+\)$/\1/p')
            [[ $bloques =~ ^[0-9]+$ && $tb =~ ^[0-9]+$ ]] || forja_falla "No se pudo calcular el mínimo de $1"
            (( bloques * tb + @HOLGURA@ <= $3 )) || forja_falla "No hay espacio libre suficiente dentro de $1"
            ;;
        btrfs)
            (( $(btrfs filesystem show "$1" | grep -c 'devid') == 1 )) || forja_falla "$1 es un btrfs de varios dispositivos"
            m=$(mktemp -d)
            mount -o ro "$1" "$m" || { rmdir "$m"; forja_falla "No se pudo leer el btrfs de $1"; }
            min=$(btrfs inspect-internal min-dev-size "$m" | cut -d' ' -f1) || min=
            umount "$m"; rmdir "$m"
            [[ $min =~ ^[0-9]+$ ]] && (( min + @HOLGURA@ <= $3 )) || forja_falla "No hay espacio libre suficiente dentro de $1"
            btrfs check --readonly "$1" >/dev/null 2>&1 || forja_falla "El btrfs de $1 tiene errores"
            ;;
        *) forja_falla "Solo se reducen NTFS, ext4 y btrfs" ;;
    esac
}
forja_reducir() {
    local m
    case $2 in
        ntfs) printf 'y\n' | ntfsresize --no-progress-bar --size "$3" "$1" ;;
        ext2|ext3|ext4) e2fsck -fp "$1"; resize2fs "$1" "$(( $3 / 1024 ))K" ;;
        btrfs)
            m=$(mktemp -d)
            mount "$1" "$m"
            btrfs filesystem resize "1:$3" "$m" || { umount "$m"; rmdir "$m"; return 1; }
            umount "$m"; rmdir "$m"
            ;;
    esac
}
forja_verificar() {
    case $2 in
        ntfs) ntfsfix --no-action "$1" >/dev/null ;;
        ext2|ext3|ext4) e2fsck -fn "$1" >/dev/null ;;
        btrfs) btrfs check --readonly "$1" >/dev/null ;;
    esac
}
declare -A forja_ocupadas=()
while read -r forja_b; do
    [[ -r /sys/class/block/$forja_b/partition ]] && forja_ocupadas[$(cat "/sys/class/block/$forja_b/partition")]=1
done < <(lsblk -nro KNAME "$forja_d")
forja_ranura() {
    local n
    for ((n=1; n<=128; n++)); do
        if [[ ! ${forja_ocupadas[$n]+x} ]]; then forja_ocupadas[$n]=1; forja_r=$n; return; fi
    done
    forja_falla 'No quedan entradas GPT libres'
}
forja_previo=() forja_tabla=()"#;

/// # Errors
///
/// Falla si la configuración no supera `validar`.
#[allow(clippy::too_many_lines)] // Guion lineal: el orden de las fases es la garantía.
pub fn plan(c: &Config) -> Result<Plan, &'static str> {
    validar(c)?;
    let ops = operaciones(c);
    let pref = prefijo(&c.disco);
    let mut herramientas = std::collections::BTreeSet::new();
    for o in &ops {
        if o.reduce() {
            herramientas.extend([
                "ntfsfix",
                "ntfs-3g.probe",
                "ntfsresize",
                "e2fsck",
                "resize2fs",
                "dumpe2fs",
            ]);
        }
        if o.formato {
            herramientas.insert(match o.fs.as_str() {
                "vfat" => "mkfs.fat",
                "ext4" => "mkfs.ext4",
                "xfs" => "mkfs.xfs",
                _ => "mkfs.btrfs",
            });
        }
    }
    if ops.iter().any(Op::reduce) {
        herramientas.insert("btrfs");
    }
    let mut s = AYUDAS
        .replace("@DISCO@", &c.disco)
        .replace(
            "@HERRAMIENTAS@",
            &herramientas.into_iter().collect::<Vec<_>>().join(" "),
        )
        .replace("@HOLGURA@", &HOLGURA.to_string());
    s.push('\n');
    let mut boot = String::new();
    let mut raiz = String::new();
    let mut formatear_boot = true;
    // Fase 1: identidad, uso y simulación de cada partición existente.
    for (i, o) in ops.iter().enumerate().filter(|(_, o)| o.existente()) {
        let _ = writeln!(s, "forja_n{i}=$(forja_numero {})", o.ruta);
        let _ = writeln!(s, "forja_identidad {} '{}'", o.ruta, o.uuid);
        if o.quitar {
            let _ = writeln!(
                s,
                "forja_previo+=(-d \"$forja_n{i}\"); forja_tabla+=(-d \"$forja_n{i}\")"
            );
        }
        if o.reduce() {
            let nuevo = match o.tam {
                Tam::Liberar(g) => {
                    format!("(forja_tam{i} - {}) / {MIB} * {MIB}", u64::from(g) * GIB)
                }
                Tam::Fijo(g) => (u64::from(g) * GIB).to_string(),
                _ => unreachable!(),
            };
            let _ = writeln!(
                s,
                r#"forja_tam{i}=$(blockdev --getsize64 {r})
forja_nuevo{i}=$(( {nuevo} ))
(( forja_nuevo{i} >= {GIB} && forja_nuevo{i} < forja_tam{i} )) || forja_falla 'Tamaño nuevo inválido para {r}'
forja_fs{i}=$(( forja_nuevo{i} - {MIB} ))
forja_tipo{i}=$(blkid -p -s TYPE -o value {r})
# NTFS guarda el sector de arranque de respaldo al final: debe llenar la partición.
[[ $forja_tipo{i} != ntfs ]] || forja_fs{i}=$forja_nuevo{i}
forja_comprobar {r} "$forja_tipo{i}" "$forja_fs{i}"
forja_inicio{i}=$(( $(cat /sys/class/block/{b}/start) * 512 / forja_sector ))
forja_codigo{i}=$(sgdisk -i "$forja_n{i}" "$forja_d" | sed -n 's/^Partition GUID code: \([0-9A-F-]*\).*/\1/p')
[[ -n $forja_codigo{i} ]] || forja_falla 'No se pudo leer el tipo de {r}'
forja_previo+=(-d "$forja_n{i}" -n "$forja_n{i}:$forja_inicio{i}:$(( forja_inicio{i} + forja_nuevo{i} / forja_sector - 1 ))" -t "$forja_n{i}:$forja_codigo{i}")"#,
                r = o.ruta,
                b = o.ruta.trim_start_matches("/dev/").replace('/', "!"),
            );
        }
        let dev = o.ruta.clone();
        match o.montaje.as_str() {
            "/" => raiz = dev,
            "/boot" => {
                boot = dev;
                formatear_boot = o.formato;
                let _ = writeln!(s, "a=$forja_n{i}");
            }
            _ => {}
        }
    }
    // Ranuras y simulación de las particiones nuevas.
    let mut nuevas = Vec::new();
    for (i, o) in ops.iter().enumerate().filter(|(_, o)| !o.existente()) {
        let fin = match o.tam {
            Tam::Fijo(g) => format!("+{}M", u64::from(g) * GIB / MIB),
            _ => "0".into(),
        };
        let minimo = match o.tam {
            Tam::Fijo(g) => u64::from(g) * GIB,
            _ => 8 * GIB,
        };
        let _ = writeln!(
            s,
            r#"forja_ranura; forja_n{i}=$forja_r
forja_p{i}={pref}$forja_n{i}
[[ ! -e $forja_p{i} ]] || forja_falla "$forja_p{i} ya existe"
forja_previo+=(-n "$forja_n{i}:0:{fin}" -t "$forja_n{i}:{cod}"); forja_tabla+=(-n "$forja_n{i}:0:{fin}" -t "$forja_n{i}:{cod}")"#,
            cod = codigo(&o.fs, &o.montaje),
        );
        nuevas.push((i, minimo));
        let dev = format!("$forja_p{i}");
        match o.montaje.as_str() {
            "/" => raiz = dev,
            "/boot" => {
                boot = dev;
                let _ = writeln!(s, "a=$forja_n{i}");
            }
            _ => {}
        }
    }
    s.push_str("sgdisk -P \"${forja_previo[@]}\" \"$forja_d\" >/dev/null || forja_falla 'No hay espacio libre suficiente para la tabla pedida'\n");
    for (i, minimo) in &nuevas {
        let _ = writeln!(
            s,
            r#"forja_sectores=$(sgdisk -P "${{forja_previo[@]}}" -i "$forja_n{i}" "$forja_d" | sed -n 's/^Partition size: \([0-9]*\) sectors.*/\1/p')
[[ $forja_sectores =~ ^[0-9]+$ ]] && (( forja_sectores * forja_sector >= {minimo} )) || forja_falla 'No hay espacio libre suficiente para las particiones nuevas'"#
        );
    }
    // Fase 2: escrituras.
    s.push_str("echo 'Comprobaciones superadas. Modificando el disco.'\n");
    for (i, o) in ops.iter().enumerate().filter(|(_, o)| o.reduce()) {
        let _ = writeln!(
            s,
            r#"echo 'Reduciendo {r}'
forja_reducir {r} "$forja_tipo{i}" "$forja_fs{i}" || {{ echo 'Falló la reducción de {r}. La tabla no se modificó. Restaura desde el rescate si el volumen no monta.' >&2; exit 1; }}
printf 'size=%s\n' "$(( forja_nuevo{i} / forja_sector ))" | sfdisk --no-reread --no-tell-kernel --wipe never -N "$forja_n{i}" "$forja_d"
partprobe "$forja_d"; udevadm settle
(( $(blockdev --getsize64 {r}) == forja_nuevo{i} )) || {{ echo 'El tamaño de {r} no coincide' >&2; exit 1; }}
forja_verificar {r} "$forja_tipo{i}" || {{ echo 'La verificación de {r} falló tras reducir' >&2; exit 1; }}"#,
            r = o.ruta
        );
    }
    s.push_str(
        r#"if (( ${#forja_tabla[@]} )); then
    sgdisk "${forja_tabla[@]}" "$forja_d"
    partprobe "$forja_d"; udevadm settle
fi
"#,
    );
    for (i, _) in &nuevas {
        let _ = writeln!(s, "[[ -b $forja_p{i} ]] || {{ echo \"Falta $forja_p{i} tras particionar\" >&2; exit 1; }}");
    }
    for (i, o) in ops.iter().enumerate() {
        if !o.formato || matches!(o.montaje.as_str(), "/" | "/boot") {
            continue;
        }
        let dev = if o.existente() {
            o.ruta.clone()
        } else {
            format!("$forja_p{i}")
        };
        let _ = writeln!(s, "{}", mkfs(&o.fs, &dev));
    }
    let _ = write!(s, "forja_boot={boot} forja_raiz={raiz}");
    Ok(Plan {
        ordenes: vec![s],
        boot: "$forja_boot".into(),
        raiz: "$forja_raiz".into(),
        formatear_boot,
    })
}

/// Montajes adicionales tras montar / y /boot, antes de pacstrap.
#[must_use]
pub fn montajes(c: &Config) -> Vec<String> {
    if !activo(c) {
        return Vec::new();
    }
    operaciones(c)
        .iter()
        .enumerate()
        .filter(|(_, o)| !o.quitar && matches!(o.montaje.as_str(), "/home" | "/var" | "/srv"))
        .map(|(i, o)| {
            let dev = if o.existente() {
                o.ruta.clone()
            } else {
                format!("$forja_p{i}")
            };
            format!("mount -o nodev --mkdir {dev} /mnt{}", o.montaje)
        })
        .collect()
}

/// Resumen legible para la confirmación.
#[must_use]
pub fn resumen(c: &Config) -> String {
    let mut s = String::new();
    for o in operaciones(c) {
        let nombre = if o.existente() {
            o.ruta.as_str()
        } else {
            "nueva"
        };
        let tam = match o.tam {
            Tam::Mantener => String::new(),
            Tam::Fijo(g) => format!(" {g} GiB"),
            Tam::Liberar(g) => format!(" liberar {g} GiB"),
            Tam::Resto => " resto".into(),
        };
        let accion = if o.quitar {
            "eliminar".to_owned()
        } else if o.reduce() {
            format!("reducir{tam} (primero el sistema de archivos)")
        } else if o.formato {
            format!("formatear {}{tam}", o.fs)
        } else {
            "conservar".into()
        };
        let _ = writeln!(s, "{nombre}: {accion} {}", o.montaje);
    }
    s
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn base() -> Config {
        let mut c: Config = toml::from_str(include_str!("../forja.ejemplo.toml")).unwrap();
        c.perfiles.clear();
        c.firmware = "uefi".into();
        c.bootloader = "systemd-boot".into();
        c.disco = "/dev/vdb".into();
        c
    }

    #[test]
    fn reducir_exige_rescate_y_reduce_antes_que_la_tabla() {
        let mut c = base();
        c.estrategia = "al_lado".into();
        c.sistema_previo = "/dev/vdb2".into();
        c.sistema_uuid = "AB12".into();
        c.encoger = "/dev/vdb2".into();
        c.encoger_gib = 20;
        assert!(c.validar().is_err());
        c.rescatar_origen = "/dev/vdb2".into();
        c.rescatar_destino = "/run/media/usb/r".into();
        c.validar().unwrap();
        let g = plan(&c).unwrap().ordenes.join("\n");
        let escritura = g.find("Modificando el disco").unwrap();
        for lectura in [
            "forja_comprobar /dev/vdb2",
            "sgdisk -P",
            "forja_identidad /dev/vdb2 'AB12'",
        ] {
            assert!(g.find(lectura).unwrap() < escritura, "{lectura}");
        }
        let fs = g.find("forja_reducir /dev/vdb2").unwrap();
        assert!(escritura < fs && fs < g.find("sfdisk --no-reread").unwrap());
        assert!(g.find("sfdisk --no-reread").unwrap() < g.find("sgdisk \"${forja_tabla").unwrap());
    }

    #[test]
    fn la_tabla_manual_rechaza_combinaciones_peligrosas() {
        let mut c = base();
        c.estrategia = "manual".into();
        let raiz = Parte {
            gib: 0,
            montaje: "/".into(),
            formato: true,
            fs: c.esquema.clone(),
            ..Parte::default()
        };
        let boot = Parte {
            ruta: "/dev/vdb1".into(),
            uuid: "AAAA-BBBB".into(),
            montaje: "/boot".into(),
            fs: "vfat".into(),
            ..Parte::default()
        };
        c.manual = vec![boot.clone(), raiz.clone()];
        c.validar().unwrap();
        let p = plan(&c).unwrap();
        assert!(!p.formatear_boot);
        c.manual.push(Parte {
            ruta: "/dev/vda3".into(),
            quitar: true,
            ..Parte::default()
        });
        assert!(c.validar().is_err(), "partición de otro disco");
        c.manual.pop();
        c.manual.push(Parte {
            ruta: "/dev/vdb3".into(),
            uuid: "1234".into(),
            quitar: true,
            ..Parte::default()
        });
        assert!(c.validar().is_err(), "datos sin rescate");
        c.rescatar_origen = "/dev/vdb3".into();
        c.rescatar_destino = "/r".into();
        c.validar().unwrap();
        c.manual[1].fs = "vfat".into();
        assert!(c.validar().is_err());
        c.manual[1].fs = c.esquema.clone();
        c.manual.push(raiz);
        assert!(c.validar().is_err(), "dos raíces");
    }

    #[test]
    fn un_fallo_de_comprobacion_no_escribe() {
        let mut c = base();
        c.estrategia = "reemplazar".into();
        c.sistema_previo = "/dev/vdb2".into();
        c.validar().unwrap();
        let g = plan(&c).unwrap().ordenes.join("\n");
        let guion = format!(
            "lsblk() {{ echo gpt; }}\nblockdev() {{ echo 512; }}\nsgdisk() {{ echo ESCRITO; }}\nsfdisk() {{ echo ESCRITO; }}\n{g}"
        );
        let r = std::process::Command::new("/usr/bin/bash")
            .env_clear()
            .env("PATH", "/usr/bin:/usr/sbin")
            .args(["-euo", "pipefail", "-c", &guion])
            .output()
            .unwrap();
        assert!(!r.status.success());
        assert!(!String::from_utf8_lossy(&r.stdout).contains("ESCRITO"));
    }
}
