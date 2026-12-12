//! Editor de terminal y evaluador de hojas de cálculo.

use crossterm::event::{self, Event, KeyCode as K, KeyEventKind, KeyModifiers};
use forja_calc_nucleo::{direccion, Libro, Valor};
use ratatui::{prelude::*, widgets::Paragraph};
use std::{error::Error, path::Path, process::ExitCode};
type Res<T> = Result<T, Box<dyn Error>>;
const USO: &str = "Uso: forja-calc archivo.xlsx|archivo.csv\n     forja-calc eval archivo Hoja1!B3";
fn main() -> ExitCode {
    match ejecutar() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("forja-calc: {e}");
            ExitCode::FAILURE
        }
    }
}
fn ejecutar() -> Res<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [opcion] if matches!(opcion.as_str(), "--help" | "-h") => {
            println!("{USO}");
            Ok(())
        }
        [cmd, p, a] if cmd == "eval" => {
            let l = Libro::abrir(Path::new(p))?;
            let (nombre, celda) = a.rsplit_once('!').ok_or("Use Hoja1!B3")?;
            let v = l.hoja(nombre).ok_or("Hoja inexistente")?.valor(celda);
            if let Valor::Error(e) = v {
                return Err(e.into());
            }
            println!("{v}");
            Ok(())
        }
        [p] if !p.starts_with('-') && p != "eval" => {
            let p = Path::new(p);
            let mut l = if p.try_exists()? {
                Libro::abrir(p)?
            } else {
                Libro::nuevo()
            };
            let mut terminal = ratatui::init();
            let res = editar(&mut terminal, p, &mut l);
            ratatui::restore();
            res
        }
        _ => Err(USO.into()),
    }
}
#[derive(Default)]
struct Vista {
    fila: u32,
    col: u16,
    indice: usize,
    edicion: Option<String>,
    estado: String,
    sucio: bool,
    salir: bool,
}
impl Vista {
    fn dibujar(&self, marco: &mut Frame, libro: &Libro) {
        let (nombre, hoja) = &libro.hojas[self.indice];
        let area = marco.area();
        let [barra, cab, tabla, pie] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .areas(area);
        let celda_activa = direccion(self.fila, self.col);
        let texto = self
            .edicion
            .as_deref()
            .unwrap_or_else(|| hoja.entrada(&celda_activa));
        let indicador = if self.sucio { "*" } else { "" };
        let modo = if self.edicion.is_some() {
            "EDITAR"
        } else {
            "fx"
        };
        marco.render_widget(
            Paragraph::new(format!(
                "{indicador}{nombre}!{celda_activa}  {modo}  {texto}"
            ))
            .black()
            .on_cyan(),
            barra,
        );
        let filas = u32::from(tabla.height.max(1));
        let cols = (tabla.width.saturating_sub(8) / 14).max(1);
        let r0 = self.fila / filas * filas;
        let c0 = self.col / cols * cols;
        for i in 0..tabla.height {
            let fila = r0 + u32::from(i);
            if fila >= 1_048_576 {
                break;
            }
            let y = tabla.y + i;
            marco.render_widget(
                Paragraph::new(format!("{:>7}", fila + 1)).cyan(),
                Rect::new(0, y, 8, 1).intersection(tabla),
            );
            for j in 0..cols {
                let columna = c0 + j;
                if columna >= 16_384 {
                    break;
                }
                let x = 8 + j * 14;
                if x >= area.width {
                    break;
                }
                if i == 0 {
                    let mut encabezado = direccion(0, columna);
                    encabezado.pop();
                    marco.render_widget(
                        Paragraph::new(encabezado).cyan(),
                        Rect::new(x, cab.y, 13, 1).intersection(cab),
                    );
                }
                let valor = hoja.valor(&direccion(fila, columna));
                let mut celda = Paragraph::new(valor.to_string());
                if (fila, columna) == (self.fila, self.col) {
                    celda = celda.black().on_yellow();
                } else if matches!(valor, Valor::Error(_)) {
                    celda = celda.red();
                }
                marco.render_widget(celda, Rect::new(x, y, 13, 1).intersection(tabla));
            }
        }
        let ayuda = if self.estado.is_empty() {
            "Flechas mover · Enter editar/aceptar · Esc cancelar · Tab hoja · Ctrl+S guardar · q salir"
        } else {
            &self.estado
        };
        marco.render_widget(Paragraph::new(ayuda).cyan(), pie);
    }
}
fn editar(terminal: &mut ratatui::DefaultTerminal, ruta: &Path, libro: &mut Libro) -> Res<()> {
    let mut vista = Vista::default();
    loop {
        terminal.draw(|f| vista.dibujar(f, libro))?;
        let Event::Key(tecla) = event::read()? else {
            continue;
        };
        if tecla.kind == KeyEventKind::Release {
            continue;
        }
        let direccion_celda = direccion(vista.fila, vista.col);
        vista.estado.clear();
        let ctrl = tecla.modifiers.contains(KeyModifiers::CONTROL);
        let guardar = ctrl && tecla.code == K::Char('s');
        let salir = tecla.code == K::Char('q') || (ctrl && tecla.code == K::Char('c'));
        if let Some(texto) = &mut vista.edicion {
            match tecla.code {
                K::Esc => vista.edicion = None,
                K::Enter | K::Char('s') if guardar || tecla.code == K::Enter => {
                    libro.hojas[vista.indice]
                        .1
                        .editar(&direccion_celda, texto)?;
                    vista.sucio = true;
                    vista.edicion = None;
                }
                K::Backspace => {
                    texto.pop();
                }
                K::Char(caracter) if !ctrl => texto.push(caracter),
                _ => {}
            }
            if !guardar {
                continue;
            }
        }
        if guardar {
            match libro.guardar(ruta) {
                Ok(()) => {
                    vista.sucio = false;
                    vista.estado = "Guardado".into();
                }
                Err(error) => vista.estado = error.to_string(),
            }
        } else if salir {
            if !vista.sucio || vista.salir {
                return Ok(());
            }
            vista.estado = "Cambios sin guardar. Pulsa q otra vez para descartarlos".into();
        } else {
            match tecla.code {
                K::Left => vista.col = vista.col.saturating_sub(1),
                K::Right => vista.col = (vista.col + 1).min(16_383),
                K::Up => vista.fila = vista.fila.saturating_sub(1),
                K::Down => vista.fila = (vista.fila + 1).min(1_048_575),
                K::Tab => vista.indice = (vista.indice + 1) % libro.hojas.len(),
                K::Enter | K::F(2) => {
                    vista.edicion =
                        Some(libro.hojas[vista.indice].1.entrada(&direccion_celda).into());
                }
                K::Char(caracter) if !ctrl => vista.edicion = Some(caracter.to_string()),
                K::Delete => {
                    libro.hojas[vista.indice].1.editar(&direccion_celda, "")?;
                    vista.sucio = true;
                }
                _ => {}
            }
        }
        vista.salir = salir;
    }
}
