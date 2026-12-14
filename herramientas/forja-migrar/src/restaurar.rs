use super::{
    ensure, etc, flujo, fs, inventario, nombre, permitido, seguro, Command, Context, Ejecutar,
    Inventario, Path, PathBuf, Read, Result, Rutas, Set, Write,
};
use sha2::{Digest, Sha256};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::process::Stdio;
#[derive(Debug)]
pub(super) struct Archivo {
    p: PathBuf,
    modo: u32,
    carpeta: bool,
}

fn destino(r: &Rutas, p: &Path) -> Result<(PathBuf, bool)> {
    if let Ok(rel) = p.strip_prefix("sistema") {
        ensure!(
            permitido(rel) && !rel.as_os_str().is_empty(),
            "Ruta de sistema inválida"
        );
        return Ok((
            seguro(&r.hogar, &Path::new("Rescate del sistema").join(rel))?,
            false,
        ));
    }
    let (base, rel, admin) = match p.to_str() {
        Some("tema") => (&r.forja, Path::new(".config/forja/tema"), false),
        Some("perfiles") => (
            &r.forja,
            Path::new("var/lib/forja/perfiles.toml"),
            r.forja == r.sistema,
        ),
        Some("perfiles-sistema") => (&r.sistema, Path::new("var/lib/forja/perfiles.toml"), true),
        _ if etc(p) => (&r.sistema, p, true),
        _ => {
            if let Ok(rel) = p.strip_prefix("home") {
                let mut partes = rel.iter();
                let usuario = partes.next().context("Falta usuario")?;
                ensure!(
                    nombre(usuario.to_str().context("Usuario inválido")?)
                        && partes.next().is_some()
                        && permitido(rel),
                    "Ruta inválida: {}",
                    p.display()
                );
                let base = seguro(&r.sistema, &Path::new("home").join(usuario))?;
                ensure!(
                    base.is_dir(),
                    "Crea antes el usuario {} en destino",
                    usuario.to_string_lossy()
                );
                return Ok((seguro(&r.sistema, p)?, false));
            }
            let rel = p.strip_prefix("usuario")?;
            ensure!(
                !rel.as_os_str().is_empty() && permitido(rel),
                "Ruta no permitida: {}",
                p.display()
            );
            (&r.hogar, rel, false)
        }
    };
    Ok((seguro(base, rel)?, admin))
}
fn drivers(r: &Rutas, run: &Ejecutar, i: &mut Inventario) {
    let cpu = fs::read_to_string(r.sistema.join("proc/cpuinfo")).unwrap_or_default();
    if cpu.contains("GenuineIntel") {
        i.arch.insert("intel-ucode".into());
    } else if cpu.contains("AuthenticAMD") {
        i.arch.insert("amd-ucode".into());
    } else {
        i.omitidos.push("CPU sin microcódigo identificado".into());
    }
    let pci = run(&["lspci", "-nn"])
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut gpu = false;
    for l in pci.lines().filter(|s| {
        s.contains("vga") || s.contains("3d controller") || s.contains("display controller")
    }) {
        let paquetes = if l.contains("nvidia") || l.contains("[10de:") {
            ["nvidia-open", "nvidia-utils"]
        } else if l.contains("amd") || l.contains("radeon") || l.contains("[1002:") {
            ["mesa", "vulkan-radeon"]
        } else if l.contains("intel") || l.contains("[8086:") {
            ["mesa", "vulkan-intel"]
        } else {
            continue;
        };
        gpu = true;
        i.arch.extend(paquetes.map(String::from));
    }
    if !gpu {
        i.omitidos.push("GPU no identificada".into());
    }
}
pub(super) fn verificar(
    r: &Rutas,
    entrada: impl Read,
    dir: &Path,
) -> Result<(Inventario, Vec<Archivo>)> {
    let mut tar = tar::Archive::new(entrada);
    let mut hash = Sha256::new();
    let mut suma = None;
    let mut inv = None;
    let mut rutas = vec![];
    let mut destinos = Set::new();
    for entrada in tar.entries()? {
        let mut e = entrada?;
        let tipo = e.header().entry_type();
        let carpeta = tipo.is_dir();
        let modo = e.header().mode()? & 0o777;
        ensure!(
            suma.is_none() && (tipo.is_file() || carpeta && e.size() == 0),
            "Entrada no permitida"
        );
        let p = e.path()?.into_owned();
        if p == Path::new("SHA256") {
            ensure!(e.size() == 32, "SHA256 inválido");
            let mut bytes = [0u8; 32];
            e.read_exact(&mut bytes)?;
            suma = Some(bytes);
            continue;
        }
        flujo::cabecera(&mut hash, &p, e.header())?;
        let len = e.size();
        let mut datos = flujo::Resumen(&mut e, &mut hash);
        if p == Path::new("inventario.toml") {
            ensure!(
                inv.is_none() && len <= 64 * 1024 * 1024,
                "Inventario duplicado o excesivo"
            );
            let mut texto = String::new();
            datos.read_to_string(&mut texto)?;
            inv = Some(toml::from_str::<Inventario>(&texto)?);
        } else {
            let (dst, admin) = destino(r, &p)?;
            ensure!(
                !carpeta
                    || (!admin
                        && (p.starts_with("home")
                            || p.starts_with("usuario")
                            || p.starts_with("sistema"))),
                "Directorio inválido"
            );
            ensure!(destinos.insert(dst), "Destino duplicado");
            if !carpeta {
                let mut f = fs::File::create_new(dir.join(rutas.len().to_string()))?;
                ensure!(
                    std::io::copy(&mut datos, &mut f)? == len,
                    "Archivo incompleto"
                );
            }
            rutas.push(Archivo { p, modo, carpeta });
        }
    }
    std::io::copy(&mut tar.into_inner(), &mut std::io::sink())?;
    ensure!(
        suma.context("Falta SHA256")?[..] == hash.finalize()[..],
        "SHA256 incorrecto, importación cancelada"
    );
    let i = inv.context("Falta inventario")?;
    ensure!(i.version == 1, "Versión desconocida");
    Ok((i, rutas))
}
fn leer(r: &Rutas, archivo: Option<&Path>, dir: &Path) -> Result<(Inventario, Vec<Archivo>)> {
    let mut gpg = None;
    let entrada = if let Some(p) = archivo {
        let mut f = fs::File::open(p)?;
        let mut magic = [0; 4];
        f.read_exact(&mut magic)?;
        std::io::Seek::rewind(&mut f)?;
        if magic == [0x28, 0xb5, 0x2f, 0xfd] {
            Stdio::from(f)
        } else {
            ensure!(
                matches!(magic[0], 0x8c..=0x8f | 0xc3),
                "No es una copia zstd ni GPG"
            );
            let mut g = Command::new("gpg")
                .args(["--decrypt", "--output", "-"])
                .stdin(f)
                .stdout(Stdio::piped())
                .spawn()?;
            let out = g.stdout.take().unwrap();
            gpg = Some(g);
            out.into()
        }
    } else {
        Stdio::inherit()
    };
    let mut z = Command::new("zstd")
        .args(["-dqc"])
        .stdin(entrada)
        .stdout(Stdio::piped())
        .spawn()?;
    let resultado = verificar(r, z.stdout.take().unwrap(), dir);
    let estado = z.wait()?;
    if let Some(mut g) = gpg {
        ensure!(g.wait()?.success(), "Falló GPG");
    }
    ensure!(estado.success(), "Archivo zstd dañado");
    resultado
}
fn propietario(r: &Rutas, p: &Path) -> Result<fs::Metadata> {
    let base = if let Ok(rel) = p.strip_prefix("home") {
        r.sistema
            .join("home")
            .join(rel.iter().next().context("Sin usuario")?)
    } else if p.starts_with("usuario") || p.starts_with("sistema") {
        r.hogar.clone()
    } else {
        r.forja.clone()
    };
    Ok(fs::metadata(base)?)
}
fn permisos(dst: &Path, meta: &fs::Metadata, modo: u32) -> Result<()> {
    let actual = dst.symlink_metadata()?;
    ensure!(!actual.is_symlink(), "Enlace de destino");
    if actual.uid() != meta.uid() || actual.gid() != meta.gid() {
        std::os::unix::fs::chown(dst, Some(meta.uid()), Some(meta.gid()))?;
    }
    fs::set_permissions(dst, fs::Permissions::from_mode(modo))?;
    Ok(())
}
fn copiar(r: &Rutas, src: &Path, a: &Archivo, run: &Ejecutar) -> Result<()> {
    let (dst, admin) = destino(r, &a.p)?;
    if admin {
        let modo = fs::metadata(&dst).map_or(a.modo, |m| m.permissions().mode() & 0o777);
        run(&[
            "sudo",
            "install",
            "-D",
            "-m",
            &format!("{modo:o}"),
            "--",
            src.to_str().context("Ruta inválida")?,
            dst.to_str().context("Ruta inválida")?,
        ])?;
    } else {
        let meta = propietario(r, &a.p)?;
        let dir = if a.carpeta {
            dst.as_path()
        } else {
            dst.parent().context("Falta directorio")?
        };
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        if !a.carpeta {
            let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
            std::io::copy(&mut fs::File::open(src)?, &mut tmp)?;
            tmp.flush()?;
            permisos(tmp.path(), &meta, a.modo)?;
            tmp.persist(dst)?;
        }
    }
    Ok(())
}
pub fn importar(r: &Rutas, run: &Ejecutar, archivo: Option<&Path>, simular: bool) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut i, rutas) = leer(r, archivo, dir.path())?;
    i.arch.retain(|s| !inventario::hardware(s));
    if i.solo_config {
        i.arch.clear();
        i.aur.clear();
        i.apps.clear();
        i.flatpak.clear();
        i.cajas.clear();
        i.servicios.clear();
    } else {
        drivers(r, run, &mut i);
    }
    let mut errores = 0;
    let mut ejecutar = |args: &[&str]| {
        println!("{}", args.join(" "));
        if !simular {
            if let Err(e) = run(args) {
                errores += 1;
                eprintln!("Omitido: {e}");
            }
        }
    };
    for p in i.arch {
        if nombre(&p) {
            ejecutar(&["sudo", "pacman", "-S", "--needed", "--", &p]);
        } else {
            i.omitidos.push(p);
        }
    }
    for p in i.aur {
        if nombre(&p) && !inventario::hardware(&p) {
            ejecutar(&["forja-app", "instalar", &p]);
        } else {
            i.omitidos.push(p);
        }
    }
    for p in i.flatpak {
        if nombre(&p) {
            ejecutar(&["flatpak", "install", "--user", "flathub", &p]);
        } else {
            i.omitidos.push(p);
        }
    }
    for (c, img) in i.cajas {
        if nombre(&c)
            && !img.is_empty()
            && !img.starts_with('-')
            && img
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"./:@-_".contains(&b))
        {
            ejecutar(&[
                "distrobox",
                "create",
                "--name",
                &c,
                "--image",
                &img,
                "--yes",
            ]);
        } else {
            i.omitidos.push(c);
        }
    }
    for (p, d) in i.apps {
        if nombre(&p) && matches!(d.as_str(), "ubuntu" | "fedora" | "debian" | "arch") {
            ejecutar(&["forja-app", "instalar", &p, "--distro", &d]);
        } else {
            i.omitidos.push(p);
        }
    }
    for (n, a) in rutas.iter().enumerate() {
        let (dst, _) = destino(r, &a.p)?;
        println!("Restaurar {}", dst.display());
        if !simular {
            copiar(r, &dir.path().join(n.to_string()), a, run)?;
        }
    }
    if !simular {
        for a in rutas.iter().rev().filter(|a| a.carpeta) {
            permisos(&destino(r, &a.p)?.0, &propietario(r, &a.p)?, a.modo)?;
        }
    }
    for s in i.servicios {
        if nombre(&s) && s.ends_with(".service") {
            ejecutar(&["sudo", "systemctl", "enable", "--", &s]);
        } else {
            i.omitidos.push(s);
        }
    }
    for o in i.omitidos {
        println!("Omitido: {o}");
    }
    ensure!(errores == 0, "{errores} órdenes fallidas");
    Ok(())
}

