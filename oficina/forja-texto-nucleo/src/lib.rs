//! Modelo de documentos con párrafos, tablas y formato de caracteres.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// Tramo de texto con formato de caracteres uniforme.
pub struct Run {
    /// Texto visible del tramo.
    pub texto: String,
    /// Peso tipográfico negrita.
    pub negrita: bool,
    /// Estilo cursivo.
    pub cursiva: bool,
    /// Subrayado simple.
    pub subrayado: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// Formato de bloque de un párrafo.
pub enum Estilo {
    /// Párrafo sin estilo especial.
    #[default]
    Normal,
    /// Encabezado con nivel de 1 a 9.
    Encabezado(u8),
    /// Elemento de lista con viñeta.
    Lista,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// Párrafo con estilo de bloque y tramos de texto en orden.
pub struct Parrafo {
    /// Formato aplicado al bloque.
    pub estilo: Estilo,
    /// Tramos de texto en orden de lectura.
    pub runs: Vec<Run>,
}
impl Parrafo {
    #[must_use]
    /// Crea un párrafo normal con un único tramo sin formato.
    pub fn nuevo(texto: &str) -> Self {
        Self {
            runs: vec![Run {
                texto: texto.into(),
                ..Run::default()
            }],
            ..Self::default()
        }
    }
    #[must_use]
    /// Concatena los tramos del párrafo sin formato.
    pub fn texto(&self) -> String {
        self.runs.iter().map(|r| r.texto.as_str()).collect()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
/// Elemento de nivel superior en el documento.
pub enum Bloque {
    /// Párrafo independiente.
    Parrafo(Parrafo),
    /// Tabla organizada en filas de celdas.
    Tabla(Vec<Vec<Parrafo>>),
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// Documento ordenado de párrafos y tablas.
pub struct Documento {
    /// Bloques en orden de aparición.
    pub bloques: Vec<Bloque>,
}
impl Documento {
    #[must_use]
    /// Construye un párrafo por línea, preservando líneas vacías.
    pub fn desde_texto(s: &str) -> Self {
        Self {
            bloques: s
                .split('\n')
                .map(|l| Bloque::Parrafo(Parrafo::nuevo(l.trim_end_matches('\r'))))
                .collect(),
        }
    }
    /// Representa el documento como líneas de texto sin formato.
    #[must_use]
    pub fn texto(&self) -> String {
        let mut lineas = vec![];
        for b in &self.bloques {
            match b {
                Bloque::Parrafo(p) => lineas.push(if p.estilo == Estilo::Lista {
                    format!("• {}", p.texto())
                } else {
                    p.texto()
                }),
                Bloque::Tabla(filas) => {
                    for fila in filas {
                        lineas.push(
                            fila.iter()
                                .map(Parrafo::texto)
                                .collect::<Vec<_>>()
                                .join("\t"),
                        );
                    }
                }
            }
        }
        lineas.join("\n")
    }
}
#[test]
fn bloques_en_orden() {
    let mut d = Documento::desde_texto("Título\r\n\n");
    let mut p = Parrafo::nuevo("un ");
    p.estilo = Estilo::Lista;
    p.runs.push(Run {
        texto: "ítem".into(),
        negrita: true,
        ..Run::default()
    });
    d.bloques.push(Bloque::Parrafo(p));
    d.bloques.push(Bloque::Tabla(vec![vec![
        Parrafo::nuevo("A"),
        Parrafo::nuevo("B"),
    ]]));
    assert_eq!(d.texto(), "Título\n\n\n• un ítem\nA\tB");
}
mod formatos;

#[cfg(unix)]
#[test]
fn guardado_privado_no_sigue_enlaces() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let d = tempfile::tempdir().unwrap();
    let original = d.path().join("original");
    std::fs::write(&original, "intacto").unwrap();
    for ext in ["txt", "docx", "odt"] {
        let salida = d.path().join(format!("salida.{ext}"));
        symlink(&original, &salida).unwrap();
        Documento::desde_texto("nuevo").guardar(&salida).unwrap();
        assert!(!salida.is_symlink());
        assert_eq!(salida.metadata().unwrap().permissions().mode() & 0o077, 0);
        assert_eq!(std::fs::read_to_string(&original).unwrap(), "intacto");
    }
}
