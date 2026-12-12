//! Pruebas de integración de la interfaz pública.

use forja_calc_nucleo::*;
#[test]
#[expect(
    clippy::many_single_char_names,
    reason = "las celdas de la matriz de prueba usan coordenadas compactas"
)]
fn ida_vuelta() {
    let d = tempfile::tempdir().unwrap();
    for ext in ["xlsx", "csv"] {
        let p = d.path().join(format!("prueba.{ext}"));
        let mut l = Libro::nuevo();
        let h = &mut l.hojas[0].1;
        for (a, v) in [
            ("C4", "2"),
            ("C5", "3"),
            ("D6", "=SUMA(C4:C5)"),
            ("D7", "'001"),
            ("D8", "'ñ,\ntexto"),
            ("E8", "TRUE"),
        ] {
            h.editar(a, v).unwrap();
        }
        if ext == "xlsx" {
            l.hojas.push(("Año 2".into(), Hoja::default()));
        }
        l.guardar(&p).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(p.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
        let b = Libro::abrir(&p).unwrap();
        if ext == "xlsx" {
            assert!(b.hoja("Año 2").is_some());
        }
        let h = b.hoja("Hoja1").unwrap();
        assert_eq!(h.valor("D6"), Valor::Numero(5.));
        assert!(h.entrada("D6").starts_with('='));
        assert_eq!(h.valor("D7"), Valor::Texto("001".into()));
        assert_eq!(h.valor("D8").to_string(), "ñ,\ntexto");
        assert_eq!(h.valor("E8"), Valor::Booleano(true));
    }
}
