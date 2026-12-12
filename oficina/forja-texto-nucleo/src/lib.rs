#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub texto: String,
    pub negrita: bool,
    pub cursiva: bool,
    pub subrayado: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Estilo {
    #[default]
    Normal,
    Encabezado(u8),
    Lista,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parrafo {
    pub estilo: Estilo,
    pub runs: Vec<Run>,
}
impl Parrafo {
    pub fn nuevo(texto: &str) -> Self {
        Self {
            runs: vec![Run {
                texto: texto.into(),
                ..Run::default()
            }],
            ..Self::default()
        }
    }
    pub fn texto(&self) -> String {
        self.runs.iter().map(|r| r.texto.as_str()).collect()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bloque {
    Parrafo(Parrafo),
    Tabla(Vec<Vec<Parrafo>>),
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Documento {
    pub bloques: Vec<Bloque>,
}
impl Documento {
    pub fn desde_texto(s: &str) -> Self {
        Self {
            bloques: s
                .split('\n')
                .map(|l| Bloque::Parrafo(Parrafo::nuevo(l.trim_end_matches('\r'))))
                .collect(),
        }
    }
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
                        )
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
