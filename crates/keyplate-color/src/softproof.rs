use std::fs;
use std::path::Path;

use moxcms::{ColorProfile, Layout, TransformOptions};

use crate::icc::{
    CmykImage, CmykStats, ColorError, ColorPipelineConfig, Intent, convert_image_file_to_cmyk,
};

/// Converte un'immagine CMYK8 in anteprima sRGB8 per soft-proofing a schermo.
/// Se `cmyk_icc` è fornito, esegue la trasformazione inversa reale via `moxcms`.
pub fn cmyk_to_srgb_preview(
    cmyk: &CmykImage,
    cmyk_icc: Option<&Path>,
    intent: Intent,
) -> Result<Vec<u8>, ColorError> {
    let pixel_count = (cmyk.width as usize) * (cmyk.height as usize);
    let expected = pixel_count * 4;
    if cmyk.data.len() != expected {
        return Err(ColorError::InvalidBufferLength {
            expected,
            actual: cmyk.data.len(),
        });
    }

    if let Some(icc_path) = cmyk_icc {
        let src_bytes = fs::read(icc_path)?;
        let src_profile = ColorProfile::new_from_slice(&src_bytes)
            .map_err(|e| ColorError::InvalidProfile(format!("{e:?}")))?;
        let dst_profile = ColorProfile::new_srgb();
        let opts = TransformOptions {
            rendering_intent: intent.into(),
            ..Default::default()
        };
        let transform = src_profile
            .create_transform_8bit(Layout::Rgba, &dst_profile, Layout::Rgb, opts)
            .map_err(|e| ColorError::Transform(format!("{e:?}")))?;

        let mut rgb = vec![0u8; pixel_count * 3];
        transform
            .transform(&cmyk.data, &mut rgb)
            .map_err(|e| ColorError::Transform(format!("{e:?}")))?;
        return Ok(rgb);
    }

    let mut rgb = Vec::with_capacity(pixel_count * 3);
    for px in cmyk.data.as_chunks::<4>().0 {
        let c = px[0] as f32 / 255.0;
        let m = px[1] as f32 / 255.0;
        let y = px[2] as f32 / 255.0;
        let k = px[3] as f32 / 255.0;
        let inv_k = 1.0 - k;
        rgb.push(((1.0 - c) * inv_k * 255.0).round().clamp(0.0, 255.0) as u8);
        rgb.push(((1.0 - m) * inv_k * 255.0).round().clamp(0.0, 255.0) as u8);
        rgb.push(((1.0 - y) * inv_k * 255.0).round().clamp(0.0, 255.0) as u8);
    }
    Ok(rgb)
}

/// Esegue la pipeline completa RGB -> CMYK -> anteprima sRGB e salva il risultato in PNG.
/// Se `highlight_tac_over` è impostato (es. `Some(300)`), evidenzia in magenta neon i pixel oltre soglia.
pub fn softproof_image_to_png(
    input_path: &Path,
    output_png: &Path,
    cfg: &ColorPipelineConfig,
    highlight_tac_over: Option<u16>,
) -> Result<CmykStats, ColorError> {
    let cmyk = convert_image_file_to_cmyk(input_path, cfg)?;
    let stats = cmyk.stats();
    let mut preview = cmyk_to_srgb_preview(&cmyk, cfg.dest_cmyk_icc.as_deref(), cfg.intent)?;

    if let Some(tac_pct) = highlight_tac_over {
        let limit_bytes = ((tac_pct as f32 / 100.0) * 255.0).round() as u16;
        for (cmyk_px, rgb_px) in cmyk
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .zip(preview.as_chunks_mut::<3>().0)
        {
            let sum = cmyk_px[0] as u16 + cmyk_px[1] as u16 + cmyk_px[2] as u16 + cmyk_px[3] as u16;
            if sum > limit_bytes {
                rgb_px[0] = 255;
                rgb_px[1] = 0;
                rgb_px[2] = 255;
            }
        }
    }

    let img = image::RgbImage::from_raw(cmyk.width, cmyk.height, preview).ok_or_else(|| {
        ColorError::Transform("impossibile costruire l'immagine PNG di soft-proof".to_string())
    })?;
    img.save(output_png)?;
    Ok(stats)
}
