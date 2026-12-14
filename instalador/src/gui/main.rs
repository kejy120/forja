mod catalogo;
mod pasos;
use catalogo::Catalogo;
use forja_install::{
    aplicaciones::{marcar, Busqueda},
    mismo_pc, perfiles,
};
use iced::{
    widget::{
        button, checkbox, column, container, progress_bar, row, scrollable, text, text_input,
        Column,
    },
    Color, Element, Fill, Font, Task, Theme,
};
#[allow(clippy::enum_glob_use)] // Los pasos se nombran en todo el asistente.
use pasos::{Guia, Paso::*, PASOS};

mod cuenta;
mod disco;
mod teclado;
mod vistas;
use forja_install::ejecucion;
use std::sync::mpsc;
const TITULOS: [&str; PASOS.len()] = [
    "Bienvenida",
    "Ubicación y teclado",
    "Disco",
    "Tu cuenta",
    "Personalizar",
    "Resumen e instalación",
];
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let simular = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [arg] if arg == "--simular" => true,
        _ => return Err("Uso: forja-install-gui [--simular]".into()),
    };
    let base = perfiles::raiz();
    let mut guia = Guia::nueva(
        Catalogo::leer(&base)?,
        if simular {
            catalogo::analizar(include_bytes!("simulacion.json"))?
        } else {
            catalogo::discos()?
        },
    );
    if !simular && !std::path::Path::new("/sys/firmware/efi").exists() {
        guia.config.firmware = "bios".into();
        guia.config.bootloader = "grub".into();
    }
    let sistemas = if simular {
        mismo_pc::parsear(
            r#"[{"dispositivo":"/dev/vdb2","uuid":"ABCD","nombre":"Windows"},{"dispositivo":"/dev/vdc1","uuid":"1234","nombre":"Ubuntu"}]"#,
        )
    } else {
        mismo_pc::detectar()
    };
    iced::application(
        move || App::nueva(guia.clone(), sistemas.clone(), simular),
        App::actualizar,
        App::vista,
    )
    .title("Forja · Instalación guiada")
    .theme(|_: &App| {
        Theme::custom(
            "Forja",
            iced::theme::Palette {
                background: Color::from_rgb8(21, 24, 32),
                primary: Color::from_rgb8(249, 151, 75),
                ..iced::theme::Palette::DARK
            },
        )
    })
    .exit_on_close_request(false)
    .subscription(App::suscripcion)
    .window_size((1024., 720.))
    .run()?;
    Ok(())
}
#[allow(clippy::struct_excessive_bools)] // Preferencias independientes de la vista.
struct App {
    guia: Guia,
    aviso: String,
    bloqueado: bool,
    apps: String,
    busqueda: Busqueda,
    paquetes_extra: String,
    paquetes_excluir: String,
    tweaks: String,
    widgets: String,
    sistemas: Result<Vec<mismo_pc::Detectado>, String>,
    cuadros_inicio: u32,
    datos: cuenta::Datos,
    teclado: &'static str,
    prueba: String,
    filtro: String,
    zonas: Vec<String>,
    avanzado: bool,
    simulacion: bool,
    disco: disco::Editor,
    fin: Option<bool>,
    registro: Vec<String>,
    receptor: Option<mpsc::Receiver<String>>,
    desplegado: bool,
    inicio: std::time::Instant,
    atajos: Option<usize>,
}

