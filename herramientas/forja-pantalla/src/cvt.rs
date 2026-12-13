//! Cálculo de modelines CVT con borrado reducido (CVT-RB v1), equivalente a `cvt -r`.

use serde::Serialize;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Modo {
    /// Reloj de píxel en kHz.
    pub reloj_khz: u32,
    pub h: [u16; 4],
    pub v: [u16; 4],
    pub hz: f64,
}

const H_BLANK: u32 = 160;
const H_SYNC: u32 = 32;
const MIN_VBLANK_US: f64 = 460.0;
const V_FRONT: u32 = 3;
const V_BACK_MIN: u32 = 6;

fn v_sync(ancho: u32, alto: u32) -> u32 {
    // Igual que `cvt`: la relación se compara con el ancho redondeado a 8.
    let es = |a: u32, b: u32| alto * a / b / 8 * 8 == ancho;
    if es(4, 3) {
        4
    } else if es(16, 9) {
        5
    } else if es(16, 10) {
        6
    } else if es(5, 4) || es(15, 9) {
        7
    } else {
        10
    }
}

/// Calcula el modo CVT-RB para `ancho`x`alto` a `hz`.
#[must_use]
pub fn cvt_rb(ancho: u32, alto: u32, hz: f64) -> Modo {
    let ancho = ancho / 8 * 8;
    let vs = v_sync(ancho, alto);
    let periodo_h = (1_000_000.0 / hz - MIN_VBLANK_US) / f64::from(alto);
    // floor + 1, como la fórmula oficial.
    let mut vbi = (MIN_VBLANK_US / periodo_h) as u32 + 1;
    vbi = vbi.max(V_FRONT + vs + V_BACK_MIN);
    let total_v = alto + vbi;
    let total_h = ancho + H_BLANK;
    let mhz = (hz * f64::from(total_v) * f64::from(total_h) / 1_000_000.0 / 0.25).floor() * 0.25;
    let reloj_khz = (mhz * 1000.0).round() as u32;
    let hs = ancho + H_BLANK / 2 - H_SYNC;
    let a = |x: u32| u16::try_from(x).unwrap_or(u16::MAX);
    Modo {
        reloj_khz,
        h: [a(ancho), a(hs), a(hs + H_SYNC), a(total_h)],
        v: [
            a(alto),
            a(alto + V_FRONT),
            a(alto + V_FRONT + vs),
            a(total_v),
        ],
        hz: f64::from(reloj_khz) * 1000.0 / (f64::from(total_h) * f64::from(total_v)),
    }
}

impl Modo {
    #[must_use]
    pub fn nombre(&self) -> String {
        format!("{}x{}_{:.2}", self.h[0], self.v[0], self.hz)
    }
}

impl fmt::Display for Modo {
    /// Formato de modeline de X11 (`xrandr --newmode`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "\"{}\" {:.2} {} {} {} {} {} {} {} {} +hsync -vsync",
            self.nombre(),
            f64::from(self.reloj_khz) / 1000.0,
            self.h[0],
            self.h[1],
            self.h[2],
            self.h[3],
            self.v[0],
            self.v[1],
            self.v[2],
            self.v[3]
        )
    }
}
