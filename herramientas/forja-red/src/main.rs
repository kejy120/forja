//! Agregación de enlaces de red con balanceo, respaldo o MPTCP.

use std::{env, fs, io::Write, net::Ipv4Addr, path::PathBuf, process::Command};
use std::{fmt::Write as _, os::unix::fs::OpenOptionsExt};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const HELP:&str="forja-red estado | configurar (--todas | INTERFAZ[:PESO]...) [--modo balanceo|respaldo|mptcp] | quitar | sondear\nOpciones: [--raiz DIR] [--simular]";
struct Host {
    root: Option<PathBuf>,
    dry: bool,
}
impl Host {
    fn path(&self, name: &str) -> Result<PathBuf> {
        let mut path = self.root.clone().unwrap_or_else(|| PathBuf::from("/"));
        for part in std::path::Path::new(name).components() {
            let std::path::Component::Normal(part) = part else {
                return Err("Ruta de red no válida".into());
            };
            path.push(part);
            // En el sistema real las interfaces de sysfs son enlaces del núcleo.
            if (self.root.is_some() || !name.starts_with("sys/")) && path.is_symlink() {
                return Err(format!("Enlace no permitido: {}", path.display()).into());
            }
        }
        Ok(path)
    }
    fn read(&self, name: &str) -> Result<String> {
        Ok(fs::read_to_string(self.path(name)?)?)
    }
    fn write(&self, name: &str, data: &str) -> Result<()> {
        if self.dry {
            println!("escribir {name}: {data}");
            return Ok(());
        }
        let path = self.path(name)?;
        fs::create_dir_all(path.parent().unwrap())?;
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        tmp.write_all(data.as_bytes())?;
        tmp.persist(path)?;
        Ok(())
    }
    fn query(&self, fixture: &str, args: &str) -> Result<String> {
        if self.root.is_some() {
            return self.read(&format!("run/forja-red/{fixture}"));
        }
        let out = Command::new("ip").args(args.split_whitespace()).output()?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).to_string().into());
        }
        Ok(String::from_utf8(out.stdout)?)
    }
    fn run(&self, line: &str) -> Result<()> {
        if self.dry {
            println!("{line}");
            return Ok(());
        }
        if self.root.is_some() {
            let log = self.path("run/forja-red/acciones")?;
            fs::create_dir_all(log.parent().unwrap())?;
            writeln!(
                fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .mode(0o600)
                    .custom_flags(i32::try_from(rustix::fs::OFlags::NOFOLLOW.bits())?)
                    .open(log)?,
                "{line}"
            )?;
            return Ok(());
        }
        let mut args = line.split_whitespace();
        let exe = args.next().ok_or("orden vacía")?;
        let out = Command::new(exe).args(args).env("LC_ALL", "C").output()?;
        if !out.status.success() {
            let msg = String::from_utf8_lossy(&out.stderr);
            if line.contains(" del ")
                && [
                    "No such process",
                    "No such file or directory",
                    "No such device",
                    "Cannot find device",
                ]
                .iter()
                .any(|s| msg.contains(s))
            {
                return Ok(());
            }
            return Err(format!("{line}: {msg}").into());
        }
        Ok(())
    }
}
#[derive(Clone)]
struct Link {
    name: String,
    gw: Ipv4Addr,
    src: Ipv4Addr,
    weight: u16,
    up: bool,
}
fn valid(name: &str) -> bool {
    (1..=15).contains(&name.len())
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|x| x.is_ascii_alphanumeric() || b"_.-".contains(&x))
}
fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let mut words = line.split_whitespace();
    words.find(|s| *s == key)?;
    words.next()
}
fn detect(h: &Host) -> Result<Vec<Link>> {
    let routes = h.query("rutas", "-4 route show table main default")?;
    let mut links = Vec::new();
    for line in routes.lines().filter(|l| l.starts_with("default ")) {
        let (Some(name), Some(gw)) = (field(line, "dev"), field(line, "via")) else {
            continue;
        };
        if !valid(name) || links.iter().any(|l: &Link| l.name == name) {
            continue;
        }
        let src = if let Some(ip) = field(line, "src") {
            ip.parse()?
        } else {
            let addr = h.query("direcciones", "-o -4 addr show scope global")?;
            let Some(ip) = addr
                .lines()
                .find(|l| l.split_whitespace().nth(1) == Some(name))
                .and_then(|l| field(l, "inet"))
            else {
                continue;
            };
            ip.split('/').next().unwrap().parse()?
        };
        let state = h
            .read(&format!("sys/class/net/{name}/operstate"))
            .unwrap_or_default();
        links.push(Link {
            name: name.into(),
            gw: gw.parse()?,
            src,
            weight: 1,
            up: !line.split_whitespace().any(|w| w == "linkdown")
                && matches!(state.trim(), "up" | "unknown"),
        });
    }
    Ok(links)
}
const CFG: &str = "etc/forja-red/config";
const ACTIVE: &str = "run/forja-red/activo";
const SERVICE: &str = "etc/systemd/system/forja-red.service";
const TIMER: &str = "etc/systemd/system/forja-red.timer";
const TIMER_BODY:&str="[Unit]\nDescription=Sondeo de enlaces de Forja\n[Timer]\nOnBootSec=10s\nOnUnitInactiveSec=30s\n[Install]\nWantedBy=timers.target\n";
fn select(all: &[Link], names: &[&str], strict: bool) -> Result<Vec<Link>> {
    if names == ["--todas"] {
        return Ok(all.to_vec());
    }
    if names.is_empty() {
        return Err(HELP.into());
    }
    let mut links = Vec::new();
    let mut seen = Vec::new();
    for arg in names.iter().flat_map(|s| s.split(',')) {
        let (name, weight) = arg.split_once(':').unwrap_or((arg, "1"));
        let weight = weight.parse()?;
        if !valid(name) || seen.contains(&name) || !(1..=256).contains(&weight) {
            return Err(format!("Interfaz o peso no válido: {arg}").into());
        }
        seen.push(name);
        if let Some(mut l) = all.iter().find(|l| l.name == name).cloned() {
            l.weight = weight;
            links.push(l);
        } else if strict {
            return Err(format!("Sin ruta IPv4: {name}").into());
        }
    }
    Ok(links)
}
// La tabla main conserva las rutas locales, VPN y de NetworkManager. Solo
// interceptamos la ruta por defecto, sin reemplazar las entradas del sistema.
fn plan(mode: &str, links: &[Link]) -> Result<Vec<String>> {
    if !matches!(mode, "balanceo" | "respaldo" | "mptcp") {
        return Err(HELP.into());
    }
    if links.len() > 32 {
        return Err("Máximo 32 enlaces".into());
    }
    if links.is_empty() {
        return Ok(vec![]);
    }
    let mut cmds = vec!["ip -4 rule add priority 30000 lookup main suppress_prefixlength 0".into()];
    let mut ecmp = String::from("ip -4 route add table 30100 default");
    for (i, l) in links.iter().enumerate() {
        let table = 30101 + i;
        let via = format!("via {} dev {} onlink", l.gw, l.name);
        cmds.push(format!(
            "ip -4 route add table {table} default {via} src {}",
            l.src
        ));
        cmds.push(format!(
            "ip -4 rule add priority {} from {}/32 lookup {table}",
            30001 + i,
            l.src
        ));
        if mode == "mptcp" {
            cmds.push(format!(
                "ip mptcp endpoint add {} dev {} id {} subflow",
                l.src,
                l.name,
                200 + i
            ));
        }
        if mode == "balanceo" {
            write!(
                ecmp,
                " nexthop via {} dev {} weight {} onlink",
                l.gw, l.name, l.weight
            )?;
        } else {
            cmds.push(format!(
                "ip -4 route add table 30100 default {via} metric {}",
                100 + i
            ));
        }
    }
    if mode == "balanceo" {
        cmds.push(ecmp);
    }
    cmds.push("ip -4 rule add priority 30099 lookup 30100".into());
    Ok(cmds)
}
fn undo(cmd: &str) -> Result<String> {
    if cmd.starts_with("ip mptcp endpoint add ") {
        let id = field(cmd, "id").ok_or("Falta id")?.parse::<u8>()?;
        return Ok(format!("ip mptcp endpoint del id {id}"));
    }
    if !cmd.starts_with("ip -4 route add ") && !cmd.starts_with("ip -4 rule add ") {
        return Err("Registro de red dañado".into());
    }
    // Al desconectar un dispositivo el núcleo puede haber retirado un nexthop.
    if cmd.contains(" nexthop ") {
        return Ok("ip -4 route del table 30100 default".into());
    }
    Ok(cmd.replacen(" add ", " del ", 1))
}
fn reconcile(h: &Host, wanted: Vec<String>) -> Result<()> {
    let mut current = if h.path(ACTIVE)?.try_exists()? {
        h.read(ACTIVE)?.lines().map(str::to_owned).collect()
    } else {
        Vec::new()
    };
    if current == wanted {
        return Ok(());
    }
    while let Some(cmd) = current.last() {
        h.run(&undo(cmd)?)?;
        current.pop();
        h.write(ACTIVE, &current.join("\n"))?;
    }
    for cmd in wanted {
        if let Err(err) = h.run(&cmd) {
            if !current.is_empty() {
                reconcile(h, vec![])?;
            }
            return Err(err);
        }
        current.push(cmd);
        h.write(ACTIVE, &current.join("\n"))?;
    }
    Ok(())
}
fn install(h: &Host, mode: &str, names: &[&str]) -> Result<()> {
    let daemon = if mode == "mptcp" {
        "Wants=mptcpd.service\nAfter=mptcpd.service\n"
    } else {
        ""
    };
    h.write(CFG, &format!("{mode} {}\n", names.join(" ")))?;
    h.write(SERVICE,&format!("[Unit]\nDescription=Comprobar salidas IPv4 de Forja\nAfter=network-online.target\n{daemon}[Service]\nType=oneshot\nExecStart=/usr/local/bin/forja-red sondear\nTimeoutStartSec=180\n"))?;
    h.write(TIMER, TIMER_BODY)?;
    h.run("systemctl daemon-reload")?;
    h.run("systemctl enable --now forja-red.timer")
}
fn healthy(h: &Host, l: &Link) -> Result<bool> {
    if !l.up {
        return Ok(false);
    }
    if h.root.is_some() {
        return Ok(h.read(&format!("run/forja-red/salud/{}", l.name))?.trim() == "ok");
    }
    for target in ["1.1.1.1", "9.9.9.9"] {
        if Command::new("ping")
            .args(["-4", "-n", "-c", "1", "-W", "2", "-I", &l.name, target])
            .output()?
            .status
            .success()
        {
            return Ok(true);
        }
    }
    Ok(false)
}
fn remove(h: &Host) -> Result<()> {
    let timer = h.path(TIMER)?.try_exists()?;
    if timer {
        h.run("systemctl disable --now forja-red.timer")?;
    }
    reconcile(h, vec![])?;
    for name in [ACTIVE, CFG, TIMER, SERVICE] {
        if h.path(name)?.try_exists()? {
            if h.dry {
                println!("eliminar {name}");
            } else {
                fs::remove_file(h.path(name)?)?;
            }
        }
    }
    if timer {
        h.run("systemctl daemon-reload")?;
    }
    Ok(())
}
fn execute() -> Result<()> {
    let mut args = env::args().skip(1);
    let action = args.next().ok_or(HELP)?;
    let mut h = Host {
        root: None,
        dry: false,
    };
    let mut mode = None;
    let mut names = vec![];
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--raiz" => {
                let dir = PathBuf::from(args.next().ok_or(HELP)?).canonicalize()?;
                if dir == std::path::Path::new("/") || !dir.is_dir() {
                    return Err("Raíz de pruebas no válida".into());
                }
                h.root = Some(dir);
            }
            "--simular" => h.dry = true,
            "--modo" if action == "configurar" => mode = Some(args.next().ok_or(HELP)?),
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            _ if action == "configurar" => names.push(arg),
            _ => return Err(HELP.into()),
        }
    }
    match action.as_str() {
        "--help" | "-h" => {
            println!("{HELP}");
            return Ok(());
        }
        "estado" => {
            for l in detect(&h)? {
                println!(
                    "{} {} vía {} {}",
                    l.name,
                    l.src,
                    l.gw,
                    if l.up { "activa" } else { "caída" }
                );
            }
            return Ok(());
        }
        "configurar" | "sondear" | "quitar" => (),
        _ => return Err(HELP.into()),
    }
    let _lock = if h.dry {
        None
    } else {
        let dir = h.path("run/forja-red")?;
        fs::create_dir_all(&dir)?;
        let lock = fs::File::open(dir)?;
        esperar_cerrojo(&lock)?;
        Some(lock)
    };
    if action == "quitar" {
        if !h.path(CFG)?.try_exists()? {
            return reconcile(&h, vec![]);
        }
        return remove(&h);
    }
    let probing = action == "sondear";
    if probing {
        let config = h.read(CFG)?;
        let mut words = config.split_whitespace();
        mode = Some(words.next().ok_or(HELP)?.into());
        names = words.map(str::to_owned).collect();
    }
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let mode = mode.as_deref().unwrap_or("balanceo");
    let mut links = vec![];
    for l in select(&detect(&h)?, &names, !probing)? {
        if l.up && (!probing || h.dry || healthy(&h, &l)?) {
            links.push(l);
        }
    }
    if !probing && links.is_empty() {
        return Err("Sin enlaces activos con ruta IPv4".into());
    }
    let cmds = plan(mode, &links)?;
    let first = !h.path(CFG)?.try_exists()?;
    if first && (h.path(SERVICE)?.try_exists()? || h.path(TIMER)?.try_exists()?) {
        return Err("Ya existen unidades forja-red sin configuración propia".into());
    }
    reconcile(&h, cmds)?;
    if !probing {
        if let Err(err) = install(&h, mode, &names) {
            if first {
                reconcile(&h, vec![])?;
                remove(&h)?;
            }
            return Err(err);
        }
    }
    Ok(())
}
/// Espera el cerrojo (lo puede tener `forja-red.timer`) hasta un límite.
fn esperar_cerrojo(lock: &fs::File) -> Result<()> {
    let limite = env::var("FORJA_RED_ESPERA")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30u64);
    let fin = std::time::Instant::now() + std::time::Duration::from_secs(limite);
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(()),
            Err(fs::TryLockError::WouldBlock) if std::time::Instant::now() < fin => {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(format!(
                    "otra instancia de forja-red (p. ej. forja-red.timer) sigue en curso tras {limite} s; reintenta en unos segundos"
                )
                .into())
            }
            Err(fs::TryLockError::Error(e)) => return Err(e.into()),
        }
    }
}
fn main() {
    if let Err(e) = execute() {
        eprintln!("forja-red: {e}");
        std::process::exit(1)
    }
}
