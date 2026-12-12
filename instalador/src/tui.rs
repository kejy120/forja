use super::{Config, Resultado};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{
    widgets::{Block, Paragraph, Wrap},
    DefaultTerminal,
};
use std::{
    fs::File,
    io::{self, IsTerminal, Write},
};

pub fn experto() -> Resultado<Config> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("Usa --respuestas archivo.toml sin terminal".into());
    }
    let mut terminal = ratatui::try_init()?;
    let resultado = formulario(&mut terminal);
    ratatui::restore();
    let c = resultado?;
    let texto = toml::to_string_pretty(&c)?;
    File::create_new("forja.toml")
        .map_err(|e| format!("No se puede crear forja.toml: {e}. No se sobrescriben respuestas."))?
        .write_all(texto.as_bytes())?;
    Ok(c)
}
fn formulario(t: &mut DefaultTerminal) -> Resultado<Config> {
    let mut campos: Vec<_> = include_str!("../forja.ejemplo.toml")
        .lines()
        .map(|s| {
            let (k, v) = s.split_once(" = ").unwrap();
            (k, v.trim_matches('"').to_string())
        })
        .collect();
    campos[0].1.clear();
    let mut i = 0;
    let mut aviso = String::new();
    loop {
        let (nombre, valor) = &campos[i];
        let pista = match *nombre {
            "disco" => "Ruta completa, p. ej. /dev/vda. Se usará TODO el disco.",
            "firmware" => "uefi / bios",
            "esquema" => "ext4 / btrfs / xfs",
            "luks" => "true / false",
            "kernel" => "linux / lts / zen",
            "bootloader" => "systemd-boot (UEFI) / grub / limine",
            "perfiles" | "paquetes_extra" | "compilar" => "Lista TOML, p. ej. [\"nano\", \"git\"]",
            "shell" => "bash / zsh / fish",
            _ => "Escribe el valor sin comillas.",
        };
        let titulo = format!(" Forja · Experto · {}/{} ", i + 1, campos.len());
        let texto=format!("\n {nombre}\n {pista}\n\n > {valor}▏\n\n Enter: siguiente o guardar · ↑: atrás · Ctrl+U: limpiar · Esc: salir\n {aviso}");
        t.draw(|f| {
            f.render_widget(
                Paragraph::new(texto)
                    .wrap(Wrap { trim: false })
                    .block(Block::bordered().title(titulo)),
                f.area(),
            )
        })?;
        let Event::Key(k) = event::read()? else {
            continue;
        };
        if k.kind == KeyEventKind::Release {
            continue;
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Esc => return Err("Cancelado".into()),
            KeyCode::Char('c') if ctrl => return Err("Cancelado".into()),
            KeyCode::Char('u') if ctrl => campos[i].1.clear(),
            KeyCode::Char(x) if !ctrl => campos[i].1.push(x),
            KeyCode::Backspace => {
                campos[i].1.pop();
            }
            KeyCode::Up => i = i.saturating_sub(1),
            KeyCode::Enter if i + 1 < campos.len() => i += 1,
            KeyCode::Enter => match respuestas(&campos) {
                Ok(c) => return Ok(c),
                Err(e) => aviso = e.to_string(),
            },
            _ => {}
        }
    }
}
fn respuestas(campos: &[(&str, String)]) -> Resultado<Config> {
    let mut tabla = toml::Table::new();
    for (k, v) in campos {
        let valor = match *k {
            "luks" => toml::Value::Boolean(v.parse()?),
            "perfiles" | "paquetes_extra" | "compilar" => toml::Value::try_from(
                toml::from_str::<toml::Table>(&format!("lista = {v}"))?
                    .remove("lista")
                    .ok_or("lista inválida")?,
            )?,
            _ => toml::Value::String(v.clone()),
        };
        tabla.insert(k.to_string(), valor);
    }
    let c: Config = toml::Value::Table(tabla).try_into()?;
    c.validar()?;
    Ok(c)
}
#[test]
fn formulario_de_ejemplo() {
    let campos: Vec<_> = include_str!("../forja.ejemplo.toml")
        .lines()
        .map(|s| {
            let (k, v) = s.split_once(" = ").unwrap();
            (k, v.trim_matches('"').to_string())
        })
        .collect();
    let c = respuestas(&campos).unwrap();
    assert_eq!(c.paquetes_extra, ["nano"]);
    assert!(!c.luks);
}
