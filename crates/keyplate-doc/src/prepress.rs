use image::RgbImage;
use serde::{Deserialize, Serialize};

/// Micro-regolazioni prestampa non distruttive applicate prima della separazione CMYK.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrepressAdjustments {
    /// Spostamento luminosità (-50..=+50, default 0).
    pub brightness: i16,
    /// Regolazione contrasto intorno al grigio medio (-50..=+50, default 0).
    pub contrast: i16,
    /// Gamma mezzitoni (0.60..=1.60, default 1.00; >1.0 apre le ombre sulle laser).
    pub gamma: f32,
    /// Spinta o contenimento saturazione (-50..=+50, default 0).
    pub saturation: i16,
    /// Se true e `bleed_mm > 0`, sintetizza l'abbondanza specchiando i bordi esterni
    /// mantenendo il file sorgente esattamente dentro il Trim Box.
    pub auto_bleed: bool,
}

impl Default for PrepressAdjustments {
    fn default() -> Self {
        Self {
            brightness: 0,
            contrast: 0,
            gamma: 1.0,
            saturation: 0,
            auto_bleed: false,
        }
    }
}

impl PrepressAdjustments {
    pub fn is_tonal_identity(self) -> bool {
        self.brightness == 0
            && self.contrast == 0
            && self.saturation == 0
            && (self.gamma - 1.0).abs() < 0.005
    }
}

