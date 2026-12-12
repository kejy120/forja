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
