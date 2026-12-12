//! Pruebas de integración de la interfaz pública.

use forja_calc_nucleo::Libro;
use std::process::Command;
#[test]
fn eval() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("libro.xlsx");
    let mut l = Libro::nuevo();
    l.hojas[0].1.editar("B3", "=SUMA(20;22)").unwrap();
    l.guardar(&p).unwrap();
    for (a, ok) in [("Hoja1!B3", true), ("Otra!B3", false), ("Hoja1!A0", false)] {
        let o = Command::new(env!("CARGO_BIN_EXE_forja-calc"))
            .arg("eval")
            .arg(&p)
            .arg(a)
            .output()
            .unwrap();
        assert_eq!(o.status.success(), ok);
        if ok {
            assert_eq!(o.stdout, b"42\n");
        }
    }
}