fn hogar_windows(r: &Rutas, usuario: &str) -> PathBuf {
    let propio = r
        .sistema
        .join("home")
        .join(usuario.to_lowercase().replace(' ', ""));
    if nombre(&usuario.to_lowercase().replace(' ', "")) && propio.is_dir() {
        propio
    } else {
        r.hogar.clone()
    }
}
/// Destino y hogar propietario de una ruta de un rescate local.
fn destino_rescate(r: &Rutas, p: &Path) -> Result<Option<(PathBuf, PathBuf)>> {
    let mut partes = p.iter();
    let raiz = partes.next().and_then(|s| s.to_str());
    let usuario = partes.next().and_then(|s| s.to_str()).unwrap_or_default();
    let resto: PathBuf = partes.collect();
    ensure!(permitido(p), "Ruta no permitida: {}", p.display());
    Ok(match raiz {
        Some("home") if nombre(usuario) => {
            let h = r.sistema.join("home").join(usuario);
            if !h.is_dir() {
                return Ok(None);
            }
            Some((seguro(&h, &resto)?, h))
        }
        Some("windows") if !usuario.is_empty() => {
            let h = hogar_windows(r, usuario);
            let rel = if resto.starts_with("Fondos") {
                Path::new("Imágenes").join(&resto)
            } else if resto.starts_with("Navegadores") || resto.starts_with("Favoritos") {
                Path::new("Rescate de Windows").join(&resto)
            } else {
                resto
            };
            Some((seguro(&h, &rel)?, h))
        }
        _ => None,
    })
}
pub fn importar_rescate(r: &Rutas, run: &Ejecutar, dir: &Path, simular: bool) -> Result<()> {
    let entradas = forja_migrar::entradas_verificadas(dir)?;
    println!("{} archivos verificados", entradas.len());
    let mut omitidos = vec![];
    let mut plan = vec![];
    for entrada in &entradas {
        let rel = entrada.ruta.as_path();
        match destino_rescate(r, rel)? {
            Some((dst, h)) => plan.push((entrada, dst, h)),
            None => omitidos.push(rel.display().to_string()),
        }
    }
    let mut errores = 0;
    let mut ejecutar = |args: &[&str]| {
        println!("{}", args.join(" "));
        if !simular {
            if let Err(e) = run(args) {
                errores += 1;
                eprintln!("Falló: {e}");
            }
        }
    };
    let inventario = Path::new("programas.tsv");
    let archivo = seguro(dir, inventario)?;
    let programas = if let Some(e) = entradas.iter().find(|e| e.ruta == inventario) {
        let texto = fs::read_to_string(archivo)?;
        ensure!(
            Sha256::digest(texto.as_bytes())[..] == e.sha256,
            "Inventario modificado"
        );
        texto
    } else {
        ensure!(!archivo.try_exists()?, "Inventario sin verificar");
        String::new()
    };
    for l in programas.lines() {
        let Some((k, v)) = l.split_once('\t') else {
            continue;
        };
        if !nombre(v) {
            omitidos.push(v.into());
            continue;
        }
        match k {
            "arch" => ejecutar(&["sudo", "pacman", "-S", "--needed", "--", v]),
            "flatpak" => ejecutar(&["flatpak", "install", "--user", "flathub", v]),
            "forja-app" => ejecutar(&["forja-app", "instalar", v]),
            _ => omitidos.push(format!("Sin equivalente: {v}")),
        }
    }
    for (entrada, dst, hogar) in plan {
        println!("Restaurar {}", dst.display());
        if simular {
            continue;
        }
        let meta = fs::metadata(&hogar)?;
        let carpeta = dst.parent().context("Falta directorio")?;
        let mut faltan = vec![];
        let mut d = carpeta;
        while !d.exists() {
            faltan.push(d.to_owned());
            d = d.parent().context("Ruta")?;
        }
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(carpeta)?;
        for f in faltan {
            permisos(&f, &meta, 0o700)?;
        }
        let src = seguro(dir, &entrada.ruta)?;
        let mut tmp = tempfile::NamedTempFile::new_in(carpeta)?;
        std::io::copy(&mut fs::File::open(&src)?, &mut tmp)?;
        tmp.as_file().sync_all()?;
        let mut hash = Sha256::new();
        std::io::copy(&mut tmp.reopen()?, &mut hash)?;
        ensure!(
            hash.finalize()[..] == entrada.sha256,
            "Origen modificado durante la importación"
        );
        let modo = fs::metadata(&src)?.permissions().mode() & 0o777;
        if dst.symlink_metadata().is_ok() {
            let previo = dst.with_file_name(format!(
                "{}.forja-anterior",
                dst.file_name().context("Nombre")?.to_string_lossy()
            ));
            if previo.symlink_metadata().is_err() {
                fs::rename(&dst, previo)?;
            } else {
                omitidos.push(format!("Ya existe {}", dst.display()));
                continue;
            }
        }
        permisos(tmp.path(), &meta, modo)?;
        tmp.persist_noclobber(&dst)?;
    }
    for o in omitidos {
        println!("Omitido: {o}");
    }
    ensure!(errores == 0, "{errores} órdenes fallidas");
    Ok(())
}
