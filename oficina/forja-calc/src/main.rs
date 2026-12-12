use crossterm::event::{self, Event, KeyCode as K, KeyEventKind, KeyModifiers};
use forja_calc_nucleo::{direccion, Libro, Valor};
use ratatui::{prelude::*, widgets::Paragraph};
use std::{error::Error, path::Path, process::ExitCode};
type Res<T> = Result<T, Box<dyn Error>>;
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
        [p] if p != "--help" => {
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
        _ => Err("Uso: forja-calc archivo.xlsx | forja-calc eval archivo.xlsx Hoja1!B3".into()),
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
    fn dibujar(&self, f: &mut Frame, l: &Libro) {
        let (nombre, h) = &l.hojas[self.indice];
        let area = f.area();
        let [barra, cab, tabla, pie] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .areas(area);
        let a = direccion(self.fila, self.col);
        let s = self.edicion.as_deref().unwrap_or_else(|| h.entrada(&a));
        let marca = if self.sucio { "*" } else { "" };
        let modo = if self.edicion.is_some() {
            "EDITAR"
        } else {
            "fx"
        };
        f.render_widget(
            Paragraph::new(format!("{marca}{nombre}!{a}  {modo}  {s}"))
                .black()
                .on_cyan(),
            barra,
        );
        let filas = u32::from(tabla.height.max(1));
        let cols = (tabla.width.saturating_sub(8) / 14).max(1);
        let r0 = self.fila / filas * filas;
        let c0 = self.col / cols * cols;
        for i in 0..tabla.height {
            let r = r0 + u32::from(i);
            if r >= 1048576 {
                break;
            }
            let y = tabla.y + i;
            f.render_widget(
                Paragraph::new(format!("{:>7}", r + 1)).cyan(),
                Rect::new(0, y, 8, 1).intersection(tabla),
            );
            for j in 0..cols {
                let c = c0 + j;
                if c >= 16384 {
                    break;
                }
                let x = 8 + j * 14;
                if x >= area.width {
                    break;
                }
                if i == 0 {
                    let mut t = direccion(0, c);
                    t.pop();
                    f.render_widget(
                        Paragraph::new(t).cyan(),
                        Rect::new(x, cab.y, 13, 1).intersection(cab),
                    );
                }
                let v = h.valor(&direccion(r, c));
                let mut celda = Paragraph::new(v.to_string());
                if (r, c) == (self.fila, self.col) {
                    celda = celda.black().on_yellow()
                } else if matches!(v, Valor::Error(_)) {
                    celda = celda.red()
                }
                f.render_widget(celda, Rect::new(x, y, 13, 1).intersection(tabla));
            }
        }
        let texto = if self.estado.is_empty() {
            "Flechas mover · Enter editar/aceptar · Esc cancelar · Tab hoja · Ctrl+S guardar · q salir"
        } else {
            &self.estado
        };
        f.render_widget(Paragraph::new(texto).cyan(), pie);
    }
}
fn editar(t: &mut ratatui::DefaultTerminal, p: &Path, l: &mut Libro) -> Res<()> {
    let mut v = Vista::default();
    loop {
        t.draw(|f| v.dibujar(f, l))?;
        let Event::Key(k) = event::read()? else {
            continue;
        };
        if k.kind == KeyEventKind::Release {
            continue;
        }
        let a = direccion(v.fila, v.col);
        v.estado.clear();
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let guardar = ctrl && k.code == K::Char('s');
        let salir = k.code == K::Char('q') || (ctrl && k.code == K::Char('c'));
        if let Some(s) = &mut v.edicion {
            match k.code {
                K::Esc => v.edicion = None,
                K::Enter | K::Char('s') if guardar || k.code == K::Enter => {
                    l.hojas[v.indice].1.editar(&a, s)?;
                    v.sucio = true;
                    v.edicion = None;
                }
                K::Backspace => {
                    s.pop();
                }
                K::Char(c) if !ctrl => s.push(c),
                _ => {}
            }
            if !guardar {
                continue;
            }
        }
        if guardar {
            match l.guardar(p) {
                Ok(()) => {
                    v.sucio = false;
                    v.estado = "Guardado".into()
                }
                Err(e) => v.estado = e.to_string(),
            }
        } else if salir {
            if !v.sucio || v.salir {
                return Ok(());
            }
            v.estado = "Cambios sin guardar. Pulsa q otra vez para descartarlos".into();
        } else {
            match k.code {
                K::Left => v.col = v.col.saturating_sub(1),
                K::Right => v.col = (v.col + 1).min(16383),
                K::Up => v.fila = v.fila.saturating_sub(1),
                K::Down => v.fila = (v.fila + 1).min(1048575),
                K::Tab => v.indice = (v.indice + 1) % l.hojas.len(),
                K::Enter | K::F(2) => v.edicion = Some(l.hojas[v.indice].1.entrada(&a).into()),
                K::Char(c) if !ctrl => v.edicion = Some(c.to_string()),
                K::Delete => {
                    l.hojas[v.indice].1.editar(&a, "")?;
                    v.sucio = true
                }
                _ => {}
            }
        }
        v.salir = salir;
    }
}
