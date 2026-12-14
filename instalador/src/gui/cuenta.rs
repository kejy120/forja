use super::{App, Mensaje};
use forja_install::ejecucion::Cuenta;
use iced::{
    widget::{checkbox, column, progress_bar, text, text_input},
    Element,
};

#[derive(Default)]
pub struct Datos {
    pub nombre: String,
    pub equipo: String,
    pub automatico: bool,
    pub usuario_editado: bool,
    pub equipo_editado: bool,
    pub clave: String,
    pub repetir: String,
}
impl Datos {
    pub fn cuenta<'a>(&'a self, teclado: &'a str) -> Cuenta<'a> {
        Cuenta {
            nombre: &self.nombre,
            equipo: &self.equipo,
            automatico: self.automatico,
            teclado,
            clave: &self.clave,
        }
    }
    pub fn validar(&self) -> Result<(), &'static str> {
        if self.nombre.trim().is_empty() {
            return Err("Escribe tu nombre.");
        }
        if self.clave.chars().count() < 8
            || self.clave.len() > 512
            || self.clave.chars().any(char::is_control)
        {
            return Err("Usa al menos 8 caracteres sin saltos de línea (máximo 512 bytes).");
        }
        if self.clave != self.repetir {
            return Err("Las contraseñas no coinciden.");
        }
        Ok(())
    }
}
pub fn identificador(nombre: &str) -> String {
    nombre
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' => 'n',
            _ => c,
        })
        .filter(char::is_ascii_alphanumeric)
        .skip_while(char::is_ascii_digit)
        .take(24)
        .collect()
}
impl App {
    pub fn vista_cuenta(&self) -> Element<'_, Mensaje> {
        let d = &self.datos;
        let n = d.clave.chars().count();
        let nivel = if n < 8 {
            0.2
        } else if n < 12 {
            0.5
        } else if n < 16 {
            0.75
        } else {
            1.
        };
        column![
            text("Nombre completo"),
            text_input("Ana Pérez", &d.nombre)
                .padding(10)
                .on_input(Mensaje::Nombre),
            text("Usuario"),
            text_input("anaperez", &self.guia.config.usuario)
                .padding(10)
                .on_input(Mensaje::Elegir),
            text("Nombre del equipo"),
            text_input("forja-anaperez", &d.equipo)
                .padding(10)
                .on_input(Mensaje::Equipo),
            text(if self.guia.config.luks {
                "Contraseña de la cuenta y del disco LUKS"
            } else {
                "Contraseña de administrador · root estará bloqueado"
            }),
            text_input("Mínimo 8 caracteres", &d.clave)
                .secure(true)
                .padding(10)
                .on_input(Mensaje::Clave),
            progress_bar(0.0..=1., nivel).girth(5),
            text(if n < 8 {
                "Demasiado corta"
            } else if n < 12 {
                "Aceptable · mejor una frase larga"
            } else {
                "Buena longitud"
            })
            .size(15),
            text_input("Repite la contraseña", &d.repetir)
                .secure(true)
                .padding(10)
                .on_input(Mensaje::Repetir),
            checkbox(d.automatico)
                .label("Iniciar sesión automáticamente (sin pedir contraseña al entrar)")
                .on_toggle(Mensaje::Automatico)
        ]
        .spacing(9)
        .into()
    }
}
