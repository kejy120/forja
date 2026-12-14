use super::{catalogo::Disco, cuenta::Datos, vistas::tarjeta, App, Mensaje};
use forja_install::{ejecucion, mismo_pc, particiones, Config};
use iced::{
    widget::{button, checkbox, column, container, row, slider, text, text_input, Column, Space},
    Color, Element, Length,
};
use std::fmt::Write;
const GIB: u64 = 1 << 30;
const MIB: u64 = 1 << 20;
const TONOS: [Color; 5] = [
    Color::from_rgb(0.38, 0.71, 0.91),
    Color::from_rgb(0.69, 0.57, 0.93),
    Color::from_rgb(0.4, 0.8, 0.65),
    Color::from_rgb(0.95, 0.57, 0.24),
    Color::from_rgb(0.65, 0.68, 0.76),
];
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    #[default]
    Borrar,
    Junto,
    Reemplazar,
    Manual,
}
#[derive(Default)]
pub struct Editor {
    modo: Modo,
    objetivo: usize,
    liberar: u32,
    filas: Vec<Fila>,
}
struct Fila {
    ruta: String,
    gib: String,
    montaje: String,
    formato: bool,
    luks: bool,
    fs: String,
    original: u64,
}
#[derive(Clone)]
pub enum Accion {
    Modo(Modo),
    Objetivo(usize),
    Liberar(u32),
    Cifrar(bool),
    Crear,
    Borrar(usize),
    Tamano(usize, String),
    Montaje(usize, String),
    Formato(usize, bool),
    Luks(usize, bool),
    Fs(usize),
}
fn mensaje(a: Accion) -> Mensaje {
    Mensaje::Particion(a)
}
pub fn limpiar(c: &mut Config) {
    c.estrategia = "borrar".into();
    c.sistema_previo.clear();
    c.sistema_uuid.clear();
    c.home_existente.clear();
    c.rescatar_origen.clear();
    c.rescatar_destino.clear();
    c.encoger.clear();
    c.encoger_gib = 0;
    c.manual.clear();
}
fn tamano(n: u64) -> String {
    if n < GIB {
        format!("{} MiB", n / MIB)
    } else {
        format!("{}.{:01} GiB", n / GIB, (n % GIB) * 10 / GIB)
    }
}
impl Disco {
    fn ocupado(&self) -> bool {
        !self.children.is_empty() || self.fstype.is_some() || self.pttype.is_some()
    }
    fn libre_contiguo(&self) -> u64 {
        let mut fin = MIB;
        let mut mayor = 0;
        let mut partes: Vec<_> = self.children.iter().collect();
        partes.sort_by_key(|p| p.start);
        for p in partes {
            let Some(inicio) = p.start.and_then(|x| x.checked_mul(512)) else {
                return 0;
            };
            mayor = mayor.max(inicio.saturating_sub(fin));
            fin = fin.max(inicio.saturating_add(p.size));
        }
        mayor.max(self.size.saturating_sub(fin).saturating_sub(MIB))
    }
    fn maximo(&self) -> u32 {
        u32::try_from((self.size / GIB).saturating_sub(8)).unwrap_or(u32::MAX)
    }
}
impl Fila {
    fn bytes(&self) -> u64 {
        if self.original > 0 {
            self.original
        } else {
            self.gib.parse::<u64>().unwrap_or(0).saturating_mul(GIB)
        }
    }
}
impl Editor {
    /// Modos que modifican particiones existentes con el motor transaccional.
    pub fn avanzado(&self) -> bool {
        matches!(self.modo, Modo::Manual | Modo::Reemplazar) || self.liberar > 0
    }
    pub fn descripcion(&self, c: &Config) -> String {
        let mut s=format!("{} · antes de modificar datos se exige un rescate externo verificado. Cualquier comprobación fallida cancela sin escribir.\n",c.disco);
        match self.modo {
            Modo::Junto => {
                let _ = writeln!(s, "Liberar {} GiB para Forja.", self.liberar);
            }
            Modo::Reemplazar => s.push_str("Reemplazar únicamente la partición seleccionada.\n"),
            Modo::Manual => {
                for f in &self.filas {
                    let _ = writeln!(
                        s,
                        "{} · {} · {} · {} · {} · LUKS: {}",
                        f.ruta,
                        tamano(f.bytes()),
                        f.fs,
                        f.montaje,
                        if f.formato { "formatear" } else { "conservar" },
                        f.luks
                    );
                }
            }
            Modo::Borrar => (),
        }
        s
    }
    fn validar_manual(&self, d: &Disco) -> Result<(), &'static str> {
        let mut sitios = std::collections::HashSet::new();
        let mut total = 0u64;
        for fila in &self.filas {
            let m = fila.montaje.as_str();
            if fila.bytes() == 0 {
                return Err("Indica el tamaño de cada partición en GiB enteros.");
            }
            total = total.saturating_add(fila.bytes());
            if m.is_empty() && !fila.formato {
                continue;
            }
            if !matches!(m, "/" | "/boot" | "/home" | "/var" | "/srv") || !sitios.insert(m) {
                return Err("Usa puntos de montaje únicos: /, /boot, /home, /var o /srv.");
            }
            if m == "/" && (fila.bytes() < 8 * GIB || !fila.formato || fila.fs == "vfat") {
                return Err("La raíz necesita al menos 8 GiB y formato Linux.");
            }
            if m == "/boot" && (fila.fs != "vfat" || fila.luks || fila.bytes() < GIB) {
                return Err("Usa /boot FAT32 de al menos 1 GiB sin cifrar.");
            }
        }
        if total > d.size.saturating_sub(2 * MIB) {
            return Err("Las particiones sobrepasan el espacio disponible.");
        }
        if !sitios.contains("/") || !sitios.contains("/boot") {
            return Err("Asigna / y /boot en la tabla manual.");
        }
        Ok(())
    }
}
impl App {
    fn destino(&self) -> Option<&Disco> {
        self.guia
            .discos
            .iter()
            .find(|d| d.path == self.guia.config.disco)
    }
    fn sistema(&self, p: &Disco) -> Option<usize> {
        self.sistemas.as_deref().ok()?.iter().position(|s| {
            s.dispositivo == p.path && p.uuid.as_deref() == Some(&s.uuid) && !s.uuid.is_empty()
        })
    }
    fn detalle(&self, p: &Disco) -> String {
        let nombre = self
            .sistema(p)
            .and_then(|i| self.sistemas.as_ref().ok()?.get(i))
            .map_or("", |s| &s.nombre);
        format!(
            "{} · {} {} {}",
            p.path,
            p.fstype.as_deref().unwrap_or("sin formato"),
            p.label
                .as_deref()
                .filter(|etiqueta| *etiqueta != nombre)
                .unwrap_or_default(),
            nombre
        )
    }
    pub fn aplicar_sistema(&mut self, i: usize, e: &'static str) {
        if let Some(s) = self.sistemas.as_ref().ok().and_then(|v| v.get(i)) {
            if !self.destino().is_some_and(|d| {
                d.children
                    .iter()
                    .any(|p| p.path == s.dispositivo && p.uuid.as_ref() == Some(&s.uuid))
            }) {
                self.aviso = "El sistema no pertenece al disco seleccionado.".into();
                return;
            }
            if let Err(e) = mismo_pc::aplicar(&mut self.guia.config, s, e) {
                self.aviso = e.into();
                return;
            }
            self.disco.modo = if e == "borrar" {
                Modo::Borrar
            } else {
                Modo::Junto
            };
            self.disco.liberar = 0;
        }
    }
    pub fn editar_disco(&mut self, a: Accion) {
        let Some(d) = self.destino().cloned() else {
            return;
        };
        let editor = &mut self.disco;
        match a {
            Accion::Modo(modo) => {
                editor.modo = modo;
                editor.liberar = 0;
                limpiar(&mut self.guia.config);
                if modo == Modo::Manual && editor.filas.is_empty() {
                    editor.filas = d
                        .children
                        .iter()
                        .map(|p| Fila {
                            ruta: p.path.clone(),
                            gib: tamano(p.size),
                            montaje: String::new(),
                            formato: false,
                            luks: false,
                            fs: p.fstype.clone().unwrap_or_default(),
                            original: p.size,
                        })
                        .collect();
                }
                if modo == Modo::Junto {
                    self.guia.config.estrategia = "espacio_libre".into();
                    self.guia.config.luks = false;
                }
                if let Some((n, i)) = d
                    .children
                    .iter()
                    .enumerate()
                    .find_map(|(n, p)| self.sistema(p).map(|i| (n, i)))
                {
                    self.disco.objetivo = n;
                    if matches!(modo, Modo::Borrar | Modo::Junto) {
                        self.aplicar_sistema(
                            i,
                            if modo == Modo::Borrar {
                                "borrar"
                            } else {
                                "al_lado"
                            },
                        );
                    }
                }
            }
            Accion::Objetivo(i) => {
                editor.objetivo = i;
                editor.liberar = 0;
                if editor.modo == Modo::Junto {
                    limpiar(&mut self.guia.config);
                    self.guia.config.estrategia = "espacio_libre".into();
                    if let Some(s) = d.children.get(i).and_then(|p| self.sistema(p)) {
                        self.aplicar_sistema(s, "al_lado");
                    }
                }
            }
            Accion::Liberar(v) => editor.liberar = v,
            Accion::Cifrar(v) => self.guia.config.luks = v,
            Accion::Crear => editor.filas.push(Fila {
                ruta: "Nueva".into(),
                gib: "1".into(),
                montaje: String::new(),
                formato: true,
                luks: false,
                fs: "btrfs".into(),
                original: 0,
            }),
            Accion::Borrar(i) => {
                if i < editor.filas.len() {
                    editor.filas.remove(i);
                }
            }
            Accion::Tamano(i, v) => editor.filas[i].gib = v,
            Accion::Montaje(i, v) => editor.filas[i].montaje = v,
            Accion::Formato(i, v) => {
                editor.filas[i].formato = v;
                if !v {
                    editor.filas[i].luks = false;
                }
            }
            Accion::Luks(i, v) => editor.filas[i].luks = v,
            Accion::Fs(i) => {
                let f = &mut editor.filas[i];
                f.fs = match f.fs.as_str() {
                    "btrfs" => "ext4",
                    "ext4" => "vfat",
                    _ => "btrfs",
                }
                .into();
            }
        }
        self.sincronizar(&d);
    }
    /// Traduce el editor a la configuración que ejecuta el motor de particiones.
    fn sincronizar(&mut self, d: &Disco) {
        let destino = std::mem::take(&mut self.guia.config.rescatar_destino);
        let e = &self.disco;
        let c = &mut self.guia.config;
        c.encoger.clear();
        c.encoger_gib = 0;
        c.manual.clear();
        c.rescatar_origen.clear();
        let mut tocadas: Vec<&Disco> = Vec::new();
        match e.modo {
            Modo::Borrar => {
                c.rescatar_destino = destino;
                return;
            }
            Modo::Junto if e.liberar > 0 => {
                if let Some(p) = d.children.get(e.objetivo) {
                    if c.sistema_previo == p.path {
                        c.encoger.clone_from(&p.path);
                        c.encoger_gib = e.liberar;
                        tocadas.push(p);
                    }
                }
            }
            Modo::Junto => {}
            Modo::Reemplazar => {
                if let Some(p) = d.children.get(e.objetivo) {
                    c.estrategia = "reemplazar".into();
                    c.sistema_previo.clone_from(&p.path);
                    c.sistema_uuid = p.uuid.clone().unwrap_or_default();
                    c.home_existente.clear();
                    if p.fstype.is_some() {
                        tocadas.push(p);
                    }
                }
            }
            Modo::Manual => {
                c.estrategia = "manual".into();
                c.sistema_previo.clear();
                c.sistema_uuid.clear();
                c.home_existente.clear();
                for p in &d.children {
                    let fila = e.filas.iter().find(|f| f.ruta == p.path);
                    if fila.is_none_or(|f| f.formato) && p.fstype.is_some() {
                        tocadas.push(p);
                    }
                    if fila.is_none() {
                        c.manual.push(particiones::Parte {
                            ruta: p.path.clone(),
                            uuid: p.uuid.clone().unwrap_or_default(),
                            quitar: true,
                            ..particiones::Parte::default()
                        });
                    }
                }
                for f in &e.filas {
                    let nueva = f.original == 0;
                    let uuid = d
                        .children
                        .iter()
                        .find(|p| p.path == f.ruta)
                        .and_then(|p| p.uuid.clone())
                        .unwrap_or_default();
                    if f.montaje == "/" {
                        c.luks = f.luks;
                        c.esquema.clone_from(&f.fs);
                    }
                    c.manual.push(particiones::Parte {
                        ruta: if nueva { String::new() } else { f.ruta.clone() },
                        uuid: if nueva { String::new() } else { uuid },
                        gib: if nueva { f.gib.parse().unwrap_or(0) } else { 0 },
                        montaje: f.montaje.clone(),
                        formato: f.formato,
                        fs: f.fs.clone(),
                        luks: f.luks,
                        quitar: false,
                    });
                }
            }
        }
        let sistemas = self.sistemas.as_deref().unwrap_or_default();
        let origen = tocadas.iter().find_map(|p| {
            sistemas
                .iter()
                .find(|s| s.dispositivo == p.path || s.home_separado.as_deref() == Some(&p.path))
        });
        if let Some(s) = origen.filter(|_| !tocadas.is_empty()) {
            c.rescatar_origen.clone_from(&s.dispositivo);
            c.rescatar_destino = destino;
        }
    }
    pub fn validar_disco(&self) -> Result<(), &'static str> {
        let d = self
            .destino()
            .ok_or("Selecciona un disco desmontado con permiso de escritura.")?;
        let c = &self.guia.config;
        let e = &self.disco;
        if d.size < 9 * GIB + 2 * MIB {
            return Err("Se necesitan más de 9 GiB para Forja.");
        }
        match e.modo {
            Modo::Borrar if d.ocupado() => {
                if !c.rescata()
                    || !c.rescatar_destino.starts_with('/')
                    || c.rescatar_destino.chars().any(char::is_control)
                    || !d
                        .children
                        .iter()
                        .any(|p| p.path == c.rescatar_origen && self.sistema(p).is_some())
                {
                    return Err(
                        "Hay datos. Selecciona un sistema y la ruta absoluta de una carpeta en otro USB.",
                    );
                }
            }
            Modo::Junto if e.liberar == 0 => {
                if d.pttype.as_deref() != Some("gpt") || d.libre_contiguo() < 9 * GIB {
                    return Err("Se necesitan 9 GiB contiguos libres en GPT. El redimensionado solo se simula.");
                }
            }
            Modo::Junto => {
                let p = d
                    .children
                    .get(e.objetivo)
                    .ok_or("Selecciona una partición.")?;
                if p.start.is_none()
                    || p.uuid.as_deref().is_none_or(str::is_empty)
                    || !matches!(p.fstype.as_deref(), Some("ntfs" | "ext4" | "btrfs"))
                    || !(10..=p.maximo()).contains(&e.liberar)
                {
                    return Err(
                        "Reduce NTFS, ext4 o btrfs al menos 10 GiB y conserva al menos 8 GiB.",
                    );
                }
                if self.sistema(p).is_none() {
                    return Err(
                        "Solo se reduce la partición de un sistema detectado, con rescate.",
                    );
                }
            }
            Modo::Reemplazar => {
                let p = d
                    .children
                    .get(e.objetivo)
                    .filter(|p| p.size >= 10 * GIB)
                    .ok_or("Selecciona una partición de al menos 10 GiB.")?;
                if p.fstype.is_some() && self.sistema(p).is_none() {
                    return Err("Esa partición tiene datos sin un sistema detectado que rescatar.");
                }
            }
            Modo::Manual => e.validar_manual(d)?,
            Modo::Borrar => (),
        }
        if e.avanzado() && c.rescata() && !c.rescatar_destino.starts_with('/') {
            return Err("Indica la carpeta vacía del USB externo para el rescate.");
        }
        mismo_pc::validar(c)?;
        Ok(())
    }
    pub fn plan_visible(&self, c: &Config, datos: &Datos) -> String {
        let real = ejecucion::plan_gui(c, &datos.cuenta(self.teclado))
            .map_or_else(String::from, |p| p.join("\n"));
        if !self.disco.avanzado() {
            return real;
        }
        let mut s = self.disco.descripcion(c);
        s.push_str(&particiones::resumen(c));
        if let Some(d) = self.destino() {
            if self.disco.modo == Modo::Manual {
                for p in &d.children {
                    if !self.disco.filas.iter().any(|f| f.ruta == p.path) {
                        let _ = writeln!(s, "Eliminar {} tras verificar la copia", p.path);
                    }
                }
            } else if let Some(p) = d.children.get(self.disco.objetivo) {
                let _ = writeln!(s, "{} · {}", self.detalle(p), c.esquema);
                if self.disco.liberar > 0 {
                    let destino = p.size.saturating_sub(u64::from(self.disco.liberar) * GIB);
                    let inicio = p.start.unwrap_or_default().saturating_mul(512);
                    let fin = inicio.saturating_add(destino).saturating_sub(1);
                    let margen = destino.saturating_sub(MIB);
                    let _=writeln!(s,"1. forja-migrar verificar <copia externa> · exigir UUID {} y volumen desmontado. Cancelar ante cualquier error.",p.uuid.as_deref().unwrap_or("desconocido"));
                    if p.fstype.as_deref() == Some("ntfs") {
                        let _=writeln!(s,"2. ntfsresize --no-action --size {margen} {} · solo si está limpio, no hibernado y cabe: ntfsresize --size {margen} {}",p.path,p.path);
                    } else {
                        let _=writeln!(s,"2. e2fsck -f {} · comprobar mínimo con resize2fs -P y reducir con resize2fs {} {}M",p.path,p.path,margen/MIB);
                    }
                    let _=writeln!(s,"3. Verificar reducción antes de sfdisk · {} · inicio fijo {inicio} B · último byte {fin} B.\n4. Comprobar volumen y reservar 1 GiB para EFI y el resto para Forja.",p.path);
                }
            }
        }
        s.push('\n');
        s.push_str(&real);
        s
    }
    fn tramos(&self, d: &Disco, despues: bool) -> Vec<(String, u64, Color)> {
        let e = &self.disco;
        let mut v = vec![];
        let nueva = |v: &mut Vec<_>, n: u64| {
            v.push(("Arranque".into(), GIB, TONOS[2]));
            v.push(("Forja · btrfs".into(), n.saturating_sub(GIB), TONOS[3]));
        };
        if despues && e.modo == Modo::Manual {
            for f in &e.filas {
                v.push((
                    format!("{} {} {}", f.ruta, f.fs, f.montaje),
                    f.bytes(),
                    TONOS[v.len() % 4],
                ));
            }
        } else if despues && e.modo == Modo::Borrar {
            nueva(&mut v, d.size);
        } else {
            for (i, p) in d.children.iter().enumerate() {
                let elegido = despues && i == e.objetivo;
                if elegido && e.modo == Modo::Reemplazar {
                    nueva(&mut v, p.size);
                    continue;
                }
                let liberar = if elegido {
                    u64::from(e.liberar) * GIB
                } else {
                    0
                };
                v.push((
                    self.detalle(p),
                    p.size.saturating_sub(liberar),
                    TONOS[i % 3],
                ));
                if liberar > 0 {
                    nueva(&mut v, liberar);
                }
            }
            if despues && e.modo == Modo::Junto && e.liberar == 0 && d.libre_contiguo() >= 9 * GIB {
                nueva(&mut v, d.libre_contiguo());
            }
        }
        let libre = v.iter().fold(d.size, |n, (_, t, _)| n.saturating_sub(*t));
        if libre > 0 {
            v.push((
                if d.fstype.is_some() && d.children.is_empty() {
                    self.detalle(d)
                } else {
                    "Sin asignar".into()
                },
                libre,
                TONOS[4],
            ));
        }
        v
    }
    fn barra(&self, d: &Disco, despues: bool) -> Element<'static, Mensaje> {
        let mut barra = row![].spacing(2);
        let mut leyenda = Column::new().spacing(2);
        for (nombre, n, color) in self.tramos(d, despues) {
            let peso = u16::try_from(u128::from(n) * 10000 / u128::from(d.size.max(1)))
                .unwrap_or(u16::MAX)
                .max(1);
            barra = barra.push(
                container(Space::new().height(30))
                    .width(Length::FillPortion(peso))
                    .style(move |_| container::background(color)),
            );
            leyenda = leyenda.push(
                text(format!("■  {nombre}    {}", tamano(n)))
                    .size(15)
                    .color(color),
            );
        }
        column![barra, leyenda].spacing(6).into()
    }
    pub fn acciones_disco(&self) -> Vec<(String, Mensaje)> {
        let mut acciones = vec![];
        for d in &self.guia.discos {
            acciones.push((
                format!(
                    "{}   {}   {}",
                    d.path,
                    d.model.as_deref().unwrap_or(""),
                    tamano(d.size)
                ),
                Mensaje::Elegir(d.path.clone()),
            ));
        }
        let Some(d) = self.destino() else {
            return acciones;
        };
        let nombre = d
            .children
            .iter()
            .find_map(|p| self.sistema(p))
            .and_then(|i| self.sistemas.as_ref().ok()?.get(i))
            .map_or("otro sistema", |s| s.nombre.as_str());
        for (m, t) in [
            (Modo::Borrar, "Borrar disco e instalar".into()),
            (Modo::Junto, format!("Instalar junto a {nombre}")),
            (Modo::Reemplazar, "Reemplazar partición".into()),
            (Modo::Manual, "Manual".into()),
        ] {
            acciones.push((t, mensaje(Accion::Modo(m))));
        }
        match self.disco.modo {
            Modo::Borrar => {
                for p in &d.children {
                    if let Some(i) = self.sistema(p) {
                        acciones.push((
                            format!("Rescatar {}", self.detalle(p)),
                            Mensaje::MismoPc(i, "borrar"),
                        ));
                    }
                }
                acciones.push((
                    "Cifrar con LUKS".into(),
                    mensaje(Accion::Cifrar(!self.guia.config.luks)),
                ));
            }
            Modo::Junto | Modo::Reemplazar => {
                for (i, p) in d.children.iter().enumerate() {
                    acciones.push((self.detalle(p), mensaje(Accion::Objetivo(i))));
                }
                if self.disco.modo == Modo::Junto {
                    if let Some(p) = d.children.get(self.disco.objetivo) {
                        let n = self.disco.liberar;
                        acciones.push((
                            "Liberar 1 GiB más".into(),
                            mensaje(Accion::Liberar(n.saturating_add(1).min(p.maximo()))),
                        ));
                        acciones.push((
                            "Liberar 1 GiB menos".into(),
                            mensaje(Accion::Liberar(n.saturating_sub(1))),
                        ));
                    }
                }
            }
            Modo::Manual => {
                acciones.push(("Crear partición".into(), mensaje(Accion::Crear)));
                for (i, f) in self.disco.filas.iter().enumerate() {
                    let n = i + 1;
                    acciones.push((format!("Eliminar fila {n}"), mensaje(Accion::Borrar(i))));
                    if f.original != 0 {
                        acciones.push((
                            format!("Formatear fila {n}"),
                            mensaje(Accion::Formato(i, !f.formato)),
                        ));
                    }
                    if f.formato {
                        acciones.push((
                            format!("Cifrar fila {n}"),
                            mensaje(Accion::Luks(i, !f.luks)),
                        ));
                        acciones
                            .push((format!("Cambiar formato fila {n}"), mensaje(Accion::Fs(i))));
                    }
                }
            }
        }
        acciones
    }
    #[allow(clippy::too_many_lines)]
    pub fn vista_disco(&self) -> Element<'_, Mensaje> {
        let c = &self.guia.config;
        let e = &self.disco;
        let mut cuerpo = column![text(
            "Antes · comprueba el modelo y el tamaño del disco desmontado"
        )]
        .spacing(10);
        for (t, m) in self.acciones_disco() {
            match &m {
                Mensaje::Elegir(path) => {
                    cuerpo = cuerpo.push(tarjeta(t, *path == c.disco, m.clone()));
                    if let Some(d) = self.guia.discos.iter().find(|d| d.path == *path) {
                        cuerpo = cuerpo.push(self.barra(d, false));
                    }
                }
                Mensaje::Particion(Accion::Modo(modo)) => {
                    cuerpo = cuerpo.push(tarjeta(t, *modo == e.modo, m));
                }
                Mensaje::Particion(Accion::Objetivo(i)) => {
                    cuerpo = cuerpo.push(tarjeta(t, *i == e.objetivo, m));
                }
                Mensaje::MismoPc(i, _) => {
                    cuerpo = cuerpo.push(tarjeta(
                        t,
                        self.sistemas
                            .as_ref()
                            .ok()
                            .and_then(|v| v.get(*i))
                            .is_some_and(|s| s.dispositivo == c.rescatar_origen),
                        m,
                    ));
                }
                _ => (),
            }
        }
        let Some(d) = self.destino() else {
            return cuerpo.into();
        };
        match e.modo {
            Modo::Borrar => {
                cuerpo=cuerpo.push(text("Se perderá TODO el contenido. Si hay datos, se exige un rescate verificado en otro USB antes de borrar."));
                if d.ocupado() {
                    cuerpo = cuerpo.push(
                        text_input("Carpeta vacía del USB externo", &c.rescatar_destino)
                            .on_input(Mensaje::RescateDestino)
                            .padding(10),
                    );
                }
                cuerpo = cuerpo.push(
                    checkbox(c.luks)
                        .label("Cifrar la raíz con LUKS2 usando la contraseña de tu cuenta")
                        .on_toggle(|v| mensaje(Accion::Cifrar(v))),
                );
            }
            Modo::Junto => {
                if let Some(p) = d.children.get(e.objetivo).filter(|p| {
                    p.maximo() >= 10
                        && matches!(p.fstype.as_deref(), Some("ntfs" | "ext4" | "btrfs"))
                }) {
                    cuerpo=cuerpo.push(text(format!("Liberar {} GiB · 0 usa espacio disponible · se reduce primero el sistema de archivos",e.liberar))).push(slider(0..=p.maximo(),e.liberar,|v|mensaje(Accion::Liberar(v))));
                }
            }
            Modo::Manual => {
                cuerpo = cuerpo.push(text("Partición / GiB / montaje / formato / cifrado"));
                for (i, f) in e.filas.iter().enumerate() {
                    let mut fila = row![
                        text(&f.ruta).width(120),
                        text_input("GiB", &f.gib).width(90).on_input_maybe(
                            (f.original == 0).then_some(move |v| mensaje(Accion::Tamano(i, v)))
                        ),
                        text_input("Montaje", &f.montaje)
                            .width(112)
                            .on_input(move |v| mensaje(Accion::Montaje(i, v))),
                        button(text(&f.fs))
                            .on_press_maybe(f.formato.then_some(mensaje(Accion::Fs(i))))
                    ]
                    .spacing(8);
                    if f.original > 0 {
                        fila = fila.push(
                            checkbox(f.formato)
                                .label("Formatear")
                                .on_toggle(move |v| mensaje(Accion::Formato(i, v))),
                        );
                    }
                    if f.formato {
                        fila = fila.push(
                            checkbox(f.luks)
                                .label("LUKS")
                                .on_toggle(move |v| mensaje(Accion::Luks(i, v))),
                        );
                    }
                    cuerpo = cuerpo
                        .push(fila.push(button("Borrar").on_press(mensaje(Accion::Borrar(i)))));
                }
                cuerpo = cuerpo.push(button("Crear partición").on_press(mensaje(Accion::Crear)));
            }
            Modo::Reemplazar => (),
        }
        if e.avanzado() && !c.rescatar_origen.is_empty() {
            cuerpo = cuerpo
                .push(text(format!(
                    "Rescate obligatorio de {} antes de tocarlo. Se verifica antes de escribir.",
                    c.rescatar_origen
                )))
                .push(
                    text_input("Carpeta vacía del USB externo", &c.rescatar_destino)
                        .on_input(Mensaje::RescateDestino)
                        .padding(10),
                );
        }
        cuerpo
            .push(text("Después · previsión").size(21))
            .push(self.barra(d, true))
            .push(text(if e.avanzado() {
                "Se mostrará el plan completo y se pedirá confirmación escrita antes de escribir."
            } else {
                "Btrfs con instantánea inicial de solo lectura."
            }))
            .into()
    }
}
