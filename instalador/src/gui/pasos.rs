use crate::catalogo::{Catalogo, Disco};
use forja_install::{plan, Config};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paso {
    Idioma,
    Ubicacion,
    Disco,
    Usuario,
    Personalizar,
    Resumen,
}
#[allow(clippy::enum_glob_use)]
use Paso::*;
pub const PASOS: [Paso; 6] = [Idioma, Ubicacion, Disco, Usuario, Personalizar, Resumen];
#[derive(Clone)]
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
        config.esquema = "btrfs".into();
        config.drivers = true;
        config.gestos = true;
        if let Some(zona) = std::fs::read_link("/etc/localtime").ok().and_then(|p| {
            p.to_str()?
                .split_once("zoneinfo/")
                .map(|(_, zona)| zona.to_owned())
        }) {
            config.zona_horaria = zona;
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
    pub fn elegir_motor(&mut self, motor: String) {
        if motor == "ninguno" {
            self.config.motores_extra.clear();
        } else {
            self.config.motores_extra.retain(|m| m != &motor);
        }
        self.config.motor = motor;
    }
    pub fn marcar_motor(&mut self, id: String, instalar: bool) {
        self.config.motores_extra.retain(|m| m != &id);
        if instalar && self.config.motor != "ninguno" && id != self.config.motor {
            self.config.motores_extra.push(id);
        }
    }
    pub fn paso(&self) -> Paso {
        PASOS[self.indice]
    }
    pub fn avanzar(&mut self) -> Result<(), &'static str> {
        match self.paso() {
            Idioma | Ubicacion => {}
            Disco => {
                if !self.discos.iter().any(|d| d.path == self.config.disco) {
                    return Err("No hay disco disponible sin montar.");
                }
            }
            Resumen => return Err("Ya estás en el resumen"),
            Personalizar => {
                self.simular()?;
            }
            Usuario => self.config.validar()?,
        }
        self.indice += 1;
        Ok(())
    }
    pub fn volver(&mut self) {
        self.confirmacion.clear();
        self.indice = self.indice.saturating_sub(1);
    }
    #[cfg(test)]
    pub fn revisar(&mut self) -> Result<(), &'static str> {
        if !self.discos.iter().any(|d| d.path == self.config.disco) {
            return Err("No hay disco disponible sin montar.");
        }
        self.simular()?;
        self.editar(PASOS.len() - 1);
        Ok(())
    }
    pub fn editar(&mut self, indice: usize) {
        if indice < PASOS.len() {
            self.confirmacion.clear();
            self.indice = indice;
        }
    }
    pub fn confirmado(&self) -> bool {
        self.paso() == Resumen
            && !self.config.disco.is_empty()
            && self.confirmacion == self.config.disco
    }
    pub fn respuestas(&self) -> Result<Config, &'static str> {
        let mut c = self.config.clone();
        if self.navegador != "ninguno" {
            c.paquetes_extra.push(self.navegador.clone());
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
        assert_eq!(g.config.perfiles, ["rust-moderno"]);
        for nombre in [
            "dev",
            "enterprise",
            "gaming",
            "seguridad",
            "ia",
            "ia-cuda",
            "ia-rocm",
            "datos",
            "multimedia-diseno",
            "rust-moderno",
            "red-multiple",
        ] {
            assert!(g.catalogo.perfiles.contains_key(nombre));
        }
    }
    #[test]
    fn pasos_y_confirmacion_no_persistente() {
        let mut g = guia();
        for p in PASOS {
            assert_eq!(g.paso(), p);
            if p != Resumen {
                assert!(!g.confirmado());
                g.avanzar().unwrap();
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
            assert!(paquetes.split_whitespace().any(|p| p == nombre));
        }
        assert!(!paquetes.contains("onlyoffice-bin") && !paquetes.contains("us.zoom.Zoom"));
    }
    #[test]
    fn revisa_sin_completar_pasos_opcionales_y_edita() {
        let mut g = guia();
        g.config.motor = "ninguno".into();
        g.config.terminal = "ninguno".into();
        g.navegador = "ninguno".into();
        g.config.perfiles.clear();
        g.revisar().unwrap();
        assert_eq!(g.paso(), Resumen);
        let texto = g.simular().unwrap();
        for p in ["sway", "foot", "firefox", "ripgrep", "ninguno"] {
            assert!(!texto
                .lines()
                .find(|s| s.starts_with("pacstrap"))
                .unwrap()
                .split_whitespace()
                .any(|s| s == p));
        }
        g.confirmacion = g.config.disco.clone();
        g.editar(3);
        assert_eq!(g.paso(), Usuario);
        g.revisar().unwrap();
        assert!(!g.confirmado());
    }
}
