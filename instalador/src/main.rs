mod tui;
use forja_install::{plan, Config};
use std::{
    env, fs,
    io::{self, IsTerminal, Write},
    path::Path,
    process::Command,
};
type Resultado<T> = Result<T, Box<dyn std::error::Error>>;
const USO:&str="forja-install [--experto | --respuestas forja.toml] [--simular | --ejecutar]\nSin argumentos: asistente experto y simulación. --ejecutar borra el disco completo tras confirmar.";

#[derive(Default)]
struct Opciones {
    archivo: Option<String>,
    ejecutar: bool,
}
fn opciones(mut args: impl Iterator<Item = String>) -> Resultado<Opciones> {
    let mut modo = None;
    let mut entrada = false;
    let mut archivo = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--experto" if !entrada => entrada = true,
            "--respuestas" if !entrada => {
                entrada = true;
                archivo = Some(args.next().filter(|a| !a.starts_with('-')).ok_or(USO)?);
            }
            "--simular" | "--ejecutar" if modo.is_none() => modo = Some(arg == "--ejecutar"),
            _ => return Err(USO.into()),
        }
    }
    Ok(Opciones {
        archivo,
        ejecutar: modo.unwrap_or(false),
    })
}
fn comprobar_destino(c: &Config) -> Resultado<()> {
    let d = c.disco.as_str();
    if !fs::read_to_string("/proc/self/status")?
        .lines()
        .any(|l| l.starts_with("Uid:") && l.split_whitespace().nth(2) == Some("0"))
    {
        return Err("Se requiere root para instalar".into());
    }
    if !Path::new("/usr/share/zoneinfo")
        .join(&c.zona_horaria)
        .is_file()
    {
        return Err("Zona horaria inexistente".into());
    }
    let mut herramientas = vec![
        "sgdisk",
        "partprobe",
        "udevadm",
        "mount",
        "pacstrap",
        "genfstab",
        "arch-chroot",
        "blkid",
        "umount",
    ];
    if c.luks {
        herramientas.push("cryptsetup");
    }
    herramientas.push(if c.firmware == "uefi" {
        "mkfs.fat"
    } else {
        "mkfs.ext4"
    });
    let mkfs = format!("mkfs.{}", c.esquema);
    herramientas.push(&mkfs);
    for herramienta in herramientas {
        if !Path::new("/usr/bin").join(herramienta).is_file() {
            return Err(format!("Falta {herramienta} en el medio live").into());
        }
    }
    if !Path::new("/run/archiso").exists() {
        return Err("Se exige arrancar desde Archiso".into());
    }
    if fs::read_dir("/mnt")?.next().is_some() || Path::new("/dev/mapper/forja_root").exists() {
        return Err("/mnt o forja_root ocupado".into());
    }
    let mounts = fs::read_to_string("/proc/self/mountinfo")?;
    if mounts
        .lines()
        .any(|s| s.split_whitespace().nth(4) == Some("/mnt"))
    {
        return Err("/mnt ya montado".into());
    }
    let salida = Command::new("/usr/bin/lsblk")
        .args(["-nr", "-o", "TYPE,MOUNTPOINTS", d])
        .output()?;
    let texto = String::from_utf8(salida.stdout)?;
    let mut lineas = texto.lines();
    if !salida.status.success()
        || lineas.next().map(str::trim) != Some("disk")
        || lineas.any(|x| x.trim() != "part")
    {
        return Err("Disco inexistente, montado o con dispositivos activos".into());
    }
    Ok(())
}
fn ejecutar(c: &Config, script: &str) -> Resultado<()> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err("Confirmación interactiva obligatoria".into());
    }
    eprint!(
        "Se BORRARÁ TODO en {}. Escribe la ruta completa del disco: ",
        c.disco
    );
    io::stderr().flush()?;
    let mut linea = String::new();
    io::stdin().read_line(&mut linea)?;
    if linea.trim_end_matches('\n') != c.disco {
        return Err("Cancelado".into());
    }
    comprobar_destino(c)?;
    let status = Command::new("/usr/bin/bash")
        .env_clear()
        .env("PATH", "/usr/bin:/usr/sbin")
        .env("HOME", "/root")
        .env("TERM", "linux")
        .args(["-euo", "pipefail", "-c", script])
        .status()?;
    if !status.success() {
        return Err("Falló la instalación. Revisa los montajes antes de reintentar.".into());
    }
    Ok(())
}
fn main() -> Resultado<()> {
    if env::args()
        .skip(1)
        .any(|arg| matches!(arg.as_str(), "-h" | "--help"))
    {
        println!("{USO}");
        return Ok(());
    }
    let opts = opciones(env::args().skip(1))?;
    let c: Config = if let Some(path) = opts.archivo {
        toml::from_str(&fs::read_to_string(path)?)?
    } else {
        tui::experto()?
    };
    let script = plan(&c)?.join("\n");
    println!(
        "# {}\n{script}",
        if opts.ejecutar {
            "Plan de instalación"
        } else {
            "Simulación: no se ejecutará ningún comando"
        }
    );
    if opts.ejecutar {
        ejecutar(&c, &script)?
    }
    Ok(())
}
#[test]
fn simulacion_por_defecto() {
    let parse = |s: &str| opciones(s.split_whitespace().map(str::to_string));
    assert!(!parse("").unwrap().ejecutar);
    assert!(!parse("--respuestas forja.toml").unwrap().ejecutar);
    assert!(parse("--ejecutar --simular").is_err());
    assert!(parse("--respuestas --ejecutar").is_err());
    assert!(parse("--ejecutar --si").is_err());
    assert!(
        parse("--ejecutar --respuestas forja.toml")
            .unwrap()
            .ejecutar
    );
}
