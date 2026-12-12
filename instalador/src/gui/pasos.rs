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
#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogo::analizar;
    use std::path::Path;
    fn guia() -> Guia {
        let datos=br#"{"blockdevices":[
 {"path":"/dev/sda","size":"128G","ro":false,"type":"disk","mountpoints":[null],"children":[{"path":"/dev/sda1","size":"128G","ro":false,"type":"part","mountpoints":["/"]}]},
 {"path":"/dev/sdb","size":"64G","ro":true,"type":"disk","mountpoints":[null]},
 {"path":"/dev/vda","size":"80G","ro":false,"type":"disk","mountpoints":[null]}]}"#;
        let cat = Catalogo::leer(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap();
        Guia::nueva(cat, analizar(datos).unwrap())
    }
    #[test]
    fn recomendaciones_y_discos_libres() {
        let g = guia();
        assert_eq!(g.discos.len(), 1);
        assert_eq!(g.config.disco, "/dev/vda");
        assert_eq!(g.config.tema, "forja");
        assert_eq!(g.config.motor, "sway");
        assert_eq!(g.catalogo.temas["forja"].paleta.len(), 16);
        assert_eq!(g.navegador, "firefox");
        assert!(g.config.perfiles.is_empty());
    }
    #[test]
    fn pasos_y_confirmacion_no_persistente() {
        let mut g = guia();
        for p in PASOS {
            assert_eq!(g.paso(), p);
            if p != Resumen {
                assert!(!g.confirmado());
                g.avanzar().unwrap()
            }
        }
        assert!(g.avanzar().is_err());
        g.confirmacion = "vda".into();
        assert!(!g.confirmado());
        g.confirmacion = "/dev/vda".into();
        assert!(g.confirmado());
        g.volver();
        g.avanzar().unwrap();
        assert!(!g.confirmado());
    }
    #[test]
    fn bloquea_sin_destino_y_usuario_invalido() {
        let mut g = guia();
        g.avanzar().unwrap();
        g.config.disco = "/dev/sda".into();
        assert!(g.avanzar().is_err());
        g.config.disco = "/dev/vda".into();
        g.avanzar().unwrap();
        g.config.usuario = "root".into();
        assert!(g.avanzar().is_err());
        assert_eq!(g.paso(), Usuario);
    }
    #[test]
    fn perfiles_reutilizan_el_mismo_plan() {
        let mut g = guia();
        g.config.perfiles = vec!["dev".into(), "enterprise".into()];
        g.navegador = "chromium".into();
        let c = g.respuestas().unwrap();
        let toml = toml::to_string(&c).unwrap();
        let sim = g.simular().unwrap();
        assert_eq!(
            sim,
            plan(&toml::from_str(&toml).unwrap()).unwrap().join("\n")
        );
        let paquetes = sim.lines().find(|l| l.starts_with("pacstrap")).unwrap();
        for nombre in ["chromium", "swaybg", "rustup", "thunderbird"] {
            assert!(paquetes.split_whitespace().any(|p| p == nombre))
        }
        assert!(!paquetes.contains("onlyoffice-bin") && !paquetes.contains("us.zoom.Zoom"));
    }
}
