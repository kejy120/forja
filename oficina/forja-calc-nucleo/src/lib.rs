//! Modelo de libros, celdas y dependencias de fórmulas de Forja Calc.

mod formula;
use formula::Expr;
use std::collections::{HashMap, HashSet};
#[derive(Clone, Debug, PartialEq, Default)]
/// Resultado de evaluar una celda, separado de su entrada original.
pub enum Valor {
    /// Número finito.
    Numero(f64),
    /// Texto literal.
    Texto(String),
    /// Valor lógico.
    Booleano(bool),
    /// Celda sin contenido.
    #[default]
    Vacio,
    /// Código de error de hoja de cálculo.
    Error(&'static str),
}
impl std::fmt::Display for Valor {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Numero(n) => write!(f, "{n}"),
            Self::Texto(s) => f.write_str(s),
            Self::Booleano(b) => f.write_str(if *b { "TRUE" } else { "FALSE" }),
            Self::Vacio => Ok(()),
            Self::Error(e) => f.write_str(e),
        }
    }
}
#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq, Ord, PartialOrd)]
struct Pos(u32, u16);
impl Pos {
    fn parse(s: &str) -> Option<Self> {
        let s = s.replace('$', "").to_ascii_uppercase();
        let i = s.find(|c: char| c.is_ascii_digit())?;
        let (col, row) = s.split_at(i);
        if col.is_empty() || col.len() > 3 || !col.bytes().all(|b| b.is_ascii_uppercase()) {
            return None;
        }
        let c = col.bytes().fold(0u16, |n, b| n * 26 + u16::from(b - 64));
        let r: u32 = row.parse().ok()?;
        if !(1..=1_048_576).contains(&r) || c > 16_384 {
            return None;
        }
        Some(Self(r - 1, c - 1))
    }
}
/// Convierte una fila y una columna de base cero a una dirección A1.
#[must_use]
pub fn direccion(fila: u32, col: u16) -> String {
    let mut c = u32::from(col) + 1;
    let mut s = String::new();
    while c > 0 {
        c -= 1;
        s.insert(0, (65 + (c % 26) as u8) as char);
        c /= 26;
    }
    format!("{s}{}", fila + 1)
}
#[derive(Default)]
/// Libro con hojas nombradas en el orden en que aparecen en el archivo.
pub struct Libro {
    /// Hojas con su nombre visible.
    pub hojas: Vec<(String, Hoja)>,
}
impl Libro {
    #[must_use]
    /// Crea un libro vacío con la hoja inicial.
    pub fn nuevo() -> Self {
        Self {
            hojas: vec![("Hoja1".into(), Hoja::default())],
        }
    }
    #[must_use]
    /// Busca una hoja por su nombre.
    pub fn hoja(&self, n: &str) -> Option<&Hoja> {
        self.hojas
            .iter()
            .find(|(s, _)| s.eq_ignore_ascii_case(n))
            .map(|(_, h)| h)
    }
}
struct Celda {
    entrada: String,
    expr: Expr,
    valor: Valor,
    deps: HashSet<Pos>,
}
#[derive(Default)]
/// Celdas de una planilla, con sus entradas y dependencias calculadas.
pub struct Hoja {
    datos: HashMap<Pos, Celda>,
    usuarios: HashMap<Pos, HashSet<Pos>>,
}
impl Hoja {
    #[must_use]
    /// Devuelve la expresión o el texto original de la celda.
    pub fn entrada(&self, a: &str) -> &str {
        Pos::parse(a)
            .and_then(|p| self.datos.get(&p))
            .map_or("", |c| &c.entrada)
    }
    #[must_use]
    /// Devuelve el resultado calculado para la dirección indicada.
    pub fn valor(&self, a: &str) -> Valor {
        Pos::parse(a).map_or(Valor::Error("#REF!"), |p| self.leer(p))
    }
    fn leer(&self, p: Pos) -> Valor {
        self.datos
            .get(&p)
            .map(|c| c.valor.clone())
            .unwrap_or_default()
    }
    /// Devuelve el tamaño del subgrafo afectado, incluida la edición.
    /// Cambia la entrada de una celda y actualiza las dependencias.
    ///
    /// # Errors
    ///
    /// Si la dirección no es válida.
    pub fn editar(&mut self, a: &str, s: &str) -> Result<usize, String> {
        let p = Pos::parse(a).ok_or("Dirección inválida")?;
        self.poner(p, s);
        Ok(self.recalcular([p]))
    }
    fn poner(&mut self, p: Pos, s: &str) {
        if let Some(old) = self.datos.remove(&p) {
            for d in old.deps {
                if let Some(u) = self.usuarios.get_mut(&d) {
                    u.remove(&p);
                    if u.is_empty() {
                        self.usuarios.remove(&d);
                    }
                }
            }
        }
        if s.is_empty() {
            return;
        }
        let (expr, deps) = formula::analizar(s);
        for d in &deps {
            self.usuarios.entry(*d).or_default().insert(p);
        }
        self.datos.insert(
            p,
            Celda {
                entrada: s.into(),
                expr,
                valor: Valor::Vacio,
                deps,
            },
        );
    }
    fn recalcular(&mut self, raices: impl IntoIterator<Item = Pos>) -> usize {
        let mut cola: Vec<_> = raices.into_iter().collect();
        let mut afectados = HashSet::new();
        while let Some(p) = cola.pop() {
            if afectados.insert(p) {
                cola.extend(self.usuarios.get(&p).into_iter().flatten().copied());
            }
        }
        // Kahn sólo sobre los descendientes. Las demás dependencias ya tienen caché válida.
        let mut pendientes = HashMap::new();
        for &p in &afectados {
            let n = self
                .datos
                .get(&p)
                .map_or(0, |c| c.deps.intersection(&afectados).count());
            if n == 0 {
                cola.push(p);
            }
            pendientes.insert(p, n);
        }
        while let Some(p) = cola.pop() {
            pendientes.remove(&p);
            if let Some(c) = self.datos.get(&p) {
                let v = c.expr.eval(self).unwrap_or_else(Valor::Error);
                self.datos.get_mut(&p).unwrap().valor = v;
            }
            for u in self.usuarios.get(&p).into_iter().flatten() {
                let n = pendientes.get_mut(u).unwrap();
                *n -= 1;
                if *n == 0 {
                    cola.push(*u);
                }
            }
        }
        for p in pendientes.keys() {
            self.datos.get_mut(p).unwrap().valor = Valor::Error("#CICLO!");
        }
        afectados.len()
    }
}
mod archivos;
