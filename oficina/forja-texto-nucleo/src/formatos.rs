//! Lectura y guardado de documentos TXT, DOCX y ODT.

use super::{Bloque, Documento, Estilo, Parrafo, Run};
use roxmltree::Node;
use std::{
    fmt::Write as _,
    fs::File,
    io::{Read, Write},
    path::Path,
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};
type Res<T> = Result<T, Box<dyn std::error::Error>>;
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const MAX_XML: u64 = 16 * 1024 * 1024;
const MIME: &str = "application/vnd.oasis.opendocument.text";
fn extension(p: &Path) -> String {
    p.extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}
impl Documento {
    /// Lee un documento detectando el formato por la extensión.
    ///
    /// # Errors
    ///
    /// Si la ruta no se puede leer o el documento usa un formato inválido o no compatible.
    pub fn abrir(p: &Path) -> Res<Self> {
        match extension(p).as_str() {
            "txt" => Ok(Self::desde_texto(&std::fs::read_to_string(p)?)),
            "docx" => {
                let mut z = ZipArchive::new(File::open(p)?)?;
                let mut xml = String::new();
                z.by_name("word/document.xml")?
                    .take(MAX_XML + 1)
                    .read_to_string(&mut xml)?;
                if xml.len() as u64 > MAX_XML {
                    return Err("document.xml supera 16 MiB".into());
                }
                leer(&xml)
            }
            _ => Err("Entrada esperada: DOCX o TXT".into()),
        }
    }
    /// Escribe un documento según la extensión de destino.
    ///
    /// # Errors
    ///
    /// Si el formato no es compatible o la ruta no se puede escribir sin seguir enlaces.
    pub fn guardar(&self, p: &Path) -> Res<()> {
        let mut f = tempfile::NamedTempFile::new_in(p.parent().unwrap_or(Path::new(".")))?;
        match extension(p).as_str() {
            "txt" => f.write_all(self.texto().as_bytes())?,
            "docx" | "odt" => {
                let mut zip = ZipWriter::new(f.as_file_mut());
                let odt = extension(p) == "odt";
                let partes = if odt { self.odt() } else { self.docx() };
                for (nombre, xml) in partes {
                    if nombre != "mimetype" {
                        roxmltree::Document::parse(&xml)?;
                    }
                    zip.start_file(
                        nombre,
                        SimpleFileOptions::default().compression_method(if nombre == "mimetype" {
                            CompressionMethod::Stored
                        } else {
                            CompressionMethod::Deflated
                        }),
                    )?;
                    zip.write_all(xml.as_bytes())?;
                }
                zip.finish()?;
            }
            _ => return Err("Salida esperada: DOCX, ODT o TXT".into()),
        }
        f.persist(p)?;
        Ok(())
    }
}
fn hijos<'a, 'i>(n: Node<'a, 'i>, tag: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(move |c| c.has_tag_name((W, tag)))
}
fn parrafo(n: Node) -> Parrafo {
    let mut p = Parrafo::default();
    if let Some(prop) = hijos(n, "pPr").next() {
        let estilo = hijos(prop, "pStyle")
            .next()
            .and_then(|s| s.attribute((W, "val")))
            .unwrap_or("");
        if let Some(k) = estilo
            .strip_prefix("Heading")
            .and_then(|v| v.parse().ok())
            .filter(|k| (1..=9).contains(k))
        {
            p.estilo = Estilo::Encabezado(k);
        } else if estilo == "ListBullet" || hijos(prop, "numPr").next().is_some() {
            p.estilo = Estilo::Lista;
        }
    }
    for r in n.descendants().filter(|r| r.has_tag_name((W, "r"))) {
        let activo = |tag| {
            hijos(r, "rPr").flat_map(|pr| hijos(pr, tag)).any(|e| {
                !matches!(
                    e.attribute((W, "val")),
                    Some("none" | "false" | "off" | "0")
                )
            })
        };
        let mut texto = String::new();
        for c in r.children().filter(|c| c.tag_name().namespace() == Some(W)) {
            match c.tag_name().name() {
                "t" => texto.push_str(c.text().unwrap_or_default()),
                "br" | "cr" => texto.push('\n'),
                "tab" => texto.push('\t'),
                _ => (),
            }
        }
        p.runs.push(Run {
            texto,
            negrita: activo("b"),
            cursiva: activo("i"),
            subrayado: activo("u"),
        });
    }
    p
}
fn leer(xml: &str) -> Res<Documento> {
    let arbol = roxmltree::Document::parse_with_options(
        xml,
        roxmltree::ParsingOptions {
            nodes_limit: 500_000,
            ..Default::default()
        },
    )?;
    let raiz = arbol.root_element();
    if !raiz.has_tag_name((W, "document")) {
        return Err("Documento WordprocessingML inválido".into());
    }
    let cuerpo = hijos(raiz, "body").next().ok_or("Falta w:body")?;
    let mut bloques = vec![];
    for n in cuerpo.children() {
        if n.has_tag_name((W, "p")) {
            bloques.push(Bloque::Parrafo(parrafo(n)));
        } else if n.has_tag_name((W, "tbl")) {
            let filas = hijos(n, "tr")
                .map(|fila| {
                    hijos(fila, "tc")
                        .map(|celda| {
                            let mut ps = hijos(celda, "p").map(parrafo);
                            let mut p = ps.next().unwrap_or_default();
                            for otro in ps {
                                p.runs.push(Run {
                                    texto: "\n".into(),
                                    ..Default::default()
                                });
                                p.runs.extend(otro.runs);
                            }
                            p
                        })
                        .collect()
                })
                .collect();
            bloques.push(Bloque::Tabla(filas));
        }
    }
    Ok(Documento { bloques })
}
fn escapar(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn escribir_p(p: &Parrafo) -> String {
    let mut xml = String::from("<w:p>");
    match p.estilo {
        Estilo::Normal => (),
        Estilo::Encabezado(n) => {
            write!(xml, r#"<w:pPr><w:pStyle w:val="Heading{n}"/></w:pPr>"#)
                .expect("escribir en String no falla");
        }
        Estilo::Lista => {
            xml += r#"<w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>"#;
        }
    }
    for r in &p.runs {
        xml += "<w:r><w:rPr>";
        if r.negrita {
            xml += "<w:b/>";
        }
        if r.cursiva {
            xml += "<w:i/>";
        }
        if r.subrayado {
            xml += r#"<w:u w:val="single"/>"#;
        }
        xml += "</w:rPr><w:t xml:space=\"preserve\">";
        xml += &escapar(&r.texto)
            .replace('\n', "</w:t><w:br/><w:t xml:space=\"preserve\">")
            .replace('\t', "</w:t><w:tab/><w:t xml:space=\"preserve\">");
        xml += "</w:t></w:r>";
    }
    xml + "</w:p>"
}
impl Documento {
    fn docx(&self) -> Vec<(&'static str, String)> {
        let mut xml = format!(r#"<w:document xmlns:w="{W}"><w:body>"#);
        for b in &self.bloques {
            match b {
                Bloque::Parrafo(p) => xml += &escribir_p(p),
                Bloque::Tabla(filas) => {
                    xml += "<w:tbl><w:tblPr/><w:tblGrid>";
                    xml += &"<w:gridCol/>"
                        .repeat(filas.iter().map(Vec::len).max().unwrap_or_default());
                    xml += "</w:tblGrid>";
                    for fila in filas {
                        xml += "<w:tr>";
                        for p in fila {
                            xml += "<w:tc>";
                            xml += &escribir_p(p);
                            xml += "</w:tc>";
                        }
                        xml += "</w:tr>";
                    }
                    xml += "</w:tbl>";
                }
            }
        }
        xml += "</w:body></w:document>";
        let mut estilos = format!(
            r#"<w:styles xmlns:w="{W}"><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#
        );
        for n in 1..=9 {
            write!(estilos,
                r#"<w:style w:type="paragraph" w:styleId="Heading{n}"><w:name w:val="heading {n}"/><w:basedOn w:val="Normal"/><w:pPr><w:outlineLvl w:val="{}"/></w:pPr><w:rPr><w:b/><w:sz w:val="{}"/></w:rPr></w:style>"#,
                n - 1,
                40 - 2 * n
            )
            .expect("escribir en String no falla");
        }
        estilos += "</w:styles>";
        let lista = format!(
            r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
        );
        vec![
            ("[Content_Types].xml", include_str!("tipos.xml").into()),
            ("_rels/.rels", include_str!("raiz.xml").into()),
            (
                "word/_rels/document.xml.rels",
                include_str!("relaciones.xml").into(),
            ),
            ("word/document.xml", xml),
            ("word/styles.xml", estilos),
            ("word/numbering.xml", lista),
        ]
    }
    fn odt(&self) -> Vec<(&'static str, String)> {
        let mut xml = String::from(
            r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3"><office:body><office:text>"#,
        );
        for linea in self.texto().split('\n') {
            xml += "<text:p>";
            xml += &escapar(linea)
                .replace(' ', "<text:s/>")
                .replace('\t', "<text:tab/>");
            xml += "</text:p>";
        }
        xml += "</office:text></office:body></office:document-content>";
        vec![
            ("mimetype", MIME.into()),
            (
                "META-INF/manifest.xml",
                format!(
                    r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:media-type="{MIME}"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#
                ),
            ),
            ("content.xml", xml),
        ]
    }
}
#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn ida_y_vuelta() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("a.docx");
        let mut titulo = Parrafo::nuevo(" A&B <ñ> ");
        titulo.estilo = Estilo::Encabezado(2);
        titulo.runs.push(Run {
            texto: "\t🦀\nfin".into(),
            negrita: true,
            cursiva: true,
            subrayado: true,
        });
        let mut item = Parrafo::nuevo("uno");
        item.estilo = Estilo::Lista;
        let d = Documento {
            bloques: vec![
                Bloque::Parrafo(titulo),
                Bloque::Parrafo(item),
                Bloque::Tabla(vec![vec![Parrafo::nuevo("a"), Parrafo::nuevo("b")]]),
            ],
        };
        d.guardar(&ruta).unwrap();
        assert_eq!(Documento::abrir(&ruta).unwrap(), d);
        let mut z = ZipArchive::new(File::open(ruta).unwrap()).unwrap();
        assert!(z.by_name("word/styles.xml").unwrap().size() > 100);
    }
    #[test]
    fn prefijo_alternativo() {
        let xml = format!(
            r#"<x:document xmlns:x="{W}"><x:body><x:p><x:r><x:rPr><x:b x:val="0"/><x:i/></x:rPr><x:t>Dos</x:t><x:tab/><x:t>tres</x:t></x:r></x:p></x:body></x:document>"#
        );
        let d = leer(&xml).unwrap();
        let Bloque::Parrafo(p) = &d.bloques[0] else {
            panic!()
        };
        assert_eq!(p.texto(), "Dos\ttres");
        assert!(!p.runs[0].negrita && p.runs[0].cursiva);
        assert!(leer("<document/>").is_err());
    }
    #[test]
    fn paquete_odt() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("a.odt");
        Documento::desde_texto("a & b\nñ").guardar(&ruta).unwrap();
        let mut z = ZipArchive::new(File::open(ruta).unwrap()).unwrap();
        let mut mime = String::new();
        {
            let mut f = z.by_index(0).unwrap();
            assert_eq!(f.name().unwrap(), "mimetype");
            assert_eq!(f.compression(), CompressionMethod::Stored);
            f.read_to_string(&mut mime).unwrap();
        }
        assert_eq!(mime, MIME);
        assert!(z.by_name("META-INF/manifest.xml").is_ok());
        let mut xml = String::new();
        z.by_name("content.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        assert!(xml.contains("a<text:s/>&amp;<text:s/>b</text:p><text:p>ñ"));
    }
}
