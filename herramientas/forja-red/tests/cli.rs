//! Pruebas de integración de la interfaz pública.

use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};
struct Root(PathBuf);
impl Drop for Root {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
impl Root {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let r = Self(std::env::temp_dir().join(format!(
            "forja-red-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )));
        fs::create_dir(&r.0).unwrap();
        r.put("run/forja-red/rutas","default via 192.168.0.1 dev eth0 proto dhcp src 192.168.0.2 metric 100\ndefault via 10.0.0.1 dev wlan0 metric 600\n");
        r.put(
            "run/forja-red/direcciones",
            "3: wlan0 inet 10.0.0.2/24 scope global wlan0\n",
        );
        for iface in ["eth0", "wlan0"] {
            r.put(&format!("sys/class/net/{iface}/operstate"), "up\n");
            r.put(&format!("run/forja-red/salud/{iface}"), "ok");
        }
        r
    }
    fn put(&self, name: &str, data: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }
    fn get(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }
    fn run(&self, args: &str, success: bool) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_forja-red"))
            .args(args.split_whitespace())
            .arg("--raiz")
            .arg(&self.0)
            .env("PATH", &self.0)
            .output()
            .unwrap();
        assert_eq!(
            out.status.success(),
            success,
            "{args}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
}
#[test]
fn estado_y_simulacion() {
    let r = Root::new();
    let s = r.run("estado", true);
    assert!(s.contains("wlan0 10.0.0.2 vía 10.0.0.1 activa"));
    let s = r.run("configurar eth0:3 wlan0 --simular", true);
    assert!(s.contains(
        "nexthop via 192.168.0.1 dev eth0 weight 3 onlink nexthop via 10.0.0.1 dev wlan0 weight 1"
    ));
    assert!(s.contains("from 10.0.0.2/32 lookup 30102"));
    assert!(!r.0.join("etc").exists());
    assert!(!r.0.join("run/forja-red/acciones").exists());
}
#[test]
fn modos_y_reversion() {
    let r = Root::new();
    r.run("configurar wlan0,eth0 --modo respaldo", true);
    let a = r.get("run/forja-red/activo");
    assert!(a.contains("dev wlan0 onlink metric 100"));
    assert!(a.contains("dev eth0 onlink metric 101"));
    r.run("configurar --todas --modo mptcp", true);
    assert!(r
        .get("etc/systemd/system/forja-red.service")
        .contains("mptcpd.service"));
    assert!(r
        .get("run/forja-red/activo")
        .contains("endpoint add 10.0.0.2 dev wlan0 id 201 subflow"));
    r.run("quitar", true);
    let log = r.get("run/forja-red/acciones");
    assert!(log.contains("endpoint del id 201"));
    assert!(log.contains("rule del priority 30099 lookup 30100"));
    assert!(!log.contains("flush"));
    assert!(!r.0.join("etc/forja-red/config").exists());
    assert!(!r.0.join("etc/systemd/system/forja-red.timer").exists());
    r.run("quitar", true);
    assert_eq!(log, r.get("run/forja-red/acciones"));
}
#[test]
fn sondeo_y_recuperacion() {
    let r = Root::new();
    r.run("configurar --todas", true);
    let log = r.get("run/forja-red/acciones");
    r.run("sondear", true);
    assert_eq!(log, r.get("run/forja-red/acciones"));
    r.put("run/forja-red/salud/eth0", "fallo");
    r.run("sondear", true);
    let a = r.get("run/forja-red/activo");
    assert!(!a.contains("eth0"));
    assert!(a.contains("wlan0"));
    r.put("sys/class/net/wlan0/operstate", "down");
    r.run("sondear", true);
    assert_eq!(r.get("run/forja-red/activo"), "");
    r.put("run/forja-red/salud/eth0", "ok");
    r.run("sondear", true);
    assert!(r.get("run/forja-red/activo").contains("eth0"));
}
#[test]
fn rechaza_sin_mutar() {
    let r = Root::new();
    for args in [
        "eth0:0",
        "eth0:257",
        "eth0 eth0",
        "--todas wlan0",
        "--todas --modo otro",
        "usb0",
        "../eth0",
    ] {
        r.run(&format!("configurar {args}"), false);
    }
    assert!(!r.0.join("run/forja-red/acciones").exists());
}

#[test]
fn la_seleccion_persiste_al_desaparecer_una_ruta() {
    let r = Root::new();
    let routes = r.get("run/forja-red/rutas");
    r.run("configurar eth0:4", true);
    r.put("run/forja-red/rutas", routes.lines().nth(1).unwrap());
    r.run("sondear", true);
    assert_eq!(r.get("run/forja-red/activo"), "");
    r.put("run/forja-red/rutas", &routes);
    r.run("sondear", true);
    let restored = r.get("run/forja-red/activo");
    assert!(restored.contains("eth0 weight 4"));
    assert!(!restored.contains("wlan0"));
    let log = r.get("run/forja-red/acciones");
    assert!(r.run("quitar --simular", true).contains("route del"));
    assert_eq!(r.get("run/forja-red/acciones"), log);
    assert_eq!(r.get("run/forja-red/activo"), restored);
}

#[test]
fn conserva_unidades_ajenas() {
    let r = Root::new();
    let unit = "etc/systemd/system/forja-red.service";
    r.put(unit, "externa");
    r.run("configurar --todas", false);
    r.run("quitar", true);
    assert_eq!(r.get(unit), "externa");
    assert!(!r.0.join("run/forja-red/acciones").exists());
}

#[test]
fn no_sigue_temporales_ni_enlaces_de_prueba() {
    use std::os::unix::fs::symlink;
    let r = Root::new();
    r.put("testigo", "intacto");
    let testigo = r.0.join("testigo");
    symlink(&testigo, r.0.join("run/forja-red/activo.nuevo")).unwrap();
    r.run("configurar eth0 wlan0", true);
    assert_eq!(r.get("testigo"), "intacto");
    let log = r.0.join("run/forja-red/acciones");
    fs::remove_file(&log).unwrap();
    symlink(&testigo, log).unwrap();
    r.run("quitar", false);
    assert_eq!(r.get("testigo"), "intacto");
}

#[test]
fn rechaza_directorio_de_configuracion_enlazado() {
    let r = Root::new();
    fs::create_dir(r.0.join("otro")).unwrap();
    std::os::unix::fs::symlink(r.0.join("otro"), r.0.join("etc")).unwrap();
    r.run("configurar eth0 wlan0", false);
    assert!(!r.0.join("otro/forja-red/config").exists());
}
#[test]
fn sondear_espera_el_cerrojo_del_temporizador() {
    let r = Root::new();
    r.run("configurar --todas", true);
    let dir = r.0.join("run/forja-red");
    let lock = fs::File::open(&dir).unwrap();
    lock.lock().unwrap();
    let ocupado = Command::new(env!("CARGO_BIN_EXE_forja-red"))
        .args(["sondear", "--raiz"])
        .arg(&r.0)
        .env("PATH", &r.0)
        .env("FORJA_RED_ESPERA", "1")
        .output()
        .unwrap();
    assert!(!ocupado.status.success());
    let err = String::from_utf8_lossy(&ocupado.stderr);
    assert!(err.contains("otra instancia"), "{err}");
    assert!(!err.contains("would block"), "{err}");
    let hijo = Command::new(env!("CARGO_BIN_EXE_forja-red"))
        .args(["sondear", "--raiz"])
        .arg(&r.0)
        .env("PATH", &r.0)
        .env("FORJA_RED_ESPERA", "20")
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    lock.unlock().unwrap();
    assert!(hijo.wait_with_output().unwrap().status.success());
}
