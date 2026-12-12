use super::*;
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
        if !permitido(&rel)
            || o.excluir.iter().any(|g| {
                g.matches_path(&rel)
                    || g.matches_path(&id)
                    || g.matches_path(&entrada.path())
                    || g.matches_path(Path::new(&entrada.file_name()))
            })
        {
            continue;
        }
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
            a.insert(id, entrada.path());
            if tipo.is_dir() {
                recorrer(base, prefijo, &rel, a, i, o)?;
            }
        } else if tipo.is_symlink() {
            i.omitidos.push(format!("Enlace: {}", id.display()));
        }
    }
    Ok(())
}
pub fn recoger(r: &Rutas, run: &Ejecutar, o: &Opciones) -> Result<(Inventario, Archivos)> {
    let mut i = Inventario {
        version: 1,
        solo_config: o.solo_config,
        ..Default::default()
    };
    let mut a = Archivos::new();
    let hogares = r.sistema.join("home");
    if hogares.is_dir() {
        for e in fs::read_dir(&hogares)? {
            let e = e?;
            if e.file_type()?.is_dir() {
                let prefijo = Path::new("home").join(e.file_name());
                if !o
                    .excluir
                    .iter()
                    .any(|g| g.matches_path(&prefijo) || g.matches_path(&e.path()))
                {
                    recorrer(&e.path(), &prefijo, Path::new(""), &mut a, &mut i, o)?;
                }
            }
        }
    }
    if r.hogar.parent() != Some(hogares.as_path()) {
        recorrer(
            &r.hogar,
            Path::new("usuario"),
            Path::new(""),
            &mut a,
            &mut i,
            o,
        )?;
    }
    for (id, base, p) in [
        ("tema", &r.forja, ".config/forja/tema"),
        ("perfiles", &r.forja, "var/lib/forja/perfiles.toml"),
        (
            "perfiles-sistema",
            &r.sistema,
            "var/lib/forja/perfiles.toml",
        ),
    ] {
        if let Ok(src) = seguro(base, Path::new(p)) {
            if src.is_file()
                && !src.starts_with(&hogares)
                && !a.values().any(|v| v == &src)
                && !o.excluir.iter().any(|g| g.matches_path(Path::new(p)))
            {
                a.insert(id.into(), src);
            }
        }
    }
    if let Ok(lista) = run(&["pacman", "-Qqen"]) {
        i.origen = "pacman".into();
        for (texto, destino) in [
            (lista, &mut i.arch),
            (run(&["pacman", "-Qqem"])?, &mut i.aur),
        ] {
            for s in texto.lines() {
                if nombre(s) && !hardware(s) {
                    destino.insert(s.into());
                } else {
                    i.omitidos.push(s.into())
                }
            }
        }
        for l in run(&["pacman", "-Qii"])?.lines() {
            let Some(p) = l
                .trim()
                .strip_prefix("MODIFIED")
                .map(str::trim)
                .and_then(|p| p.strip_prefix('/'))
            else {
                continue;
            };
            let p = Path::new(p);
            if etc(p)
                && !o
                    .excluir
                    .iter()
                    .any(|g| g.matches_path(p) || g.matches_path(&r.sistema.join(p)))
            {
                if let Ok(src) = seguro(&r.sistema, p) {
                    if src.is_file() {
                        a.insert(p.into(), src);
                        continue;
                    }
                }
            }
            i.omitidos.push(p.display().to_string());
        }
    } else {
        externos(run, &mut i);
    }
    let mut consulta = |args: &[&str]| {
        run(args).unwrap_or_else(|e| {
            i.omitidos.push(format!("{}: {e}", args[0]));
            String::new()
        })
    };
    i.flatpak = consulta(&["flatpak", "list", "--app", "--columns=application"])
        .lines()
        .filter(|s| nombre(s) && s.contains('.'))
        .map(String::from)
        .collect();
    for l in consulta(&[
        "systemctl",
        "list-unit-files",
        "--state=enabled",
        "--no-legend",
        "--no-pager",
    ])
    .lines()
    {
        if let Some(s) = l
            .split_whitespace()
            .next()
            .filter(|s| nombre(s) && s.ends_with(".service"))
        {
            i.servicios.insert(s.into());
        }
    }
    for l in consulta(&["distrobox", "list", "--no-color"]).lines() {
        let c: Vec<_> = l.split('|').map(str::trim).collect();
        if c.len() >= 4 && c[1] != "NAME" && nombre(c[1]) {
            i.cajas.insert((c[1].into(), c[3].into()));
        }
    }
    for l in consulta(&["forja-app", "listar"]).lines() {
        let c: Vec<_> = l.split('\t').collect();
        if c.len() == 3 {
            if let Some(d) = c[2]
                .split_whitespace()
                .next()
                .and_then(|s| s.strip_prefix("forja-"))
            {
                i.apps.insert((c[0].into(), d.into()));
            }
        }
    }
    ensure!(
        !i.origen.is_empty() || !i.flatpak.is_empty() || !i.apps.is_empty() || !i.cajas.is_empty(),
        "Sin gestor de paquetes compatible"
    );
    Ok((i, a))
}
fn externos(run: &Ejecutar, i: &mut Inventario) {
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
        i.origen = args[0].to_owned();
        if args[0] == "zypper" {
            i.omitidos.push(
                "forja-app no ofrece openSUSE: se intentará Ubuntu para paquetes sin equivalente"
                    .into(),
            );
        }
        for l in lista.lines() {
            let s = if args[0] == "zypper" {
                let mut columnas = l.split('|').map(str::trim);
                if !columnas.next().is_some_and(|v| v.starts_with('i')) {
                    continue;
                }
                columnas.nth(1).unwrap_or_default()
            } else {
                l.split(':').next().unwrap_or_default().trim()
            };
            if !nombre(s) || hardware(s) {
                i.omitidos.push(s.into());
                continue;
            }
            let arch = match s {
                "build-essential" | "gcc-c++" | "gcc-fortran" => "base-devel",
                "python3" => "python",
                "python3-pip" => "python-pip",
                "python3-devel" | "python3-dev" => "python",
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
                | "thunderbird" => s,
                _ => {
                    i.apps.insert((s.into(), distro.into()));
                    continue;
                }
            };
            i.arch.insert(arch.into());
        }
        break;
    }
}
