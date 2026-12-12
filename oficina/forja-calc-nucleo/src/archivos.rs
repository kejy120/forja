use super::*;
use calamine::{open_workbook, Data, Reader, Xlsx};
use rust_xlsxwriter::{Formula, Workbook};
use std::{error::Error, fs::File, path::Path};
type Res<T> = Result<T, Box<dyn Error>>;
fn csv(p: &Path) -> Res<bool> {
    match p
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "csv" => Ok(true),
        "xlsx" => Ok(false),
        _ => Err("Se requiere .xlsx o .csv".into()),
    }
}
fn posicion((r, c): (u32, u32), i: usize, j: usize) -> Res<Pos> {
    let r = r as usize + i;
    let c = c as usize + j;
    if r >= 1048576 || c >= 16384 {
        return Err("Fuera de la hoja".into());
    }
    Ok(Pos(r as u32, c as u16))
}
impl Hoja {
    fn calcular_todo(&mut self) {
        let ps: Vec<_> = self.datos.keys().copied().collect();
        self.recalcular(ps);
    }
}
impl Libro {
    pub fn abrir(p: &Path) -> Res<Self> {
        if csv(p)? {
            let mut l = Self::nuevo();
            let h = &mut l.hojas[0].1;
            let mut rdr = csv::ReaderBuilder::new()
                .has_headers(false)
                .flexible(true)
                .from_path(p)?;
            for (i, row) in rdr.records().enumerate() {
                for (j, s) in row?.iter().enumerate() {
                    h.poner(posicion((0, 0), i, j)?, s);
                }
            }
            h.calcular_todo();
            return Ok(l);
        }
        let mut x: Xlsx<_> = open_workbook(p)?;
        let mut l = Self::default();
        for nombre in x.sheet_names() {
            let mut h = Hoja::default();
            let datos = x.worksheet_range(&nombre)?;
            let inicio = datos.start().unwrap_or_default();
            for (i, j, v) in datos.used_cells() {
                let s = match v {
                    Data::String(t) => format!("'{t}"),
                    Data::DateTime(d) => d.as_f64().to_string(),
                    _ => v.to_string(),
                };
                h.poner(posicion(inicio, i, j)?, &s);
            }
            let formulas = x.worksheet_formula(&nombre)?;
            let inicio = formulas.start().unwrap_or_default();
            for (i, j, f) in formulas.used_cells() {
                h.poner(posicion(inicio, i, j)?, &format!("={f}"));
            }
            h.calcular_todo();
            l.hojas.push((nombre, h));
        }
        if l.hojas.is_empty() {
            return Err("Libro sin hojas".into());
        }
        Ok(l)
    }
    pub fn guardar(&self, p: &Path) -> Res<()> {
        if self.hojas.is_empty() {
            return Err("Libro sin hojas".into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(p.parent().unwrap_or(Path::new(".")))?;
        if csv(p)? {
            self.escribir_csv(tmp.as_file_mut())?
        } else {
            self.escribir_xlsx(tmp.as_file_mut())?
        }
        tmp.as_file().sync_all()?;
        tmp.persist(p)?;
        Ok(())
    }
    fn escribir_csv(&self, file: &mut File) -> Res<()> {
        if self.hojas.len() != 1 {
            return Err("CSV admite una sola hoja".into());
        }
        let h = &self.hojas[0].1;
        let mut w = csv::Writer::from_writer(file);
        if let Some(fin) = h.datos.keys().max() {
            let col = h.datos.keys().map(|p| p.1).max().unwrap();
            for r in 0..=fin.0 {
                w.write_record(
                    (0..=col).map(|c| h.datos.get(&Pos(r, c)).map_or("", |v| v.entrada.as_str())),
                )?;
            }
        }
        w.flush()?;
        Ok(())
    }
    fn escribir_xlsx(&self, file: &mut File) -> Res<()> {
        let mut x = Workbook::new();
        for (nombre, h) in &self.hojas {
            let hoja = x.add_worksheet();
            hoja.set_name(nombre)?;
            for (&Pos(r, c), v) in &h.datos {
                if v.entrada.starts_with('=') {
                    hoja.write_formula(
                        r,
                        c,
                        Formula::new(formula::excel(&v.entrada)).set_result(v.valor.to_string()),
                    )?;
                } else {
                    match &v.valor {
                        Valor::Numero(n) => hoja.write_number(r, c, *n)?,
                        Valor::Booleano(b) => hoja.write_boolean(r, c, *b)?,
                        _ => hoja.write_string(r, c, v.valor.to_string())?,
                    };
                }
            }
        }
        x.save_to_writer(file)?;
        Ok(())
    }
}