fn color_hex(texto: &str) -> Option<Color> {
    let hex = texto.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
    Some(Color::from_rgb8(r, g, b))
}
#[derive(Clone)]
enum Mensaje {
    Cuadro,
    Atras,
    Siguiente,
    Probar,
    Reiniciar,
    Avanzado,
    Registro,
    Tecla(iced::keyboard::Event),
    Filtro(String),
    Zona(String),
    Teclado(&'static str),
    Prueba(String),
    Nombre(String),
    Equipo(String),
    Clave(String),
    Repetir(String),
    Automatico(bool),
    Motor(String),
    Tema(String),
    Terminal(String),
    Navegador(String),
    Perfil(String),
    Importar(String),
    Tweaks(String),
    Particion(disco::Accion),
    Editar(usize),
    Elegir(String),
    MotorExtra(String, bool),
    RedMultiple(bool),
    Drivers(bool),
    Enlace(&'static str, bool),
    Compat(bool),
    Widgets(String),
    Android(bool),
    GooglePlay(bool),
    Telefono(bool),
    MismoPc(usize, &'static str),
    SinMigracion,
    RescateDestino(String),
    Apps(String),
    BuscarLibre(String),
    Resultados(String, Vec<String>),
    Libre(String, bool),
    Gestos(bool),
    PaquetesExtra(String),
    PaquetesExcluir(String),
    SinPerfiles,
    Ejecutar,
    Fin(Result<(), String>),
}
impl std::fmt::Debug for Mensaje {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Mensaje privado")
    }
}
impl App {
    fn nueva(
        guia: Guia,
        sistemas: Result<Vec<mismo_pc::Detectado>, String>,
        simulacion: bool,
    ) -> Self {
        let mut zonas: Vec<_> = std::fs::read_to_string("/usr/share/zoneinfo/zone.tab")
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split('\t').nth(2).map(str::to_owned))
            .collect();
        zonas.extend([guia.config.zona_horaria.clone(), "UTC".into()]);
        zonas.sort();
        zonas.dedup();
        Self {
            tweaks: guia.config.tweaks.join(", "),
            widgets: guia.config.widgets.join(", "),
            guia,
            aviso: String::new(),
            bloqueado: false,
            apps: String::new(),
            busqueda: Busqueda::default(),
            paquetes_extra: "nano".into(),
            paquetes_excluir: String::new(),
            sistemas,
            cuadros_inicio: 0,
            datos: cuenta::Datos::default(),
            teclado: "es",
            prueba: String::new(),
            filtro: String::new(),
            zonas,
            avanzado: false,
            simulacion,
            disco: disco::Editor::default(),
            fin: None,
            registro: vec![],
            receptor: None,
            desplegado: false,
            inicio: std::time::Instant::now(),
            atajos: None,
        }
    }
    fn elegir(&mut self, v: String) {
        let g = &mut self.guia;
        match g.paso() {
            Idioma => g.config.locale = v,
            Disco => {
                if g.config.disco != v {
                    self.disco = disco::Editor::default();
                    disco::limpiar(&mut g.config);
                    g.config.disco = v;
                }
            }
            Usuario => {
                self.datos.usuario_editado = true;
                g.config.usuario = v;
                if !self.datos.equipo_editado {
                    self.datos.equipo = format!("forja-{}", g.config.usuario);
                }
            }
            Ubicacion | Personalizar => (),
            Resumen => g.confirmacion = v,
        }
    }
    fn buscar(&mut self, filtro: String) -> Task<Mensaje> {
        if let Some(buscar) = self.busqueda.cambiar(filtro) {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(buscar());
            });
            return Task::perform(async move { rx.await.unwrap_or_default() }, |(q, ids)| {
                Mensaje::Resultados(q, ids)
            });
        }
        Task::none()
    }
    /// Fuerza repintado los primeros cuadros: algunos compositores kiosco
    /// (cage) muestran negro hasta el primer evento de entrada.
    fn suscripcion(&self) -> iced::Subscription<Mensaje> {
        let teclas = iced::Subscription::batch([
            iced::keyboard::listen().map(Mensaje::Tecla),
            iced::window::close_requests().map(|_| Mensaje::Probar),
        ]);
        if self.cuadros_inicio < 180 || self.bloqueado && self.fin.is_none() {
            iced::Subscription::batch([teclas, iced::window::frames().map(|_| Mensaje::Cuadro)])
        } else {
            teclas
        }
    }
    fn validar(&self) -> Result<(), &'static str> {
        let g = &self.guia;
        match g.paso() {
            Idioma => Ok(()),
            Ubicacion => {
                if self.zonas.contains(&g.config.zona_horaria) {
                    Ok(())
                } else {
                    Err("Elige una zona horaria de la lista.")
                }
            }
            Disco => self.validar_disco(),
            Usuario | Personalizar | Resumen => {
                self.datos.validar()?;
                self.validar_disco()?;
                ejecucion::plan_gui(&g.respuestas()?, &self.datos.cuenta(self.teclado))?;
                Ok(())
            }
        }
    }
    fn leer_registro(&mut self) {
        if let Some(rx) = &self.receptor {
            self.registro.extend(rx.try_iter());
            let exceso = self.registro.len().saturating_sub(300);
            self.registro.drain(..exceso);
        }
    }
    #[allow(clippy::too_many_lines)]
    fn actualizar(&mut self, m: Mensaje) -> Task<Mensaje> {
        match m {
            Mensaje::Cuadro => {
                self.cuadros_inicio = self.cuadros_inicio.saturating_add(1);
                self.leer_registro();
                return Task::none();
            }
            Mensaje::Tecla(evento) => return self.tecla(&evento),
            Mensaje::Registro => {
                self.desplegado = !self.desplegado;
                return Task::none();
            }
            Mensaje::Fin(resultado) => {
                self.leer_registro();
                self.fin = Some(resultado.is_ok());
                self.aviso = resultado.err().unwrap_or_default();
                return Task::none();
            }
            Mensaje::Probar if !self.bloqueado || self.fin.is_some() => return iced::exit(),
            Mensaje::Reiniciar if self.fin == Some(true) && !self.simulacion => {
                if !std::process::Command::new("/usr/bin/systemctl")
                    .arg("reboot")
                    .status()
                    .is_ok_and(|s| s.success())
                {
                    self.aviso = "No se pudo reiniciar. Reinicia desde el escritorio.".into();
                }
                return Task::none();
            }
            _ if self.bloqueado => return Task::none(),
            _ => (),
        }
        self.aviso.clear();
        if matches!(m, Mensaje::Siguiente | Mensaje::Ejecutar) {
            if let Err(e) = self.validar() {
                self.aviso = e.into();
                return Task::none();
            }
        }
        let navegar = matches!(m, Mensaje::Atras | Mensaje::Siguiente | Mensaje::Editar(_));
        let g = &mut self.guia;
        match m {
            Mensaje::Avanzado => self.avanzado = !self.avanzado,
            Mensaje::Particion(a) => self.editar_disco(a),
            Mensaje::Filtro(v) => self.filtro = v,
            Mensaje::Zona(v) => g.config.zona_horaria = v,
            Mensaje::Teclado(v) => self.teclado = v,
            Mensaje::Prueba(v) => self.prueba = v,
            Mensaje::Nombre(v) => {
                if !self.datos.usuario_editado {
                    g.config.usuario = cuenta::identificador(&v);
                }
                if !self.datos.equipo_editado {
                    self.datos.equipo = format!("forja-{}", g.config.usuario);
                }
                self.datos.nombre = v;
            }
            Mensaje::Equipo(v) => {
                self.datos.equipo_editado = true;
                self.datos.equipo = v;
            }
            Mensaje::Clave(v) => self.datos.clave = v,
            Mensaje::Repetir(v) => self.datos.repetir = v,
            Mensaje::Automatico(v) => self.datos.automatico = v,
            Mensaje::Motor(v) => g.elegir_motor(v),
            Mensaje::Tema(v) => g.config.tema = v,
            Mensaje::Terminal(v) => g.config.terminal = v,
            Mensaje::Navegador(v) => g.navegador = v,
            Mensaje::Perfil(v) => {
                let lista = &mut g.config.perfiles;
                if lista.contains(&v) {
                    lista.retain(|s| s != &v);
                } else {
                    lista.push(v);
                }
            }
            Mensaje::Importar(v) => g.config.migrar_desde = v,
            Mensaje::Tweaks(v) => {
                g.config.tweaks = lista(&v);
                self.tweaks = v;
            }
            Mensaje::BuscarLibre(filtro) => return self.buscar(filtro),
            Mensaje::Resultados(q, ids) => self.busqueda.recibir(&q, ids),
            Mensaje::Libre(id, activo) => marcar(&mut g.config.apps_libres, &id, activo),
            Mensaje::Gestos(activo) => g.config.gestos = activo,
            Mensaje::Atras => g.volver(),
            Mensaje::Siguiente => {
                if let Err(e) = g.avanzar() {
                    self.aviso = e.into();
                }
            }
            Mensaje::Editar(indice) => g.editar(indice),
            Mensaje::Elegir(v) => self.elegir(v),
            Mensaje::MotorExtra(id, instalar) => g.marcar_motor(id, instalar),
            Mensaje::RedMultiple(activar) => g.config.red_multiple = activar,
            Mensaje::Drivers(activar) => g.config.drivers = activar,
            Mensaje::Enlace(id, activar) => {
                g.config.enlace.retain(|x| x != id);
                if activar {
                    g.config.enlace.push(id.into());
                }
            }
            Mensaje::Compat(activar) => g.config.compat_arquitecturas = activar,
            Mensaje::Widgets(v) => {
                g.config.widgets = lista(&v);
                self.widgets = v;
            }
            Mensaje::Android(activar) => g.config.android = activar,
            Mensaje::GooglePlay(activar) => g.config.android_google_play = activar,
            Mensaje::Telefono(activar) => g.config.telefono = activar,
            Mensaje::MismoPc(i, e) => self.aplicar_sistema(i, e),
            Mensaje::SinMigracion => {
                disco::limpiar(&mut g.config);
                self.disco = disco::Editor::default();
            }
            Mensaje::RescateDestino(v) => g.config.rescatar_destino = v,
            Mensaje::Apps(valor) => {
                g.config.apps_extra = lista(&valor);
                self.apps = valor;
            }
            Mensaje::PaquetesExtra(valor) => {
                g.config.paquetes_extra = lista(&valor);
                self.paquetes_extra = valor;
            }
            Mensaje::PaquetesExcluir(valor) => {
                g.config.paquetes_excluir = lista(&valor);
                self.paquetes_excluir = valor;
            }
            Mensaje::SinPerfiles => g.config.perfiles.clear(),
            Mensaje::Ejecutar if g.confirmado() => return self.instalar(),
            _ => (),
        }
        if navegar {
            self.atajos = None;
            return iced::widget::operation::snap_to(
                "paso",
                iced::widget::operation::RelativeOffset::START,
            );
        }
        Task::none()
    }
    fn instalar(&mut self) -> Task<Mensaje> {
        let Ok(config) = self.guia.respuestas() else {
            return Task::none();
        };
        let ruta = std::mem::take(&mut self.guia.confirmacion);
        let datos = std::mem::take(&mut self.datos);
        let teclado = self.teclado;
        self.bloqueado = true;
        self.inicio = std::time::Instant::now();
        if self.simulacion {
            self.registro = self
                .plan_visible(&config, &datos)
                .lines()
                .map(str::to_owned)
                .collect();
            return Task::done(Mensaje::Fin(Ok(())));
        }
        let (tx, rx) = mpsc::channel();
        self.receptor = Some(rx);
        Task::perform(
            async move {
                ejecucion::ejecutar_gui(&config, &ruta, &datos.cuenta(teclado), &tx)
                    .map_err(|e| e.to_string())
            },
            Mensaje::Fin,
        )
    }
    fn vista_libres(&self) -> Element<'_, Mensaje> {
        let c = &self.guia.config;
        let mut cuerpo = Column::new().spacing(10).width(Fill);

        cuerpo = cuerpo
            .push(
                checkbox(c.gestos)
                    .label("Gestos del touchpad")
                    .on_toggle(Mensaje::Gestos),
            )
            .push(
                text_input(
                    "Buscar en el catálogo y en Arch (desde 3 letras)",
                    &self.busqueda.filtro,
                )
                .on_input(Mensaje::BuscarLibre)
                .padding(10),
            )
            .push(text(format!(
                "Opcional · {} seleccionadas",
                c.apps_libres.len()
            )));
        let mut categoria = "";
        for (grupo, id, nombre) in self.busqueda.filas(&c.apps_libres) {
            if categoria != grupo {
                categoria = grupo;
                cuerpo = cuerpo.push(text(grupo).size(21));
            }
            cuerpo = cuerpo.push(
                checkbox(c.apps_libres.iter().any(|s| s == id))
                    .label(nombre)
                    .on_toggle(move |v| Mensaje::Libre(id.into(), v)),
            );
        }
        cuerpo.into()
    }
}
fn lista(texto: &str) -> Vec<String> {
    texto
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod pruebas;