/// Applica luminosità, contrasto, gamma mezzitoni e saturazione in-place su un buffer `RgbImage`.
pub fn apply_tonal_adjustments(img: &mut RgbImage, adj: PrepressAdjustments) {
    if adj.is_tonal_identity() {
        return;
    }

    let bright = (adj.brightness.clamp(-50, 50) as f32) / 100.0;
    let c_norm = (adj.contrast.clamp(-50, 50) as f32) / 50.0;
    // Fattore morbido: -50 -> ~0.55x, 0 -> 1.0x, +50 -> ~1.75x
    let contrast_factor = if c_norm >= 0.0 {
        1.0 + c_norm * 0.75
    } else {
        1.0 + c_norm * 0.45
    };
    let gamma = adj.gamma.clamp(0.60, 1.60);
    let inv_gamma = 1.0 / gamma;

    // Tabella LUT 256 valori per luminosità + contrasto + gamma (velocissima in anteprima live)
    let mut lut = [0u8; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        let mut v = i as f32 / 255.0;
        v = (v - 0.5) * contrast_factor + 0.5 + bright;
        v = v.clamp(0.0, 1.0);
        if (gamma - 1.0).abs() >= 0.005 {
            v = v.powf(inv_gamma);
        }
        *slot = (v * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    let raw = img.as_mut();
    let sat = adj.saturation.clamp(-50, 50);
    if sat == 0 {
        for ch in raw.iter_mut() {
            *ch = lut[*ch as usize];
        }
    } else {
        let sat_factor = 1.0 + (sat as f32) / 100.0;
        for px in raw.as_chunks_mut::<3>().0 {
            let r = lut[px[0] as usize] as f32;
            let g = lut[px[1] as usize] as f32;
            let b = lut[px[2] as usize] as f32;
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            px[0] = (luma + (r - luma) * sat_factor).round().clamp(0.0, 255.0) as u8;
            px[1] = (luma + (g - luma) * sat_factor).round().clamp(0.0, 255.0) as u8;
            px[2] = (luma + (b - luma) * sat_factor).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Sintetizza un bordo di abbondanza (`bleed_mm`) attorno all'immagine sorgente specchiando
/// in modo continuo i pixel lungo i 4 lati.
///
/// `trim_w_mm` e `trim_h_mm` sono le dimensioni finite del pezzo dopo il taglio: il padding in
/// pixel viene calcolato proporzionalmente così la grafica originale resta esattamente dentro
/// il Trim Box e i pixel specchiati riempiono l'area esterna ai crocini.
pub fn expand_with_mirror_bleed(
    src: &RgbImage,
    bleed_mm: f64,
    trim_w_mm: f64,
    trim_h_mm: f64,
) -> RgbImage {
    if bleed_mm <= 0.05 || trim_w_mm <= 1.0 || trim_h_mm <= 1.0 {
        return src.clone();
    }

    let (w, h) = src.dimensions();
    if w == 0 || h == 0 {
        return src.clone();
    }

    let pad_x = ((w as f64) * (bleed_mm / trim_w_mm)).round() as u32;
    let pad_y = ((h as f64) * (bleed_mm / trim_h_mm)).round() as u32;
    let pad_x = pad_x.min(w);
    let pad_y = pad_y.min(h);

    if pad_x == 0 && pad_y == 0 {
        return src.clone();
    }

    let new_w = w + 2 * pad_x;
    let new_h = h + 2 * pad_y;
    let mut out = RgbImage::new(new_w, new_h);

    let src_raw = src.as_raw();
    let out_raw = out.as_mut();
    let src_stride = (w as usize) * 3;
    let out_stride = (new_w as usize) * 3;

    // Precalcola la mappatura X una sola volta per tutte le righe
    let x_map: Vec<usize> = (0..new_w)
        .map(|nx| (reflect_index(nx as isize - pad_x as isize, w) as usize) * 3)
        .collect();

    for ny in 0..new_h {
        let sy = reflect_index(ny as isize - pad_y as isize, h) as usize;
        let src_row = &src_raw[sy * src_stride..(sy + 1) * src_stride];
        let dst_row = &mut out_raw[ny as usize * out_stride..(ny as usize + 1) * out_stride];

        for (nx, &sx_off) in x_map.iter().enumerate() {
            let dx_off = nx * 3;
            dst_row[dx_off] = src_row[sx_off];
            dst_row[dx_off + 1] = src_row[sx_off + 1];
            dst_row[dx_off + 2] = src_row[sx_off + 2];
        }
    }

    out
}

fn reflect_index(idx: isize, len: u32) -> u32 {
    if len <= 1 {
        return 0;
    }
    let n = len as isize;
    let period = 2 * n;
    let m = idx.rem_euclid(period);
    if m < n {
        m as u32
    } else {
        (period - 1 - m) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn identity_adjustments_leave_pixels_unchanged() {
        let mut img = RgbImage::from_pixel(4, 4, Rgb([40, 120, 210]));
        apply_tonal_adjustments(&mut img, PrepressAdjustments::default());
        assert_eq!(img.get_pixel(0, 0).0, [40, 120, 210]);
    }

    #[test]
    fn gamma_above_one_lifts_midtones_keeping_black_and_white() {
        let mut img = RgbImage::new(3, 1);
        img.put_pixel(0, 0, Rgb([0, 0, 0]));
        img.put_pixel(1, 0, Rgb([128, 128, 128]));
        img.put_pixel(2, 0, Rgb([255, 255, 255]));

        apply_tonal_adjustments(
            &mut img,
            PrepressAdjustments {
                gamma: 1.25,
                ..Default::default()
            },
        );
        assert_eq!(img.get_pixel(0, 0).0, [0, 0, 0]);
        assert!(img.get_pixel(1, 0).0[0] > 140);
        assert_eq!(img.get_pixel(2, 0).0, [255, 255, 255]);
    }

    #[test]
    fn mirror_bleed_expands_edges_and_preserves_center() {
        let mut src = RgbImage::new(10, 10);
        for y in 0..10 {
            for x in 0..10 {
                src.put_pixel(x, y, Rgb([(x * 20) as u8, (y * 20) as u8, 100]));
            }
        }
        // 10 px su 10 mm con 2 mm di bleed -> 2 px di padding per lato -> 14x14
        let padded = expand_with_mirror_bleed(&src, 2.0, 10.0, 10.0);
        assert_eq!(padded.dimensions(), (14, 14));
        // Centro invariato
        assert_eq!(padded.get_pixel(2, 2).0, src.get_pixel(0, 0).0);
        // Bordo sinistro specchiato correttamente
        assert_eq!(padded.get_pixel(1, 2).0, src.get_pixel(0, 0).0);
        assert_eq!(padded.get_pixel(0, 2).0, src.get_pixel(1, 0).0);
    }
}
