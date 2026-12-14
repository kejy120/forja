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

const TITULOS: [&str; PASOS.len()] = [
    "Idioma del sistema",
    "Disco de destino",
    "Cuenta de usuario",
    "Motor gráfico",
    "Tema de escritorio",
    "Terminal",
    "Navegador",
    "Perfiles opcionales",
    "Aplicaciones libres",
    "Importar desde otro sistema",
    "Ajustes opcionales",
    "Revisa la instalación",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base = perfiles::raiz();
    let mut guia = Guia::nueva(Catalogo::leer(&base)?, catalogo::discos()?);
    if !std::path::Path::new("/sys/firmware/efi").exists() {
        guia.config.firmware = "bios".into();
        guia.config.bootloader = "grub".into();
    }
    let sistemas = mismo_pc::detectar();
    iced::application(
        move || App::nueva(guia.clone(), sistemas.clone()),
        App::actualizar,
        App::vista,
    )
    .title("Forja · Instalación guiada")
    .theme(|_: &App| Theme::Dark)
    .subscription(App::suscripcion)
    .window_size((880., 680.))
    .run()?;
    Ok(())
}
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
}

fn color_hex(texto: &str) -> Option<Color> {
    let hex = texto.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
    Some(Color::from_rgb8(r, g, b))
}
#[derive(Clone, Debug)]
enum Mensaje {
    Cuadro,
    Atras,
    Siguiente,
    Revisar,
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
impl App {
    fn nueva(guia: Guia, sistemas: Result<Vec<mismo_pc::Detectado>, String>) -> Self {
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
        }
    }
    fn elegir(&mut self, v: String) {
        let g = &mut self.guia;
        match g.paso() {
            Idioma => g.config.locale = v,
            Disco => g.config.disco = v,
            Usuario => g.config.usuario = v,
            Motor => g.elegir_motor(v),
            Tema => g.config.tema = v,
            Terminal => g.config.terminal = v,
            Navegador => g.navegador = v,
            Perfiles => {
                let lista = &mut g.config.perfiles;
                if lista.contains(&v) {
                    lista.retain(|s| s != &v);
                } else {
                    lista.push(v);
                }
            }
            Libres => {}
            Importar => g.config.migrar_desde = v,
            Ajustes => {
                g.config.tweaks = lista(&v);
                self.tweaks = v;
            }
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
        if self.cuadros_inicio < 180 {
            iced::window::frames().map(|_| Mensaje::Cuadro)
        } else {
            iced::Subscription::none()
        }
    }

    fn actualizar(&mut self, m: Mensaje) -> Task<Mensaje> {
        if let Mensaje::Cuadro = m {
            self.cuadros_inicio += 1;
            return Task::none();
        }
        if let Mensaje::Fin(resultado) = m {
            self.aviso = resultado
                .err()
                .unwrap_or_else(|| "Instalación terminada. Puedes cerrar la ventana.".into());
            return Task::none();
        }
        if self.bloqueado {
            return Task::none();
        }
        let g = &mut self.guia;
        self.aviso.clear();
        match m {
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
            Mensaje::Revisar => {
                if let Err(e) = g.revisar() {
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
            Mensaje::MismoPc(i, estrategia) => {
                if let Some(s) = self.sistemas.as_ref().ok().and_then(|v| v.get(i)) {
                    if let Err(e) = mismo_pc::aplicar(&mut g.config, s, estrategia) {
                        self.aviso = e.into();
                    }
                }
            }
            Mensaje::SinMigracion => {
                g.config.estrategia = "borrar".into();
                g.config.sistema_previo.clear();
                g.config.sistema_uuid.clear();
                g.config.home_existente.clear();
                g.config.rescatar_origen.clear();
                g.config.rescatar_destino.clear();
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
            Mensaje::Ejecutar if g.confirmado() => match g.respuestas() {
                Ok(config) => {
                    let ruta = std::mem::take(&mut g.confirmacion);
                    self.bloqueado = true;
                    self.aviso="Instalando. Continúa en la terminal para las contraseñas. No cierres la ventana.".into();
                    return Task::perform(
                        async move {
                            forja_install::ejecucion::ejecutar_confirmado(&config, &ruta)
                                .map_err(|e| e.to_string())
                        },
                        Mensaje::Fin,
                    );
                }
                Err(e) => self.aviso = e.into(),
            },
            _ => {}
        }
        Task::none()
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
    fn vista(&self) -> Element<'_, Mensaje> {
        let g = &self.guia;
        let c = &g.config;
        let mut cuerpo = Column::new().spacing(12).width(Fill);
        match g.paso(){
 Idioma|Terminal|Navegador=>{let (actual,opciones)=match g.paso(){Idioma=>(&c.locale,vec!["es_ES.UTF-8","en_US.UTF-8"]),Terminal=>(&c.terminal,vec!["foot","kitty","alacritty","konsole","ninguno"]),_=>(&g.navegador,vec!["firefox","chromium","ninguno"])};for (i,v) in opciones.into_iter().enumerate(){cuerpo=cuerpo.push(opcion(v,actual,v,i==0));}},
 Disco=>{cuerpo=cuerpo.push(text("Verifica modelo y tamaño. Solo se muestran discos sin montar y con escritura. El resumen indica qué se modificará."));if g.discos.is_empty(){cuerpo=cuerpo.push(text("No hay destinos disponibles."))}for(i,d)in g.discos.iter().enumerate(){cuerpo=cuerpo.push(opcion(&d.path,&c.disco,&format!("{}   {}   {}",d.path,d.model.as_deref().unwrap_or(""),d.size),i==0));}},
 Usuario=>cuerpo=cuerpo.push(text("Nombre recomendado: forja. Si reutilizas /home, usa el mismo nombre de usuario del sistema anterior.")).push(text_input("Usuario",&c.usuario).on_input(Mensaje::Elegir).padding(12)),
 Motor=>cuerpo=cuerpo.push(vista_motores(c)),
 Tema=>{cuerpo=cuerpo.push(opcion("ninguno",&c.tema,"Sin tema",false)); for(k,t)in &g.catalogo.temas{let mut muestras=row![].spacing(3);for hex in t.paleta.values(){if let Some(color)=color_hex(hex){muestras=muestras.push(container(iced::widget::Space::new().width(21).height(25)).style(move |_|container::background(color)));}}cuerpo=cuerpo.push(opcion(k,&c.tema,k,k=="forja")).push(muestras);}},
 Libres=>cuerpo=cuerpo.push(self.vista_libres()),
 Perfiles=>{cuerpo=cuerpo.push(text("Recomendado: rust-moderno. Solo se instalarán paquetes de repositorios oficiales. AUR y Flatpak quedan pendientes."))
 .push(button("Sin perfiles").on_press(Mensaje::SinPerfiles))
 .push(text("Paquetes por nombre, separados por comas"))
 .push(text_input("Añadir paquetes", &self.paquetes_extra).on_input(Mensaje::PaquetesExtra).padding(12))
 .push(text_input("Excluir paquetes de los perfiles y extras", &self.paquetes_excluir).on_input(Mensaje::PaquetesExcluir).padding(12));
 for (k,p) in &g.catalogo.perfiles{let nombre=k.clone();cuerpo=cuerpo.push(checkbox(c.perfiles.contains(k)).label(format!("{} · {} paquetes de repositorio",k,p.paquetes.iter().filter(|x|x.origen=="repo").count())).on_toggle(move |_|Mensaje::Elegir(nombre.clone())));} cuerpo = cuerpo
 .push(checkbox(c.red_multiple).label("Activar varias conexiones a la vez").on_toggle(Mensaje::RedMultiple))
 .push(checkbox(c.drivers).label("Instalar los controladores óptimos para tu gráfica y CPU (recomendado)").on_toggle(Mensaje::Drivers))
 .push(checkbox(c.compat_arquitecturas).label("Ejecutar programas de otras arquitecturas (ARM, RISC-V) con forja-compat").on_toggle(Mensaje::Compat))
 .push(text("Ecosistema entre dispositivos (forja-enlace), todo opcional:"))
 .push(forja_install::ENLACE.iter().fold(column![], |col, (id, pkg, ..)| { let id: &'static str = id; col.push(checkbox(c.enlace.iter().any(|x| x == id)).label(format!("{id} · {pkg}")).on_toggle(move |v| Mensaje::Enlace(id, v))) }))
 .push(checkbox(c.prepara_android()).label("Apps Android (APK) como apps nativas").on_toggle(Mensaje::Android))
 .push(checkbox(c.android_google_play).label("Incluir Google Play").on_toggle(Mensaje::GooglePlay))
 .push(checkbox(c.telefono).label("Conectar el teléfono (Android e iOS)").on_toggle(Mensaje::Telefono))
 .push(text("Aplicaciones extra (separadas por comas; Distrobox como alternativa)"))
 .push(text_input("p. ej. htop, libreoffice", &self.apps).on_input(Mensaje::Apps).padding(12));},
 Importar=>cuerpo=cuerpo.push(text("Selecciona un archivo exportado de confianza, en un medio distinto al disco que se borrará. Deja vacío para omitir."))
 .push(text_input("Ruta al archivo de migración", &c.migrar_desde).on_input(Mensaje::Elegir).padding(12))
 .push(text(match &self.sistemas { Err(e) => e.clone(), Ok(v) if v.is_empty() => "No se han encontrado otros sistemas en este PC.".to_string(), Ok(_) => format!("Sistemas en este PC. Elegido: {} · estrategia {}", if c.sistema_previo.is_empty() { "ninguno" } else { &c.sistema_previo }, c.estrategia) }))
 .push(button("Instalación limpia en disco vacío").on_press(Mensaje::SinMigracion))
 .push(self.sistemas.as_deref().unwrap_or_default().iter().enumerate().fold(Column::new().spacing(6), |col, (i, s)| {
     let mut opciones = column![text(s.etiqueta())].spacing(4);
     for (e, etiqueta) in mismo_pc::ESTRATEGIAS {
         if *e != "reutilizar_home" || s.home_separado.is_some() {
             opciones = opciones.push(button(text(*etiqueta)).on_press(Mensaje::MismoPc(i, e)));
         }
     }
     col.push(opciones)
 }))
 .push(text("El borrado de un sistema requiere una carpeta vacía en un USB externo. Para conservar particiones, prepara al menos 9 GiB contiguos de espacio sin asignar."))
 .push(if c.rescatar_origen.is_empty() { column![] } else { column![text_input("Carpeta de rescate en el USB", &c.rescatar_destino).on_input(Mensaje::RescateDestino).padding(12)] }),
 Ajustes=>cuerpo=cuerpo.push(text("IDs de forja-tweaks separados por comas. Consulta forja-tweaks listar. Deja vacío para omitir."))
 .push(text_input("p. ej. zram, fstrim", &self.tweaks).on_input(Mensaje::Elegir).padding(12))
 .push(text("Widgets iniciales de forja-widgets separados por comas. Deja vacío para omitir."))
 .push(text_input("p. ej. reloj", &self.widgets).on_input(Mensaje::Widgets).padding(12)),
 Resumen=>{
 for (indice, titulo) in TITULOS.iter().enumerate().take(PASOS.len()-1) {
     cuerpo = cuerpo.push(button(text(format!("Editar: {titulo}"))).on_press(Mensaje::Editar(indice)));
 }
 cuerpo=cuerpo.push(text(format!("Aplicaciones libres: {} · Gestos del touchpad: {}",c.apps_libres.join(", "),if c.gestos{"sí"}else{"no"})));
 cuerpo=cuerpo.push(text(format!("Motores extra: {}",if c.motores_extra.is_empty(){"ninguno".into()}else{c.motores_extra.join(", ")})));
 cuerpo=cuerpo.push(text(format!("{} · {} · {} · {} · {}\n{} · {} · {} · {} · {}\nPerfiles: {}",c.disco,c.esquema,c.firmware,c.bootloader,c.locale,c.usuario,c.motor,c.tema,c.terminal,g.navegador,if c.perfiles.is_empty(){"ninguno".into()}else{c.perfiles.join(", ")})))
 .push(text(format!("Varias conexiones: {}\nApps extra: {}", if c.red_multiple { "sí" } else { "no" }, if c.apps_extra.is_empty() { "ninguna".into() } else { c.apps_extra.join(", ") })))
 .push(text("Impacto en el disco").size(21))
 .push(text(mismo_pc::impacto(c)))
 .push(text("Escribe la ruta completa del disco para confirmar. Se requiere una terminal para las contraseñas."))
 .push(text_input("Ruta del disco",&g.confirmacion).on_input(Mensaje::Elegir).padding(12))
 .push(button(if c.estrategia == "borrar" { "Borrar disco e instalar" } else { "Instalar conservando las particiones existentes" }).style(button::danger).on_press_maybe((g.confirmado()&&!self.bloqueado).then_some(Mensaje::Ejecutar)))
 .push(text("Simulación · comandos previstos").size(21))
 .push(text(g.simular().unwrap_or_else(String::from)).font(Font::MONOSPACE).size(14));
 }}
        let mut pie = row![button("Atrás")
            .on_press_maybe((g.indice > 0 && !self.bloqueado).then_some(Mensaje::Atras))]
        .spacing(15);
        if g.paso() != Resumen {
            let texto = if g.paso() == Disco {
                "Confirmar selección"
            } else {
                "Continuar con estos valores"
            };
            pie = pie.push(button(texto).on_press(Mensaje::Siguiente));
            if g.indice > 1 {
                pie = pie.push(button("Omitir pasos y revisar").on_press(Mensaje::Revisar));
            }
        }
        container(
            column![
                text(format!("FORJA    /    {} de {}", g.indice + 1, PASOS.len())).size(15),
                progress_bar(
                    0.0..=12.0,
                    f32::from(u8::try_from(g.indice + 1).unwrap_or(12))
                )
                .girth(4),
                text(TITULOS[g.indice]).size(32),
                scrollable(cuerpo).height(Fill),
                text(&self.aviso),
                pie
            ]
            .spacing(16),
        )
        .padding(32)
        .into()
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
fn vista_motores(c: &forja_install::Config) -> Element<'static, Mensaje> {
    use forja_install::motores::{etiqueta, CATALOGO};
    let mut cuerpo = column![
        text("Elige el escritorio principal. Marca Instalar también para añadir otros."),
        opcion("ninguno", &c.motor, "Solo consola", false),
    ]
    .spacing(12);
    let memoria_baja = c.tweaks.iter().any(|t| t == "memoria-baja");
    for (id, motor) in &*CATALOGO {
        let mut linea = row![opcion(
            id,
            &c.motor,
            &etiqueta(id, motor, memoria_baja),
            id == "sway"
        )]
        .spacing(12);
        if c.motor != "ninguno" && id != &c.motor {
            let nombre = id.clone();
            linea = linea.push(
                checkbox(c.motores_extra.contains(id))
                    .label("Instalar también")
                    .on_toggle(move |v| Mensaje::MotorExtra(nombre.clone(), v)),
            );
        }
        cuerpo = cuerpo.push(linea);
    }
    cuerpo.into()
}

fn opcion(
    valor: &str,
    actual: &str,
    etiqueta: &str,
    recomendada: bool,
) -> Element<'static, Mensaje> {
    let nombre = if recomendada {
        format!("{etiqueta}    ·    Recomendado")
    } else {
        etiqueta.into()
    };
    button(text(nombre))
        .width(Fill)
        .padding(12)
        .style(if valor == actual {
            button::primary
        } else {
            button::secondary
        })
        .on_press(Mensaje::Elegir(valor.into()))
        .into()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::path::Path;

    fn app() -> App {
        let catalogo = Catalogo::leer(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap();
        let discos = catalogo::analizar(br#"{"blockdevices":[{"path":"/dev/vda","size":"50G","ro":false,"type":"disk","mountpoints":[null]}]}"#).unwrap();
        let sistemas = mismo_pc::parsear(
            r#"[{"dispositivo":"/dev/vda2","uuid":"abc1","tipo":"linux","nombre":"Forja anterior","home_separado":"/dev/vda3","usuarios":["ana"]}]"#,
        );
        App::nueva(Guia::nueva(catalogo, discos), sistemas)
    }

    fn elegir(app: &mut App, paso: pasos::Paso, valor: &str) {
        assert_eq!(app.guia.paso(), paso);
        drop(app.vista());
        drop(app.actualizar(Mensaje::Elegir(valor.into())));
    }

    fn siguiente(app: &mut App) {
        drop(app.actualizar(Mensaje::Siguiente));
        assert!(app.aviso.is_empty(), "{}", app.aviso);
    }

    #[test]
    fn marca_extras_y_los_limpia_al_elegir_consola() {
        let mut app = app();
        app.guia.editar(3);
        elegir(&mut app, Motor, "sway");
        for id in ["cinnamon", "lxqt"] {
            drop(app.actualizar(Mensaje::MotorExtra(id.into(), true)));
        }
        assert_eq!(app.guia.config.motores_extra, ["cinnamon", "lxqt"]);
        elegir(&mut app, Motor, "cinnamon");
        assert_eq!(app.guia.config.motores_extra, ["lxqt"]);
        elegir(&mut app, Motor, "ninguno");
        assert_eq!(app.guia.config.motores_extra, [] as [String; 0]);
        assert!(!app.guia.simular().unwrap().contains("greetd"));
    }

    #[test]
    fn cada_paso_guarda_su_opcion_y_el_resumen_no_instala_sin_confirmar() {
        let mut app = app();
        elegir(&mut app, Idioma, "en_US.UTF-8");
        siguiente(&mut app);
        elegir(&mut app, Disco, "/dev/no-existe");
        drop(app.actualizar(Mensaje::Siguiente));
        assert_eq!(app.guia.paso(), Disco);
        assert_ne!(app.aviso, "");
        elegir(&mut app, Disco, "/dev/vda");
        siguiente(&mut app);
        elegir(&mut app, Usuario, "ana");
        siguiente(&mut app);
        elegir(&mut app, Motor, "ninguno");
        siguiente(&mut app);
        elegir(&mut app, Tema, "ninguno");
        siguiente(&mut app);
        elegir(&mut app, Terminal, "--interactivo");
        drop(app.actualizar(Mensaje::Siguiente));
        assert_eq!(app.guia.paso(), Terminal);
        elegir(&mut app, Terminal, "ninguno");
        siguiente(&mut app);
        elegir(&mut app, Navegador, "chromium");
        siguiente(&mut app);
        elegir(&mut app, Perfiles, "seguridad");
        drop(app.actualizar(Mensaje::SinPerfiles));
        drop(app.actualizar(Mensaje::RedMultiple(true)));
        drop(app.actualizar(Mensaje::Drivers(true)));
        assert!(app.guia.config.drivers);
        drop(app.actualizar(Mensaje::Enlace("red", true)));
        drop(app.actualizar(Mensaje::Enlace("archivos", true)));
        drop(app.actualizar(Mensaje::Enlace("red", false)));
        assert_eq!(app.guia.config.enlace, ["archivos"]);
        drop(app.actualizar(Mensaje::Compat(true)));
        assert!(app.guia.config.compat_arquitecturas);
        drop(app.actualizar(Mensaje::Widgets("reloj, cpu".into())));
        assert_eq!(app.guia.config.widgets, ["reloj", "cpu"]);
        drop(app.actualizar(Mensaje::Android(true)));
        drop(app.actualizar(Mensaje::GooglePlay(true)));
        drop(app.actualizar(Mensaje::Telefono(true)));
        drop(app.actualizar(Mensaje::Apps("htop, , ripgrep".into())));
        drop(app.actualizar(Mensaje::PaquetesExtra("curl, jq".into())));
        drop(app.actualizar(Mensaje::PaquetesExcluir("nano".into())));
        siguiente(&mut app);
        assert_eq!(app.guia.paso(), Libres);
        for id in ["krita", "gimp"] {
            drop(app.actualizar(Mensaje::Libre(id.into(), true)));
        }
        drop(app.actualizar(Mensaje::Gestos(true)));
        assert_eq!(app.guia.config.apps_libres, ["krita", "gimp"]);
        assert!(app.guia.config.gestos);
        siguiente(&mut app);
        elegir(&mut app, Importar, "/media/copias/exportacion.tar.zst");
        drop(app.actualizar(Mensaje::MismoPc(0, "reutilizar_home")));
        siguiente(&mut app);
        elegir(&mut app, Ajustes, "zram, fstrim");
        siguiente(&mut app);
        elegir(&mut app, Resumen, "/dev/sdb");
        drop(app.actualizar(Mensaje::Ejecutar));
        assert!(!app.bloqueado);
        let c = app.guia.respuestas().unwrap();
        assert_eq!(
            (c.locale.as_str(), c.disco.as_str(), c.usuario.as_str()),
            ("en_US.UTF-8", "/dev/vda", "ana")
        );
        assert_eq!(
            (c.motor.as_str(), c.tema.as_str(), c.terminal.as_str()),
            ("ninguno", "ninguno", "ninguno")
        );
        assert_eq!(c.perfiles, [] as [std::string::String; 0]);
        assert!(c.red_multiple && c.android && c.android_google_play && c.telefono);
        assert_eq!(c.apps_extra, ["htop", "ripgrep"]);
        assert_eq!(c.paquetes_extra, ["chromium", "curl", "jq"]);
        assert_eq!(c.paquetes_excluir, ["nano"]);
        assert_eq!(c.home_existente, "/dev/vda3");
        assert_eq!(c.migrar_desde, "/media/copias/exportacion.tar.zst");
        assert_eq!(c.tweaks, ["zram", "fstrim"]);
        elegir(&mut app, Resumen, "/dev/vda");
        assert!(app.guia.confirmado());
        drop(app.actualizar(Mensaje::Atras));
        siguiente(&mut app);
        assert!(!app.guia.confirmado());
    }

    #[test]
    fn el_borrado_requiere_destino_de_rescate_y_se_puede_quitar_la_seleccion() {
        let mut app = app();
        app.guia.editar(9);
        drop(app.actualizar(Mensaje::MismoPc(0, "borrar")));
        drop(app.actualizar(Mensaje::Siguiente));
        assert_eq!(app.guia.paso(), Importar);
        assert!(app.aviso.contains("rescate necesita origen y destino"));
        drop(app.actualizar(Mensaje::RescateDestino("/media/usb/copia".into())));
        assert_eq!(app.guia.config.rescatar_destino, "/media/usb/copia");
        drop(app.actualizar(Mensaje::SinMigracion));
        assert_eq!(app.guia.config.rescatar_destino, "");
        assert_eq!(app.guia.config.sistema_previo, "");
        siguiente(&mut app);
    }
}
