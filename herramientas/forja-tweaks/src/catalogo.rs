#[derive(Clone, Copy)]
pub enum Edicion {
    Texto(&'static str),
    Enlace(&'static str),
    Pacman,
    Ufw,
    UfwPolitica,
    Nft,
    Cmdline,
    SystemdBoot,
    Grub,
    Limine,
}

impl Edicion {
    pub fn arranque(self) -> bool {
        matches!(
            self,
            Self::Cmdline | Self::SystemdBoot | Self::Grub | Self::Limine
        )
    }
}

pub struct Ajuste {
    pub id: &'static str,
    pub descripcion: &'static str,
    pub conflicto: Option<&'static str>,
    pub cambios: &'static [(&'static str, Edicion)],
}

use Edicion::{Cmdline, Enlace, Grub, Limine, Nft, Pacman, SystemdBoot, Texto, Ufw, UfwPolitica};

macro_rules! unidad {
    ($objetivo:literal, $nombre:literal) => {
        (
            concat!("etc/systemd/system/", $objetivo, ".wants/", $nombre),
            Enlace(concat!("/usr/lib/systemd/system/", $nombre)),
        )
    };
}

macro_rules! ajuste {
    ($id:literal, $descripcion:literal, [$($cambio:expr),+ $(,)?]) => {
        Ajuste { id: $id, descripcion: $descripcion, conflicto: None, cambios: &[$($cambio),+] }
    };
    ($id:literal, $descripcion:literal, $conflicto:literal, [$($cambio:expr),+ $(,)?]) => {
        Ajuste { id: $id, descripcion: $descripcion, conflicto: Some($conflicto), cambios: &[$($cambio),+] }
    };
}

pub const LOGICA_IO: &str = r#"ACTION!="add|change", GOTO="forja_scheduler_end"
SUBSYSTEM!="block", GOTO="forja_scheduler_end"
ENV{DEVTYPE}!="disk", GOTO="forja_scheduler_end"
KERNEL=="nvme*n*", ATTR{queue/scheduler}=="*none*", ATTR{queue/scheduler}="none", GOTO="forja_scheduler_end"
KERNEL=="sd*|vd*|xvd*|mmcblk*", ATTR{queue/rotational}=="1", ATTR{queue/scheduler}=="*bfq*", ATTR{queue/scheduler}="bfq", GOTO="forja_scheduler_end"
KERNEL=="sd*|vd*|xvd*|mmcblk*", ATTR{queue/scheduler}=="*mq-deadline*", ATTR{queue/scheduler}="mq-deadline"
LABEL="forja_scheduler_end"
"#;

pub const REGLAS_NFT: &str = r#"table inet forja_tweaks {
    chain entrada {
        type filter hook input priority filter; policy drop;
        iifname "lo" accept
        ct state invalid drop
        ct state { established, related } accept
        ip protocol icmp accept
        meta l4proto ipv6-icmp accept
        udp sport 67 udp dport 68 accept
        udp sport 547 udp dport 546 accept
    }
}
"#;

