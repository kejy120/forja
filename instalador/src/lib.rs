use serde::{Deserialize, Serialize};

pub mod aplicaciones;
pub mod ejecucion;
pub mod mismo_pc;
pub mod motores;
pub mod particiones;
pub mod perfiles;

fn verdadero() -> bool {
    true
}
fn estrategia_borrar() -> String {
    "borrar".into()
}
fn perfiles_recomendados() -> Vec<String> {
    vec![perfiles::RECOMENDADO.into()]
}
/// Respuestas del asistente. Los booleanos son opciones independientes del TOML público.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub disco: String,
    pub firmware: String,
    pub esquema: String,
    pub luks: bool,
    pub kernel: String,
    pub bootloader: String,
    pub locale: String,
    pub zona_horaria: String,
    pub usuario: String,
    pub motor: String,
    #[serde(default)]
    pub motores_extra: Vec<String>,
    pub tema: String,
    pub terminal: String,
    pub shell: String,
    #[serde(default = "perfiles_recomendados")]
    pub perfiles: Vec<String>,
    #[serde(default)]
    pub red_multiple: bool,
    #[serde(default)]
    pub android: bool,
    #[serde(default)]
    pub android_google_play: bool,
    /// Conexión con el teléfono (Android e iOS): `KDE Connect`, `GSConnect` y `LocalSend`.
    #[serde(default)]
    pub telefono: bool,
    #[serde(default)]
    pub apps_extra: Vec<String>,
    #[serde(default)]
    pub apps_libres: Vec<String>,
    #[serde(default)]
    pub gestos: bool,
    #[serde(default)]
    pub paquetes_extra: Vec<String>,
    #[serde(default)]
    pub paquetes_excluir: Vec<String>,
    #[serde(default)]
    pub compilar: Vec<String>,
    #[serde(default)]
    pub migrar_desde: String,
    #[serde(default)]
    pub rescatar_origen: String,
    #[serde(default)]
    pub rescatar_destino: String,
    #[serde(default)]
    pub tweaks: Vec<String>,
    /// Detecta GPU y CPU e instala los controladores óptimos con forja-drivers.
    #[serde(default)]
    pub drivers: bool,
    /// Servicios del ecosistema forja-enlace: archivos, continuidad, envio, red, control, pantalla.
    #[serde(default)]
    pub enlace: Vec<String>,
    /// Widgets iniciales de forja-widgets para el usuario.
    #[serde(default)]
    pub widgets: Vec<String>,
    /// Activa binfmt para binarios de otras arquitecturas (forja-compat).
    #[serde(default)]
    pub compat_arquitecturas: bool,
    /// Comprueba a diario si hay actualizaciones firmadas y avisa en el escritorio.
    #[serde(default = "verdadero")]
    pub avisos_actualizaciones: bool,
    #[serde(default = "estrategia_borrar")]
    pub estrategia: String,
    #[serde(default)]
    pub sistema_previo: String,
    #[serde(default)]
    pub sistema_uuid: String,
    #[serde(default)]
    pub home_existente: String,
    #[serde(default)]
    pub encoger: String,
    #[serde(default)]
    pub encoger_gib: u32,
    /// Tabla para estrategia = "manual".
    #[serde(default)]
    pub manual: Vec<particiones::Parte>,
    pub cflags: String,
}

/// Piezas de forja-enlace: (id, paquete, servicio de sistema, servicio de usuario).
pub const ENLACE: [(&str, &str, &str, &str); 6] = [
    ("archivos", "syncthing", "", "syncthing.service"),
    ("continuidad", "kdeconnect", "", ""),
    ("envio", "localsend", "", ""),
    ("red", "tailscale", "tailscaled.service", ""),
    ("control", "deskflow", "", ""),
    ("pantalla", "sunshine", "", "sunshine.service"),
];

