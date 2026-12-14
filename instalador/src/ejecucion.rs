use crate::{mismo_pc, plan, Config};
use forja_migrar::{autorizar_formateo, detectar_en, rescatar_en, Real};
use serde::Deserialize;
use std::{
    env, fs,
    io::{self, IsTerminal},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Command,
};
type Resultado<T> = Result<T, Box<dyn std::error::Error>>;

fn path_de_confianza(path: &std::ffi::OsStr) -> Resultado<()> {
    let mut contiene_usr_bin = false;
    for dir in env::split_paths(path) {
        if !matches!(
            dir.to_str(),
            Some(
                "/usr/local/bin" | "/usr/local/sbin" | "/usr/bin" | "/usr/sbin" | "/bin" | "/sbin"
            )
        ) {
            return Err("PATH contiene un directorio no confiable. Ejecuta con PATH=/usr/local/bin:/usr/bin".into());
        }
        contiene_usr_bin |= dir == Path::new("/usr/bin");
        let meta = fs::metadata(dir)?;
        if !meta.is_dir() || meta.uid() != 0 || meta.mode() & 0o022 != 0 {
            return Err(
                "PATH contiene un directorio que puede modificar un usuario sin privilegios".into(),
            );
        }
    }
    if !contiene_usr_bin {
        return Err("PATH no incluye /usr/bin".into());
    }
    Ok(())
}

#[derive(Deserialize)]
struct Inventario {
    blockdevices: Vec<Dispositivo>,
}

#[derive(Deserialize)]
struct Dispositivo {
    path: String,
    parttype: Option<String>,
}

