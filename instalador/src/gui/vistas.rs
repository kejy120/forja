use super::{
    button, checkbox, color_hex, column, container, progress_bar, row, scrollable, text,
    text_input, App, Column, Disco, Element, Fill, Font, Idioma, Mensaje, Personalizar, Resumen,
    Ubicacion, Usuario, TITULOS,
};
use forja_install::{mismo_pc, motores::CATALOGO};
use iced::widget::Space;

pub fn tarjeta(
    etiqueta: impl Into<String>,
    activo: bool,
    accion: Mensaje,
) -> Element<'static, Mensaje> {
    button(text(etiqueta.into()).size(18))
        .style(if activo {
            button::primary
        } else {
            button::secondary
        })
        .padding(13)
        .width(Fill)
        .on_press(accion)
        .into()
}
impl App {
    #[allow(clippy::too_many_lines)]
    pub fn vista(&self) -> Element<'_, Mensaje> {
        let g = &self.guia;
        if self.bloqueado {
            return self.progreso();
        }
        let c = &g.config;
        let cuerpo: Element<'_, Mensaje> = match g.paso() {
            Idioma => column![
                text("Forja Linux").size(42),
                text("Prueba el escritorio sin instalar nada o prepara tu nuevo sistema."),
                text("Idioma del sistema").size(21),
                row![
                    tarjeta(
                        "Español",
                        c.locale == "es_ES.UTF-8",
                        Mensaje::Elegir("es_ES.UTF-8".into())
                    ),
                    tarjeta(
                        "English",
                        c.locale == "en_US.UTF-8",
                        Mensaje::Elegir("en_US.UTF-8".into())
                    )
                ]
                .spacing(12),
                Space::new().height(20),
                button("Probar Forja")
                    .style(button::secondary)
                    .padding(16)
                    .on_press(Mensaje::Probar)
            ]
            .spacing(20)
            .into(),
            Ubicacion => {
                let mut zonas = Column::new().spacing(4);
                for z in self.zonas_filtradas() {
                    zonas = zonas.push(tarjeta(z, z == &c.zona_horaria, Mensaje::Zona(z.clone())));
                }
                let mut teclados = row![].spacing(8);
                for (id, etiqueta) in super::teclado::TECLADOS {
                    teclados =
                        teclados.push(tarjeta(etiqueta, self.teclado == id, Mensaje::Teclado(id)));
                }
                column![
                    text(format!("Zona horaria · {}", c.zona_horaria)).size(22),
                    text_input("Buscar una ciudad o región", &self.filtro)
                        .on_input(Mensaje::Filtro)
                        .padding(10),
                    scrollable(zonas).height(172),
                    text("Distribución de teclado").size(22),
                    teclados,
                    text_input("Prueba el teclado de la sesión live aquí", &self.prueba)
                        .on_input(Mensaje::Prueba)
                        .padding(12)
                ]
                .spacing(12)
                .into()
            }
            Disco => self.vista_disco(),
            Usuario => self.vista_cuenta(),
            Personalizar => self.personalizar(),
            Resumen => self.resumen(),
        };
        let error = self.validar().err();
        let mut pie = row![
            button("Atrás")
                .style(button::secondary)
                .padding(12)
                .on_press_maybe((g.indice > 0).then_some(Mensaje::Atras)),
            Space::new().width(Fill)
        ]
        .spacing(10);
        if g.paso() != Resumen {
            pie = pie.push(
                button(if g.paso() == Idioma {
                    "Instalar Forja"
                } else {
                    "Continuar"
                })
                .padding(12)
                .on_press_maybe(error.is_none().then_some(Mensaje::Siguiente)),
            );
        }
        let modo = if self.simulacion {
            "SIMULACIÓN · Sin cambios"
        } else {
            "FORJA"
        };
        let mut todo = column![
            row![
                text(format!("{modo}    /    {} de 6", g.indice + 1)),
                Space::new().width(Fill),
                text("F2 Acciones    Tab Campos    Esc Atrás    Intro Continuar").size(14)
            ],
            progress_bar(0.0..=6., f32::from(u8::try_from(g.indice + 1).unwrap_or(6))).girth(5),
            text(TITULOS[g.indice]).size(31)
        ]
        .spacing(14);
        if let Some(i) = self.atajos {
            todo = todo.push(self.selector(i));
        }
        container(
            todo.push(scrollable(cuerpo).id("paso").height(Fill))
                .push(
                    text(if self.aviso.is_empty() {
                        error.unwrap_or_default()
                    } else {
                        &self.aviso
                    })
                    .color(iced::Color::from_rgb8(255, 181, 100)),
                )
                .push(pie),
        )
        .padding(25)
        .into()
    }
    fn progreso(&self) -> Element<'_, Mensaje> {
        let diapositivas = [
            (
                "Un escritorio a tu medida",
                "Cambia de sesión y prueba otros escritorios con forja-motor.",
            ),
            (
                "Tu teléfono, conectado",
                "Comparte archivos entre dispositivos con forja-enlace.",
            ),
            ("Aplicaciones libres", "Explora el catálogo con forja-app."),
            (
                "Ajustes reversibles",
                "Consulta las opciones de rendimiento con forja-tweaks listar.",
            ),
        ];
        let i =
            usize::try_from(self.inicio.elapsed().as_secs() / 7).unwrap_or(0) % diapositivas.len();
        let (titulo, detalle) = diapositivas[i];
        let mut cuerpo = column![
            text(match self.fin {
                None => "Instalando Forja…",
                Some(false) => "No se completó la instalación",
                Some(true) if self.simulacion => "Simulación terminada · sin cambios",
                Some(true) => "Forja está lista",
            })
            .size(34),
            text(&self.aviso)
        ]
        .spacing(18);
        if self.fin.is_none() {
            cuerpo = cuerpo
                .push(text(titulo).size(25))
                .push(text(detalle))
                .push(text(
                    "No apagues el equipo ni retires el medio de instalación.",
                ));
        }
        cuerpo = cuerpo.push(
            button(if self.desplegado {
                "Ocultar registro (F3)"
            } else {
                "Mostrar registro (F3)"
            })
            .on_press(Mensaje::Registro),
        );
        if self.desplegado {
            cuerpo = cuerpo.push(
                scrollable(
                    text(self.registro.join("\n"))
                        .size(14)
                        .font(Font::MONOSPACE),
                )
                .anchor_bottom()
                .height(Fill),
            );
        }
        if self.fin.is_some() {
            cuerpo = cuerpo.push(
                row![
                    button("Seguir probando (Esc)")
                        .padding(12)
                        .on_press(Mensaje::Probar),
                    button("Reiniciar (F10)").padding(12).on_press_maybe(
                        (!self.simulacion && self.fin == Some(true)).then_some(Mensaje::Reiniciar)
                    )
                ]
                .spacing(12),
            );
        }
        container(cuerpo).padding(32).into()
    }
    fn resumen(&self) -> Element<'_, Mensaje> {
        let g = &self.guia;
        let c = &g.config;
        let mut cuerpo = Column::new().spacing(9);
        let datos = [
            c.locale.clone(),
            format!("{} · {}", c.zona_horaria, self.teclado),
            format!(
                "{} · {} · {} · LUKS: {}",
                c.disco, c.esquema, c.firmware, c.luks
            ),
            format!(
                "{} · {}@{} · inicio automático: {}",
                self.datos.nombre, c.usuario, self.datos.equipo, self.datos.automatico
            ),
            format!(
                "{} · {} · {} · {} · {}",
                c.motor,
                c.tema,
                c.terminal,
                g.navegador,
                c.perfiles.join(", ")
            ),
        ];
        for (i, dato) in datos.into_iter().enumerate() {
            cuerpo = cuerpo.push(
                row![
                    button(text(TITULOS[i]))
                        .width(205)
                        .style(button::secondary)
                        .on_press(Mensaje::Editar(i)),
                    text(dato)
                ]
                .spacing(15),
            );
        }
        let impacto = if self.disco.avanzado() {
            self.disco.descripcion(c) + &forja_install::particiones::resumen(c)
        } else {
            mismo_pc::impacto(c)
        };
        cuerpo
            .push(text(format!(
                "Apps libres: {} · Extras: {} · Escritorios adicionales: {}",
                c.apps_libres.join(", "),
                c.apps_extra.join(", "),
                c.motores_extra.join(", ")
            )))
            .push(text(impacto).size(19))
            .push(text(format!("Escribe {} para confirmar", c.disco)))
            .push(
                text_input("Ruta completa del disco", &g.confirmacion)
                    .on_input(Mensaje::Elegir)
                    .padding(12),
            )
            .push(
                button(if self.simulacion {
                    "Simular instalación"
                } else if c.estrategia == "borrar" {
                    "Borrar disco e instalar"
                } else {
                    "Instalar en espacio libre"
                })
                .style(button::danger)
                .padding(14)
                .on_press_maybe(g.confirmado().then_some(Mensaje::Ejecutar)),
            )
            .push(text("Órdenes previstas").size(20))
            .push(
                text(g.respuestas().map_or_else(String::from, |config| {
                    self.plan_visible(&config, &self.datos)
                }))
                .font(Font::MONOSPACE)
                .size(14),
            )
            .into()
    }
    #[allow(clippy::too_many_lines)]
    fn personalizar(&self) -> Element<'_, Mensaje> {
        let g = &self.guia;
        let c = &g.config;
        let mut cuerpo = column![
            text("Escritorio · Sway recomendado").size(23),
            tarjeta(
                "Solo consola",
                c.motor == "ninguno",
                Mensaje::Motor("ninguno".into())
            )
        ]
        .spacing(12);
        for (id, motor) in &*CATALOGO {
            let mosaico = matches!(id.as_str(), "sway" | "hyprland" | "qtile" | "i3");
            let panel = |w, h| {
                container(Space::new().width(w).height(h))
                    .style(|_| container::background(iced::Color::from_rgb8(108, 143, 186)))
            };
            let mini = if mosaico {
                column![
                    panel(86, 4),
                    row![
                        panel(49, 42),
                        column![panel(34, 20), panel(34, 19)].spacing(3)
                    ]
                    .spacing(3)
                ]
            } else {
                column![row![Space::new().width(14), panel(58, 37)], panel(86, 6)]
            };
            let mut fila = row![
                container(mini.spacing(4))
                    .padding(6)
                    .style(container::rounded_box),
                tarjeta(
                    forja_install::motores::etiqueta(id, motor, false),
                    c.motor == *id,
                    Mensaje::Motor(id.clone())
                )
            ]
            .spacing(10);
            if c.motor != "ninguno" && c.motor != *id {
                fila = fila.push(
                    checkbox(c.motores_extra.contains(id))
                        .label("Añadir también")
                        .on_toggle(|v| Mensaje::MotorExtra(id.clone(), v)),
                );
            }
            cuerpo = cuerpo.push(fila);
        }
        cuerpo = cuerpo
            .push(text("Perfiles").size(23))
            .push(button("Sin perfiles").on_press(Mensaje::SinPerfiles));
        for (k, p) in &g.catalogo.perfiles {
            cuerpo = cuerpo.push(
                checkbox(c.perfiles.contains(k))
                    .label(format!(
                        "{} · {} paquetes",
                        k,
                        p.paquetes.iter().filter(|x| x.origen == "repo").count()
                    ))
                    .on_toggle(move |_| Mensaje::Perfil(k.clone())),
            );
        }
        cuerpo = cuerpo
            .push(
                checkbox(c.drivers)
                    .label("Controladores de CPU y gráfica recomendados")
                    .on_toggle(Mensaje::Drivers),
            )
            .push(
                checkbox(c.telefono)
                    .label("Conectar teléfono Android o iOS")
                    .on_toggle(Mensaje::Telefono),
            )
            .push(
                button(if self.avanzado {
                    "Ocultar opciones avanzadas"
                } else {
                    "Avanzado"
                })
                .padding(12)
                .on_press(Mensaje::Avanzado),
            );
        if self.avanzado {
            cuerpo = cuerpo.push(text("Tema")).push(tarjeta(
                "Sin tema",
                c.tema == "ninguno",
                Mensaje::Tema("ninguno".into()),
            ));
            for (k, t) in &g.catalogo.temas {
                let mut muestras = row![].spacing(3);
                for hex in t.paleta.values() {
                    if let Some(color) = color_hex(hex) {
                        muestras = muestras.push(
                            container(Space::new().width(21).height(25))
                                .style(move |_| container::background(color)),
                        );
                    }
                }
                cuerpo = cuerpo
                    .push(tarjeta(k, k == &c.tema, Mensaje::Tema(k.clone())))
                    .push(muestras);
            }
            cuerpo = cuerpo.push(text("Terminal"));
            for v in super::teclado::TERMINALES {
                cuerpo = cuerpo.push(tarjeta(v, v == c.terminal, Mensaje::Terminal(v.into())));
            }
            cuerpo = cuerpo.push(text("Navegador"));
            for v in super::teclado::NAVEGADORES {
                cuerpo = cuerpo.push(tarjeta(v, v == g.navegador, Mensaje::Navegador(v.into())));
            }
            cuerpo = cuerpo
                .push(text("Paquetes por nombre, separados por comas"))
                .push(
                    text_input("Añadir paquetes", &self.paquetes_extra)
                        .on_input(Mensaje::PaquetesExtra)
                        .padding(12),
                )
                .push(
                    text_input(
                        "Excluir paquetes de los perfiles y extras",
                        &self.paquetes_excluir,
                    )
                    .on_input(Mensaje::PaquetesExcluir)
                    .padding(12),
                );
            cuerpo=cuerpo .push(checkbox(c.red_multiple).label("Activar varias conexiones a la vez").on_toggle(Mensaje::RedMultiple))
 .push(checkbox(c.compat_arquitecturas).label("Ejecutar programas de otras arquitecturas (ARM, RISC-V) con forja-compat").on_toggle(Mensaje::Compat))
 .push(text("Ecosistema entre dispositivos (forja-enlace), todo opcional:"))
 .push(forja_install::ENLACE.iter().fold(column![], |col, (id, pkg, ..)| { let id: &'static str = id; col.push(checkbox(c.enlace.iter().any(|x| x == id)).label(format!("{id} · {pkg}")).on_toggle(move |v| Mensaje::Enlace(id, v))) }))
 .push(checkbox(c.prepara_android()).label("Apps Android (APK) como apps nativas").on_toggle(Mensaje::Android))
 .push(checkbox(c.android_google_play).label("Incluir Google Play").on_toggle(Mensaje::GooglePlay))
 .push(text("Aplicaciones extra (separadas por comas; Distrobox como alternativa)"))
 .push(text_input("p. ej. htop, libreoffice", &self.apps).on_input(Mensaje::Apps).padding(12));
            cuerpo=cuerpo.push(text("Selecciona un archivo exportado de confianza, en un medio distinto al disco que se borrará. Deja vacío para omitir."))
 .push(text_input("Ruta al archivo de migración", &c.migrar_desde).on_input(Mensaje::Importar).padding(12))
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
 .push(if c.rescatar_origen.is_empty() { column![] } else { column![text_input("Carpeta de rescate en el USB", &c.rescatar_destino).on_input(Mensaje::RescateDestino).padding(12)] });
            cuerpo=cuerpo.push(text("IDs de forja-tweaks separados por comas. Consulta forja-tweaks listar. Deja vacío para omitir."))
 .push(text_input("p. ej. zram, fstrim", &self.tweaks).on_input(Mensaje::Tweaks).padding(12))
 .push(text("Widgets iniciales de forja-widgets separados por comas. Deja vacío para omitir."))
 .push(text_input("p. ej. reloj", &self.widgets).on_input(Mensaje::Widgets).padding(12));
        }
        cuerpo
            .push(text("Aplicaciones libres").size(23))
            .push(self.vista_libres())
            .into()
    }
}