fn cita_shell(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn paquete(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.+".contains(&b))
}
fn disco(s: &str) -> bool {
    let Some(n) = s.strip_prefix("/dev/") else {
        return false;
    };
    let numero = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
    ["sd", "vd", "xvd"].iter().any(|p| {
        n.strip_prefix(p)
            .is_some_and(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_lowercase()))
    }) || n.strip_prefix("mmcblk").is_some_and(numero)
        || n.strip_prefix("nvme")
            .and_then(|x| x.split_once('n'))
            .is_some_and(|(a, b)| numero(a) && numero(b))
}
impl Config {
    fn herramientas_opcionales(&self) -> impl Iterator<Item = &'static str> {
        self.red_multiple
            .then_some("forja-red")
            .into_iter()
            .chain((self.necesita_apps() || !self.apps_libres.is_empty()).then_some("forja-app"))
            .chain(
                (!self.migrar_desde.is_empty() || self.rescata() || self.estrategia == "al_lado")
                    .then_some("forja-migrar"),
            )
            .chain((!self.tweaks.is_empty()).then_some("forja-tweaks"))
            .chain(self.drivers.then_some("forja-drivers"))
            .chain((!self.enlace.is_empty()).then_some("forja-enlace"))
            .chain((!self.widgets.is_empty()).then_some("forja-widgets"))
            .chain(self.compat_arquitecturas.then_some("forja-compat"))
            .chain(self.prepara_android().then_some("forja-android"))
    }

    /// El perfil movil-android incluye la preparación de apps Android.
    #[must_use]
    pub fn prepara_android(&self) -> bool {
        self.android || self.perfiles.iter().any(|p| p == "movil-android")
    }

    fn necesita_apps(&self) -> bool {
        !self.apps_extra.is_empty()
            || !self.migrar_desde.is_empty()
            || self.rescata()
            || self.estrategia == "al_lado"
    }

    /// Rescate del sistema previo a un medio externo antes de borrar el disco.
    #[must_use]
    pub fn rescata(&self) -> bool {
        !self.rescatar_origen.is_empty()
    }

    /// Comprueba la configuración. Los valores interpolados deben pertenecer a una
    /// gramática cerrada o pasar por `cita_shell`.
    ///
    /// # Errors
    ///
    /// Devuelve el primer campo inválido con un mensaje legible.
    pub fn validar(&self) -> Result<(), &'static str> {
        if !disco(&self.disco) {
            return Err("disco: indica un disco completo como /dev/vda o /dev/nvme0n1");
        }
        let u = &self.usuario;
        if u == "root"
            || u.len() > 32
            || !u.starts_with(|c: char| c.is_ascii_lowercase())
            || !u
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
        {
            return Err("usuario inválido");
        }
        if !matches!(self.firmware.as_str(), "bios" | "uefi") {
            return Err("firmware: bios o uefi");
        }
        if !matches!(self.esquema.as_str(), "ext4" | "btrfs" | "xfs") {
            return Err("esquema: ext4, btrfs o xfs");
        }
        if !matches!(
            self.kernel.as_str(),
            "linux" | "lts" | "zen" | "linux-lts" | "linux-zen"
        ) {
            return Err("kernel: linux, lts o zen");
        }
        if !matches!(self.bootloader.as_str(), "systemd-boot" | "grub" | "limine")
            || self.firmware == "bios" && self.bootloader == "systemd-boot"
        {
            return Err("bootloader: grub, limine o systemd-boot (solo UEFI)");
        }
        if !matches!(self.shell.as_str(), "bash" | "zsh" | "fish") {
            return Err("shell: bash, zsh o fish");
        }
        if !self.zona_horaria.split('/').all(paquete) {
            return Err("zona_horaria inválida");
        }
        if !self.locale.ends_with(".UTF-8") || !paquete(&self.locale) {
            return Err("locale inválido");
        }
        motores::validar(&self.motor, &self.motores_extra)?;
        if ![&self.motor, &self.tema, &self.terminal]
            .into_iter()
            .chain(&self.paquetes_extra)
            .chain(&self.paquetes_excluir)
            .chain(&self.perfiles)
            .chain(&self.compilar)
            .all(|s| paquete(s))
        {
            return Err("nombre de paquete, perfil o tema inválido");
        }
        if !self
            .apps_extra
            .iter()
            .chain(&self.apps_libres)
            .all(|s| paquete(s) && s.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric))
        {
            return Err("nombre de aplicación extra inválido");
        }
        if self.migrar_desde.chars().any(char::is_control) {
            return Err("ruta de migración inválida");
        }
        if self.rescatar_origen.is_empty() != self.rescatar_destino.is_empty() {
            return Err("el rescate necesita origen y destino");
        }
        if self.rescata()
            && (!self.rescatar_origen.strip_prefix("/dev/").is_some_and(|x| {
                !x.is_empty()
                    && !x.contains("..")
                    && x.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b))
            }) || !self.rescatar_destino.starts_with('/')
                || self.rescatar_destino.chars().any(char::is_control))
        {
            return Err("origen o destino de rescate inválido");
        }
        mismo_pc::validar(self)?;
        self.validar_opciones()
    }

    fn validar_opciones(&self) -> Result<(), &'static str> {
        if !self
            .enlace
            .iter()
            .all(|id| ENLACE.iter().any(|(e, ..)| e == id))
        {
            return Err("servicio de forja-enlace desconocido");
        }
        if !self.widgets.iter().all(|id| paquete(id)) {
            return Err("identificador de widget inválido");
        }
        if !self.tweaks.iter().all(|id| paquete(id)) {
            return Err("identificador de ajuste inválido");
        }
        if !self.cflags.split(' ').all(|f| {
            matches!(
                f,
                "-O0"
                    | "-O1"
                    | "-O2"
                    | "-O3"
                    | "-Os"
                    | "-pipe"
                    | "-march=native"
                    | "-mtune=native"
                    | "-flto"
                    | "-fno-omit-frame-pointer"
            )
        }) {
            return Err("cflags no admitidos");
        }
        Ok(())
    }
}

/// Impresoras y escáneres modernos: IPP Everywhere, `AirPrint`, `IPP-USB` y `eSCL`.
pub const IMPRESION: [&str; 10] = [
    "cups",
    "cups-browsed",
    "avahi",
    "nss-mdns",
    "ipp-usb",
    "sane-airscan",
    "gutenprint",
    "foomatic-db",
    "hplip",
    "system-config-printer",
];

/// Paquetes del teléfono según el motor: `GSConnect` en GNOME, `KDE Connect` en el resto.
#[must_use]
pub fn paquetes_telefono(motor: &str) -> [&'static str; 2] {
    let puente = if motor == "gnome" {
        "gnome-shell-extension-gsconnect"
    } else {
        "kdeconnect"
    };
    [puente, "flatpak"]
}

/// Puertos 1714-1764 (`KDE Connect`) y 53317 (`LocalSend`) y `LocalSend` desde Flathub
/// al primer arranque, cuando ya hay red.
fn ordenes_telefono() -> Vec<String> {
    vec![
        concat!(
            "cat > /mnt/etc/systemd/system/forja-telefono-inicial.service <<'FORJA_TELEFONO'\n",
            "[Unit]\nDescription=Preparar la conexión con el teléfono\n",
            "Wants=network-online.target\nAfter=network-online.target firewalld.service ufw.service\n",
            "ConditionPathExists=!/var/lib/forja-telefono-inicial/listo\n",
            "[Service]\nType=oneshot\nStateDirectory=forja-telefono-inicial\n",
            "ExecStart=/bin/sh -c 'if command -v firewall-cmd >/dev/null; then firewall-cmd --permanent --add-port=1714-1764/tcp --add-port=1714-1764/udp --add-port=53317/tcp --add-port=53317/udp && firewall-cmd --reload; elif command -v ufw >/dev/null; then ufw allow 1714:1764/tcp && ufw allow 1714:1764/udp && ufw allow 53317; fi'\n",
            "ExecStart=/usr/bin/flatpak install --system --noninteractive flathub org.localsend.localsend_app\n",
            "ExecStartPost=/usr/bin/touch /var/lib/forja-telefono-inicial/listo\n",
            "[Install]\nWantedBy=multi-user.target\nFORJA_TELEFONO",
        )
        .into(),
        "arch-chroot /mnt flatpak remote-add --system --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo".into(),
        "arch-chroot /mnt systemctl enable forja-telefono-inicial.service".into(),
    ]
}

