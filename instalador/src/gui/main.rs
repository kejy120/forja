mod catalogo;
mod pasos;
use catalogo::Catalogo;
use forja_install::{mismo_pc, perfiles};
use iced::{
    widget::{
        button, checkbox, column, container, progress_bar, row, scrollable, text, text_input,
        Column,
    },
    Color, Element, Fill, Font, Task, Theme,
};
use pasos::{Guia, Paso::*, PASOS};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base = perfiles::raiz();
    let mut guia = Guia::nueva(Catalogo::leer(&base)?, catalogo::discos()?);
    if !std::path::Path::new("/sys/firmware/efi").exists() {
        guia.config.firmware = "bios".into();
        guia.config.bootloader = "grub".into()
    }
    iced::application("Forja · Instalación guiada", App::actualizar, App::vista)
        .theme(|_| Theme::Dark)
        .window_size((880., 680.))
        .run_with(move || {
            (
                App {
                    guia,
                    aviso: String::new(),
                    bloqueado: false,
                    apps: String::new(),
                    paquetes_extra: "nano".into(),
                    paquetes_excluir: String::new(),
                    tweaks: String::new(),
                    sistemas: mismo_pc::detectar(),
                },
                Task::none(),
            )
        })?;
    Ok(())
}
struct App {
    guia: Guia,
    aviso: String,
    bloqueado: bool,
    apps: String,
    paquetes_extra: String,
    paquetes_excluir: String,
    tweaks: String,
    sistemas: Result<Vec<mismo_pc::Detectado>, String>,
}
#[derive(Clone, Debug)]
enum Mensaje {
    Atras,
    Siguiente,
    Revisar,
    Editar(usize),
    Elegir(String),
    RedMultiple(bool),
    Android(bool),
    GooglePlay(bool),
    MismoPc(usize, &'static str),
    SinMigracion,
    RescateDestino(String),
    Apps(String),
    PaquetesExtra(String),
    PaquetesExcluir(String),
    SinPerfiles,
    Ejecutar,
    Fin(Result<(), String>),
}
impl App {
    fn actualizar(&mut self, m: Mensaje) -> Task<Mensaje> {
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
            Mensaje::Atras => g.volver(),
            Mensaje::Siguiente => {
                if let Err(e) = g.avanzar() {
                    self.aviso = e.into()
                }
            }
            Mensaje::Revisar => {
                if let Err(e) = g.revisar() {
                    self.aviso = e.into();
                }
            }
            Mensaje::Editar(indice) => g.editar(indice),
            Mensaje::Elegir(v) => match g.paso() {
                Idioma => g.config.locale = v,
                Disco => g.config.disco = v,
                Usuario => g.config.usuario = v,
                Motor => g.config.motor = v,
                Tema => g.config.tema = v,
                Terminal => g.config.terminal = v,
                Navegador => g.navegador = v,
                Perfiles => {
                    let lista = &mut g.config.perfiles;
                    if lista.contains(&v) {
                        lista.retain(|s| s != &v)
                    } else {
                        lista.push(v)
                    }
                }
                Importar => g.config.migrar_desde = v,
                Ajustes => {
                    g.config.tweaks = lista(&v);
                    self.tweaks = v;
                }
                Resumen => g.confirmacion = v,
            },
            Mensaje::RedMultiple(activar) => g.config.red_multiple = activar,
            Mensaje::Android(activar) => g.config.android = activar,
            Mensaje::GooglePlay(activar) => g.config.android_google_play = activar,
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
    fn vista(&self) -> Element<'_, Mensaje> {
        let g = &self.guia;
        let c = &g.config;
        let titulos = [
            "Idioma del sistema",
            "Disco de destino",
            "Cuenta de usuario",
            "Motor gráfico",
            "Tema de escritorio",
            "Terminal",
            "Navegador",
            "Perfiles opcionales",
            "Importar desde otro sistema",
            "Ajustes opcionales",
            "Revisa la instalación",
        ];
        let mut cuerpo = Column::new().spacing(12).width(Fill);
        match g.paso(){
 Idioma|Terminal|Navegador=>{let (actual,opciones)=match g.paso(){Idioma=>(&c.locale,vec!["es_ES.UTF-8","en_US.UTF-8"]),Terminal=>(&c.terminal,vec!["foot","kitty","alacritty","konsole","ninguno"]),_=>(&g.navegador,vec!["firefox","chromium","ninguno"])};for (i,v) in opciones.into_iter().enumerate(){cuerpo=cuerpo.push(opcion(v,actual,v,i==0));}},
 Disco=>{cuerpo=cuerpo.push(text("Verifica modelo y tamaño. Solo se muestran discos sin montar y con escritura. El resumen indica qué se modificará."));if g.discos.is_empty(){cuerpo=cuerpo.push(text("No hay destinos disponibles."))}for(i,d)in g.discos.iter().enumerate(){cuerpo=cuerpo.push(opcion(&d.path,&c.disco,&format!("{}   {}   {}",d.path,d.model.as_deref().unwrap_or(""),d.size),i==0));}},
 Usuario=>cuerpo=cuerpo.push(text("Nombre recomendado: forja. Si reutilizas /home, usa el mismo nombre de usuario del sistema anterior.")).push(text_input("Usuario",&c.usuario).on_input(Mensaje::Elegir).padding(12)),
 Motor=>{cuerpo=cuerpo.push(opcion("ninguno",&c.motor,"Sin escritorio",false)); for (k,m) in &g.catalogo.motores{cuerpo=cuerpo.push(opcion(k,&c.motor,&format!("{k} · {}",m.sesion),k=="sway"));}},
 Tema=>{cuerpo=cuerpo.push(opcion("ninguno",&c.tema,"Sin tema",false)); for(k,t)in &g.catalogo.temas{let mut muestras=row![].spacing(3);for hex in t.paleta.values(){if let Some(color)=Color::parse(hex){muestras=muestras.push(container(iced::widget::Space::new(21,25)).style(move |_|container::background(color)));}}cuerpo=cuerpo.push(opcion(k,&c.tema,k,k=="forja")).push(muestras);}},
 Perfiles=>{cuerpo=cuerpo.push(text("Recomendado: rust-moderno. Solo se instalarán paquetes de repositorios oficiales. AUR y Flatpak quedan pendientes."))
 .push(button("Sin perfiles").on_press(Mensaje::SinPerfiles))
 .push(text("Paquetes por nombre, separados por comas"))
 .push(text_input("Añadir paquetes", &self.paquetes_extra).on_input(Mensaje::PaquetesExtra).padding(12))
 .push(text_input("Excluir paquetes de los perfiles y extras", &self.paquetes_excluir).on_input(Mensaje::PaquetesExcluir).padding(12));
 for (k,p) in &g.catalogo.perfiles{let nombre=k.clone();cuerpo=cuerpo.push(checkbox(format!("{} · {} paquetes de repositorio",k,p.paquetes.iter().filter(|x|x.origen=="repo").count()),c.perfiles.contains(k)).on_toggle(move |_|Mensaje::Elegir(nombre.clone())));} cuerpo = cuerpo
 .push(checkbox("Activar varias conexiones a la vez", c.red_multiple).on_toggle(Mensaje::RedMultiple))
 .push(checkbox("Apps Android (APK) como apps nativas", c.prepara_android()).on_toggle(Mensaje::Android))
 .push(checkbox("Incluir Google Play", c.android_google_play).on_toggle(Mensaje::GooglePlay))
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
 .push(text_input("p. ej. zram, fstrim", &self.tweaks).on_input(Mensaje::Elegir).padding(12)),
 Resumen=>{
 for (indice, titulo) in titulos.iter().enumerate().take(PASOS.len()-1) {
     cuerpo = cuerpo.push(button(text(format!("Editar: {titulo}"))).on_press(Mensaje::Editar(indice)));
 }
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
                progress_bar(0.0..=PASOS.len() as f32, (g.indice + 1) as f32).height(4),
                text(titulos[g.indice]).size(32),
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
