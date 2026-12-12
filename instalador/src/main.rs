mod tui;
use forja_install::{plan, Config};
use std::{
    env, fs,
    io::{self, IsTerminal, Write},
};
type Resultado<T> = Result<T, Box<dyn std::error::Error>>;
const USO:&str="forja-install [--experto | --respuestas forja.toml] [--simular | --ejecutar]\nforja-install --listar-perfiles\nSin argumentos: asistente experto y simulación. --ejecutar aplica la estrategia tras confirmar su impacto.";

#[derive(Default)]
struct Opciones {
    archivo: Option<String>,
    ejecutar: bool,
}
fn opciones(mut args: impl Iterator<Item = String>) -> Resultado<Opciones> {
    let mut modo = None;
    let mut entrada = false;
    let mut archivo = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--experto" if !entrada => entrada = true,
            "--respuestas" if !entrada => {
                entrada = true;
                archivo = Some(args.next().filter(|a| !a.starts_with('-')).ok_or(USO)?);
            }
            "--simular" | "--ejecutar" if modo.is_none() => modo = Some(arg == "--ejecutar"),
            _ => return Err(USO.into()),
        }
    }
    Ok(Opciones {
        archivo,
        ejecutar: modo.unwrap_or(false),
    })
}
fn ejecutar(c: &Config) -> Resultado<()> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err("Confirmación interactiva obligatoria".into());
    }
    eprint!(
        "{}\nEscribe la ruta completa del disco ({}): ",
        forja_install::mismo_pc::impacto(c),
        c.disco
    );
    io::stderr().flush()?;
    let mut linea = String::new();
    io::stdin().read_line(&mut linea)?;
    forja_install::ejecucion::ejecutar_confirmado(c, linea.trim_end_matches('\n'))
}
fn main() -> Resultado<()> {
    if env::args()
        .skip(1)
        .any(|arg| matches!(arg.as_str(), "-h" | "--help"))
    {
        println!("{USO}");
        return Ok(());
    }
    if env::args().skip(1).eq(["--listar-perfiles".to_string()]) {
        let catalogo = forja_install::perfiles::leer(&forja_install::perfiles::raiz())?;
        for nombre in catalogo.keys() {
            println!(
                "{nombre}{}",
                if nombre == forja_install::perfiles::RECOMENDADO {
                    " (recomendado)"
                } else {
                    ""
                }
            );
        }
        return Ok(());
    }
    let opts = opciones(env::args().skip(1))?;
    let c: Config = if let Some(path) = opts.archivo {
        toml::from_str(&fs::read_to_string(path)?)?
    } else {
        tui::experto()?
    };
    let script = plan(&c)?.join("\n");
    println!(
        "# {}\n{script}",
        if opts.ejecutar {
            "Plan de instalación"
        } else {
            "Simulación: no se ejecutará ningún comando"
        }
    );
    if opts.ejecutar {
        ejecutar(&c)?;
    }
    Ok(())
}
#[test]
fn simulacion_por_defecto() {
    let parse = |s: &str| opciones(s.split_whitespace().map(str::to_string));
    assert!(!parse("").unwrap().ejecutar);
    assert!(!parse("--respuestas forja.toml").unwrap().ejecutar);
    assert!(parse("--ejecutar --simular").is_err());
    assert!(parse("--respuestas --ejecutar").is_err());
    assert!(parse("--ejecutar --si").is_err());
    assert!(
        parse("--ejecutar --respuestas forja.toml")
            .unwrap()
            .ejecutar
    );
}
