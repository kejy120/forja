//! Barrido interactivo: cada paso parte de la configuración que sigue activa.
use crate::{
    enlace,
    modos::{self, Ejecutor},
    sistema, Backend, Res, AVISO,
};
use anyhow::{ensure, Context, Result};
use std::{io::Write, path::Path};

#[derive(clap::Args)]
pub struct Barrido {
    salida: String,
    /// Incremento de Hz por confirmación.
    #[arg(long,default_value_t=5,value_parser=clap::value_parser!(u32).range(1..=10))]
    paso: u32,
    /// Techo en Hz. Sin esta opción, como máximo 30 Hz sobre el modo actual.
    #[arg(long,value_parser=clap::value_parser!(u32).range(10..=1000))]
    hasta: Option<u32>,
    /// Mostrar alternativas de generación de fotogramas y VRR.
    #[arg(long)]
    frames: bool,
}
impl Barrido {
    pub fn ejecutar(
        &self,
        b: Backend,
        limite: u32,
        hogar: &Path,
        ej: &mut sistema::Real,
        s: &mut impl Write,
    ) -> Result<()> {
        ensure!(
            b != Backend::Kernel,
            "El barrido requiere sesión gráfica y retorno temporal. En consola usa edid --simular"
        );
        let salida = &self.salida;
        let (ancho, alto, actual) =
            modos::modo_actual(b, salida, &ej.leer(&modos::orden_listar(b))?)
                .context("No se pudo leer la frecuencia activa")?;
        let inicial = actual.parse::<f64>()?;
        ensure!(
            inicial.is_finite() && (1.0..=1000.).contains(&inicial),
            "Hz actuales inválidos"
        );
        let mut estable = inicial.round() as u32;
        let hasta = self.hasta.unwrap_or((estable + 30).min(1000));
        let destino = hogar.join(format!(".local/state/forja/pantalla/{salida}.json"));
        writeln!(s, "{AVISO}")?;
        let mut resultado = Ok(());
        for hz in (estable + self.paso..=hasta).step_by(self.paso as usize) {
            let m = Res {
                ancho,
                alto,
                hz: f64::from(hz),
            }
            .modo()?;
            if let Err(e) = enlace::comprobar(&m, limite) {
                writeln!(s, "Fin del barrido: {e}")?;
                break;
            }
            if ej.simular {
                writeln!(s, "Simulación: {} (retorno en 15 s)", m.nombre())?;
                continue;
            }
            match modos::probar(b, salida, &m, ej, || crate::confirmar(15), s, 15) {
                Ok(true) => {
                    estable = hz;
                    let datos = serde_json::json!({"salida":salida,"ancho":ancho,"alto":alto,"hz":hz,"hz_cvt":m.hz});
                    sistema::escribir_atomico(&destino, &serde_json::to_vec_pretty(&datos)?)?;
                    writeln!(
                        s,
                        "Máximo confirmado: {estable} Hz en {}",
                        destino.display()
                    )?;
                }
                Ok(false) => break,
                Err(e) => {
                    resultado = Err(e);
                    break;
                }
            }
        }
        writeln!(s,"Alternativa sin forzar el panel: VRR, gamescope y lsfg-vk. Usa --frames para ver instrucciones.")?;
        if self.frames {
            sistema::frames(estable, ancho, alto, false, hogar, s)?;
        }
        resultado
    }
    pub fn salida(&self) -> &str {
        &self.salida
    }
}
