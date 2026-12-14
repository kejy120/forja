use super::{
    ensure, fs, inventario, nombre, Command, Context, Ejecutar, Opciones, Path, Read, Result,
    Rutas, Write,
};
use sha2::{Digest, Sha256};
use std::{
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    process::Stdio,
};

pub struct Resumen<'a, R>(pub R, pub &'a mut Sha256);
impl<R: Read> Read for Resumen<'_, R> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read(b)?;
        self.1.update(&b[..n]);
        Ok(n)
    }
}
pub fn cabecera(hash: &mut Sha256, p: &Path, h: &tar::Header) -> Result<()> {
    hash.update(p.as_os_str().as_encoded_bytes());
    hash.update([0, h.entry_type().as_byte()]);
    hash.update(h.mode()?.to_le_bytes());
    hash.update(h.size()?.to_le_bytes());
    Ok(())
}
fn agregar(
    t: &mut tar::Builder<impl Write>,
    hash: &mut Sha256,
    p: &Path,
    modo: u32,
    len: u64,
    directorio: bool,
    datos: impl Read,
) -> Result<()> {
    let mut h = tar::Header::new_gnu();
    h.set_mode(modo & 0o777);
    h.set_size(len);
    h.set_entry_type(if directorio {
        tar::EntryType::Directory
    } else {
        tar::EntryType::Regular
    });
    h.set_cksum();
    cabecera(hash, p, &h)?;
    t.append_data(&mut h, p, Resumen(datos, hash))?;
    Ok(())
}
pub fn empaquetar(
    r: &Rutas,
    run: &Ejecutar,
    o: &Opciones,
    out: impl Write,
    ignorar: Option<&Path>,
) -> Result<()> {
    let (mut i, archivos) = inventario::recoger(r, run, o)?;
    super::mostrar(&i.plan, o.json)?;
    let mut tar = tar::Builder::new(out);
    let mut hash = Sha256::new();
    for (p, ruta) in archivos {
        if Some(ruta.as_path()) == ignorar {
            continue;
        }
        let meta = ruta.symlink_metadata()?;
        let modo = meta.permissions().mode();
        if meta.is_dir() {
            agregar(&mut tar, &mut hash, &p, modo, 0, true, std::io::empty())?;
        } else if meta.is_file() {
            let f = fs::OpenOptions::new()
                .read(true)
                .custom_flags(0o400_000)
                .open(&ruta)
                .with_context(|| ruta.display().to_string())?;
            let len = f.metadata()?.len();
            let mut datos = f.take(len);
            agregar(&mut tar, &mut hash, &p, modo, len, false, &mut datos)?;
            ensure!(
                datos.limit() == 0,
                "Cambió {} durante la copia",
                ruta.display()
            );
        } else {
            i.omitidos.push(p.display().to_string());
        }
    }
    let texto = toml::to_string(&i)?;
    agregar(
        &mut tar,
        &mut hash,
        Path::new("inventario.toml"),
        0o600,
        texto.len() as u64,
        false,
        texto.as_bytes(),
    )?;
    let suma = hash.finalize();
    let mut h = tar::Header::new_gnu();
    h.set_mode(0o600);
    h.set_size(32);
    h.set_cksum();
    tar.append_data(&mut h, "SHA256", &suma[..])?;
    tar.finish()?;
    for o in i.omitidos {
        eprintln!("Omitido: {o}");
    }
    Ok(())
}
fn comprimir(
    r: &Rutas,
    run: &Ejecutar,
    o: &Opciones,
    out: Stdio,
    ignorar: Option<&Path>,
) -> Result<()> {
    let mut z = Command::new("zstd")
        .args(["-qc"])
        .stdin(Stdio::piped())
        .stdout(out)
        .spawn()?;
    let resultado = empaquetar(r, run, o, z.stdin.take().unwrap(), ignorar);
    let estado = z.wait()?;
    resultado?;
    ensure!(estado.success(), "Error de compresión");
    Ok(())
}
pub fn exportar(
    r: &Rutas,
    run: &Ejecutar,
    salida: &Path,
    o: &Opciones,
    cifrar: bool,
) -> Result<()> {
    ensure!(!salida.exists(), "Ya existe {}", salida.display());
    let dir = salida
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    let tmp = tempfile::NamedTempFile::new_in(dir)?;
    if cifrar {
        let mut g = Command::new("gpg")
            .args([
                "--symmetric",
                "--cipher-algo",
                "AES256",
                "--compress-algo",
                "none",
                "--output",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(tmp.reopen()?)
            .spawn()?;
        let res = comprimir(r, run, o, g.stdin.take().unwrap().into(), Some(tmp.path()));
        let estado = g.wait()?;
        res?;
        ensure!(estado.success(), "Falló GPG");
    } else {
        comprimir(r, run, o, tmp.reopen()?.into(), Some(tmp.path()))?;
    }
    tmp.persist_noclobber(salida)?;
    Ok(())
}
pub fn enviar(r: &Rutas, run: &Ejecutar, destino: &str, o: &Opciones, simular: bool) -> Result<()> {
    ensure!(nombre(destino), "Indica usuario@host o un alias SSH");
    let mut cmd = Command::new("ssh");
    cmd.args(["-T", "--", destino, "forja-migrar", "recibir"]);
    if simular {
        cmd.arg("--simular");
    }
    let mut ssh = cmd.stdin(Stdio::piped()).spawn()?;
    let res = comprimir(r, run, o, ssh.stdin.take().unwrap().into(), None);
    let estado = ssh.wait()?;
    res?;
    ensure!(estado.success(), "Falló el receptor SSH");
    Ok(())
}
