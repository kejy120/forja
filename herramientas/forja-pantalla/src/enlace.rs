//! Presupuesto de píxel RGB 8 bpc, sin DSC ni submuestreo.
use crate::{cvt::Modo, edid, sistema};
use anyhow::{ensure, Result};
use std::path::Path;

#[derive(clap::Args, Clone, Copy, Default)]
pub struct Enlace {
    /// Límite TMDS del puerto/cable HDMI en MHz.
    #[arg(long,global=true,value_parser=clap::value_parser!(u32).range(1..=600))]
    tmds_mhz: Option<u32>,
    /// Tasa bruta DP/eDP por carril en Mbit/s (por defecto HBR2).
    #[arg(long,global=true,value_parser=clap::value_parser!(u32).range(1..=20000))]
    dp_mbps: Option<u32>,
    /// Carriles DP/eDP (1, 2 o 4). Por defecto 2 internos, 4 externos.
    #[arg(long,global=true,value_parser=clap::value_parser!(u32).range(1..=4))]
    carriles: Option<u32>,
}

// CTA: HDMI VSDB y HDMI Forum VSDB expresan el máximo en unidades de 5 MHz.
fn tmds(base: &[u8]) -> Option<u32> {
    let mut max = None;
    for ext in base
        .as_chunks::<128>()
        .0
        .iter()
        .skip(1)
        .filter(|e| e[0] == 2)
    {
        let mut bloques = ext.get(4..usize::from(ext[2]).min(127)).unwrap_or_default();
        while let Some((&tag, resto)) = bloques.split_first() {
            let n = usize::from(tag & 31);
            let Some(datos) = resto.get(..n) else { break };
            bloques = &resto[n..];
            if tag >> 5 != 3 {
                continue;
            }
            let reloj = match datos {
                [3, 12, 0, _, _, _, r, ..] | [216, 93, 196, _, r, ..] => u32::from(*r) * 5,
                _ => 0,
            };
            if reloj > 0 {
                max = max.max(Some(reloj));
            }
        }
    }
    max
}
impl Enlace {
    pub fn limite(self, raiz: &Path, con: &str, origen: Option<&Path>) -> Result<u32> {
        ensure!(sistema::conector_valido(con), "Conector no válido: {con}");
        if con.starts_with("eDP") {
            eprintln!("Panel interno: mayor consumo de batería y riesgo de pantalla negra. Conecta la alimentación.");
        }
        if con.starts_with("HDMI") {
            let ruta = origen.map(Path::to_path_buf).or_else(|| {
                sistema::conectores(raiz)
                    .into_iter()
                    .find(|(c, _)| c == con || c.replace("HDMI-A-", "HDMI-") == con)
                    .map(|x| x.1)
            });
            let monitor = if let Some(p) = ruta {
                let bytes = std::fs::read(p)?;
                edid::leer(&bytes)?;
                tmds(&bytes)
            } else {
                None
            };
            let puerto = self.tmds_mhz.unwrap_or(600);
            return Ok(1000 * puerto.min(monitor.or(self.tmds_mhz).unwrap_or(165)));
        }
        if con.starts_with("DP") || con.starts_with("eDP") {
            let lanes = self
                .carriles
                .unwrap_or(if con.starts_with("eDP") { 2 } else { 4 });
            ensure!(lanes != 3, "Usa 1, 2 o 4 carriles");
            let rate = self.dp_mbps.unwrap_or(5400);
            let (num, den) = if rate > 8100 { (128_u64, 132) } else { (8, 10) };
            return Ok((u64::from(rate * lanes * 1000) * num / (den * 24)) as u32);
        }
        Ok(u32::MAX)
    }
}
pub fn comprobar(m: &Modo, limite: u32) -> Result<()> {
    ensure!(
        m.reloj_khz > 0 && m.reloj_khz <= limite,
        "Reloj {} kHz fuera del presupuesto del enlace ({limite} kHz)",
        m.reloj_khz
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capturas() {
        let tv = include_bytes!("../tests/edid/tv.bin");
        edid::leer(tv).unwrap();
        assert_eq!(tmds(tv), Some(225));
        let p = edid::leer(include_bytes!("../tests/edid/portatil.bin")).unwrap();
        assert_eq!(p.modos[0].2.round() as u32, 60);
        let m = edid::leer(include_bytes!("../tests/edid/monitor.bin")).unwrap();
        assert!(m.modos.iter().any(|x| x.2.round() as u32 == 144));
        let limite = Enlace::default()
            .limite(Path::new("/"), "eDP-1", None)
            .unwrap();
        assert_eq!(limite, 360_000);
        assert!(comprobar(&crate::cvt::cvt_rb(3840, 2160, 120.), limite).is_err());
    }
}
