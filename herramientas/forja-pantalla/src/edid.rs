//! Lectura y edición del EDID base (128 bytes) para fijar un modo con más refresco.

use crate::cvt::Modo;
use anyhow::{bail, Result};
use serde::Serialize;

#[derive(Debug, Serialize, PartialEq)]
pub struct Info {
    pub fabricante: String,
    pub nombre: String,
    pub modos: Vec<(u16, u16, f64)>,
    /// Rango vertical declarado (Hz) y reloj máximo (MHz), si existen.
    pub rango_hz: Option<(u8, u8)>,
    pub reloj_max_mhz: Option<u16>,
}

const CABECERA: [u8; 8] = [0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0];

fn comprobar(e: &[u8]) -> Result<()> {
    if e.len() < 128 || e[..8] != CABECERA {
        bail!("EDID no válido o vacío");
    }
    if e.len() != 128 * (1 + usize::from(e[126]))
        || e.as_chunks::<128>()
            .0
            .iter()
            .any(|b| b.iter().copied().fold(0u8, u8::wrapping_add) != 0)
    {
        bail!("EDID truncado o suma de comprobación incorrecta");
    }
    Ok(())
}

fn descriptores(e: &[u8]) -> impl Iterator<Item = (usize, &[u8])> {
    (0..4).map(move |i| {
        let o = 54 + i * 18;
        (o, &e[o..o + 18])
    })
}

fn dtd(d: &[u8]) -> Option<(u16, u16, f64)> {
    let reloj = u32::from(u16::from_le_bytes([d[0], d[1]])) * 10_000;
    if reloj == 0 {
        return None;
    }
    let ha = u16::from(d[2]) | u16::from(d[4] >> 4) << 8;
    let hb = u16::from(d[3]) | u16::from(d[4] & 0xf) << 8;
    let va = u16::from(d[5]) | u16::from(d[7] >> 4) << 8;
    let vb = u16::from(d[6]) | u16::from(d[7] & 0xf) << 8;
    let hz = f64::from(reloj) / (f64::from(ha + hb) * f64::from(va + vb));
    Some((ha, va, (hz * 100.0).round() / 100.0))
}

/// Interpreta el bloque base.
///
/// # Errors
///
/// Si el EDID no tiene la cabecera estándar.
pub fn leer(e: &[u8]) -> Result<Info> {
    comprobar(e)?;
    let m = u16::from_be_bytes([e[8], e[9]]);
    let letra = |s: u16| char::from(b'@' + u8::try_from(s & 0x1f).unwrap_or(0));
    let mut info = Info {
        fabricante: [letra(m >> 10), letra(m >> 5), letra(m)].iter().collect(),
        nombre: String::new(),
        modos: Vec::new(),
        rango_hz: None,
        reloj_max_mhz: None,
    };
    for (_, d) in descriptores(e) {
        if let Some(m) = dtd(d) {
            info.modos.push(m);
        } else if d[3] == 0xfc {
            String::from_utf8_lossy(&d[5..])
                .trim_end_matches(['\n', ' '])
                .clone_into(&mut info.nombre);
        } else if d[3] == 0xfd {
            info.rango_hz = Some((d[5], d[6]));
            info.reloj_max_mhz = Some(u16::from(d[9]) * 10);
        }
    }
    for cta in e
        .as_chunks::<128>()
        .0
        .iter()
        .skip(1)
        .filter(|b| b[0] == 2 && (4..=126).contains(&b[2]))
    {
        info.modos.extend(
            cta[usize::from(cta[2])..127]
                .as_chunks::<18>()
                .0
                .iter()
                .filter_map(|d| dtd(d)),
        );
    }
    Ok(info)
}

fn codificar(m: &Modo, original: &[u8]) -> [u8; 18] {
    let [ha, hss, hse, ht] = m.h;
    let [va, vss, vse, vt] = m.v;
    let (hb, vb) = (ht - ha, vt - va);
    let (hso, hsw, vso, vsw) = (hss - ha, hse - hss, vss - va, vse - vss);
    let lo = |x: u16| (x & 0xff) as u8;
    let hi4 = |x: u16| ((x >> 8) & 0xf) as u8;
    let reloj = u16::try_from(m.reloj_khz / 10)
        .unwrap_or(u16::MAX)
        .to_le_bytes();
    let mut d = [0u8; 18];
    d[0] = reloj[0];
    d[1] = reloj[1];
    d[2] = lo(ha);
    d[3] = lo(hb);
    d[4] = hi4(ha) << 4 | hi4(hb);
    d[5] = lo(va);
    d[6] = lo(vb);
    d[7] = hi4(va) << 4 | hi4(vb);
    d[8] = lo(hso);
    d[9] = lo(hsw);
    d[10] = ((vso & 0xf) as u8) << 4 | (vsw & 0xf) as u8;
    d[11] = (((hso >> 8) & 3) as u8) << 6
        | (((hsw >> 8) & 3) as u8) << 4
        | (((vso >> 4) & 3) as u8) << 2
        | ((vsw >> 4) & 3) as u8;
    // Conserva el tamaño físico del modo original.
    d[12..15].copy_from_slice(&original[12..15]);
    d[17] = 0x1a; // digital separada, +hsync -vsync
    d
}

/// Sustituye el modo preferido por `m`, amplía el rango declarado y recalcula la suma.
///
/// # Errors
///
/// Si el EDID no es válido o no tiene un modo preferido en el primer descriptor.
pub fn con_modo(e: &[u8], m: &Modo) -> Result<Vec<u8>> {
    comprobar(e)?;
    if m.reloj_khz > 655_350 || [m.h[0], m.v[0], m.v[3] - m.v[0]].iter().any(|&x| x > 4095) {
        bail!("El modo no cabe en un descriptor EDID");
    }
    let mut n = e.to_vec();
    if dtd(&e[54..72]).is_none() {
        bail!("El EDID no declara un modo preferido editable");
    }
    let nuevo = codificar(m, &e[54..72]);
    n[54..72].copy_from_slice(&nuevo);
    let hz = m.hz.ceil();
    let khz_h = f64::from(m.reloj_khz) / f64::from(m.h[3]);
    for i in 0..4 {
        let o = 54 + i * 18;
        if n[o..o + 3] == [0, 0, 0] && n[o + 3] == 0xfd && n[o + 4] == 0 {
            n[o + 6] = n[o + 6].max(hz.min(255.0) as u8);
            n[o + 8] = n[o + 8].max(khz_h.ceil().min(255.0) as u8);
            n[o + 9] = n[o + 9].max(u8::try_from(m.reloj_khz.div_ceil(10_000)).unwrap_or(255));
        }
    }
    let suma = n[..127].iter().fold(0u8, |a, b| a.wrapping_add(*b));
    n[127] = 0u8.wrapping_sub(suma);
    Ok(n)
}
