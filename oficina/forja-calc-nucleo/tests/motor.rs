//! Pruebas de integración de la interfaz pública.

use forja_calc_nucleo::*;
#[test]
fn motor() {
    let mut h = Hoja::default();
    for (a, s) in [
        ("A1", "2"),
        ("A2", "4"),
        ("B1", "=SUMA(A1:A2)"),
        ("C1", "=SI(B1>=6;PROMEDIO(A1:A2);1/0)"),
        ("D1", "=2+3*4^2"),
        ("E1", "=CONCATENAR(\"x\";C1)"),
    ] {
        h.editar(a, s).unwrap();
    }
    assert_eq!(h.valor("E1").to_string(), "x3");
    assert_eq!(h.valor("D1").to_string(), "50");
    assert_eq!(h.editar("A1", "6").unwrap(), 4);
    assert_eq!(h.valor("E1").to_string(), "x5");
    h.editar("A1", "=B1").unwrap();
    assert_eq!(h.valor("B1").to_string(), "#CICLO!");
    h.editar("A1", "1").unwrap();
    assert_eq!(h.valor("B1").to_string(), "5");
}
#[test]
fn funciones_y_errores() {
    let mut h = Hoja::default();
    for (a, v) in [("A1", "4"), ("A2", "hola"), ("A3", "2")] {
        h.editar(a, v).unwrap();
    }
    for (s, esperado) in [
        ("=MIN(A1:A3)", "2"),
        ("=MAX(A1:A3)", "4"),
        ("=COUNT(A1:A3)+CONTAR(A1:A3)", "4"),
        ("=IF(1,AVERAGE(A1:A3),1/0)", "3"),
        ("=SUM($A$1:A3)", "6"),
        ("=1/0", "#DIV/0!"),
        ("=SUMA (A1:A3)", "6"),
        ("=CONCATENAR(\"SUMA(;\";A1)", "SUMA(;4"),
        ("=1+", "#VALOR!"),
    ] {
        h.editar("B1", s).unwrap();
        assert_eq!(h.valor("B1").to_string(), esperado, "{s}");
    }
}
#[test]
fn quitar_dependencia() {
    let mut h = Hoja::default();
    h.editar("A1", "=A1").unwrap();
    assert_eq!(h.valor("A1"), Valor::Error("#CICLO!"));
    h.editar("A1", "=Z1").unwrap();
    h.editar("A1", "=AA1+1").unwrap();
    assert_eq!(h.editar("Z1", "2").unwrap(), 1);
    assert_eq!(h.editar("AA1", "4").unwrap(), 2);
    assert_eq!(h.valor("A1"), Valor::Numero(5.));
    assert_eq!(direccion(1_048_575, 16_383), "XFD1048576");
}

#[test]
fn limita_expansion_de_texto_en_operadores_y_rangos() {
    let mut h = Hoja::default();
    h.editar("A1", &"á".repeat(16_384)).unwrap();
    h.editar("A2", "=A1").unwrap();
    for formula in ["=A1&A1", "=CONCATENAR(A1:A2)", "=CONCAT(A1;A2)"] {
        h.editar("B1", formula).unwrap();
        assert!(
            matches!(h.valor("B1"), Valor::Error("#VALOR!")),
            "{formula}"
        );
    }
    h.editar("A1", &"á".repeat(16_383)).unwrap();
    assert_eq!(h.valor("B1").to_string().chars().count(), 32_766);
}
