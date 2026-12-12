use crate::android::*;
use crate::sistema::{Entorno, Orden};
use anyhow::{bail, Result};
use std::collections::HashMap;

#[derive(Default)]
struct Doble {
    vars: HashMap<String, String>,
    archivos: HashMap<String, String>,
    programas: Vec<&'static str>,
    respuestas: HashMap<String, String>,
    hechas: Vec<String>,
    root: bool,
    falla: Vec<&'static str>,
}

impl Entorno for Doble {
    fn consultar(&mut self, o: &Orden) -> Option<String> {
        if o.0[0] == "sh" && o.0[2].starts_with("command -v ") {
            let p = o.0[4].as_str();
            return self.programas.contains(&p).then(String::new);
        }
        self.respuestas.get(&o.to_string()).cloned()
    }
    fn ejecutar(&mut self, o: &Orden) -> Result<()> {
        let s = o.to_string();
        self.hechas.push(s.clone());
        if self.falla.iter().any(|f| s.contains(f)) {
            bail!("falla simulada");
        }
        if s.contains("waydroid init") {
            let tipo = if s.contains("GAPPS") {
                "GAPPS"
            } else {
                "VANILLA"
            };
            self.archivos
                .insert(CFG.into(), format!("[waydroid]\nsystem_type = {tipo}\n"));
        }
        Ok(())
    }
    fn var(&self, n: &str) -> Option<String> {
        self.vars.get(n).cloned()
    }
    fn leer(&self, r: &str) -> Option<String> {
        self.archivos.get(r).cloned()
    }
    fn es_root(&self) -> bool {
        self.root
    }
    fn escribir_sistema(&mut self, r: &str, c: &str) -> Result<()> {
        self.hechas.push(format!("escribir {r}"));
        self.archivos.insert(r.into(), c.into());
        Ok(())
    }
}

fn root_amd() -> Doble {
    let mut d = Doble {
        root: true,
        ..Default::default()
    };
    d.archivos
        .insert("/proc/cpuinfo".into(), "vendor_id\t: AuthenticAMD\n".into());
    d.programas.push("waydroid-extras");
    d
}

#[test]
fn traduccion_segun_cpu() {
    assert_eq!(
        traduccion_para("vendor_id : GenuineIntel"),
        Some("libhoudini")
    );
    assert_eq!(traduccion_para("vendor_id : AuthenticAMD"), Some("libndk"));
    assert_eq!(traduccion_para("nada"), None);
}

#[test]
fn propiedades_sin_duplicar() {
    let a = fijar_propiedades("[waydroid]\nx = 1\n", &[("p", "true")]);
    assert_eq!(a, "[waydroid]\nx = 1\n\n[properties]\np = true\n");
    let b = fijar_propiedades(
        "[properties]\np = false\n[otro]\n",
        &[("p", "true"), ("q", "1")],
    );
    assert_eq!(b, "[properties]\np = true\nq = 1\n[otro]\n");
    assert_eq!(fijar_propiedades(&b, &[("p", "true"), ("q", "1")]), b);
}

#[test]
fn preparar_primer_arranque_e_idempotente() {
    let mut d = root_amd();
    preparar(&mut d, true).unwrap();
    let h = d.hechas.join("\n");
    assert!(h.contains("pacman -S --needed --noconfirm waydroid"), "{h}");
    assert!(!h.contains("sudo"), "root no usa sudo: {h}");
    assert!(h.contains("waydroid init -s GAPPS"));
    assert!(h.contains("escribir /var/lib/waydroid/waydroid.cfg"));
    assert!(h.contains("waydroid-extras install libndk"));
    assert!(d.archivos[CFG].contains("persist.waydroid.multi_windows = true"));

    d.programas.push("waydroid");
    d.archivos.insert(
        BASE_PROP.into(),
        "ro.dalvik.vm.native.bridge=libndk_translation.so\n".into(),
    );
    d.hechas.clear();
    preparar(&mut d, true).unwrap();
    assert!(
        d.hechas.is_empty(),
        "segunda pasada no debe hacer nada: {:?}",
        d.hechas
    );
}

#[test]
fn preparar_pasa_a_gapps_y_cae_a_aur() {
    let mut d = root_amd();
    let dir = tempfile::tempdir().unwrap();
    d.root = false;
    d.vars
        .insert("XDG_DATA_HOME".into(), dir.path().to_string_lossy().into());
    d.programas.push("paru");
    d.falla.push("pacman");
    d.archivos
        .insert(CFG.into(), "system_type = VANILLA\n".into());
    preparar(&mut d, true).unwrap();
    let h = d.hechas.join("\n");
    assert!(h.contains("paru -S --needed waydroid"));
    assert!(h.contains("waydroid init -s GAPPS -f"));
}