pub const CATALOGO: &[Ajuste] = &[
    ajuste!("memoria-baja", "Zram zstd, journal volátil y protección de sesiones ante presión de memoria", [
        ("etc/systemd/zram-generator.conf.d/80-forja-memoria-baja.conf", Texto("[zram0]\nzram-size = min(ram / 2, 4096)\ncompression-algorithm = zstd\nswap-priority = 100\n")),
        ("etc/sysctl.d/80-forja-memoria-baja.conf", Texto("vm.swappiness = 100\nvm.vfs_cache_pressure = 125\n")),
        ("etc/systemd/journald.conf.d/80-forja-memoria-baja.conf", Texto("[Journal]\nStorage=volatile\nRuntimeMaxUse=16M\nSystemMaxUse=32M\n")),
        ("etc/systemd/system/user@.service.d/80-forja-memoria-baja.conf", Texto("[Service]\nManagedOOMMemoryPressure=kill\nManagedOOMMemoryPressureLimit=80%\n")),
        unidad!("multi-user.target", "systemd-oomd.service"),
    ]),
    ajuste!("zram", "Swap comprimido: mitad de la RAM, máximo 4 GiB (zram-generator)", [
        ("etc/systemd/zram-generator.conf.d/90-forja.conf", Texto("[zram0]\nzram-size = min(ram / 2, 4096)\nswap-priority = 100\n")),
    ]),
    ajuste!("sysctl", "Swappiness 30, presión de caché VFS 75, TCP BBR y cola fq", [
        ("etc/sysctl.d/90-forja-memoria.conf", Texto("vm.swappiness = 30\nvm.vfs_cache_pressure = 75\n")),
        ("etc/modules-load.d/90-forja-bbr.conf", Texto("tcp_bbr\n")),
        ("etc/sysctl.d/90-forja-bbr.conf", Texto("net.core.default_qdisc = fq\nnet.ipv4.tcp_congestion_control = bbr\n")),
    ]),
    ajuste!("scheduler-io", "Udev: none en NVMe, BFQ en discos rotatorios si existe y mq-deadline como alternativa", [
        ("etc/udev/rules.d/90-forja-scheduler.rules", Texto(LOGICA_IO)),
    ]),
    ajuste!("touchpad-gestos", "Inicia Touchégg para gestos X11 (perfiles con forja-gestos activar)", [unidad!("multi-user.target", "touchegg.service")]),
    ajuste!("irqbalance", "Activa irqbalance al arrancar", [unidad!("multi-user.target", "irqbalance.service")]),
    ajuste!("ananicy-cpp", "Activa Ananicy C++ al arrancar", [unidad!("local-fs.target", "ananicy-cpp.service")]),
    ajuste!("tuned", "Activa TuneD al arrancar", "energia", [unidad!("multi-user.target", "tuned.service")]),
    ajuste!("power-profiles", "Activa power-profiles-daemon al arrancar", "energia", [unidad!("multi-user.target", "power-profiles-daemon.service")]),
    ajuste!("pacman", "Cinco descargas paralelas, Color e ILoveCandy", [("etc/pacman.conf", Pacman)]),
    ajuste!("reflector", "Refresca periódicamente los mirrors HTTPS (requiere reflector)", [
        ("etc/xdg/reflector/reflector.conf", Texto("--save /etc/pacman.d/mirrorlist\n--protocol https\n--latest 20\n--sort rate\n")),
        unidad!("timers.target", "reflector.timer"),
    ]),
    ajuste!("makepkg", "Compila para la CPU local con jobs según nproc; no apto para redistribución", [
        ("etc/makepkg.conf.d/90-forja-native.conf", Texto("CFLAGS+=\" -march=native\"\nCXXFLAGS+=\" -march=native\"\nMAKEFLAGS=\"-j$(nproc)\"\n")),
    ]),
    ajuste!("paccache", "Programa la limpieza periódica de la caché de paquetes", [unidad!("timers.target", "paccache.timer")]),
    ajuste!("fstrim", "Programa TRIM periódico para sistemas de archivos compatibles", [unidad!("timers.target", "fstrim.timer")]),
    ajuste!("journald", "Limita el journal persistente a 256 MiB y el volátil a 64 MiB", [
        ("etc/systemd/journald.conf.d/90-forja-limite.conf", Texto("[Journal]\nSystemMaxUse=256M\nRuntimeMaxUse=64M\n")),
    ]),
    ajuste!("dns-dot", "Configura DNS sobre TLS estricto con Cloudflare y systemd-resolved", [
        ("etc/systemd/resolved.conf.d/90-forja-dot.conf", Texto("[Resolve]\nDNS=\nDNS=1.1.1.1#cloudflare-dns.com 1.0.0.1#cloudflare-dns.com\nDNSOverTLS=yes\nDNSStubListener=yes\n")),
        ("etc/NetworkManager/conf.d/90-forja-resolved.conf", Texto("[main]\ndns=systemd-resolved\nrc-manager=unmanaged\n")),
        ("etc/resolv.conf", Enlace("../run/systemd/resolve/stub-resolv.conf")),
        unidad!("sysinit.target", "systemd-resolved.service"),
        ("etc/systemd/system/dbus-org.freedesktop.resolve1.service", Enlace("/usr/lib/systemd/system/systemd-resolved.service")),
    ]),
    ajuste!("firewall-ufw", "UFW: bloquea entradas por defecto; revisa SSH y excepciones antes de reiniciar", "firewall", [
        ("etc/ufw/ufw.conf", Ufw),
        ("etc/default/ufw", UfwPolitica),
        unidad!("multi-user.target", "ufw.service"),
    ]),
    ajuste!("firewall-nftables", "Nftables: bloquea entradas no solicitadas; revisa SSH y excepciones antes de reiniciar", "firewall", [
        ("etc/forja-tweaks/firewall.nft", Texto(REGLAS_NFT)),
        ("etc/nftables.conf", Nft),
        unidad!("multi-user.target", "nftables.service"),
    ]),
    ajuste!("earlyoom", "Activa earlyoom para responder antes a la falta de memoria", [unidad!("multi-user.target", "earlyoom.service")]),
    ajuste!("preload", "Activa preload si su paquete proporciona la unidad", [unidad!("multi-user.target", "preload.service")]),
    ajuste!("watchdog-off", "Desactiva detectores de bloqueo del kernel y el watchdog de systemd", [
        ("etc/sysctl.d/90-forja-watchdog.conf", Texto("kernel.watchdog = 0\n")),
        ("etc/systemd/system.conf.d/90-forja-watchdog.conf", Texto("[Manager]\nRuntimeWatchdogSec=0\n")),
    ]),
    ajuste!("gaming", "Aumenta vm.max_map_count para juegos y herramientas exigentes", [
        ("etc/sysctl.d/90-forja-gaming.conf", Texto("vm.max_map_count = 1048576\n")),
    ]),
    ajuste!("gaming-split-lock", "Desactiva split lock en x86; reduce protección ante abusos. GRUB/UKI requieren regenerar el arranque", [
        ("etc/kernel/cmdline", Cmdline),
        ("boot/loader/entries/forja.conf", SystemdBoot),
        ("etc/default/grub", Grub),
        ("boot/limine.conf", Limine),
    ]),
];
