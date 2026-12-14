use super::{
    ensure, etc, fs, nombre, seguro, Context, Ejecutar, Inventario, Opciones, Path, PathBuf,
    Result, Rutas,
};
use std::collections::BTreeMap;
type Archivos = BTreeMap<PathBuf, PathBuf>;
pub fn hardware(s: &str) -> bool {
    let s = s.to_ascii_lowercase();
    [
        "ucode",
        "microcode",
        "nvidia",
        "amdgpu",
        "linux-firmware",
        "xf86-video",
        "vulkan-intel",
        "vulkan-radeon",
        "intel-media-driver",
        "mesa-vdpau",
        "firmware-",
        "linux-headers-",
        "linux-image-",
        "kernel-core",
    ]
    .iter()
    .any(|k| s.contains(k))
}
fn recorrer(
    base: &Path,
    prefijo: &Path,
    p: &Path,
    a: &mut Archivos,
    i: &mut Inventario,
    o: &Opciones,
) -> Result<()> {
    for entrada in fs::read_dir(base.join(p))
        .with_context(|| format!("No se puede leer {}", base.join(p).display()))?
    {
        let entrada = entrada?;
        let rel = p.join(entrada.file_name());
        let id = prefijo.join(&rel);
        let config = rel.starts_with(".config")
            || [
                "var",
                "var/lib",
                "var/lib/forja",
                "var/lib/forja/perfiles.toml",
            ]
            .iter()
            .any(|v| rel == Path::new(v))
            || (rel.components().count() == 1
                && rel.to_string_lossy().starts_with('.')
                && !entrada.file_type()?.is_dir());
        let aceptar = o.reglas.acepta(&id, &rel, &entrada.path());
        if (o.sin_datos || o.solo_config)
            && (!config
                || [
                    ".config/google-chrome",
                    ".config/chromium",
                    ".config/BraveSoftware",
                    ".config/Keyrings",
                    ".netrc",
                    ".bash_history",
                    ".zsh_history",
                    ".git-credentials",
                ]
                .iter()
                .any(|s| rel.starts_with(s)))
        {
            continue;
        }
        let tipo = entrada.file_type()?;
        if tipo.is_file() || tipo.is_dir() {
            if tipo.is_file() {
                i.plan.sumar(&id, entrada.metadata()?.len(), aceptar);
            }
            if aceptar {
                a.insert(id, entrada.path());
            }
            if tipo.is_dir() {
                recorrer(base, prefijo, &rel, a, i, o)?;
            }
        } else if tipo.is_symlink() {
            i.omitidos.push(format!("Enlace: {}", id.display()));
        }
    }
    Ok(())
}
#[expect(
    clippy::too_many_lines,
    reason = "conserva juntas la prioridad de gestores y el inventario para cada origen"
)]
pub fn recoger(
    rutas: &Rutas,
    run: &Ejecutar,
    opciones: &Opciones,
) -> Result<(Inventario, Archivos)> {
    let mut inventario = Inventario {
        version: 1,
        solo_config: opciones.solo_config,
        ..Default::default()
    };
    let mut archivos = Archivos::new();
    let hogares = rutas.sistema.join("home");
    if hogares.is_dir() {
        for entrada in fs::read_dir(&hogares)? {
            let entrada = entrada?;
            if entrada.file_type()?.is_dir() {
                let prefijo = Path::new("home").join(entrada.file_name());
                recorrer(
                    &entrada.path(),
                    &prefijo,
                    Path::new(""),
                    &mut archivos,
                    &mut inventario,
                    opciones,
                )?;
            }
        }
    }
    if rutas.hogar.parent() != Some(hogares.as_path()) {
        recorrer(
            &rutas.hogar,
            Path::new("usuario"),
            Path::new(""),
            &mut archivos,
            &mut inventario,
            opciones,
        )?;
    }
    if opciones.solo_archivos {
        // El formato ya permite restaurar sin ejecutar los gestores del sistema.
        inventario.solo_config = true;
        return Ok((inventario, archivos));
    }
    if !opciones.solo_config && !opciones.sin_datos {
        inventario.plan.medir_descartados_linux(&rutas.sistema);
        for ruta in [
            "srv",
            "opt",
            "usr/local",
            "var/spool/cron",
            "etc/NetworkManager/system-connections",
            "etc/iwd",
            "etc/cups",
            "etc/cron.d",
        ] {
            let Ok(base) = seguro(&rutas.sistema, Path::new(ruta)) else {
                continue;
            };
            if base.is_dir() {
                recorrer(
                    &base,
                    &Path::new("sistema").join(ruta),
                    Path::new(""),
                    &mut archivos,
                    &mut inventario,
                    opciones,
                )?;
            }
        }
    }
    for (id, base, ruta) in [
        ("tema", &rutas.forja, ".config/forja/tema"),
        ("perfiles", &rutas.forja, "var/lib/forja/perfiles.toml"),
        (
            "perfiles-sistema",
            &rutas.sistema,
            "var/lib/forja/perfiles.toml",
        ),
    ] {
        if let Ok(src) = seguro(base, Path::new(ruta)) {
            if src.is_file()
                && !src.starts_with(&hogares)
                && !archivos.values().any(|valor| valor == &src)
                && opciones.reglas.acepta(Path::new(id), Path::new(ruta), &src)
            {
                inventario
                    .plan
                    .sumar(Path::new(ruta), src.metadata()?.len(), true);
                archivos.insert(id.into(), src);
            }
        }
    }
    if let Ok(lista) = run(&["pacman", "-Qqen"]) {
        inventario.origen = "pacman".into();
        for (texto, destino) in [
            (lista, &mut inventario.arch),
            (run(&["pacman", "-Qqem"])?, &mut inventario.aur),
        ] {
            for paquete in texto.lines() {
                if nombre(paquete) && !hardware(paquete) {
                    destino.insert(paquete.into());
                } else {
                    inventario.omitidos.push(paquete.into());
                }
            }
        }
        for linea in run(&["pacman", "-Qii"])?.lines() {
            let Some(ruta) = linea
                .trim()
                .strip_prefix("MODIFIED")
                .map(str::trim)
                .and_then(|ruta| ruta.strip_prefix('/'))
            else {
                continue;
            };
            let ruta = Path::new(ruta);
            if etc(ruta)
                && opciones
                    .reglas
                    .acepta(ruta, ruta, &rutas.sistema.join(ruta))
            {
                if let Ok(src) = seguro(&rutas.sistema, ruta) {
                    if src.is_file() {
                        if archivos.contains_key(&Path::new("sistema").join(ruta)) {
                            continue;
                        }
                        inventario.plan.sumar(ruta, src.metadata()?.len(), true);
                        archivos.insert(ruta.into(), src);
                        continue;
                    }
                }
            }
            inventario.omitidos.push(ruta.display().to_string());
        }
    } else {
        externos(run, &mut inventario);
    }
    let mut consulta = |args: &[&str]| {
        run(args).unwrap_or_else(|entrada| {
            inventario.omitidos.push(format!("{}: {entrada}", args[0]));
            String::new()
        })
    };
    inventario.flatpak = consulta(&["flatpak", "list", "--app", "--columns=application"])
        .lines()
        .filter(|paquete| nombre(paquete) && paquete.contains('.'))
        .map(String::from)
        .collect();
    for linea in consulta(&[
        "systemctl",
        "list-unit-files",
        "--state=enabled",
        "--no-legend",
        "--no-pager",
    ])
    .lines()
    {
        if let Some(paquete) = linea
            .split_whitespace()
            .next()
            .filter(|paquete| nombre(paquete) && paquete.ends_with(".service"))
        {
            inventario.servicios.insert(paquete.into());
        }
    }
    for linea in consulta(&["distrobox", "list", "--no-color"]).lines() {
        let c: Vec<_> = linea.split('|').map(str::trim).collect();
        if c.len() >= 4 && c[1] != "NAME" && nombre(c[1]) {
            inventario.cajas.insert((c[1].into(), c[3].into()));
        }
    }
    for linea in consulta(&["forja-app", "listar"]).lines() {
        let c: Vec<_> = linea.split('\t').collect();
        if c.len() == 3 {
            if let Some(d) = c[2]
                .split_whitespace()
                .next()
                .and_then(|paquete| paquete.strip_prefix("forja-"))
            {
                inventario.apps.insert((c[0].into(), d.into()));
            }
        }
    }
    ensure!(
        opciones.solo_config
            || !inventario.origen.is_empty()
            || !inventario.flatpak.is_empty()
            || !inventario.apps.is_empty()
            || !inventario.cajas.is_empty(),
        "Sin gestor de paquetes compatible"
    );
    Ok((inventario, archivos))
}
fn externos(run: &Ejecutar, inventario: &mut Inventario) {
    let gestores: &[(&[&str], &str)] = &[
        (&["apt-mark", "showmanual"], "ubuntu"),
        (
            &[
                "dnf",
                "repoquery",
                "--installed",
                "--userinstalled",
                "--qf",
                "%{name}",
            ],
            "fedora",
        ),
        (
            &["zypper", "--non-interactive", "packages", "--userinstalled"],
            "ubuntu",
        ),
    ];
    for &(args, distro) in gestores {
        let Ok(lista) = run(args) else { continue };
        args[0].clone_into(&mut inventario.origen);
        if args[0] == "zypper" {
            inventario.omitidos.push(
                "forja-app no ofrece openSUSE: se intentará Ubuntu para paquetes sin equivalente"
                    .into(),
            );
        }
        for linea in lista.lines() {
            let paquete = if args[0] == "zypper" {
                let mut columnas = linea.split('|').map(str::trim);
                if !columnas.next().is_some_and(|valor| valor.starts_with('i')) {
                    continue;
                }
                columnas.nth(1).unwrap_or_default()
            } else {
                linea.split(':').next().unwrap_or_default().trim()
            };
            if !nombre(paquete) || hardware(paquete) {
                inventario.omitidos.push(paquete.into());
                continue;
            }
            let arch = match paquete {
                "build-essential" | "gcc-c++" | "gcc-fortran" => "base-devel",
                "python3" | "python3-devel" | "python3-dev" => "python",
                "python3-pip" => "python-pip",
                "openssh-client" | "openssh-server" | "openssh-clients" => "openssh",
                "libssl-dev" | "openssl-devel" | "libopenssl-devel" => "openssl",
                "firefox-esr" | "MozillaFirefox" => "firefox",
                "chromium-browser" => "chromium",
                "fd-find" => "fd",
                "batcat" => "bat",
                "vim-enhanced" => "vim",
                "docker.io" => "docker",
                "libreoffice" => "libreoffice-fresh",
                "network-manager" | "NetworkManager" => "networkmanager",
                "git" | "firefox" | "vim" | "neovim" | "curl" | "wget" | "htop" | "tmux"
                | "zsh" | "fish" | "nano" | "vlc" | "gimp" | "inkscape" | "ripgrep" | "flatpak"
                | "podman" | "distrobox" | "nodejs" | "npm" | "cmake" | "unzip" | "rsync"
                | "thunderbird" => paquete,
                _ => {
                    inventario.apps.insert((paquete.into(), distro.into()));
                    continue;
                }
            };
            inventario.arch.insert(arch.into());
        }
        break;
    }
}