#[test]
fn usuario_usa_sudo_y_registra_mime() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = root_amd();
    d.root = false;
    d.programas.push("waydroid");
    d.vars
        .insert("XDG_DATA_HOME".into(), dir.path().to_string_lossy().into());
    d.archivos
        .insert(CFG.into(), "system_type = VANILLA\n".into());
    preparar(&mut d, false).unwrap();
    assert!(d
        .hechas
        .iter()
        .any(|h| h == "sudo -n waydroid upgrade --offline"));
    let desk = std::fs::read_to_string(
        dir.path()
            .join("applications/forja-android-instalador.desktop"),
    )
    .unwrap();
    assert!(desk.contains("application/vnd.android.package-archive"));
    assert!(dir.path().join("mime/packages/forja-android.xml").exists());
}

#[test]
fn instalar_listar_quitar_apk() {
    let dir = tempfile::tempdir().unwrap();
    let apk = dir.path().join("juego.apk");
    std::fs::write(&apk, b"PK").unwrap();
    let apk_s = std::fs::canonicalize(&apk)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let mut d = Doble::default();
    d.vars.insert(
        "XDG_DATA_HOME".into(),
        dir.path().join("datos").to_string_lossy().into(),
    );
    d.respuestas.insert(
        "waydroid status".into(),
        "Session:\tRUNNING\nIP address:\t192.168.240.112\n".into(),
    );
    d.respuestas.insert(
        Orden::de(&["aapt", "dump", "badging", &apk_s]).to_string(),
        "package: name='org.juego' versionCode='1'\napplication-label:'Juego'\n".into(),
    );
    let pkg = instalar(&mut d, &apk).unwrap();
    assert_eq!(pkg, "org.juego");
    assert!(d
        .hechas
        .iter()
        .any(|h| h.starts_with("adb -s 192.168.240.112:5555 install -r ")));
    let desk = dir
        .path()
        .join("datos/applications/forja-android-org.juego.desktop");
    let txt = std::fs::read_to_string(&desk).unwrap();
    assert!(txt.contains("Name=Juego") && txt.contains("Exec=forja-android abrir org.juego"));
    assert_eq!(cargar(&d).unwrap().apps["org.juego"].nombre, "Juego");

    quitar(&mut d, "org.juego").unwrap();
    assert!(d
        .hechas
        .iter()
        .any(|h| h == "waydroid app remove org.juego"));
    assert!(!desk.exists());
    assert!(cargar(&d).unwrap().apps.is_empty());
    assert!(quitar(&mut d, "org.juego").is_err());
}

#[test]
fn formato_desconocido() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("a.zip");
    std::fs::write(&f, b"").unwrap();
    assert!(instalar(&mut Doble::default(), &f).is_err());
}

#[test]
fn abrir_wayland_o_cage() {
    let mut d = Doble::default();
    d.vars.insert("WAYLAND_DISPLAY".into(), "wayland-0".into());
    abrir(&mut d, Some("org.x")).unwrap();
    assert_eq!(d.hechas, ["waydroid app launch org.x"]);

    let mut x = Doble {
        programas: vec!["cage"],
        ..Default::default()
    };
    abrir(&mut x, None).unwrap();
    assert_eq!(x.hechas, ["cage -- waydroid show-full-ui"]);
    assert!(abrir(&mut Doble::default(), None).is_err());
}

#[test]
fn extras_no_ejecuta_aur_ni_clones_como_root() {
    let mut d = Doble {
        programas: vec!["yay"],
        ..Default::default()
    };
    asegurar_extras(&mut d).unwrap();
    assert_eq!(d.hechas, ["yay -S --needed waydroid-script-git"]);
    for programas in [vec!["yay"], vec![]] {
        let mut c = Doble {
            root: true,
            programas,
            ..Default::default()
        };
        assert!(asegurar_extras(&mut c).is_err());
        assert_eq!(c.hechas, [] as [std::string::String; 0]);
        c.falla.push("pacman");
        assert!(preparar(&mut c, false).is_err());
        assert_eq!(c.hechas.len(), 1);
        assert!(c.hechas[0].starts_with("pacman "));
    }

    let mut ya = Doble {
        root: true,
        programas: vec!["waydroid-extras"],
        ..Default::default()
    };
    asegurar_extras(&mut ya).unwrap();
    assert_eq!(ya.hechas, [] as [std::string::String; 0]);
}

#[test]
fn identificador_invalido_no_llega_a_waydroid() {
    for pkg in ["../fuera", "--help", "app\nExec=otra", "org.app %f", "a..b"] {
        let mut d = Doble::default();
        d.vars.insert("WAYLAND_DISPLAY".into(), "wayland-0".into());
        assert!(abrir(&mut d, Some(pkg)).is_err());
        assert_eq!(d.hechas, [] as [std::string::String; 0]);
    }
}
