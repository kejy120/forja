//! Editor de terminal y conversor de documentos.

use forja_texto_nucleo::{Bloque, Documento, Estilo, Parrafo};
use std::{
    error::Error,
    io::{self, BufRead, Write},
    path::Path,
    process::ExitCode,
};
type Res<T> = Result<T, Box<dyn Error>>;
const USO: &str =
    "Uso: forja-texto ver archivo | convertir entrada salida | editar archivo | archivo";
fn main() -> ExitCode {
    match ejecutar() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("forja-texto: {e}");
            ExitCode::FAILURE
        }
    }
}
fn ejecutar() -> Res<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [c] if matches!(c.as_str(), "--help" | "-h") => println!("{USO}"),
        [c, p] if c == "ver" => print!("{}", Documento::abrir(Path::new(p))?.texto()),
        [c, p, q] if c == "convertir" => Documento::abrir(Path::new(p))?.guardar(Path::new(q))?,
        [c, p] if c == "editar" => editar(Path::new(p))?,
        [p] if !p.starts_with('-') && !matches!(p.as_str(), "ver" | "convertir" | "editar") => {
            editar(Path::new(p))?;
        }
        _ => return Err(USO.into()),
    }
    Ok(())
}
fn mostrar(d: &Documento) {
    for (i, b) in d.bloques.iter().enumerate() {
        match b {
            Bloque::Parrafo(p) => println!("{}: {}", i + 1, p.texto()),
            Bloque::Tabla(f) => println!("{}: [tabla de {} filas]", i + 1, f.len()),
        }
    }
}
fn editar(p: &Path) -> Res<()> {
    if !matches!(
        p.extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("docx" | "txt")
    ) {
        return Err("Edite un DOCX o TXT".into());
    }
    let mut d = if p.try_exists()? {
        Documento::abrir(p)?
    } else {
        Documento::default()
    };
    let mut sucio = false;
    println!("Texto para añadir, :titulo texto, :lista texto, :editar N texto, :borrar N, :ver, :guardar, :salir, :descartar");
    mostrar(&d);
    let mut lineas = io::stdin().lock().lines();
    loop {
        print!("> ");
        io::stdout().flush()?;
        let Some(linea) = lineas.next() else {
            if sucio {
                return Err("Fin de entrada sin guardar".into());
            }
            break;
        };
        let linea = linea?;
        let (cmd, arg) = linea.split_once(' ').unwrap_or((&linea, ""));
        match cmd {
            ":guardar" => {
                d.guardar(p)?;
                sucio = false;
                continue;
            }
            ":ver" => {
                mostrar(&d);
                continue;
            }
            ":salir" if sucio => {
                println!("Use :guardar o :descartar");
                continue;
            }
            ":salir" | ":descartar" => break,
            ":editar" | ":borrar" => {
                let (num, texto) = arg.split_once(' ').unwrap_or((arg, ""));
                let Some(i) = num
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .filter(|i| *i < d.bloques.len())
                else {
                    println!("Número inexistente");
                    continue;
                };
                if cmd == ":borrar" {
                    d.bloques.remove(i);
                } else if let Bloque::Parrafo(p) = &mut d.bloques[i] {
                    p.runs = Parrafo::nuevo(texto).runs;
                } else {
                    println!("No se editan tablas");
                    continue;
                }
            }
            _ => {
                let parrafo = match cmd {
                    ":titulo" => Parrafo {
                        estilo: Estilo::Encabezado(1),
                        ..Parrafo::nuevo(arg)
                    },
                    ":lista" => Parrafo {
                        estilo: Estilo::Lista,
                        ..Parrafo::nuevo(arg)
                    },
                    _ if linea.starts_with(':') => {
                        println!("Orden desconocida");
                        continue;
                    }
                    _ => Parrafo::nuevo(&linea),
                };
                d.bloques.push(Bloque::Parrafo(parrafo));
            }
        }
        sucio = true;
    }
    Ok(())
}
