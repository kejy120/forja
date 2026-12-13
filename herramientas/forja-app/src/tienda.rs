//! Tienda de terminal por páginas, sin dependencias gráficas ni secuencias ANSI.
use crate::{
    catalogo::{App, APPS},
    comandos::{Ejecutor, Orden, Sistema},
    libres, Aplicacion, Fuente, Registro,
};
use anyhow::{ensure, Result};
use std::{
    collections::BTreeSet,
    io::{self, BufRead, Write},
};

const PAGINA: usize = 12;

fn elegir(entrada: impl BufRead, salida: &mut impl Write) -> Result<Vec<&'static str>> {
    let mut lineas = entrada.lines();
    let mut seleccion = BTreeSet::new();
    let mut inicio = 0;
    let mut filtro = String::new();
    loop {
        let visibles: Vec<&App> = APPS
            .iter()
            .filter(|a| {
                [&a.id, &a.nombre, &a.categoria, &a.descripcion]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&filtro))
            })
            .collect();
        let pagina: Vec<_> = visibles.iter().skip(inicio).take(PAGINA).collect();
        writeln!(
            salida,
            "\nAplicaciones libres · {} resultados · página {} de {}",
            visibles.len(),
            inicio / PAGINA + 1,
            visibles.len().div_ceil(PAGINA).max(1)
        )?;
        for (n, a) in pagina.iter().enumerate() {
            let marca = if seleccion.contains(a.id.as_str()) {
                "x"
            } else {
                " "
            };
            writeln!(
                salida,
                "{:2} [{marca}] {} · {} · {}",
                n + 1,
                a.categoria,
                a.nombre,
                a.descripcion
            )?;
        }
        writeln!(
            salida,
            "Selección: {}",
            seleccion.iter().copied().collect::<Vec<&str>>().join(", ")
        )?;
        write!(
            salida,
            "Números para marcar · /filtro · / limpiar · < > página · instalar · salir\n> "
        )?;
        salida.flush()?;
        let Some(linea) = lineas.next().transpose()? else {
            return Ok(vec![]);
        };
        match linea.trim() {
            "salir" => return Ok(vec![]),
            "instalar" if !seleccion.is_empty() => return Ok(seleccion.into_iter().collect()),
            ">" if inicio + PAGINA < visibles.len() => inicio += PAGINA,
            "<" => inicio = inicio.saturating_sub(PAGINA),
            texto if texto.starts_with('/') => {
                filtro = texto[1..].trim().to_lowercase();
                inicio = 0;
            }
            numeros => {
                for s in numeros.split_whitespace() {
                    if let Some(a) = s
                        .parse::<usize>()
                        .ok()
                        .and_then(|n| n.checked_sub(1))
                        .and_then(|n| pagina.get(n))
                    {
                        if !seleccion.insert(a.id.as_str()) {
                            seleccion.remove(a.id.as_str());
                        }
                    }
                }
            }
        }
    }
}

pub fn abrir(simular: bool, salida: &mut impl Write) -> Result<()> {
    let ids = elegir(io::stdin().lock(), salida)?;
    if ids.is_empty() {
        return Ok(());
    }
    let mut args = vec!["pacman", "-S", "--needed", "--"];
    args.extend(&ids);
    let orden = Orden::nueva("sudo", &args);
    if simular {
        writeln!(salida, "Plan: {orden}")?;
        return Ok(());
    }
    let registro = Registro::del_usuario()?;
    let previas = registro.listar()?;
    for id in &ids {
        ensure!(
            !previas
                .iter()
                .any(|a| a.nombre == *id && a.fuente != Fuente::Pacman),
            "{id} ya está registrado con otro origen"
        );
        ensure!(
            libres::repo(&mut Sistema, id, None),
            "Licencia libre no comprobada: {id}"
        );
    }
    Sistema.ejecutar(orden)?;
    for id in ids {
        registro.guardar(&Aplicacion {
            nombre: id.into(),
            id: id.into(),
            fuente: Fuente::Pacman,
            exportada: false,
            lanzadores: vec![],
        })?;
    }
    Ok(())
}

#[test]
fn seleccion_persistente_y_cancelacion_segura() {
    let mut salida = vec![];
    assert_eq!(
        elegir("/krita\n1\n/gimp\n1\ninstalar\n".as_bytes(), &mut salida).unwrap(),
        ["gimp", "krita"]
    );
    for entrada in ["1 2\nsalir\n", "1\n", "0 999\ninstalar\n"] {
        assert_eq!(
            elegir(entrada.as_bytes(), &mut salida).unwrap(),
            [] as [&str; 0]
        );
    }
}
