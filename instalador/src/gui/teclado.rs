use super::{App, Element, Mensaje, Task};
pub const TECLADOS: [(&str, &str); 3] = [
    ("es", "España"),
    ("la-latin1", "Latinoamérica"),
    ("us", "Estados Unidos"),
];
pub const TERMINALES: [&str; 5] = ["foot", "kitty", "alacritty", "konsole", "ninguno"];
pub const NAVEGADORES: [&str; 3] = ["firefox", "chromium", "ninguno"];
impl App {
    pub fn zonas_filtradas(&self) -> impl Iterator<Item = &String> {
        let f = self.filtro.to_lowercase().replace(' ', "_");
        self.zonas
            .iter()
            .filter(move |z| z.to_lowercase().contains(&f))
    }
}
use super::{Disco, Idioma, Personalizar, Resumen, Ubicacion, Usuario, TITULOS};
use iced::{
    keyboard::{key::Named, Event, Key},
    widget::{container, operation, text},
};
impl App {
    #[allow(clippy::too_many_lines)]
    fn acciones(&self) -> Vec<(String, Mensaje)> {
        let g = &self.guia;
        let c = &g.config;
        let mut a = Vec::new();
        match g.paso() {
            Idioma => a.extend([
                ("Probar Forja".into(), Mensaje::Probar),
                ("Español".into(), Mensaje::Elegir("es_ES.UTF-8".into())),
                ("English".into(), Mensaje::Elegir("en_US.UTF-8".into())),
            ]),
            Ubicacion => {
                for (id, n) in TECLADOS {
                    a.push((n.into(), Mensaje::Teclado(id)));
                }
                for z in self.zonas_filtradas() {
                    a.push((z.clone(), Mensaje::Zona(z.clone())));
                }
            }
            Disco => a = self.acciones_disco(),
            Usuario => a.push((
                "Cambiar inicio automático".into(),
                Mensaje::Automatico(!self.datos.automatico),
            )),
            Personalizar => {
                a.extend([
                    ("Avanzado".into(), Mensaje::Avanzado),
                    ("Controladores".into(), Mensaje::Drivers(!c.drivers)),
                    ("Teléfono".into(), Mensaje::Telefono(!c.telefono)),
                    ("Gestos".into(), Mensaje::Gestos(!c.gestos)),
                    ("Solo consola".into(), Mensaje::Motor("ninguno".into())),
                    ("Sin perfiles".into(), Mensaje::SinPerfiles),
                ]);
                for id in forja_install::motores::CATALOGO.keys() {
                    a.push((format!("Escritorio {id}"), Mensaje::Motor(id.clone())));
                    if c.motor != "ninguno" && c.motor != *id {
                        a.push((
                            format!("Alternar extra {id}"),
                            Mensaje::MotorExtra(id.clone(), !c.motores_extra.contains(id)),
                        ));
                    }
                }
                for id in g.catalogo.perfiles.keys() {
                    a.push((format!("Perfil {id}"), Mensaje::Perfil(id.clone())));
                }
                if self.avanzado {
                    a.extend([
                        ("Multi-WAN".into(), Mensaje::RedMultiple(!c.red_multiple)),
                        (
                            "Otras arquitecturas".into(),
                            Mensaje::Compat(!c.compat_arquitecturas),
                        ),
                        ("Android".into(), Mensaje::Android(!c.android)),
                        (
                            "Google Play".into(),
                            Mensaje::GooglePlay(!c.android_google_play),
                        ),
                        ("Sin tema".into(), Mensaje::Tema("ninguno".into())),
                        ("Sin migración".into(), Mensaje::SinMigracion),
                    ]);
                    for (id, ..) in forja_install::ENLACE {
                        a.push((
                            format!("Enlace {id}"),
                            Mensaje::Enlace(id, !c.enlace.iter().any(|x| x == id)),
                        ));
                    }
                    for id in g.catalogo.temas.keys() {
                        a.push((format!("Tema {id}"), Mensaje::Tema(id.clone())));
                    }
                    for v in TERMINALES {
                        a.push((format!("Terminal {v}"), Mensaje::Terminal(v.into())));
                    }
                    for v in NAVEGADORES {
                        a.push((format!("Navegador {v}"), Mensaje::Navegador(v.into())));
                    }
                    for (i, s) in self
                        .sistemas
                        .as_deref()
                        .unwrap_or_default()
                        .iter()
                        .enumerate()
                    {
                        for (e, n) in mismo_pc::ESTRATEGIAS {
                            if *e != "reutilizar_home" || s.home_separado.is_some() {
                                a.push((format!("{} · {n}", s.nombre), Mensaje::MismoPc(i, e)));
                            }
                        }
                    }
                }
                for (_, id, n) in self.busqueda.filas(&c.apps_libres) {
                    a.push((
                        format!("Aplicación {n}"),
                        Mensaje::Libre(id.into(), !c.apps_libres.iter().any(|s| s == id)),
                    ));
                }
            }
            Resumen => {
                for (i, t) in TITULOS.iter().take(5).enumerate() {
                    a.push((format!("Editar {t}"), Mensaje::Editar(i)));
                }
                if g.confirmado() {
                    a.push(("Confirmar instalación".into(), Mensaje::Ejecutar));
                }
            }
        }
        a
    }
    pub fn selector(&self, i: usize) -> Element<'static, Mensaje> {
        let a = self.acciones();
        let n = a.len();
        let titulo = a.get(i).map_or("Sin acciones", |(t, _)| t.as_str());
        container(text(format!(
            "↑ ↓  {} / {n}    {titulo}    ·    Intro para elegir",
            i + 1
        )))
        .padding(12)
        .style(container::rounded_box)
        .into()
    }
    pub fn tecla(&mut self, event: &Event) -> Task<Mensaje> {
        let Event::KeyPressed {
            key: Key::Named(k),
            modifiers,
            repeat,
            ..
        } = event
        else {
            return Task::none();
        };
        let k = *k;
        if *repeat && matches!(k, Named::Enter | Named::Escape | Named::F2 | Named::F10) {
            return Task::none();
        }
        if self.bloqueado {
            return match k {
                Named::F3 => self.actualizar(Mensaje::Registro),
                Named::Escape => self.actualizar(Mensaje::Probar),
                Named::F10 => self.actualizar(Mensaje::Reiniciar),
                _ => Task::none(),
            };
        }
        if let Some(i) = self.atajos {
            let a = self.acciones();
            let n = a.len().max(1);
            match k {
                Named::ArrowDown => self.atajos = Some((i + 1) % n),
                Named::ArrowUp => self.atajos = Some((i + n - 1) % n),
                Named::Enter => {
                    self.atajos = None;
                    if let Some((_, m)) = a.into_iter().nth(i) {
                        return self.actualizar(m);
                    }
                }
                Named::F2 | Named::Escape => self.atajos = None,
                _ => (),
            }
            return Task::none();
        }
        match k {
            Named::F2 => {
                self.atajos = Some(0);
                operation::focus("acciones")
            }
            Named::Tab if modifiers.shift() => operation::focus_previous(),
            Named::Tab => operation::focus_next(),
            Named::Escape => self.actualizar(Mensaje::Atras),
            Named::PageUp | Named::PageDown => operation::scroll_by(
                "paso",
                operation::AbsoluteOffset {
                    x: 0.,
                    y: if k == Named::PageUp { -320. } else { 320. },
                },
            ),
            Named::Enter if self.guia.paso() != Resumen => self.actualizar(Mensaje::Siguiente),
            _ => Task::none(),
        }
    }
}
use forja_install::mismo_pc;
