use crate::ruta::{decidir, plan_equivalente, plan_web, Entorno};
use crate::tipo::{detectar, Arquitectura, Tipo};
use std::path::Path;

struct Falso(&'static [&'static str], Arquitectura);
impl Entorno for Falso {
    fn tiene(&self, b: &str) -> bool {
        self.0.contains(&b)
    }
    fn arch(&self) -> Arquitectura {
        self.1
    }
}

fn elf(m: u16) -> Vec<u8> {
    let mut c = vec![0u8; 64];
    c[..4].copy_from_slice(b"\x7fELF");
    c[5] = 1;
    c[18..20].copy_from_slice(&m.to_le_bytes());
    c
}

#[test]
fn detecta_tipos() {
    let p = Path::new("x");
    assert_eq!(detectar(&elf(0xb7), p), Tipo::Elf(Arquitectura::Aarch64));
    let mut ai = elf(0x3e);
    ai[8..11].copy_from_slice(b"AI\x02");
    assert_eq!(detectar(&ai, p), Tipo::AppImage(Arquitectura::X86_64));
    assert_eq!(detectar(b"MZ\x90\0", p), Tipo::Windows);
    assert_eq!(
        detectar(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1], p),
        Tipo::Msi
    );
    assert_eq!(detectar(b"!<arch>\ndebian-binary", p), Tipo::Deb);
    assert_eq!(detectar(&[0xed, 0xab, 0xee, 0xdb, 3], p), Tipo::Rpm);
    assert_eq!(detectar(b"PK\x03\x04", Path::new("a.APK")), Tipo::Apk);
    assert_eq!(
        detectar(b"PK\x03\x04", Path::new("a.zip")),
        Tipo::Desconocido
    );
    assert_eq!(detectar(b"\x7fELF", p), Tipo::Desconocido);
}

#[test]
fn nativo_misma_arquitectura() {
    let e = Falso(&[], Arquitectura::X86_64);
    let p = decidir(
        Tipo::AppImage(Arquitectura::X86_64),
        "a",
        &["-v".into()],
        &e,
    )
    .unwrap();
    assert_eq!(p.ruta, "nativa");
    assert_eq!(p.ordenes[1], ["a", "-v"]);
}

#[test]
fn otra_arquitectura_prefiere_fex_luego_box64_luego_qemu() {
    let x86 = Tipo::Elf(Arquitectura::X86_64);
    let arm = Arquitectura::Aarch64;
    let p = decidir(x86, "a", &[], &Falso(&["FEXInterpreter", "box64"], arm)).unwrap();
    assert_eq!(p.ordenes[0][0], "FEXInterpreter");
    let p = decidir(x86, "a", &[], &Falso(&["box64"], arm)).unwrap();
    assert_eq!(p.ordenes[0][0], "box64");
    let p = decidir(
        Tipo::Elf(arm),
        "a",
        &[],
        &Falso(&["qemu-aarch64"], Arquitectura::X86_64),
    )
    .unwrap();
    assert_eq!(p.ordenes[0], ["qemu-aarch64", "a"]);
    assert!(
        decidir(Tipo::Elf(arm), "a", &[], &Falso(&[], Arquitectura::X86_64))
            .unwrap_err()
            .contains("qemu-user-static")
    );
}

#[test]
fn windows_sin_vm_explica_y_con_winapps_usa_vm() {
    let e = Falso(&[], Arquitectura::X86_64);
    let err = decidir(Tipo::Windows, "a.exe", &[], &e).unwrap_err();
    assert!(err.contains("preparar-windows") && err.contains("equivalente"));
    let p = decidir(
        Tipo::Msi,
        "a.msi",
        &[],
        &Falso(&["winapps"], Arquitectura::X86_64),
    )
    .unwrap();
    assert_eq!(p.ordenes[0], ["winapps", "manual", "a.msi"]);
}

#[test]
fn apk_deb_rpm() {
    let e = Falso(&[], Arquitectura::X86_64);
    assert_eq!(
        decidir(Tipo::Apk, "a.apk", &[], &e).unwrap().ordenes[0][0],
        "forja-android"
    );
    let d = decidir(Tipo::Deb, "a.deb", &[], &e).unwrap();
    assert!(d.ordenes[1].contains(&"apt-get".to_string()));
    let r = decidir(Tipo::Rpm, "a.rpm", &[], &e).unwrap();
    assert!(r.ordenes[0].contains(&"forja-fedora".to_string()));
    assert!(decidir(Tipo::Desconocido, "a", &[], &e).is_err());
}

#[test]
fn equivalentes_y_web() {
    assert_eq!(
        plan_equivalente("photoshop")[0],
        ["forja-app", "buscar", "photoshop"]
    );
    assert_eq!(
        plan_web("https://x.y", "chromium"),
        ["chromium", "--app=https://x.y"]
    );
}
