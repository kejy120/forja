use anyhow::{bail, ensure, Context, Result};
use std::{env, fs, io::Write, os::unix::fs::symlink, path::Path, process::Command};
use tempfile::{tempdir, NamedTempFile};

fn salida(cmd: &mut Command) -> Result<String> {
    let r = cmd
        .output()
        .with_context(|| format!("No se pudo ejecutar {cmd:?}"))?;
    ensure!(
        r.status.success(),
        "{cmd:?}: {}",
        String::from_utf8_lossy(&r.stderr)
    );
    Ok(String::from_utf8(r.stdout)?.trim().to_owned())
}

fn ejecutar(cmd: &mut Command) -> Result<()> {
    ensure!(cmd.status()?.success(), "Falló {cmd:?}");
    Ok(())
}

fn comprobar() -> Result<String> {
    let dir = tempdir()?;
    symlink("/var/lib/pacman/local", dir.path().join("local"))?;
    let mut sync = if salida(Command::new("id").arg("-u"))? == "0" {
        Command::new("pacman")
    } else {
        let mut cmd = Command::new("fakeroot");
        cmd.arg("pacman");
        cmd
    };
    salida(sync.args(["-Sy", "--dbpath"]).arg(dir.path()))?;
    let consulta = Command::new("pacman")
        .args(["-Qu", "--dbpath"])
        .arg(dir.path())
        .output()?;
    if consulta.status.code() == Some(1) && consulta.stderr.is_empty() && consulta.stdout.is_empty()
    {
        return Ok(String::new());
    }
    ensure!(
        consulta.status.success(),
        "{}",
        String::from_utf8_lossy(&consulta.stderr)
    );
    let mut lista = String::from_utf8(consulta.stdout)?;
    if lista.lines().any(|l| l.starts_with("forja-")) {
        let desc = salida(
            Command::new("bsdtar")
                .arg("-xOf")
                .arg(dir.path().join("sync/forja.db"))
                .arg("forja-base-*/desc"),
        )?;
        let notas = desc
            .split_once("%DESC%\n")
            .and_then(|(_, s)| s.lines().next())
            .context("Faltan novedades en el índice")?;
        lista.push_str(notas);
    }
    Ok(lista)
}

fn guardar(ruta: &Path, texto: &str) -> Result<()> {
    let mut tmp = NamedTempFile::new_in(ruta.parent().context("Ruta sin directorio")?)?;
    tmp.write_all(texto.as_bytes())?;
    if let Ok(m) = ruta.metadata() {
        tmp.as_file().set_permissions(m.permissions())?;
    }
    tmp.persist(ruta)?;
    Ok(())
}

fn migrar(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    let marca = dir.join("version-config");
    let version = match fs::read_to_string(&marca) {
        Ok(s) => s.trim().parse::<u32>()?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
        Err(e) => return Err(e.into()),
    };
    ensure!(version <= 1, "Configuración de una versión posterior");
    if version == 0 {
        let destino = dir.join("actualizaciones.conf");
        if !destino.try_exists()? {
            guardar(&destino, "# Configuración de avisos de Forja\nAvisos=si\n")?;
        }
        guardar(&marca, "1\n")?;
    }
    Ok(())
}

fn canal(nombre: &str) -> Result<()> {
    ensure!(matches!(nombre, "estable" | "pruebas"), "Canal desconocido");
    let ruta = Path::new("/etc/pacman.conf");
    let actual = fs::read_to_string(ruta)?;
    let plantilla = include_str!("../../../paquetes/pacman.conf");
    let nuevo = plantilla.replace("-estable-", &format!("-{nombre}-"));
    for viejo in [
        plantilla.to_owned(),
        plantilla.replace("-estable-", "-pruebas-"),
    ] {
        if actual.contains(&viejo) {
            return guardar(ruta, &actual.replacen(&viejo, &nuevo, 1));
        }
    }
    bail!("Se conserva el repositorio personalizado")
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let estado = Path::new("/var/lib/forja-actualizar");
    let snapshot = estado.join("snapshot");
    match args.first().map(String::as_str) {
        Some("comprobar"|"avisar"|"widget") => {
            let modo=&args[0];
            if modo=="avisar" && fs::read_to_string("/etc/forja/actualizaciones.conf").is_ok_and(|s|s.lines().any(|l|l=="Avisos=no")){return Ok(());}
            let lista=comprobar()?;
            if modo=="widget" {
                println!("↑ {}",lista.lines().filter(|l|l.contains(" -> ")).count());
            } else if modo=="comprobar" {
                println!("{}",if lista.is_empty(){"Sistema al día"}else{&lista});
            } else if !lista.is_empty() && salida(Command::new("notify-send").args(["--action=aplicar=Actualizar","Actualizaciones disponibles",&lista]))?=="aplicar" {
                ejecutar(Command::new("pkexec").args(["/usr/bin/forja-actualizar","aplicar","--confirmado"]))?;
            }
        }
        Some("aplicar") => {
            fs::create_dir_all(estado)?;
            let id=salida(Command::new("snapper").args(["-c","root","create","--print-number","--description","Antes de actualizar Forja"]))?.parse::<u64>()?;
            ensure!(id>0,"Snapshot no válido");
            guardar(&snapshot,&id.to_string())?;
            let mut cmd=Command::new("pacman");
            cmd.arg("-Syu");
            if args.get(1).is_some_and(|s|s=="--confirmado"){cmd.arg("--noconfirm");}
            ejecutar(&mut cmd)?;
            ejecutar(Command::new("/usr/bin/forja-actualizar").arg("migrar"))?;
        }
        Some("migrar")=>migrar(Path::new("/etc/forja"))?,
        Some("revertir")=>{
            let id=fs::read_to_string(snapshot)?.trim().parse::<u64>()?;
            ensure!(id>0,"Snapshot no válido");
            ejecutar(Command::new("snapper").args(["-c","root","rollback",&id.to_string()]))?;
            println!("Reinicia para completar la restauración");
        }
        Some("canal")=>canal(args.get(1).context("Indica estable o pruebas")?)?,
        _=>bail!("Uso: forja-actualizar comprobar|aplicar|revertir|canal estable|canal pruebas|widget|avisar"),
    }
    Ok(())
}

#[test]
fn conserva_preferencias_y_reintenta() {
    let d = tempdir().unwrap();
    let p = d.path().join("actualizaciones.conf");
    fs::write(&p, "Avisos=no").unwrap();
    migrar(d.path()).unwrap();
    migrar(d.path()).unwrap();
    assert_eq!(fs::read_to_string(p).unwrap(), "Avisos=no");
    assert_eq!(
        fs::read_to_string(d.path().join("version-config")).unwrap(),
        "1\n"
    );
}

#[test]
fn no_degrada_configuracion() {
    let d = tempdir().unwrap();
    fs::write(d.path().join("version-config"), "2").unwrap();
    assert!(migrar(d.path()).is_err());
    assert!(!d.path().join("actualizaciones.conf").exists());
}
