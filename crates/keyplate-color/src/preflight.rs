use std::fs;
use std::path::Path;

use image::{ImageDecoder, ImageReader};
use serde::{Deserialize, Serialize};

use crate::icc::{ColorError, IccColorSpace, IccProfileInfo, inspect_icc_bytes, inspect_icc_file};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageColorMode {
    Rgb,
    Cmyk,
    Gray,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreflightSeverity {
    Ok,
    Info,
    Warn,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImagePreflightReport {
    pub width: u32,
    pub height: u32,
    pub color_mode: ImageColorMode,
    pub embedded_profile: Option<IccProfileInfo>,
    pub embedded_icc_used: bool,
    pub same_as_destination: bool,
    pub severity: PreflightSeverity,
    pub summary: String,
    pub recommendation: String,
}

/// Estrae i byte grezzi del profilo ICC incorporato in PNG, JPEG, TIFF o WebP (se presente).
pub fn extract_embedded_icc_from_image(path: &Path) -> Result<Option<Vec<u8>>, ColorError> {
    let reader = ImageReader::open(path)?.with_guessed_format()?;
    let mut decoder = reader.into_decoder()?;
    Ok(decoder.icc_profile().ok().flatten())
}

/// Esegue un'analisi completa di preflight colore sul file immagine rispetto al profilo CMYK target.
pub fn inspect_image_preflight(
    path: &Path,
    dest_cmyk_icc: Option<&Path>,
) -> Result<ImagePreflightReport, ColorError> {
    let reader = ImageReader::open(path)?.with_guessed_format()?;
    let mut decoder = reader.into_decoder()?;
    let (width, height) = decoder.dimensions();
    let orig_ct = format!("{:?}", decoder.original_color_type());
    let icc_bytes = decoder.icc_profile().ok().flatten();

    let embedded_profile = icc_bytes.as_deref().and_then(|b| inspect_icc_bytes(b).ok());
    let color_mode = detect_color_mode(path, &orig_ct, embedded_profile.as_ref());

    let dest_info = dest_cmyk_icc.and_then(|p| inspect_icc_file(p).ok());
    let dest_name = dest_info
        .as_ref()
        .and_then(|d| d.description.clone())
        .or_else(|| {
            dest_cmyk_icc
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| "GCR calibrato".to_string());

    let same_as_destination = match (&embedded_profile, &dest_info) {
        (Some(src), Some(dst))
            if src.color_space == IccColorSpace::Cmyk && dst.color_space == IccColorSpace::Cmyk =>
        {
            profiles_match(src, dst)
        }
        _ => false,
    };

    let (embedded_icc_used, severity, summary, recommendation) = match color_mode {
        ImageColorMode::Cmyk => {
            let src_name = embedded_profile
                .as_ref()
                .and_then(|p| p.description.clone())
                .unwrap_or_else(|| "CMYK senza profilo".to_string());

            if same_as_destination {
                (
                    false,
                    PreflightSeverity::Ok,
                    format!("CMYK nativo · già in {src_name}"),
                    "Il file corrisponde già al profilo carta selezionato: nessuna doppia conversione necessaria.".to_string(),
                )
            } else {
                (
                    false,
                    PreflightSeverity::Warn,
                    format!("CMYK rilevato · {src_name}"),
                    format!(
                        "Profilo sorgente diverso da {dest_name}: controlla il soft-proof e il limite TAC (protezione nero K consigliata)."
                    ),
                )
            }
        }
        ImageColorMode::Gray => (
            false,
            PreflightSeverity::Info,
            "Scala di grigi (1 canale)".to_string(),
            "Consigliato attivare 'Preserva grigi neutri (solo K)' per stampare usando solo toner nero.".to_string(),
        ),
        ImageColorMode::Rgb => match &embedded_profile {
            Some(prof) if prof.color_space == IccColorSpace::Rgb && prof.moxcms_supported => {
                let pname = prof
                    .description
                    .clone()
                    .unwrap_or_else(|| "RGB incorporato".to_string());
                (
                    true,
                    PreflightSeverity::Ok,
                    format!("RGB · Profilo incorporato: {pname}"),
                    format!("Conversione calibrata attiva: {pname} → {dest_name}."),
                )
            }
            Some(prof) => {
                let pname = prof
                    .description
                    .clone()
                    .unwrap_or_else(|| format!("{}", prof.color_space));
                (
                    false,
                    PreflightSeverity::Warn,
                    format!("RGB · Profilo non compatibile ({pname})"),
                    format!("Applicato spazio sorgente selezionato verso {dest_name}."),
                )
            }
            None => (
                false,
                PreflightSeverity::Info,
                "RGB · Nessun profilo ICC incorporato".to_string(),
                format!("Assunto sRGB come sorgente verso {dest_name}."),
            ),
        },
    };

    Ok(ImagePreflightReport {
        width,
        height,
        color_mode,
        embedded_profile,
        embedded_icc_used,
        same_as_destination,
        severity,
        summary,
        recommendation,
    })
}

fn profiles_match(a: &IccProfileInfo, b: &IccProfileInfo) -> bool {
    if a.size_bytes == b.size_bytes && a.description.is_some() && a.description == b.description {
        return true;
    }
    match (&a.description, &b.description) {
        (Some(da), Some(db)) => normalize_profile_name(da) == normalize_profile_name(db),
        _ => false,
    }
}

fn normalize_profile_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn detect_color_mode(
    path: &Path,
    orig_ct_debug: &str,
    embedded: Option<&IccProfileInfo>,
) -> ImageColorMode {
    if orig_ct_debug.contains("Cmyk") {
        return ImageColorMode::Cmyk;
    }
    if embedded.is_some_and(|prof| prof.color_space == IccColorSpace::Cmyk) {
        return ImageColorMode::Cmyk;
    }
    if read_prefix(path, 65_536).is_ok_and(|header| is_jpeg_cmyk(&header) || is_tiff_cmyk(&header))
    {
        return ImageColorMode::Cmyk;
    }
    if orig_ct_debug.starts_with('L') || orig_ct_debug.contains("Gray") {
        return ImageColorMode::Gray;
    }
    ImageColorMode::Rgb
}

fn read_prefix(path: &Path, max_bytes: usize) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut f = fs::File::open(path)?;
    let mut buf = vec![0u8; max_bytes];
    let n = f.read(&mut buf)?;
    buf.truncate(n);
    Ok(buf)
}

/// Rileva JPEG a 4 componenti (CMYK / YCCK) dai marker SOF0..SOF3.
fn is_jpeg_cmyk(bytes: &[u8]) -> bool {
    if bytes.len() < 12 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return false;
    }
    let mut i = 2usize;
    while i + 4 < bytes.len() {
        if bytes[i] != 0xFF {
            i += 1;
            continue;
        }
        while i < bytes.len() && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let marker = bytes[i];
        i += 1;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if (0xD0..=0xD8).contains(&marker) || marker == 0x01 {
            continue;
        }
        if i + 2 > bytes.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > bytes.len() {
            break;
        }
        // SOF0 (0xC0), SOF1 (0xC1), SOF2 (0xC2), SOF3 (0xC3)
        if matches!(marker, 0xC0..=0xC3) && seg_len >= 8 {
            let num_components = bytes[i + 7];
            return num_components == 4;
        }
        i += seg_len;
    }
    false
}

/// Rileva TIFF CMYK (tag 262 PhotometricInterpretation == 5).
fn is_tiff_cmyk(bytes: &[u8]) -> bool {
    if bytes.len() < 16 {
        return false;
    }
    let le = match &bytes[0..4] {
        [b'I', b'I', 42, 0] => true,
        [b'M', b'M', 0, 42] => false,
        _ => return false,
    };
    let read_u16 = |off: usize| -> Option<u16> {
        let s = bytes.get(off..off + 2)?;
        Some(if le {
            u16::from_le_bytes([s[0], s[1]])
        } else {
            u16::from_be_bytes([s[0], s[1]])
        })
    };
    let read_u32 = |off: usize| -> Option<u32> {
        let s = bytes.get(off..off + 4)?;
        Some(if le {
            u32::from_le_bytes([s[0], s[1], s[2], s[3]])
        } else {
            u32::from_be_bytes([s[0], s[1], s[2], s[3]])
        })
    };

    let Some(ifd_off) = read_u32(4).map(|v| v as usize) else {
        return false;
    };
    let Some(count) = read_u16(ifd_off).map(|v| v as usize) else {
        return false;
    };
    for idx in 0..count.min(128) {
        let entry = ifd_off + 2 + idx * 12;
        if read_u16(entry) == Some(262) {
            // PhotometricInterpretation: 5 = Separated (CMYK)
            return read_u16(entry + 8) == Some(5);
        }
    }
    false
}
