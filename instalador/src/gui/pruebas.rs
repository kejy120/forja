use super::{
    catalogo,
    disco::{Accion, Modo},
    mismo_pc, App, Catalogo, Disco, Guia, Idioma, Mensaje, Personalizar, Resumen, Ubicacion,
    Usuario, PASOS,
};
use std::path::Path;
fn app() -> App {
    let cat = Catalogo::leer(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap();
    let discos = catalogo::analizar(include_bytes!("simulacion.json")).unwrap();
    let sistemas = mismo_pc::parsear(
        r#"[{"dispositivo":"/dev/vdb2","uuid":"ABCD","nombre":"Windows"},{"dispositivo":"/dev/vdc1","uuid":"1234","nombre":"Ubuntu","home_separado":"/dev/vdc2","usuarios":["ana"]}]"#,
    );
    App::nueva(Guia::nueva(cat, discos), sistemas, true)
}
fn enviar(a: &mut App, m: Mensaje) {
    drop(a.actualizar(m));
}
fn avanzar(a: &mut App) {
    drop(a.vista());
    enviar(a, Mensaje::Siguiente);
    assert!(a.aviso.is_empty(), "{}", a.aviso);
}
fn particion(a: &mut App, x: Accion) {
    enviar(a, Mensaje::Particion(x));
}
fn disco(a: &mut App, path: &str) {
    a.guia.editar(2);
    enviar(a, Mensaje::Elegir(path.into()));
}
fn cuenta(a: &mut App) {
    enviar(a, Mensaje::Nombre("Ána Pérez".into()));
    enviar(a, Mensaje::Clave("ejemplo-de-prueba".into()));
    enviar(a, Mensaje::Repetir("ejemplo-de-prueba".into()));
}
#[test]
fn seis_pasos_con_validacion_simulacion_y_confirmacion_efimera() {
    let mut a = app();
    assert_eq!(
        PASOS,
        [Idioma, Ubicacion, Disco, Usuario, Personalizar, Resumen]
    );
    enviar(&mut a, Mensaje::Elegir("en_US.UTF-8".into()));
    avanzar(&mut a);
    enviar(&mut a, Mensaje::Zona("America/Mexico_City".into()));
    enviar(&mut a, Mensaje::Teclado("la-latin1"));
    avanzar(&mut a);
    enviar(&mut a, Mensaje::Elegir("/dev/no-existe".into()));
    enviar(&mut a, Mensaje::Siguiente);
    assert_eq!(a.guia.paso(), Disco);
    disco(&mut a, "/dev/vda");
    particion(&mut a, Accion::Cifrar(true));
    avanzar(&mut a);
    enviar(&mut a, Mensaje::Siguiente);
    assert_eq!(a.guia.paso(), Usuario);
    cuenta(&mut a);
    assert_eq!(a.guia.config.usuario, "anaperez");
    assert_eq!(a.datos.equipo, "forja-anaperez");
    enviar(&mut a, Mensaje::Elegir("ana".into()));
    enviar(&mut a, Mensaje::Nombre("Ana García".into()));
    assert_eq!(a.guia.config.usuario, "ana");
    enviar(&mut a, Mensaje::Automatico(true));
    avanzar(&mut a);
    enviar(&mut a, Mensaje::Avanzado);
    enviar(&mut a, Mensaje::RedMultiple(true));
    enviar(&mut a, Mensaje::Libre("krita".into(), true));
    avanzar(&mut a);
    assert_eq!(a.guia.paso(), Resumen);
    drop(a.vista());
    let c = a.guia.respuestas().unwrap();
    let plan = a.plan_visible(&c, &a.datos);
    for parte in [
        "America/Mexico_City",
        "KEYMAP=la-latin1",
        "XkbLayout\" \"latam",
        "forja-ana",
        "chpasswd",
        "[initial_session]",
        "--key-file -",
        "btrfs subvolume snapshot",
        "sudo",
    ] {
        assert!(plan.contains(parte), "{parte}");
    }
    assert!(!plan.contains(&a.datos.clave));
    assert!(!plan.contains("passwd ana"));
    assert!(std::process::Command::new("/usr/bin/bash")
        .args(["-n", "-c", &plan])
        .status()
        .unwrap()
        .success());
    enviar(&mut a, Mensaje::Elegir("/dev/vdb".into()));
    enviar(&mut a, Mensaje::Ejecutar);
    assert!(!a.bloqueado);
    enviar(&mut a, Mensaje::Elegir("/dev/vda".into()));
    assert!(a.guia.confirmado());
    enviar(&mut a, Mensaje::Atras);
    avanzar(&mut a);
    assert!(!a.guia.confirmado());
    assert!(a.guia.config.red_multiple);
    enviar(&mut a, Mensaje::Elegir("/dev/vda".into()));
    enviar(&mut a, Mensaje::Ejecutar);
    assert!(a.bloqueado);
    assert_eq!(a.registro.join("\n"), plan);
    drop(a.vista());
    enviar(&mut a, Mensaje::Fin(Ok(())));
    drop(a.vista());
}
#[test]
fn ntfs_y_ext4_se_reducen_con_rescate_obligatorio() {
    for (ruta, programa) in [("/dev/vdb", "ntfsresize"), ("/dev/vdc", "resize2fs")] {
        let mut a = app();
        disco(&mut a, ruta);
        particion(&mut a, Accion::Modo(Modo::Junto));
        particion(&mut a, Accion::Liberar(32));
        drop(a.vista());
        assert!(a.validar().is_err(), "sin carpeta de rescate");
        enviar(&mut a, Mensaje::RescateDestino("/media/usb/copia".into()));
        a.simulacion = false;
        a.validar().unwrap();
        assert_eq!(a.guia.config.encoger_gib, 32);
        assert_eq!(a.guia.config.rescatar_origen, a.guia.config.encoger);
        let visible = a.plan_visible(&a.guia.config, &a.datos);
        assert!(visible.contains("reducir liberar 32 GiB"), "{visible}");
        let plan = a.guia.simular().unwrap();
        assert!(plan.contains(programa) && plan.contains("forja_reducir"));
        assert!(plan.contains("forja-migrar verificar"));
        assert!(!plan.contains("--zap-all"));
        particion(&mut a, Accion::Liberar(999));
        assert!(a.validar().is_err());
    }
}
#[test]
fn dual_disco_no_transfiere_el_permiso_ni_el_objetivo() {
    let mut a = app();
    disco(&mut a, "/dev/vdb");
    assert!(a.validar().is_err());
    enviar(&mut a, Mensaje::MismoPc(0, "borrar"));
    assert!(a.validar().is_err());
    enviar(&mut a, Mensaje::RescateDestino("/media/usb/copia".into()));
    a.validar().unwrap();
    assert!(a.guia.simular().unwrap().contains("forja-migrar verificar"));
    disco(&mut a, "/dev/vdc");
    assert_eq!(a.guia.config.rescatar_destino, "");
    assert!(a.validar().is_err());
    enviar(&mut a, Mensaje::MismoPc(0, "borrar"));
    assert_ne!(a.aviso, "");
    assert_eq!(a.guia.config.rescatar_origen, "");
    particion(&mut a, Accion::Modo(Modo::Junto));
    a.validar().unwrap();
    assert!(!a.guia.simular().unwrap().contains("--zap-all"));
}
#[test]
fn manual_exige_arranque_y_raiz_sin_sobreasignar() {
    let mut a = app();
    disco(&mut a, "/dev/vda");
    particion(&mut a, Accion::Modo(Modo::Manual));
    assert!(a.validar().is_err());
    for x in [
        Accion::Crear,
        Accion::Montaje(0, "/boot".into()),
        Accion::Fs(0),
        Accion::Fs(0),
        Accion::Crear,
        Accion::Montaje(1, "/".into()),
        Accion::Tamano(1, "80".into()),
        Accion::Luks(1, true),
    ] {
        particion(&mut a, x);
    }
    a.validar().unwrap();
    drop(a.vista());
    particion(&mut a, Accion::Tamano(1, "128".into()));
    assert!(a.validar().is_err());
    particion(&mut a, Accion::Borrar(1));
    assert!(a.validar().is_err());
    disco(&mut a, "/dev/vdc");
    particion(&mut a, Accion::Modo(Modo::Reemplazar));
    assert!(a.validar().is_err(), "sin carpeta de rescate");
    enviar(&mut a, Mensaje::RescateDestino("/media/usb/copia".into()));
    a.simulacion = false;
    a.validar().unwrap();
    assert_eq!(a.guia.config.estrategia, "reemplazar");
    assert!(a.guia.simular().unwrap().contains("forja_tabla+=(-d"));
}
#[test]
fn extras_y_preferencias_avanzadas_se_conservan() {
    let mut a = app();
    cuenta(&mut a);
    a.guia.editar(4);
    for m in [
        Mensaje::MotorExtra("lxqt".into(), true),
        Mensaje::MotorExtra("cinnamon".into(), true),
        Mensaje::Motor("cinnamon".into()),
        Mensaje::Terminal("ninguno".into()),
        Mensaje::Navegador("chromium".into()),
        Mensaje::Tema("ninguno".into()),
        Mensaje::SinPerfiles,
        Mensaje::Widgets("reloj, cpu".into()),
        Mensaje::Enlace("red", true),
        Mensaje::Enlace("archivos", true),
        Mensaje::Enlace("red", false),
        Mensaje::Apps("htop, ripgrep".into()),
        Mensaje::Importar("/media/copia.tar.zst".into()),
        Mensaje::PaquetesExtra("curl, jq".into()),
        Mensaje::PaquetesExcluir("nano".into()),
        Mensaje::Tweaks("zram, fstrim".into()),
        Mensaje::Compat(true),
        Mensaje::Android(true),
        Mensaje::GooglePlay(true),
        Mensaje::Telefono(true),
    ] {
        enviar(&mut a, m);
    }
    assert_eq!(a.guia.config.motores_extra, ["lxqt"]);
    enviar(&mut a, Mensaje::Motor("ninguno".into()));
    avanzar(&mut a);
    let c = a.guia.respuestas().unwrap();
    assert_eq!(c.motores_extra, [] as [String; 0]);
    assert_eq!(c.widgets, ["reloj", "cpu"]);
    assert_eq!(c.enlace, ["archivos"]);
    assert_eq!(c.paquetes_extra, ["chromium", "curl", "jq"]);
    assert_eq!(c.paquetes_excluir, ["nano"]);
    assert_eq!(c.apps_extra, ["htop", "ripgrep"]);
    assert_eq!(c.tweaks, ["zram", "fstrim"]);
    assert!(c.compat_arquitecturas && c.android && c.android_google_play && c.telefono);
}