/// Genera el plan de órdenes shell de la instalación.
///
/// # Errors
///
/// Falla si la configuración no supera [`Config::validar`] o la estrategia no es aplicable.
#[allow(clippy::too_many_lines, clippy::many_single_char_names)] // Plan lineal: dividirlo ocultaría el orden de las órdenes.
pub fn plan(c: &Config) -> Result<Vec<String>, &'static str> {
    c.validar()?;
    let catalogo = if c.perfiles.is_empty() {
        perfiles::Perfiles::new()
    } else {
        perfiles::leer(&perfiles::raiz()).map_err(|_| "No se pudo leer el catálogo de perfiles")?
    };
    let d = &c.disco;
    let pref = if d.ends_with(|x: char| x.is_ascii_digit()) {
        format!("{d}p")
    } else {
        d.clone()
    };
    let efi = c.firmware == "uefi";
    let (layout, boot, part) = if efi {
        (
            "-n1:0:+1G -t1:ef00 -n2:0:0 -t2:8300",
            format!("{pref}1"),
            format!("{pref}2"),
        )
    } else {
        (
            "-n1:0:+2M -t1:ef02 -n2:0:+1G -t2:8300 -n3:0:0 -t3:8300",
            format!("{pref}2"),
            format!("{pref}3"),
        )
    };
    let mut p = Vec::new();
    for herramienta in c.herramientas_opcionales() {
        p.push(format!("command -v {herramienta} >/dev/null || {{ echo 'Falta {herramienta} en el medio live' >&2; exit 1; }}"));
    }
    if !c.apps_libres.is_empty() {
        p.push(format!(
            "forja-app comprobar --sincronizar -- {}",
            c.apps_libres.join(" ")
        ));
    }
    if !c.migrar_desde.is_empty() {
        p.push(format!("forja_origen=$(realpath -e -- {})\n[[ -f $forja_origen && -r $forja_origen ]] || {{ echo 'No se puede leer el archivo de migración' >&2; exit 1; }}", cita_shell(&c.migrar_desde)));
    }
    if c.rescata() {
        p.push(format!("# forja-install rescata {} y autoriza el formateo antes de ejecutar el plan.\nforja_rescate=${{1:?Falta el rescate autorizado por forja-install}}\nforja-migrar verificar \"$forja_rescate\"", c.rescatar_origen));
    }
    if c.estrategia == "al_lado" {
        p.push(format!("forja_uuid=$(blkid -s UUID -o value {})\n[[ $forja_uuid =~ ^[a-fA-F0-9-]+$ ]] || {{ echo 'No se pudo identificar un UUID de origen válido' >&2; exit 1; }}", c.sistema_previo));
    }
    if !c.sistema_previo.is_empty() && !c.sistema_uuid.is_empty() {
        p.push(format!("[[ $(blkid -s UUID -o value {}) == {} ]] || {{ echo 'El UUID del origen cambió. No se modificó el disco.' >&2; exit 1; }}", c.sistema_previo, cita_shell(&c.sistema_uuid)));
    }
    let (ordenes, boot, part, formatear_boot) = if particiones::activo(c) {
        let x = particiones::plan(c)?;
        (x.ordenes, x.boot, x.raiz, x.formatear_boot)
    } else {
        let (o, b, r) = mismo_pc::particionado(c, layout, &boot, &part);
        (o, b, r, true)
    };
    p.extend(ordenes);
    let (root, opts) = if c.luks {
        p.push(format!("cryptsetup luksFormat --type luks2 {part}"));
        p.push(format!("cryptsetup open {part} forja_root"));
        ("/dev/mapper/forja_root".into(),format!("rd.luks.name=$(cryptsetup luksUUID {part})=forja_root root=/dev/mapper/forja_root rw"))
    } else {
        (
            part.clone(),
            format!("root=UUID=$(blkid -s UUID -o value {part}) rw"),
        )
    };
    let (force, utils) = match c.esquema.as_str() {
        "ext4" => ("-F", "e2fsprogs"),
        "xfs" => ("-f", "xfsprogs"),
        _ => ("-f", "btrfs-progs"),
    };
    let arm = cfg!(target_arch = "aarch64");
    if arm && (!efi || c.bootloader != "systemd-boot" || c.kernel != "linux") {
        return Err("ARM genérico requiere UEFI, systemd-boot y kernel linux");
    }
    let k = match c.kernel.as_str() {
        _ if arm => "linux-aarch64",
        "lts" => "linux-lts",
        "zen" => "linux-zen",
        x => x,
    };
    p.push(format!("mkfs.{} {force} {root}", c.esquema));
    if formatear_boot {
        p.push(if efi {
            format!("mkfs.fat -F 32 {boot}")
        } else {
            format!("mkfs.ext4 -F {boot}")
        });
    }
    p.push(format!("mount -t {} {root} /mnt", c.esquema));
    let boot_fs = if efi { "vfat" } else { "ext4" };
    p.push(format!("mount -t {boot_fs} --mkdir {boot} /mnt/boot"));
    p.extend(particiones::montajes(c));
    let mut pkgs = vec![
        "base",
        k,
        "linux-firmware",
        "mkinitcpio",
        "networkmanager",
        utils,
        &c.shell,
    ];
    let principal = motores::CATALOGO.get(&c.motor);
    if let Some(motor) = principal {
        pkgs.extend(["greetd", "greetd-tuigreet"]);
        pkgs.extend(motor.paquetes.iter().map(String::as_str));
        for extra in &c.motores_extra {
            pkgs.extend(motores::CATALOGO[extra].paquetes.iter().map(String::as_str));
        }
    }
    if c.terminal != "ninguno" {
        pkgs.push(&c.terminal);
    }
    if c.luks {
        pkgs.push("cryptsetup");
    }
    if c.bootloader != "systemd-boot" {
        pkgs.push(&c.bootloader);
    }
    if efi {
        pkgs.push("efibootmgr");
    }
    if !c.compilar.is_empty() {
        pkgs.extend(["base-devel", "git"]);
    }
    if c.necesita_apps() {
        pkgs.extend([
            "distrobox",
            "podman",
            "sudo",
            "slirp4netns",
            "fuse-overlayfs",
        ]);
    }
    if !c.migrar_desde.is_empty() {
        pkgs.push("zstd");
    }
    if !c.migrar_desde.is_empty() || c.rescata() || c.estrategia == "al_lado" {
        pkgs.push("flatpak");
    }
    if c.red_multiple {
        pkgs.extend(["iproute2", "iputils"]);
    }
    if c.prepara_android() {
        pkgs.push("waydroid");
    }
    pkgs.extend(IMPRESION);
    if c.telefono {
        pkgs.extend(paquetes_telefono(&c.motor));
    }
    if c.tweaks
        .iter()
        .any(|id| matches!(id.as_str(), "memoria-baja" | "zram"))
    {
        pkgs.push("zram-generator");
    }
    let excluidos: std::collections::HashSet<_> =
        c.paquetes_excluir.iter().map(String::as_str).collect();
    pkgs.extend(
        c.paquetes_extra
            .iter()
            .map(String::as_str)
            .filter(|p| !excluidos.contains(p)),
    );
    pkgs.extend(
        c.apps_libres
            .iter()
            .map(String::as_str)
            .filter(|id| !excluidos.contains(id)),
    );
    for nombre in &c.perfiles {
        let perfil = catalogo.get(nombre).ok_or("Perfil desconocido")?;
        pkgs.extend(
            perfil
                .paquetes
                .iter()
                .filter(|p| p.origen == "repo")
                .map(|p| p.nombre.as_str())
                .filter(|p| !excluidos.contains(p)),
        );
    }
    let mut vistos = std::collections::HashSet::new();
    pkgs.retain(|p| vistos.insert(*p));
    if arm
        && pkgs.iter().any(|p| {
            p.starts_with("lib32-")
                || p.starts_with("nvidia")
                || matches!(*p, "steam" | "intel-ucode" | "amd-ucode")
        })
    {
        return Err("Selección con paquetes exclusivos de x86_64");
    }
    p.push(
        concat!(
            "pacman_config=$(mktemp)\ntrap 'rm -f -- \"$pacman_config\"' EXIT\n",
            "awk '/^\\[/{omitir=($0==\"[forja]\")} !omitir' /etc/pacman.conf > \"$pacman_config\""
        )
        .into(),
    );
    if pkgs.contains(&"steam") {
        p.push("if ! grep -Fxq '[multilib]' \"$pacman_config\"; then printf '\\n[multilib]\\nInclude = /etc/pacman.d/mirrorlist\\n' >> \"$pacman_config\"; fi".into());
    }
    // Tres intentos: la caché del live conserva lo ya descargado entre ellos.
    p.push(concat!(
        "function pacstrap { for intento in 1 2 3; do command pacstrap \"$@\" && return 0; ",
        "echo \"Descarga fallida (intento $intento de 3).\" >&2; sleep $((intento * 5)); done; ",
        "echo 'No se pudieron descargar los paquetes. Revisa la conexión y vuelve a intentarlo.' >&2; return 1; }"
    ).into());
    p.push(format!(
        "pacstrap -C \"$pacman_config\" -K /mnt {}",
        pkgs.join(" ")
    ));
    if pkgs.contains(&"steam") {
        p.push("install -m644 -- \"$pacman_config\" /mnt/etc/pacman.conf".into());
    }
    p.extend(mismo_pc::montajes(c));
    p.push("genfstab -U /mnt > /mnt/etc/fstab".into());
    p.push(concat!(
        "if [ -s /usr/share/forja/pacman.conf ]; then ",
        "install -Dm644 -t /mnt/usr/share/pacman/keyrings /usr/share/pacman/keyrings/forja.gpg /usr/share/pacman/keyrings/forja-trusted /usr/share/pacman/keyrings/forja-revoked",
        " && { grep -Fxq '[forja]' /mnt/etc/pacman.conf || { echo; cat /usr/share/forja/pacman.conf; } >> /mnt/etc/pacman.conf; }",
        " && arch-chroot /mnt pacman-key --populate forja",
        " && arch-chroot /mnt pacman -Sy --needed --noconfirm forja-actualizar",
        " || echo 'No se pudo preparar forja-actualizar. Repite después con: sudo pacman -Sy forja-actualizar' >&2; fi"
    ).into());
    if c.avisos_actualizaciones {
        p.push("if [ -f /mnt/usr/lib/systemd/user/forja-actualizar-comprobar.timer ]; then arch-chroot /mnt systemctl --global enable forja-actualizar-comprobar.timer; fi".into());
    } else {
        p.push(
            "install -Dm644 /dev/stdin /mnt/etc/forja/actualizaciones.conf <<< 'Avisos=no'".into(),
        );
    }
    p.push(format!(
        "arch-chroot /mnt ln -sf /usr/share/zoneinfo/{} /etc/localtime",
        c.zona_horaria
    ));
    p.push(format!("echo '{} UTF-8' > /mnt/etc/locale.gen", c.locale));
    p.push("arch-chroot /mnt locale-gen".into());
    p.push(format!("echo LANG={} > /mnt/etc/locale.conf", c.locale));
    let u = &c.usuario;
    let crear_usuario = format!(
        "arch-chroot /mnt useradd -m -G wheel -s /usr/bin/{} {u}",
        c.shell
    );
    if c.estrategia == "reutilizar_home" {
        p.push(format!(r#"[[ -d /mnt/home/{u} && ! -L /mnt/home/{u} ]] || exit 1
read -r forja_uid forja_gid < <(stat -c '%u %g' /mnt/home/{u})
(( forja_uid >= 1000 && forja_gid >= 1000 )) || {{ echo 'UID o GID de /home no admitido' >&2; exit 1; }}
arch-chroot /mnt groupadd -g "$forja_gid" {u}
arch-chroot /mnt useradd -M -u "$forja_uid" -g {u} -G wheel -s /usr/bin/{shell} {u}"#, shell = c.shell));
    } else {
        p.push(crear_usuario);
    }
    p.push(format!("arch-chroot /mnt passwd {u}"));
    p.push("arch-chroot /mnt passwd root".into());
    p.push("arch-chroot /mnt systemctl enable NetworkManager".into());
    // Arranque rápido: nada espera a la red, timeouts cortos e initramfs zstd.
    p.push("arch-chroot /mnt systemctl disable NetworkManager-wait-online.service".into());
    p.push("mkdir -p /mnt/etc/systemd/system.conf.d /mnt/etc/mkinitcpio.conf.d".into());
    p.push("printf '[Manager]\\nDefaultTimeoutStartSec=10s\\nDefaultTimeoutStopSec=10s\\n' > /mnt/etc/systemd/system.conf.d/forja-arranque.conf".into());
    p.push("printf \"%s\\n\" \"COMPRESSION='zstd'\" \"MODULES_DECOMPRESS='yes'\" > /mnt/etc/mkinitcpio.conf.d/forja-compresion.conf".into());
    // Impresión sin controladores (IPP Everywhere / AirPrint) y descubrimiento mDNS.
    p.push(
        "arch-chroot /mnt systemctl enable cups.socket cups-browsed.service avahi-daemon.service"
            .into(),
    );
    p.push(r"sed -i -E '/^hosts:/{/mdns_minimal/!s/(resolve|dns)/mdns_minimal [NOTFOUND=return] \1/}' /mnt/etc/nsswitch.conf".into());
    if c.telefono {
        p.extend(ordenes_telefono());
    }
    if let Some(motor) = principal {
        let cmd = format!("tuigreet --cmd '{}'", motor.sesion);
        p.push(format!("cat > /mnt/etc/greetd/config.toml <<'FORJA_GREETD'\n[terminal]\nvt = 1\n\n[default_session]\ncommand = {cmd:?}\nuser = \"greeter\"\nFORJA_GREETD"));
        p.push("arch-chroot /mnt systemctl enable greetd.service".into());
    }
    p.push("mkdir -p /mnt/etc/forja".into());
    p.push(format!(
        "cat > /mnt/etc/forja/forja.toml <<'FORJA'\n{}FORJA",
        toml::to_string(c).map_err(|_| "TOML inválido")?
    ));
    if c.luks {
        p.push("echo 'HOOKS=(base systemd autodetect modconf keyboard sd-vconsole block sd-encrypt filesystems fsck)' > /mnt/etc/mkinitcpio.conf.d/forja.conf".into());
    }
    p.push("arch-chroot /mnt mkinitcpio -P".into());
    p.push(format!("opts=\"{opts}\""));
    match c.bootloader.as_str() {
        "systemd-boot" => {
            p.push("arch-chroot /mnt bootctl --esp-path=/boot --no-variables install".into());
            let kernel = if arm {
                "Image".to_owned()
            } else {
                format!("vmlinuz-{k}")
            };
            let initrd = if arm { "linux" } else { k };
            p.push(format!("cat > /mnt/boot/loader/entries/forja.conf <<EOF\ntitle Forja\nlinux /{kernel}\ninitrd /initramfs-{initrd}.img\noptions $opts\nEOF"));
        }
        "grub" => {
            p.push(if efi{"arch-chroot /mnt grub-install --target=x86_64-efi --efi-directory=/boot --removable".into()}else{format!("arch-chroot /mnt grub-install --target=i386-pc {d}")});
            p.push("echo 'GRUB_TIMEOUT=1' >> /mnt/etc/default/grub".into());
            p.push("echo \"GRUB_CMDLINE_LINUX=\\\"$opts\\\"\" >> /mnt/etc/default/grub".into());
            p.push("arch-chroot /mnt grub-mkconfig -o /boot/grub/grub.cfg".into());
        }
        _ => {
            if efi {
                p.push("install -Dm644 /mnt/usr/share/limine/BOOTX64.EFI /mnt/boot/EFI/BOOT/BOOTX64.EFI".into());
            } else {
                p.push("cp /mnt/usr/share/limine/limine-bios.sys /mnt/boot/".into());
                p.push(format!("arch-chroot /mnt limine bios-install {d}"));
            }
            p.push(format!("cat > /mnt/boot/limine.conf <<EOF\n/Forja\n    protocol: linux\n    path: boot():/vmlinuz-{k}\n    module_path: boot():/initramfs-{k}.img\n    cmdline: $opts\nEOF"));
        }
    }
    if c.estrategia != "borrar" {
        p.push(format!(r#"arch-chroot /mnt efibootmgr --create --disk {d} --part "$a" --label Forja --loader '\EFI\BOOT\BOOTX64.EFI'"#));
    }
    for pkg in &c.compilar {
        p.push(format!("arch-chroot /mnt runuser -u {u} -- git clone https://gitlab.archlinux.org/archlinux/packaging/packages/{pkg}.git /home/{u}/{pkg}"));
        p.push(format!("arch-chroot /mnt runuser -u {u} -- bash -ec 'cd /home/{u}/{pkg}; mkdir -p ~/.config/pacman; echo CFLAGS=\\\"{}\\\" > ~/.config/pacman/makepkg.conf; makepkg --clean'",c.cflags));
        p.push(format!(
            "arch-chroot /mnt bash -ec 'pacman -U /home/{u}/{pkg}/*.pkg.tar.zst'"
        ));
    }
    p.push(r#"if command -v forja-motor >/dev/null; then install -Dm755 -- "$(command -v forja-motor)" /mnt/usr/local/bin/forja-motor; fi"#.into());
    p.push(r#"if command -v forja-pantalla >/dev/null; then install -Dm755 -- "$(command -v forja-pantalla)" /mnt/usr/local/bin/forja-pantalla; fi"#.into());
    for herramienta in c.herramientas_opcionales() {
        p.push(format!(
            r#"install -Dm755 -- "$(command -v {herramienta})" /mnt/usr/local/bin/{herramienta}"#
        ));
    }
    if c.red_multiple {
        p.push(
            concat!(
                "cat > /mnt/etc/systemd/system/forja-red-inicial.service <<'FORJA_RED'\n",
                "[Unit]\nDescription=Activar conexiones múltiples de Forja\n",
                "Wants=network-online.target\nAfter=network-online.target\n",
                "ConditionPathExists=!/var/lib/forja-red-inicial/listo\n",
                "[Service]\nType=oneshot\nStateDirectory=forja-red-inicial\n",
                "ExecStart=/usr/bin/env forja-red configurar --todas\n",
                "ExecStartPost=/usr/bin/touch /var/lib/forja-red-inicial/listo\n",
                "[Install]\nWantedBy=multi-user.target\nFORJA_RED",
            )
            .into(),
        );
        p.push("arch-chroot /mnt systemctl enable forja-red-inicial.service".into());
    }
    if c.prepara_android() {
        // Waydroid necesita el kernel del sistema instalado y red, así que se prepara al primer arranque.
        let play = if c.android_google_play {
            " --google-play"
        } else {
            ""
        };
        p.push(format!(
            concat!(
                "cat > /mnt/etc/systemd/system/forja-android-inicial.service <<'FORJA_ANDROID'\n",
                "[Unit]\nDescription=Preparar apps Android de Forja\n",
                "Wants=network-online.target\nAfter=network-online.target\n",
                "ConditionPathExists=!/var/lib/forja-android-inicial/listo\n",
                "[Service]\nType=oneshot\nStateDirectory=forja-android-inicial\n",
                "ExecStart=/usr/bin/env forja-android preparar{}\n",
                "ExecStartPost=/usr/bin/touch /var/lib/forja-android-inicial/listo\n",
                "[Install]\nWantedBy=multi-user.target\nFORJA_ANDROID",
            ),
            play
        ));
        p.push("arch-chroot /mnt systemctl enable forja-android-inicial.service".into());
    }
    p.extend(mismo_pc::primer_arranque(c));
    if c.necesita_apps() {
        p.push("install -d -m755 /mnt/etc/sudoers.d".into());
        p.push("install -m440 /dev/null /mnt/etc/sudoers.d/10-forja-wheel".into());
        p.push("echo '%wheel ALL=(ALL:ALL) ALL' > /mnt/etc/sudoers.d/10-forja-wheel".into());
        let mut instaladas = std::collections::HashSet::new();
        for app in c.apps_extra.iter().filter(|app| instaladas.insert(*app)) {
            p.push(format!("arch-chroot /mnt runuser -u {u} -- env HOME=/home/{u} PATH=/usr/local/bin:/usr/bin:/usr/sbin forja-app instalar {app}"));
        }
    }
    if !c.migrar_desde.is_empty() {
        p.push("install -m600 -- \"$forja_origen\" /mnt/var/tmp/forja-importar.tar.zst".into());
        p.push(format!(
            "arch-chroot /mnt chown {u} /var/tmp/forja-importar.tar.zst"
        ));
        p.push(format!("if ! arch-chroot /mnt runuser -u {u} -- env HOME=/home/{u} PATH=/usr/local/bin:/usr/bin:/usr/sbin forja-migrar importar /var/tmp/forja-importar.tar.zst; then echo 'La migración quedó incompleta. Conserva el archivo original y revisa los errores.' >&2; fi"));
        p.push("rm -f -- /mnt/var/tmp/forja-importar.tar.zst".into());
    }
    if c.rescata() {
        p.push("cp -a -- \"$forja_rescate\" /mnt/var/tmp/forja-rescate".into());
        p.push(format!(
            "arch-chroot /mnt chown -R {u} /var/tmp/forja-rescate"
        ));
        p.push(format!("if ! arch-chroot /mnt runuser -u {u} -- env HOME=/home/{u} PATH=/usr/local/bin:/usr/bin:/usr/sbin forja-migrar importar /var/tmp/forja-rescate; then echo 'La importación del rescate quedó incompleta. La copia original sigue en el medio externo.' >&2; fi"));
        p.push("rm -rf -- /mnt/var/tmp/forja-rescate".into());
    }
    if c.drivers {
        p.push("if ! forja-drivers aplicar --raiz /mnt; then echo 'No se pudieron instalar los controladores. Repite después con: sudo forja-drivers aplicar' >&2; fi".into());
    }
    for (id, pkg, sistema, usuario) in ENLACE.iter().filter(|e| c.enlace.iter().any(|x| x == e.0)) {
        use std::fmt::Write as _;
        let mut o = format!("arch-chroot /mnt pacman -S --needed --noconfirm {pkg}");
        if !sistema.is_empty() {
            let _ = write!(o, " && arch-chroot /mnt systemctl enable {sistema}");
        }
        if !usuario.is_empty() {
            let _ = write!(
                o,
                " && arch-chroot /mnt systemctl --global enable {usuario}"
            );
        }
        p.push(format!("if ! {{ {o}; }}; then echo 'No se pudo preparar {id}. Repite después con: forja-enlace activar {id}' >&2; fi"));
    }
    if c.gestos {
        p.push(r#"if command -v forja-gestos >/dev/null; then install -Dm755 -- "$(command -v forja-gestos)" /mnt/usr/local/bin/forja-gestos; fi"#.into());
        p.push(format!("if [ -x /mnt/usr/local/bin/forja-gestos ]; then arch-chroot /mnt runuser -u {u} -- env HOME=/home/{u} PATH=/usr/local/bin:/usr/bin:/usr/sbin forja-gestos activar || echo 'Reintenta forja-gestos activar al iniciar sesión' >&2; fi"));
    }
    if !c.widgets.is_empty() {
        let ids = c.widgets.join(" ");
        p.push(format!("if ! arch-chroot /mnt runuser -u {u} -- env HOME=/home/{u} PATH=/usr/local/bin:/usr/bin:/usr/sbin forja-widgets instalar {ids}; then echo 'Algún widget no se instaló. Repite después con: forja-widgets instalar {ids}' >&2; fi"));
    }
    if c.compat_arquitecturas {
        p.push("if ! arch-chroot /mnt pacman -S --needed --noconfirm qemu-user-static qemu-user-static-binfmt; then echo 'No se preparó binfmt. Repite después con: forja-compat preparar-arquitecturas' >&2; fi".into());
    }
    if !c.tweaks.is_empty() {
        p.push(format!(
            "forja-tweaks aplicar {} --raiz /mnt",
            c.tweaks.join(",")
        ));
    }
    p.push("umount -R /mnt".into());
    if c.luks {
        p.push("cryptsetup close forja_root".into());
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn planifica_controladores_solo_si_se_piden() {
        let mut c = ejemplo();
        assert!(!plan(&c).unwrap().join("\n").contains("forja-drivers"));
        c.drivers = true;
        let p = plan(&c).unwrap().join("\n");
        assert!(p.contains("command -v forja-drivers"));
        assert!(p.contains("forja-drivers aplicar --raiz /mnt"));
        assert!(p.find("forja-drivers aplicar").unwrap() < p.find("umount -R /mnt").unwrap());
    }

    #[test]
    fn apps_libres_se_comprueban_antes_de_particionar() {
        let mut c = ejemplo();
        let base = plan(&c).unwrap().join("\n");
        assert!(!base.contains("forja-gestos") && !base.contains("forja-app comprobar"));
        c.apps_libres = vec!["krita".into(), "gimp".into()];
        c.gestos = true;
        let p = plan(&c).unwrap().join("\n");
        assert!(
            p.find("forja-app comprobar --sincronizar -- krita gimp")
                .unwrap()
                < p.find("sgdisk").unwrap()
        );
        assert!(p
            .lines()
            .any(|l| l.starts_with("pacstrap ") && l.contains("krita gimp")));
        assert!(
            p.contains("if [ -x /mnt/usr/local/bin/forja-gestos ]")
                && p.contains("forja-gestos activar")
        );
        c.apps_libres.push("krita;id".into());
        assert!(plan(&c).is_err());
    }

    #[test]
    fn plantilla_arranca_rapido() {
        let p = plan(&ejemplo()).unwrap().join("\n");
        assert!(p.contains("systemctl disable NetworkManager-wait-online.service"));
        assert!(p.contains("DefaultTimeoutStartSec=10s"));
        assert!(p.contains("COMPRESSION='zstd'"));
        assert!(p.find("forja-compresion.conf").unwrap() < p.find("mkinitcpio -P").unwrap());
    }

    #[test]
    fn planifica_enlace_widgets_y_compat_solo_si_se_piden() {
        let mut c = ejemplo();
        let base = plan(&c).unwrap().join("\n");
        assert!(
            !base.contains("forja-enlace")
                && !base.contains("forja-widgets")
                && !base.contains("qemu-user-static")
        );
        c.enlace = vec!["red".into(), "archivos".into()];
        c.widgets = vec!["reloj".into()];
        c.compat_arquitecturas = true;
        c.validar().unwrap();
        let p = plan(&c).unwrap().join("\n");
        assert!(
            p.contains("command -v forja-enlace")
                && p.contains("command -v forja-widgets")
                && p.contains("command -v forja-compat")
        );
        assert!(p.contains("pacman -S --needed --noconfirm tailscale && arch-chroot /mnt systemctl enable tailscaled.service"));
        assert!(p.contains("systemctl --global enable syncthing.service"));
        assert!(!p.contains("sunshine"));
        assert!(p.contains("forja-widgets instalar reloj"));
        assert!(p.contains("qemu-user-static-binfmt"));
        assert!(p.find("forja-widgets instalar").unwrap() < p.find("umount -R /mnt").unwrap());
        c.enlace = vec!["x;y".into()];
        assert!(c.validar().is_err());
        c.enlace.clear();
        c.widgets = vec!["--x".into()];
        assert!(c.validar().is_err());
    }

    fn ejemplo() -> Config {
        toml::from_str(include_str!("../forja.ejemplo.toml")).unwrap()
    }
    #[test]
    fn planifica_motores_extra_sin_cambiar_el_principal() {
        let mut c: Config = toml::from_str(include_str!("../forja.ejemplo.toml")).unwrap();
        c.motores_extra = vec!["qtile".into(), "lxqt".into()];
        let plan = super::plan(&c).unwrap().join("\n");
        let pacstrap = plan.lines().find(|l| l.starts_with("pacstrap ")).unwrap();
        for pkg in ["sway", "qtile", "lxqt-session", "greetd"] {
            assert!(pacstrap.split_whitespace().any(|p| p == pkg));
        }
        assert_eq!(
            pacstrap
                .split_whitespace()
                .filter(|p| *p == "xorg-server")
                .count(),
            1
        );
        assert!(plan.contains("tuigreet --cmd 'sway'"));
        assert!(!plan.contains("tuigreet --cmd 'startx"));
        c.motor = "ninguno".into();
        assert!(super::plan(&c).is_err());
        c.motores_extra.clear();
        let consola = super::plan(&c).unwrap().join("\n");
        assert!(!consola.contains("greetd"));
        assert!(!consola.split_whitespace().any(|p| p == "sway"));
    }

    #[test]
    fn perfiles_recomendados_y_seleccion_explicita() {
        let sin_campo =
            include_str!("../forja.ejemplo.toml").replace("perfiles = [\"rust-moderno\"]\n", "");
        let mut c: Config = toml::from_str(&sin_campo).unwrap();
        assert_eq!(c.perfiles, [perfiles::RECOMENDADO]);
        assert!(plan(&c)
            .unwrap()
            .iter()
            .any(|l| l.starts_with("pacstrap") && l.contains("uutils-coreutils")));
        c = toml::from_str(&(sin_campo + "\nperfiles = []\n")).unwrap();
        assert_eq!(c.perfiles, [] as [std::string::String; 0]);
        assert!(!plan(&c).unwrap().join("\n").contains("uutils-coreutils"));
        c.perfiles = vec!["dev".into(), "red-multiple".into(), "rust-moderno".into()];
        let salida = plan(&c).unwrap();
        let paquetes = salida.iter().find(|l| l.starts_with("pacstrap")).unwrap();
        assert!(paquetes.split_whitespace().any(|p| p == "iproute2"));
        assert_eq!(
            paquetes
                .split_whitespace()
                .filter(|p| *p == "ripgrep")
                .count(),
            1
        );
        assert!(!paquetes.contains("mptcpd"));
        assert!(!salida.join("\n").contains("forja-red configurar"));
        c.perfiles.push("inexistente".into());
        assert_eq!(plan(&c).unwrap_err(), "Perfil desconocido");
    }
    #[test]
    fn gaming_configura_multilib_sin_modificar_pacman_del_live() {
        let mut c = ejemplo();
        c.perfiles = vec!["gaming".into()];
        let salida = plan(&c).unwrap();
        assert!(salida
            .iter()
            .any(|l| l.starts_with("pacstrap -C \"$pacman_config\"")
                && l.split_whitespace().any(|p| p == "steam")));
        assert!(salida
            .iter()
            .any(|l| l.starts_with("install -m644") && l.ends_with("/mnt/etc/pacman.conf")));
    }
    #[test]
    fn excluir_paquetes_opcionales_preserva_el_arranque() {
        let mut c = ejemplo();
        c.paquetes_extra = vec!["nano".into(), "wget".into()];
        c.paquetes_excluir = vec!["ripgrep".into(), "nano".into(), "linux".into()];
        let salida = plan(&c).unwrap();
        let paquetes = salida.iter().find(|l| l.starts_with("pacstrap")).unwrap();
        let tiene = |nombre| paquetes.split_whitespace().any(|p| p == nombre);
        assert!(tiene("linux") && tiene("wget") && tiene("fd"));
        assert!(!tiene("ripgrep") && !tiene("nano"));
    }
    #[test]
    fn migracion_y_ajustes_son_optativos_y_se_ejecutan_en_destino() {
        let mut c = ejemplo();
        let inicial = plan(&c).unwrap().join("\n");
        assert!(inicial.contains("forja-tweaks aplicar memoria-baja --raiz /mnt"));
        assert!(inicial.contains("zram-generator"));
        c.tweaks.clear();
        let limpio = plan(&c).unwrap().join("\n");
        assert!(!limpio.contains("zram-generator"));
        assert!(!limpio.contains("forja-migrar") && !limpio.contains("forja-tweaks"));
        c.migrar_desde = "/run/media/copia de O'Neil $(id).tar.zst".into();
        c.tweaks = vec!["fstrim".into(), "journald".into()];
        let script = plan(&c).unwrap().join("\n");
        let mut resto = script.as_str();
        for orden in [
            r"realpath -e -- '/run/media/copia de O'\''Neil $(id).tar.zst'",
            "sgdisk --zap-all",
            "forja-migrar importar /var/tmp/forja-importar.tar.zst",
            "forja-tweaks aplicar fstrim,journald --raiz /mnt",
            "umount -R /mnt",
        ] {
            resto = resto
                .split_once(orden)
                .unwrap_or_else(|| panic!("falta {orden}"))
                .1;
        }
        c.tweaks = vec!["--raiz".into()];
        assert_eq!(plan(&c).unwrap_err(), "identificador de ajuste inválido");
    }
    #[test]
    fn rescate_se_verifica_antes_de_borrar() {
        let mut c = ejemplo();
        c.rescatar_origen = "/dev/sda2".into();
        assert_eq!(
            plan(&c).unwrap_err(),
            "el rescate necesita origen y destino"
        );
        c.rescatar_destino = "/run/media/usb/rescate".into();
        let script = plan(&c).unwrap().join("\n");
        let mut resto = script.as_str();
        for orden in [
            "command -v forja-migrar",
            "rescata /dev/sda2 y autoriza el formateo",
            "Falta el rescate autorizado por forja-install",
            "forja-migrar verificar",
            "sgdisk --zap-all",
            "forja-migrar importar /var/tmp/forja-rescate",
        ] {
            resto = resto
                .split_once(orden)
                .unwrap_or_else(|| panic!("falta {orden}"))
                .1;
        }
        c.rescatar_origen = "/dev/sda2;id".into();
        assert_eq!(
            plan(&c).unwrap_err(),
            "origen o destino de rescate inválido"
        );
    }
    #[test]
    fn android_se_prepara_al_primer_arranque() {
        let mut c = ejemplo();
        assert!(!plan(&c).unwrap().join("\n").contains("forja-android"));
        c.android = true;
        let script = plan(&c).unwrap().join("\n");
        assert!(script.contains("command -v forja-android"));
        assert!(script.contains("ExecStart=/usr/bin/env forja-android preparar\n"));
        assert!(script.contains("waydroid"));
        c.android = false;
        c.android_google_play = true;
        c.perfiles = vec!["movil-android".into()];
        let script = plan(&c).unwrap().join("\n");
        assert!(script.contains("forja-android preparar --google-play\n"));
    }
    #[test]
    fn opciones_inician_red_en_destino_y_pasan_apps_por_separado() {
        let mut c = ejemplo();
        c.red_multiple = true;
        c.apps_extra = vec!["org.gimp.GIMP".into(), "htop".into(), "htop".into()];
        let salida = plan(&c).unwrap();
        assert!(salida[0].starts_with("command -v forja-red"));
        assert!(salida[1].starts_with("command -v forja-app"));
        let script = salida.join("\n");
        assert!(script.contains("After=network-online.target"));
        assert!(script.contains("ExecStart=/usr/bin/env forja-red configurar --todas"));
        for app in ["org.gimp.GIMP", "htop"] {
            assert_eq!(
                script
                    .lines()
                    .filter(|l| l.starts_with("arch-chroot /mnt runuser -u forja --")
                        && l.ends_with(&format!("forja-app instalar {app}")))
                    .count(),
                1
            );
        }
        c.apps_extra = vec!["htop;id".into()];
        assert_eq!(plan(&c).unwrap_err(), "nombre de aplicación extra inválido");
    }
    #[test]
    fn impresion_por_defecto_y_telefono_opcional() {
        let mut c = ejemplo();
        let p = plan(&c).unwrap().join("\n");
        let pacstrap = p.lines().find(|l| l.starts_with("pacstrap ")).unwrap();
        let live = include_str!("../../iso/packages.x86_64");
        assert!(!live
            .lines()
            .chain(pacstrap.split_whitespace())
            .any(|pkg| pkg == "splix"));
        for pkg in IMPRESION {
            assert!(live.lines().any(|x| x == pkg), "falta {pkg} en la ISO");
            assert!(pacstrap.split_whitespace().any(|x| x == pkg), "falta {pkg}");
        }
        assert!(p.contains("enable cups.socket cups-browsed.service avahi-daemon.service"));
        assert!(p.contains("mdns_minimal"));
        assert!(!p.contains("kdeconnect") && !p.contains("forja-telefono"));
        c.telefono = true;
        let p = plan(&c).unwrap().join("\n");
        assert!(p.contains(" kdeconnect") && p.contains("1714-1764/udp"));
        assert!(p.contains("org.localsend.localsend_app"));
        assert!(p.contains("enable forja-telefono-inicial.service"));
        c.motor = "gnome".into();
        let p = plan(&c).unwrap().join("\n");
        assert!(p.contains("gnome-shell-extension-gsconnect") && !p.contains(" kdeconnect"));
    }
    #[test]
    fn luks_btrfs_nvme() {
        let mut c = ejemplo();
        c.luks = true;
        c.esquema = "btrfs".into();
        c.disco = "/dev/nvme0n1".into();
        c.kernel = "lts".into();
        let p = plan(&c).unwrap().join("\n");
        let mut resto = p.as_str();
        for texto in [
            "sgdisk",
            "cryptsetup luksFormat --type luks2 /dev/nvme0n1p2",
            "cryptsetup open",
            "mkfs.btrfs -f /dev/mapper/forja_root",
            "mount -t btrfs /dev/mapper/forja_root /mnt",
            "pacstrap -C \"$pacman_config\" -K /mnt base linux-lts",
            "genfstab",
            "sd-encrypt",
            "mkinitcpio -P",
            "rd.luks.name=",
            "bootctl",
            "initramfs-linux-lts.img",
            "umount",
            "cryptsetup close",
        ] {
            resto = resto
                .split_once(texto)
                .unwrap_or_else(|| panic!("falta {texto}"))
                .1;
        }
    }
    #[test]
    fn grub_usa_efi_en_uefi_y_bios_sin_esp_en_bios() {
        let mut c = ejemplo();
        c.bootloader = "grub".into();
        let e = plan(&c).unwrap().join("\n");
        assert!(
            e.contains("x86_64-efi")
                && e.contains("mkfs.fat -F 32 /dev/vda1")
                && e.contains("mount -t vfat --mkdir /dev/vda1 /mnt/boot")
                && !e.contains("cryptsetup open")
        );
        c.firmware = "bios".into();
        c.esquema = "xfs".into();
        let b = plan(&c).unwrap().join("\n");
        assert!(
            b.contains("i386-pc /dev/vda")
                && b.contains("ef02")
                && b.contains("mkfs.xfs -f /dev/vda3")
                && b.contains("mount -t xfs /dev/vda3 /mnt")
                && b.contains("mount -t ext4 --mkdir /dev/vda2 /mnt/boot")
                && !b.contains("mkfs.fat")
        );
        c.bootloader = "systemd-boot".into();
        assert!(plan(&c).is_err());
    }
    #[test]
    fn limine_y_compilacion() {
        let mut c = ejemplo();
        c.bootloader = "limine".into();
        c.compilar.push("nano".into());
        c.kernel = "zen".into();
        let p = plan(&c).unwrap().join("\n");
        assert!(
            p.contains("BOOTX64.EFI")
                && p.contains("vmlinuz-linux-zen")
                && p.contains("makepkg --clean")
                && p.contains("-O2 -pipe")
        );
        c.firmware = "bios".into();
        assert!(plan(&c)
            .unwrap()
            .join("\n")
            .contains("limine bios-install /dev/vda"));
    }
    #[test]
    fn disco_vacio_o_particion() {
        let mut c = ejemplo();
        for d in [
            "",
            "/dev/sda1",
            "/dev/nvme0n1p2",
            "/dev/sda;id",
            "/dev/loop0",
        ] {
            c.disco = d.into();
            assert!(plan(&c).is_err());
        }
    }
    #[test]
    fn usuario_invalido() {
        let mut c = ejemplo();
        for u in ["", "root", "-abc", "a b", "x;id", "a\nfoo"] {
            c.usuario = u.into();
            assert!(plan(&c).is_err());
        }
    }
    #[test]
    fn rechaza_inyeccion() {
        let mut c = ejemplo();
        c.paquetes_extra.push("$(id)".into());
        assert!(plan(&c).is_err());
        c.paquetes_extra.clear();
        c.cflags = "-O2;id".into();
        assert!(plan(&c).is_err());
    }
}
