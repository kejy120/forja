//! Catálogo de piezas libres que componen el ecosistema entre dispositivos.

/// Plataformas para las que se genera la guía.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plataforma {
    Windows,
    Linux,
    MacOs,
    Ios,
    Android,
}

impl Plataforma {
    pub const TODAS: [Self; 5] = [
        Self::Windows,
        Self::Linux,
        Self::MacOs,
        Self::Ios,
        Self::Android,
    ];

    pub fn nombre(self) -> &'static str {
        match self {
            Self::Windows => "Windows",
            Self::Linux => "Linux",
            Self::MacOs => "macOS",
            Self::Ios => "iOS/iPadOS",
            Self::Android => "Android",
        }
    }
}

/// Una pieza del ecosistema.
#[derive(Debug)]
pub struct Pieza {
    pub id: &'static str,
    pub nombre: &'static str,
    pub funcion: &'static str,
    /// Paquete de Arch en el anfitrión Forja.
    pub paquete: &'static str,
    /// Ejecutable que indica que está instalada.
    pub binario: &'static str,
    /// Servicio de usuario systemd que se habilita (vacío si no hay).
    pub servicio: &'static str,
    /// Cómo emparejar con otro dispositivo.
    pub emparejar: &'static str,
    /// Enlace oficial por plataforma (`None` si no hay cliente).
    pub clientes: [Option<&'static str>; 5],
}

impl Pieza {
    pub fn cliente(&self, p: Plataforma) -> Option<&'static str> {
        let i = Plataforma::TODAS.iter().position(|x| *x == p).unwrap_or(0);
        self.clientes[i]
    }
}

pub const PIEZAS: &[Pieza] = &[
    Pieza {
        id: "archivos",
        nombre: "Syncthing",
        funcion: "Sincronización de carpetas punto a punto (tipo iCloud Drive, sin nube)",
        paquete: "syncthing",
        binario: "syncthing",
        servicio: "syncthing.service",
        emparejar: "Abre http://127.0.0.1:8384, «Añadir dispositivo» y pega el ID mostrado abajo o escanea su QR.",
        clientes: [
            Some("https://syncthing.net/downloads/"),
            Some("https://syncthing.net/downloads/"),
            Some("https://github.com/syncthing/syncthing-macos/releases"),
            Some("https://apps.apple.com/app/mobius-sync/id1539203216"),
            Some("https://f-droid.org/packages/com.github.catfriend1.syncthingandroid/"),
        ],
    },
    Pieza {
        id: "continuidad",
        nombre: "KDE Connect",
        funcion: "Portapapeles compartido, notificaciones, SMS, control multimedia y del teléfono",
        paquete: "kdeconnect",
        binario: "kdeconnect-cli",
        servicio: "",
        emparejar: "Misma red o Tailscale: en el otro dispositivo abre KDE Connect y pulsa «Emparejar» sobre este equipo.",
        clientes: [
            Some("https://apps.microsoft.com/detail/9n93mrmsxbf0"),
            Some("https://kdeconnect.kde.org/download.html"),
            Some("https://kdeconnect.kde.org/download.html"),
            Some("https://apps.apple.com/app/kde-connect/id1580245991"),
            Some("https://f-droid.org/packages/org.kde.kdeconnect_tp/"),
        ],
    },
    Pieza {
        id: "envio",
        nombre: "LocalSend",
        funcion: "Envío rápido de archivos entre dispositivos cercanos (tipo AirDrop)",
        paquete: "localsend",
        binario: "localsend",
        servicio: "",
        emparejar: "No requiere emparejar: abre LocalSend en ambos dispositivos dentro de la misma red.",
        clientes: [
            Some("https://localsend.org/download"),
            Some("https://localsend.org/download"),
            Some("https://localsend.org/download"),
            Some("https://apps.apple.com/app/localsend/id1661733229"),
            Some("https://f-droid.org/packages/org.localsend.localsend_app/"),
        ],
    },
    Pieza {
        id: "red",
        nombre: "Tailscale (o Headscale/WireGuard propios)",
        funcion: "Red privada cifrada entre tus dispositivos estén donde estén",
        paquete: "tailscale",
        binario: "tailscale",
        servicio: "tailscaled.service",
        emparejar: "Ejecuta «sudo tailscale up --login-server <tu-headscale>» o sin servidor propio; en los demás inicia sesión con la misma cuenta. Alternativa sin coordinador: WireGuard con claves manuales.",
        clientes: [
            Some("https://tailscale.com/download/windows"),
            Some("https://tailscale.com/download/linux"),
            Some("https://tailscale.com/download/mac"),
            Some("https://apps.apple.com/app/tailscale/id1470499037"),
            Some("https://f-droid.org/packages/com.tailscale.ipn/"),
        ],
    },
    Pieza {
        id: "control",
        nombre: "Deskflow",
        funcion: "Un teclado y ratón para varios ordenadores (tipo Control Universal)",
        paquete: "deskflow",
        binario: "deskflow",
        servicio: "",
        emparejar: "Este equipo actúa de servidor: en el otro ordenador abre Deskflow como cliente e introduce la IP (Tailscale) de este equipo. Alternativa: Input Leap.",
        clientes: [
            Some("https://github.com/deskflow/deskflow/releases"),
            Some("https://github.com/deskflow/deskflow/releases"),
            Some("https://github.com/deskflow/deskflow/releases"),
            None,
            None,
        ],
    },
    Pieza {
        id: "pantalla",
        nombre: "Sunshine + Moonlight",
        funcion: "Ver y controlar este equipo desde otro dispositivo con baja latencia",
        paquete: "sunshine",
        binario: "sunshine",
        servicio: "sunshine.service",
        emparejar: "Abre https://127.0.0.1:47990, crea usuario y en Moonlight introduce el PIN que muestra el cliente.",
        clientes: [
            Some("https://github.com/moonlight-stream/moonlight-qt/releases"),
            Some("https://flathub.org/apps/com.moonlight_stream.Moonlight"),
            Some("https://github.com/moonlight-stream/moonlight-qt/releases"),
            Some("https://apps.apple.com/app/moonlight-game-streaming/id1000551566"),
            Some("https://f-droid.org/packages/com.limelight/"),
        ],
    },
];

pub fn buscar(id: &str) -> Option<&'static Pieza> {
    PIEZAS.iter().find(|p| p.id == id)
}
