//! Análisis de fórmulas, referencias y rangos de celdas.

use super::{HashSet, Hoja, Pos, Valor};
use Valor::{Booleano, Error, Numero, Texto, Vacio};
type Res<T> = Result<T, &'static str>;
const MAL: &str = "#VALOR!";
pub(super) enum Expr {
    Literal(Valor),
    Ref(Pos),
    Rango(Vec<Pos>),
    Bin(String, Box<Expr>, Box<Expr>),
    Funcion(String, Vec<Expr>),
}
fn numero(n: f64) -> Res<Valor> {
    if n.is_finite() {
        Ok(Numero(n))
    } else {
        Err("#NUM!")
    }
}
fn num(v: &Valor) -> Res<f64> {
    match v {
        Numero(n) => Ok(*n),
        Booleano(b) => Ok(u8::from(*b).into()),
        Vacio => Ok(0.),
        _ => Err(MAL),
    }
}
fn leer(h: &Hoja, p: Pos) -> Res<Valor> {
    match h.leer(p) {
        Error(e) => Err(e),
        v => Ok(v),
    }
}
// Evita que una cadena de referencias duplique el texto sin límite.
#[derive(Default)]
struct Concatenacion {
    texto: String,
    caracteres: usize,
}
impl Concatenacion {
    fn agregar(&mut self, valor: Valor) -> Res<()> {
        let texto = match valor {
            Texto(s) => s,
            otro => otro.to_string(),
        };
        self.caracteres += texto.chars().count();
        if self.caracteres > 32_767 {
            return Err(MAL);
        }
        self.texto.push_str(&texto);
        Ok(())
    }
}
impl Expr {
    #[expect(
        clippy::many_single_char_names,
        clippy::cast_precision_loss,
        reason = "usa notación de operandos y el límite de celdas mantiene el conteo exacto en f64"
    )]
    pub(super) fn eval(&self, h: &Hoja) -> Res<Valor> {
        match self {
            Self::Literal(Error(e)) => Err(e),
            Self::Literal(v) => Ok(v.clone()),
            Self::Ref(p) => leer(h, *p),
            Self::Rango(_) => Err(MAL),
            Self::Bin(op, a, b) => {
                let a = a.eval(h)?;
                let b = b.eval(h)?;
                match op.as_str() {
                    "&" => {
                        let mut salida = Concatenacion::default();
                        salida.agregar(a)?;
                        salida.agregar(b)?;
                        return Ok(Texto(salida.texto));
                    }
                    "=" => return Ok(Booleano(a == b)),
                    "<>" => return Ok(Booleano(a != b)),
                    _ => {}
                }
                let (x, y) = (num(&a)?, num(&b)?);
                numero(match op.as_str() {
                    "+" => x + y,
                    "-" => x - y,
                    "*" => x * y,
                    "/" if y == 0. => return Err("#DIV/0!"),
                    "/" => x / y,
                    "^" => x.powf(y),
                    ">" => return Ok(Booleano(x > y)),
                    "<" => return Ok(Booleano(x < y)),
                    ">=" => return Ok(Booleano(x >= y)),
                    "<=" => return Ok(Booleano(x <= y)),
                    _ => return Err(MAL),
                })
            }
            Self::Funcion(f, args) if f == "IF" => {
                if !(2..=3).contains(&args.len()) {
                    return Err(MAL);
                }
                if num(&args[0].eval(h)?)? == 0. {
                    args.get(2).map_or(Ok(Booleano(false)), |e| e.eval(h))
                } else {
                    args[1].eval(h)
                }
            }
            Self::Funcion(f, args) => {
                let mut vals = Vec::new();
                let mut texto =
                    matches!(f.as_str(), "CONCATENATE" | "CONCAT").then(Concatenacion::default);
                let mut agregar = |v| {
                    if let Some(s) = &mut texto {
                        s.agregar(v)
                    } else {
                        vals.push(v);
                        Ok(())
                    }
                };
                for a in args {
                    if let Self::Rango(ps) = a {
                        for p in ps {
                            agregar(leer(h, *p)?)?;
                        }
                    } else {
                        agregar(a.eval(h)?)?;
                    }
                }
                if let Some(s) = texto {
                    return Ok(Texto(s.texto));
                }
                let ns = vals
                    .iter()
                    .filter_map(|v| if let Numero(n) = v { Some(*n) } else { None });
                numero(match f.as_str() {
                    "SUM" => ns.sum(),
                    "COUNT" => ns.count() as f64,
                    "MIN" => ns.reduce(f64::min).unwrap_or_default(),
                    "MAX" => ns.reduce(f64::max).unwrap_or_default(),
                    "AVERAGE" => {
                        let n = ns.clone().count();
                        if n == 0 {
                            return Err("#DIV/0!");
                        }
                        ns.sum::<f64>() / n as f64
                    }
                    _ => return Err("#NOMBRE?"),
                })
            }
        }
    }
}
// Sólo traducir identificadores de función, nunca cadenas entre comillas.
pub(super) fn excel(s: &str) -> String {
    let mut out = String::new();
    let mut texto = false;
    let mut palabra = String::new();
    let mut chars = s.chars().chain(['\0']).peekable();
    while let Some(ch) = chars.next() {
        if !texto && ch.is_whitespace() && !palabra.is_empty() {
            while chars.peek().is_some_and(|c| c.is_whitespace()) {
                chars.next();
            }
            if chars.peek() == Some(&'(') {
                continue;
            }
        }
        if !texto && (ch.is_ascii_alphanumeric() || ch == '_') {
            palabra.push(ch);
            continue;
        }
        if ch == '(' {
            out.push_str(match palabra.to_ascii_uppercase().as_str() {
                "SUMA" => "SUM",
                "SI" => "IF",
                "PROMEDIO" => "AVERAGE",
                "CONTAR" => "COUNT",
                "CONCATENAR" => "CONCATENATE",
                _ => &palabra,
            });
        } else {
            out.push_str(&palabra);
        }
        palabra.clear();
        if ch == '"' {
            texto = !texto;
        }
        if ch != '\0' {
            out.push(if !texto && ch == ';' { ',' } else { ch });
        }
    }
    out
}
struct Parser<'a> {
    s: &'a str,
    deps: HashSet<Pos>,
    restantes: usize,
    area: usize,
}
impl<'a> Parser<'a> {
    fn tomar(&mut self, t: &str) -> bool {
        self.s = self.s.trim_start();
        if let Some(r) = self.s.strip_prefix(t) {
            self.s = r;
            true
        } else {
            false
        }
    }
    fn token(&mut self) -> &'a str {
        self.s = self.s.trim_start();
        let n = self
            .s
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || b"$._".contains(b))
            .count();
        let (t, r) = self.s.split_at(n);
        self.s = r;
        t
    }
    fn expr(&mut self, min: u8) -> Res<Expr> {
        self.restantes = self.restantes.checked_sub(1).ok_or(MAL)?;
        let mut a = self.atomo()?;
        loop {
            self.s = self.s.trim_start();
            let Some((op, p)) = [
                ("<=", 1),
                (">=", 1),
                ("<>", 1),
                ("<", 1),
                (">", 1),
                ("=", 1),
                ("&", 2),
                ("+", 3),
                ("-", 3),
                ("*", 4),
                ("/", 4),
                ("^", 5),
            ]
            .into_iter()
            .find(|(op, p)| *p >= min && self.s.starts_with(op)) else {
                break;
            };
            self.tomar(op);
            a = Expr::Bin(op.into(), Box::new(a), Box::new(self.expr(p + 1)?));
        }
        Ok(a)
    }
    fn atomo(&mut self) -> Res<Expr> {
        if self.tomar("(") {
            let v = self.expr(1)?;
            return self.tomar(")").then_some(v).ok_or(MAL);
        }
        if self.tomar("-") {
            return Ok(Expr::Bin(
                "-".into(),
                Box::new(Expr::Literal(Numero(0.))),
                Box::new(self.expr(6)?),
            ));
        }
        if self.tomar("+") {
            return self.expr(6);
        }
        if self.tomar("\"") {
            let mut s = String::new();
            loop {
                let (part, r) = self.s.split_once('"').ok_or(MAL)?;
                s.push_str(part);
                self.s = r;
                if let Some(r) = r.strip_prefix('"') {
                    s.push('"');
                    self.s = r;
                } else {
                    break;
                }
            }
            return Ok(Expr::Literal(Texto(s)));
        }
        let t = self.token().to_ascii_uppercase();
        if t.is_empty() {
            return Err(MAL);
        }
        if self.tomar("(") {
            let mut args = vec![];
            if !self.tomar(")") {
                loop {
                    args.push(self.expr(1)?);
                    if self.tomar(")") {
                        break;
                    }
                    if !self.tomar(",") {
                        return Err(MAL);
                    }
                }
            }
            return Ok(Expr::Funcion(t, args));
        }
        if let Ok(n) = t.parse() {
            return Ok(Expr::Literal(numero(n)?));
        }
        if t == "TRUE" || t == "FALSE" {
            return Ok(Expr::Literal(Booleano(t == "TRUE")));
        }
        let a = Pos::parse(&t).ok_or("#REF!")?;
        if !self.tomar(":") {
            self.deps.insert(a);
            return Ok(Expr::Ref(a));
        }
        let b = Pos::parse(self.token()).ok_or("#REF!")?;
        let area = (a.0.abs_diff(b.0) as usize + 1)
            .checked_mul(a.1.abs_diff(b.1) as usize + 1)
            .ok_or(MAL)?;
        self.area = self.area.checked_sub(area).ok_or("#NUM!")?;
        let mut ps = Vec::with_capacity(area);
        for r in a.0.min(b.0)..=a.0.max(b.0) {
            for c in a.1.min(b.1)..=a.1.max(b.1) {
                let p = Pos(r, c);
                ps.push(p);
                self.deps.insert(p);
            }
        }
        Ok(Expr::Rango(ps))
    }
}
pub(super) fn analizar(s: &str) -> (Expr, HashSet<Pos>) {
    if let Some(f) = s.strip_prefix('=') {
        let f = excel(f);
        let mut p = Parser {
            s: &f,
            deps: HashSet::new(),
            restantes: 256,
            area: 1_048_576,
        };
        return match p.expr(1) {
            Ok(e) if p.s.trim().is_empty() => (e, p.deps),
            e => (Expr::Literal(Error(e.err().unwrap_or(MAL))), HashSet::new()),
        };
    }
    let v = if let Some(s) = s.strip_prefix('\'') {
        Texto(s.into())
    } else if let Ok(n) = s.parse() {
        numero(n).unwrap_or_else(Error)
    } else if s.eq_ignore_ascii_case("true") || s.eq_ignore_ascii_case("false") {
        Booleano(s.eq_ignore_ascii_case("true"))
    } else {
        Texto(s.into())
    };
    (Expr::Literal(v), HashSet::new())
}
