//! Lectura de planillas externas y escritura de libros XLSX.

use super::{formula, Hoja, Libro, Pos, Valor};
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
    let r = r
        .checked_add(u32::try_from(i)?)
        .ok_or("Fila fuera de la hoja")?;
    let c = c
        .checked_add(u32::try_from(j)?)
        .ok_or("Columna fuera de la hoja")?;
    if r >= 1_048_576 || c >= 16_384 {
        return Err("Fuera de la hoja".into());
    }
    Ok(Pos(r, u16::try_from(c)?))
}
impl Hoja {
    fn calcular_todo(&mut self) {
        let ps: Vec<_> = self.datos.keys().copied().collect();
        self.recalcular(ps);
    }
}
impl Libro {
    /// Importa todas las hojas de un XLSX o la hoja única de un CSV.
    ///
    /// # Errors
    ///
    /// Si el archivo no se puede leer o no es una planilla compatible.
    pub fn abrir(ruta: &Path) -> Res<Self> {
        if csv(ruta)? {
            let mut libro = Self::nuevo();
            let hoja = &mut libro.hojas[0].1;
            let mut rdr = csv::ReaderBuilder::new()
                .has_headers(false)
                .flexible(true)
                .from_path(ruta)?;
            for (i, row) in rdr.records().enumerate() {
                for (j, texto) in row?.iter().enumerate() {
                    hoja.poner(posicion((0, 0), i, j)?, texto);
                }
            }
            hoja.calcular_todo();
            return Ok(libro);
        }
        let mut xlsx: Xlsx<_> = open_workbook(ruta)?;
        let mut libro = Self::default();
        for nombre in xlsx.sheet_names() {
            let mut hoja = Hoja::default();
            let datos = xlsx.worksheet_range(&nombre)?;
            let inicio = datos.start().unwrap_or_default();
            for (i, j, valor) in datos.used_cells() {
                let texto = match valor {
                    Data::String(t) => format!("'{t}"),
                    Data::DateTime(d) => d.as_f64().to_string(),
                    _ => valor.to_string(),
                };
                hoja.poner(posicion(inicio, i, j)?, &texto);
            }
            let formulas = xlsx.worksheet_formula(&nombre)?;
            let inicio = formulas.start().unwrap_or_default();
            for (i, j, formula) in formulas.used_cells() {
                hoja.poner(posicion(inicio, i, j)?, &format!("={formula}"));
            }
            hoja.calcular_todo();
            libro.hojas.push((nombre, hoja));
        }
        if libro.hojas.is_empty() {
            return Err("Libro sin hojas".into());
        }
        Ok(libro)
    }
    /// Guarda de forma atómica en XLSX o exporta la primera hoja en CSV.
    ///
    /// # Errors
    ///
    /// Si la ruta o los datos no se pueden representar o escribir en el formato elegido.
    pub fn guardar(&self, p: &Path) -> Res<()> {
        if self.hojas.is_empty() {
            return Err("Libro sin hojas".into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(p.parent().unwrap_or(Path::new(".")))?;
        if csv(p)? {
            self.escribir_csv(tmp.as_file_mut())?;
        } else {
            self.escribir_xlsx(tmp.as_file_mut())?;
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
