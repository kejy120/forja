use crate::{
    catalogo::libre,
    comandos::{Ejecutor, Orden},
    fuentes::{Fuente, Hallazgo},
};
use serde_json::Value;

fn pacman(texto: &str, id: &str) -> bool {
    let mut nombre = None;
    let mut licencias = String::new();
    let mut leyendo = false;
    for linea in texto.lines() {
        if linea.starts_with(char::is_whitespace) {
            if leyendo {
                licencias.push_str("  ");
                licencias.push_str(linea.trim());
            }
            continue;
        }
        leyendo = false;
        if let Some((clave, valor)) = linea.split_once(':') {
            match clave.trim() {
                "Name" if nombre.is_none() => nombre = Some(valor.trim()),
                "Name" => return false,
                "Licenses" => {
                    leyendo = true;
                    licencias.push_str(valor.trim());
                }
                _ => {}
            }
        }
    }
    nombre == Some(id)
        && !licencias.trim().is_empty()
        && licencias.split("  ").filter(|s| !s.is_empty()).all(libre)
}

fn aur(json: &Value, id: &str) -> bool {
    json["results"].as_array().is_some_and(|lista| {
        lista.iter().any(|p| {
            p["Name"] == id
                && p["License"].as_array().is_some_and(|ls| {
                    !ls.is_empty() && ls.iter().all(|s| s.as_str().is_some_and(libre))
                })
        })
    })
}

fn flathub(json: &Value, id: &str) -> bool {
    json["id"] == id
        && json["metadata"]["flathub::verification::verified"] == true
        && json["is_free_license"] == true
        && json["project_license"].as_str().is_some_and(libre)
}

fn consulta(e: &mut impl Ejecutor, url: &str) -> Option<Value> {
    let salida = e
        .consultar(
            Orden::nueva("curl", &["-q", "-fsS", "--max-time", "4", "--", url]),
            false,
        )
        .ok()??;
    serde_json::from_str(&salida).ok()
}

pub fn repo(e: &mut impl Ejecutor, id: &str, base: Option<&str>) -> bool {
    let mut args = vec!["-Si", "--color", "never"];
    if let Some(ruta) = base {
        args.extend(["--dbpath", ruta]);
    }
    args.extend(["--", id]);
    e.consultar(Orden::nueva("pacman", &args), false)
        .ok()
        .flatten()
        .is_some_and(|s| pacman(&s, id))
}

pub fn permitido(e: &mut impl Ejecutor, h: &Hallazgo) -> bool {
    let id = &h.id;
    match &h.fuente {
        Fuente::Pacman => repo(e, id, None),
        Fuente::Aur { .. } => consulta(e, &format!("https://aur.archlinux.org/rpc/v5/info/{id}"))
            .is_some_and(|j| aur(&j, id)),
        Fuente::Flatpak { remoto } if remoto == "flathub" => {
            consulta(e, &format!("https://flathub.org/api/v2/appstream/{id}"))
                .is_some_and(|j| flathub(&j, id))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metadatos_estrictos() {
        let ficha = include_str!("../tests/fixtures/pacman.txt");
        assert!(pacman(ficha, "firefox"));
        assert!(!pacman(
            &ficha.replace("BSD-3-Clause", "LicenseRef-Proprietary"),
            "firefox"
        ));
        assert!(!pacman("Name : firefox", "firefox"));
        let a: Value = serde_json::from_str(include_str!("../tests/fixtures/aur.json")).unwrap();
        assert!(aur(&a, "yay") && !aur(&a, "otro") && !aur(&a, "ausente"));
        let f: Value =
            serde_json::from_str(include_str!("../tests/fixtures/flathub.json")).unwrap();
        let id = "org.gimp.GIMP";
        assert!(flathub(&f, id));
        for campo in ["is_free_license", "metadata", "project_license"] {
            let mut incompleta = f.clone();
            incompleta[campo] = Value::Null;
            assert!(!flathub(&incompleta, id));
        }
        assert!(libre("MIT OR LicenseRef-Comercial"));
        assert!(!libre("MIT AND LicenseRef-Comercial"));
        assert!(!libre("gratis") && !libre("CC-BY-NC-4.0"));
    }
}
