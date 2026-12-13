use super::*;

#[test]
fn todas_las_piezas_con_cliente_linux_y_android_salvo_control() {
    for p in PIEZAS {
        assert!(p.cliente(Plataforma::Linux).is_some(), "{}", p.id);
        assert!(p
            .clientes
            .iter()
            .flatten()
            .all(|u| u.starts_with("https://")));
    }
    assert!(buscar("control")
        .unwrap()
        .cliente(Plataforma::Ios)
        .is_none());
}

#[test]
fn ids_unicos() {
    let mut ids: Vec<_> = PIEZAS.iter().map(|p| p.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), PIEZAS.len());
}

#[test]
fn plan_activar_usa_servicio_correcto() {
    let red = plan_activar(buscar("red").unwrap());
    assert_eq!(
        red[1],
        ["sudo", "systemctl", "enable", "--now", "tailscaled.service"]
    );
    let arch = plan_activar(buscar("archivos").unwrap());
    assert_eq!(arch[1][1], "--user");
    assert_eq!(plan_activar(buscar("envio").unwrap()).len(), 1);
}

#[test]
fn seleccion_rechaza_desconocidas() {
    assert_eq!(seleccionar(&[]).unwrap().len(), PIEZAS.len());
    assert!(seleccionar(&["nube".into()]).is_err());
}

#[test]
fn guia_texto_y_html() {
    let t = guia(Formato::Texto);
    assert!(t.contains("Syncthing") && t.contains("iOS/iPadOS") && t.contains("sin cliente"));
    let h = guia(Formato::Html);
    assert!(h.starts_with("<!doctype html>"));
    assert!(h.contains("<a href=\"https://localsend.org/download\">"));
    assert!(!h.contains("<tu-headscale>"));
}
