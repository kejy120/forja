use crate::{plan, Config};
use std::{
    fs,
    io::{self, IsTerminal},
    path::Path,
    process::Command,
};
type Resultado<T> = Result<T, Box<dyn std::error::Error>>;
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
/// Único punto de ejecución de ambos asistentes. Nunca acepta scripts externos.
pub fn ejecutar_confirmado(c: &Config, confirmacion: &str) -> Resultado<()> {
    if confirmacion != c.disco || !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err("Confirmación incorrecta o sin terminal para contraseñas".into());
    }
    let script = plan(c)?.join("\n");
    comprobar_destino(c)?;
    let status = Command::new("/usr/bin/bash")
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/usr/sbin")
        .env("HOME", "/root")
        .env("TERM", "linux")
        .args(["-euo", "pipefail", "-c", &script])
        .status()?;
    if !status.success() {
        return Err("Falló la instalación. Revisa los montajes antes de reintentar.".into());
    }
    Ok(())
}
