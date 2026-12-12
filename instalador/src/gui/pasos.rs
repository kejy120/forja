use crate::catalogo::{Catalogo, Disco};
use forja_install::{plan, Config};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paso {
    Idioma,
    Disco,
    Usuario,
    Motor,
    Tema,
    Terminal,
    Navegador,
    Perfiles,
    Resumen,
}
use Paso::*;
pub const PASOS: [Paso; 9] = [
    Idioma, Disco, Usuario, Motor, Tema, Terminal, Navegador, Perfiles, Resumen,
];
pub struct Guia {
    pub catalogo: Catalogo,
    pub discos: Vec<Disco>,
    pub config: Config,
    pub navegador: String,
    pub indice: usize,
    pub confirmacion: String,
}
impl Guia {
    pub fn nueva(catalogo: Catalogo, discos: Vec<Disco>) -> Self {
        let mut config: Config =
            toml::from_str(include_str!("../../forja.ejemplo.toml")).expect("plantilla de Forja");
        config.disco = discos.first().map(|d| d.path.clone()).unwrap_or_default();
        if !catalogo.motores.contains_key(&config.motor) {
            config.motor = catalogo.motores.keys().next().unwrap().clone()
        }
        config.tema = if catalogo.temas.contains_key("forja") {
            "forja".into()
        } else {
            catalogo.temas.keys().next().unwrap().clone()
        };
        Self {
            catalogo,
            discos,
            config,
            navegador: "firefox".into(),
            indice: 0,
            confirmacion: String::new(),
        }
    }
    pub fn paso(&self) -> Paso {
        PASOS[self.indice]
    }
    pub fn avanzar(&mut self) -> Result<(), &'static str> {
        match self.paso() {
            Idioma => {}
            Disco => {
                if !self.discos.iter().any(|d| d.path == self.config.disco) {
                    return Err("No hay disco disponible sin montar.");
                }
            }
            Resumen => return Err("Ya estás en el resumen"),
            Perfiles => {
                self.simular()?;
            }
            _ => self.config.validar()?,
        }
        self.indice += 1;
        Ok(())
    }
    pub fn volver(&mut self) {
        self.confirmacion.clear();
        self.indice = self.indice.saturating_sub(1)
    }
    pub fn confirmado(&self) -> bool {
        self.paso() == Resumen
            && !self.config.disco.is_empty()
            && self.confirmacion == self.config.disco
    }
    pub fn respuestas(&self) -> Result<Config, &'static str> {
        let mut c = self.config.clone();
        let motor = self
            .catalogo
            .motores
            .get(&c.motor)
            .ok_or("Motor no disponible")?;
        c.paquetes_extra.push(self.navegador.clone());
        c.paquetes_extra.extend(motor.paquetes.iter().cloned());
        for nombre in &c.perfiles {
            let perfil = self
                .catalogo
                .perfiles
                .get(nombre)
                .ok_or("Perfil desconocido")?;
            c.paquetes_extra.extend(
                perfil
                    .paquetes
                    .iter()
                    .filter(|p| p.origen == "repo")
                    .map(|p| p.nombre.clone()),
            );
        }
        c.paquetes_extra.sort();
        c.paquetes_extra.dedup();
        c.validar()?;
        Ok(c)
    }
    pub fn simular(&self) -> Result<String, &'static str> {
        Ok(plan(&self.respuestas()?)?.join("\n"))
    }
}