fn salida(bin: &str, args: &[&str]) -> Resultado<String> {
    let salida = Command::new(Path::new("/usr/bin").join(bin))
        .args(args)
        .output()?;
    if !salida.status.success() {
        return Err(format!(
            "Fallo de {bin}: {}",
            String::from_utf8_lossy(&salida.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8(salida.stdout)?.trim().to_owned())
}

fn particiones(disco: &str) -> Resultado<Vec<Dispositivo>> {
    let salida = salida("lsblk", &["-Jl", "-o", "PATH,PARTTYPE", disco])?;
    let mut dispositivos = serde_json::from_str::<Inventario>(&salida)?
        .blockdevices
        .into_iter();
    if dispositivos.next().is_none_or(|d| d.path != disco) {
        return Err("El inventario no coincide con el disco elegido".into());
    }
    Ok(dispositivos.collect())
}

fn comprobar_cobertura(partes: &[Dispositivo], origen: &mismo_pc::Detectado) -> Resultado<()> {
    if !partes.iter().any(|p| p.path == origen.dispositivo) {
        return Err("El origen del rescate no está en el disco que se quiere borrar".into());
    }
    for parte in partes {
        if parte.path == origen.dispositivo || origen.home_separado.as_ref() == Some(&parte.path) {
            continue;
        }
        if !matches!(
            parte.parttype.as_deref(),
            Some("c12a7328-f81f-11d2-ba4b-00a0c93ec93b" | "21686148-6449-6e6f-744e-656564454649")
        ) {
            return Err(format!(
                "{} no está cubierta por el rescate; no se borrará el disco",
                parte.path
            )
            .into());
        }
    }
    Ok(())
}

fn comprobar_usb(disco: &str, destino: &Path) -> Resultado<()> {
    let ruta = destino.to_str().ok_or("Ruta del rescate inválida")?;
    let origen = salida("findmnt", &["-n", "-o", "SOURCE", "--target", ruta])?;
    let fs = salida("findmnt", &["-n", "-o", "FSTYPE", "--target", ruta])?;
    if !origen.starts_with("/dev/") || origen.contains('\n') || fs == "btrfs" {
        return Err("El rescate necesita un sistema de archivos de un solo dispositivo USB".into());
    }
    let topologia = salida("lsblk", &["-snrpo", "NAME,TYPE,TRAN", &origen])?;
    let discos: Vec<_> = topologia
        .lines()
        .filter_map(|l| {
            let mut campos = l.split_whitespace();
            let nombre = campos.next()?;
            (campos.next()? == "disk").then(|| (nombre, campos.next()))
        })
        .collect();
    if !matches!(discos.as_slice(), [(otro, Some("usb"))] if *otro != disco) {
        return Err("El destino del rescate debe estar montado en otro disco USB".into());
    }
    Ok(())
}

#[allow(clippy::too_many_lines)] // Comprobaciones previas en orden estricto.
fn preparar(c: &Config) -> Resultado<Option<PathBuf>> {
    let partes = particiones(&c.disco)?;
    if c.estrategia == "borrar" && !c.rescata() {
        if !partes.is_empty()
            || !salida("wipefs", &["--noheadings", "--output", "TYPE", &c.disco])?.is_empty()
        {
            return Err(
                "El disco no está vacío. No se borrará sin un rescate verificado del sistema"
                    .into(),
            );
        }
        return Ok(None);
    }
    if c.sistema_previo.is_empty() && !c.rescata() {
        return Ok(None);
    }
    let origen = if c.sistema_previo.is_empty() {
        &c.rescatar_origen
    } else {
        &c.sistema_previo
    };
    let detectados: Vec<mismo_pc::Detectado> = detectar_en(&Real)?
        .iter()
        .map(|s| serde_json::from_value(s.json()))
        .collect::<Result<_, _>>()?;
    let sistema = detectados
        .iter()
        .find(|s| &s.dispositivo == origen)
        .ok_or("El sistema elegido ya no está disponible. No se modificó el disco")?;
    if !c.sistema_uuid.is_empty() && c.sistema_uuid != sistema.uuid {
        return Err("El dispositivo cambió desde la detección. No se modificó el disco".into());
    }
    if c.estrategia == "reutilizar_home" {
        if sistema.home_separado.as_deref() != Some(&c.home_existente)
            || !sistema.usuarios.contains(&c.usuario)
        {
            return Err("El /home debe corresponder al sistema elegido y el usuario debe existir en esa partición".into());
        }
        if salida(
            "lsblk",
            &["-dnro", "TYPE,RO,MOUNTPOINTS", &c.home_existente],
        )? != "part 0"
        {
            return Err("El /home debe ser una partición desmontada con escritura".into());
        }
    }
    if c.estrategia != "borrar" && !c.rescata() {
        return Ok(None);
    }
    if c.rescatar_origen != *origen || sistema.uuid.is_empty() {
        return Err("El rescate no coincide con el sistema que se quiere borrar".into());
    }
    if c.estrategia == "borrar" {
        comprobar_cobertura(&partes, sistema)?;
    } else {
        let cubiertas = [Some(origen), sistema.home_separado.as_ref()];
        if let Some(fuera) = crate::particiones::tocadas_con_datos(c)
            .iter()
            .find(|r| !cubiertas.contains(&Some(*r)))
        {
            return Err(format!(
                "{fuera} tiene datos fuera del rescate; no se modificará el disco"
            )
            .into());
        }
        if !partes.iter().any(|p| p.path == *origen) {
            return Err("El origen del rescate no está en el disco elegido".into());
        }
    }
    if c.estrategia == "borrar"
        && detectados.iter().any(|otro| {
            otro.dispositivo != *origen
                && partes.iter().any(|p| {
                    p.path == otro.dispositivo || otro.home_separado.as_deref() == Some(&p.path)
                })
        })
    {
        return Err("El disco contiene otro sistema o su /home; no se borrará".into());
    }
    let destino = Path::new(&c.rescatar_destino).canonicalize()?;
    comprobar_usb(&c.disco, &destino)?;
    let mut copia = rescatar_en(&Real, origen, &destino, false)?;
    salida(
        "sync",
        &[
            "-f",
            "--",
            destino.to_str().ok_or("Ruta del rescate inválida")?,
        ],
    )?;
    comprobar_usb(&c.disco, &destino)?;
    let metadata: serde_json::Value =
        serde_json::from_slice(&fs::read(destino.join("rescate.json"))?)?;
    if metadata["origen"].as_str() != Some(origen)
        || metadata["uuid"].as_str() != Some(&sistema.uuid)
        || metadata["home_separado"].as_str() != sistema.home_separado.as_deref()
    {
        return Err(
            "El rescate no coincide con el inventario detectado; no se borrará el disco".into(),
        );
    }
    if let Some(omision) = copia
        .omitidos
        .iter()
        .find(|e| !e.starts_with("No regular: "))
    {
        return Err(format!(
            "El rescate no pudo leer todos los datos previstos: {omision}. No se borrará el disco"
        )
        .into());
    }
    let permiso = autorizar_formateo(&mut copia, origen)?;
    if permiso.particion != *origen {
        return Err("El permiso no coincide con la partición que se quiere borrar".into());
    }
    Ok(Some(destino))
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
    if c.estrategia != "borrar" && !Path::new("/sys/firmware/efi/efivars").is_dir() {
        return Err("Arranca el medio live en UEFI para conservar las particiones".into());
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
        .args(["-nr", "-o", "TYPE,RO,MOUNTPOINTS", d])
        .output()?;
    let texto = String::from_utf8(salida.stdout)?;
    let mut lineas = texto.lines();
    if !salida.status.success()
        || lineas.next().map(str::trim) != Some("disk 0")
        || lineas.any(|x| x.trim() != "part 0")
    {
        return Err("Disco inexistente, montado o con dispositivos activos".into());
    }
    Ok(())
}
/// Único punto de ejecución de ambos asistentes. Nunca acepta scripts externos.
///
/// # Errors
///
/// Falla si la confirmación no coincide con el disco, la configuración es inválida,
/// la preparación del rescate no se verifica o el plan termina con error.
pub fn ejecutar_confirmado(c: &Config, confirmacion: &str) -> Resultado<()> {
    if confirmacion != c.disco || !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err("Confirmación incorrecta o sin terminal para contraseñas".into());
    }
    let script = plan(c)?.join("\n");
    ejecutar(c, &script, None)
}

/// Preferencias privadas del asistente. La clave no se serializa ni se pasa en argv.
#[cfg(feature = "gui")]
pub struct Cuenta<'a> {
    pub nombre: &'a str,
    pub equipo: &'a str,
    pub teclado: &'a str,
    pub automatico: bool,
    pub clave: &'a str,
}

/// Genera las mismas órdenes que se van a ejecutar, sin incluir secretos.
/// # Errors
/// Rechaza identificadores no válidos y configuraciones incompatibles.
#[cfg(feature = "gui")]
pub fn plan_gui(c: &Config, cuenta: &Cuenta<'_>) -> Result<Vec<String>, &'static str> {
    let Cuenta {
        nombre,
        equipo,
        teclado,
        automatico,
        ..
    } = *cuenta;
    if nombre.trim().is_empty()
        || nombre.len() > 100
        || nombre
            .chars()
            .any(|x| x.is_control() || ":,\"'".contains(x))
    {
        return Err("Escribe tu nombre sin comillas, comas ni dos puntos.");
    }
    if equipo.is_empty()
        || equipo.len() > 63
        || equipo.starts_with('-')
        || equipo.ends_with('-')
        || !equipo
            .bytes()
            .all(|x| x.is_ascii_alphanumeric() || x == b'-')
    {
        return Err("Equipo: usa letras, números y guiones interiores (máximo 63).");
    }
    let xkb = match teclado {
        "la-latin1" => "latam",
        "es" => "es",
        "us" => "us",
        _ => return Err("Teclado no admitido"),
    };
    if c.paquetes_excluir.iter().any(|p| p == "sudo") {
        return Err("La cuenta administradora necesita sudo.");
    }
    let mut config = c.clone();
    config.paquetes_extra.push("sudo".into());
    let mut pasos = plan(&config)?;
    let usuario = &c.usuario;
    let posicion = pasos
        .iter()
        .position(|p| p == &format!("arch-chroot /mnt passwd {usuario}"))
        .ok_or("Falta el alta de cuenta")?;
    if pasos.get(posicion + 1).map(String::as_str) != Some("arch-chroot /mnt passwd root") {
        return Err("Plan de cuentas incompatible");
    }
    pasos.splice(posicion..=posicion+1,[
        format!("arch-chroot /mnt usermod -c '{nombre}' {usuario}"),
        format!(r#"printf '%s:%s\n' '{usuario}' "$forja_clave" | arch-chroot /mnt chpasswd"#),
        "unset forja_clave".into(),
        "arch-chroot /mnt passwd -l root".into(),
        "install -d -m755 /mnt/etc/sudoers.d && install -m440 /dev/null /mnt/etc/sudoers.d/10-forja-wheel".into(),
        "echo '%wheel ALL=(ALL:ALL) ALL' > /mnt/etc/sudoers.d/10-forja-wheel".into(),
        format!("echo '{equipo}' > /mnt/etc/hostname"),
        format!("echo KEYMAP={teclado} > /mnt/etc/vconsole.conf"),
        format!(r#"mkdir -p /mnt/etc/X11/xorg.conf.d
cat > /mnt/etc/X11/xorg.conf.d/00-keyboard.conf <<'TECLADO'
Section "InputClass"
 Identifier "teclado"
 MatchIsKeyboard "on"
 Option "XkbLayout" "{xkb}"
EndSection
TECLADO"#),
    ]);
    pasos.insert(0, "exec 2>&1\nIFS= read -r forja_clave".into());
    for paso in &mut pasos {
        if paso.starts_with("cryptsetup luksFormat ") || paso.starts_with("cryptsetup open ") {
            *paso = format!(r#"printf '%s' "$forja_clave" | {paso} --key-file - --batch-mode"#);
        }
    }
    let fin = pasos
        .iter()
        .position(|p| p == "umount -R /mnt")
        .ok_or("Falta el desmontaje")?;
    if automatico {
        let motor = crate::motores::CATALOGO
            .get(&c.motor)
            .ok_or("El inicio automático necesita escritorio")?;
        pasos.insert(
            fin,
            format!(
                r#"cat >> /mnt/etc/greetd/config.toml <<'INICIO'
[initial_session]
command = {:?}
user = "{usuario}"
INICIO"#,
                motor.sesion
            ),
        );
    }
    if c.esquema == "btrfs" {
        pasos.insert(
            fin + usize::from(automatico),
            "btrfs subvolume snapshot -r /mnt /mnt/.forja-inicial".into(),
        );
    }
    Ok(pasos)
}

/// Instala desde la GUI con las mismas comprobaciones de rescate que la TUI.
/// # Errors
/// Falla antes de ejecutar si la cuenta o la confirmación no son válidas.
#[cfg(feature = "gui")]
pub fn ejecutar_gui(
    c: &Config,
    confirmacion: &str,
    cuenta: &Cuenta<'_>,
    registro: &std::sync::mpsc::Sender<String>,
) -> Resultado<()> {
    if confirmacion != c.disco
        || cuenta.clave.chars().count() < 8
        || cuenta.clave.len() > 512
        || cuenta.clave.chars().any(char::is_control)
    {
        return Err("Confirmación o contraseña inválida".into());
    }
    let script = plan_gui(c, cuenta)?.join("\n");
    ejecutar(c, &script, Some((cuenta.clave, registro)))
}

fn ejecutar(
    c: &Config,
    script: &str,
    gui: Option<(&str, &std::sync::mpsc::Sender<String>)>,
) -> Resultado<()> {
    use std::io::{BufRead, Write};
    use std::process::Stdio;
    comprobar_destino(c)?;
    path_de_confianza(&env::var_os("PATH").ok_or("PATH no está definido")?)?;
    let rescate = preparar(c)?;
    comprobar_destino(c)?;
    let mut comando = Command::new("/usr/bin/bash");
    comando
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/usr/sbin")
        .env("HOME", "/root")
        .env("TERM", "linux")
        .args(["-euo", "pipefail", "-c", script, "forja-install"])
        .arg(rescate.as_deref().unwrap_or_else(|| Path::new("")));
    let status = if let Some((clave, registro)) = gui {
        let mut hijo = comando
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        writeln!(hijo.stdin.take().ok_or("Falta entrada privada")?, "{clave}")?;
        let salida = hijo.stdout.take().ok_or("Falta salida")?;
        for linea in io::BufReader::new(salida).split(b'\n').flatten() {
            let _ = registro.send(String::from_utf8_lossy(&linea).replace(clave, "***"));
        }
        hijo.wait()?
    } else {
        comando.status()?
    };
    if !status.success() {
        return Err("Falló la instalación. Revisa los montajes antes de reintentar.".into());
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_path_privilegiado_rechaza_directorios_del_usuario() {
        for path in [
            "/tmp:/usr/bin",
            ":/usr/bin",
            "/usr/bin:.",
            "/usr/bin:/home/ana/bin",
        ] {
            assert!(path_de_confianza(std::ffi::OsStr::new(path)).is_err());
        }
        assert!(path_de_confianza(std::ffi::OsStr::new("/usr/bin")).is_ok());
    }

    #[test]
    fn el_guion_no_alcanza_el_borrado_sin_verificacion() {
        let mut c: Config = toml::from_str(include_str!("../forja.ejemplo.toml")).unwrap();
        c.perfiles.clear();
        c.rescatar_origen = "/dev/vda2".into();
        c.rescatar_destino = "/run/media/usb/rescate".into();
        let plan = plan(&c).unwrap();
        let fin = plan
            .iter()
            .position(|linea| linea.starts_with("sgdisk --zap-all"))
            .unwrap();
        let guion = format!("forja-tweaks() {{ :; }}\nforja-app() {{ :; }}\nforja-migrar() {{ [[ $1 == verificar && $2 == /copia-correcta ]]; }}\nsgdisk() {{ printf 'borrado simulado'; }}\n{}", plan[..=fin].join("\n"));
        for (ruta, esperado) in [
            ("", false),
            ("/copia-danada", false),
            ("/copia-correcta", true),
        ] {
            let r = Command::new("/usr/bin/bash")
                .env_clear()
                .args(["-euo", "pipefail", "-c", &guion, "forja-prueba", ruta])
                .output()
                .unwrap();
            assert_eq!(r.status.success(), esperado);
            assert_eq!(r.stdout == b"borrado simulado", esperado);
        }
    }

    #[test]
    fn el_rescate_solo_autoriza_su_disco_y_sus_particiones() {
        let sistemas = mismo_pc::parsear(
            r#"[{"dispositivo":"/dev/vda2","uuid":"1234","home_separado":"/dev/vda3"}]"#,
        )
        .unwrap();
        let sistema = &sistemas[0];
        let parte = |ruta: &str, tipo: Option<&str>| Dispositivo {
            path: ruta.into(),
            parttype: tipo.map(str::to_owned),
        };
        let mut partes = vec![
            parte("/dev/vda1", Some("c12a7328-f81f-11d2-ba4b-00a0c93ec93b")),
            parte("/dev/vda2", None),
            parte("/dev/vda3", None),
        ];
        assert!(comprobar_cobertura(&partes, sistema).is_ok());
        assert!(comprobar_cobertura(&[parte("/dev/vdaa2", None)], sistema).is_err());
        partes.push(parte("/dev/vda4", None));
        assert!(comprobar_cobertura(&partes, sistema)
            .unwrap_err()
            .to_string()
            .contains("/dev/vda4"));
    }
}
