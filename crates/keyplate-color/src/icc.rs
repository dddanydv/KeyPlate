use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use moxcms::{ColorProfile, Layout, RenderingIntent, TransformOptions};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ColorError {
    #[error("errore I/O lettura/scrittura file: {0}")]
    Io(#[from] std::io::Error),
    #[error("profilo ICC non valido: {0}")]
    InvalidProfile(String),
    #[error("errore trasformazione colore moxcms: {0}")]
    Transform(String),
    #[error("errore decodifica/salvataggio immagine: {0}")]
    Image(#[from] image::ImageError),
    #[error("dimensione buffer pixel non coerente: attesi {expected} byte, ricevuti {actual}")]
    InvalidBufferLength { expected: usize, actual: usize },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum IccColorSpace {
    Rgb,
    Cmyk,
    Gray,
    Lab,
    Xyz,
    Other(String),
}

impl std::fmt::Display for IccColorSpace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rgb => write!(f, "RGB"),
            Self::Cmyk => write!(f, "CMYK"),
            Self::Gray => write!(f, "Gray"),
            Self::Lab => write!(f, "Lab"),
            Self::Xyz => write!(f, "XYZ"),
            Self::Other(s) => write!(f, "{s}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum IccDeviceClass {
    Display,
    Output,
    Input,
    ColorSpace,
    Abstract,
    DeviceLink,
    NamedColor,
    Other(String),
}

impl std::fmt::Display for IccDeviceClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Display => write!(f, "Monitor (mntr)"),
            Self::Output => write!(f, "Stampante / Output (prtr)"),
            Self::Input => write!(f, "Scanner / Camera (scnr)"),
            Self::ColorSpace => write!(f, "Spazio Colore (spac)"),
            Self::Abstract => write!(f, "Astratto (abst)"),
            Self::DeviceLink => write!(f, "DeviceLink (link)"),
            Self::NamedColor => write!(f, "Colori Spot (nmcl)"),
            Self::Other(s) => write!(f, "{s}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Intent {
    #[default]
    Perceptual,
    RelativeColorimetric,
    Saturation,
    AbsoluteColorimetric,
}

impl From<Intent> for RenderingIntent {
    fn from(value: Intent) -> Self {
        match value {
            Intent::Perceptual => RenderingIntent::Perceptual,
            Intent::RelativeColorimetric => RenderingIntent::RelativeColorimetric,
            Intent::Saturation => RenderingIntent::Saturation,
            Intent::AbsoluteColorimetric => RenderingIntent::AbsoluteColorimetric,
        }
    }
}

impl std::fmt::Display for Intent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Perceptual => write!(f, "Perceptual"),
            Self::RelativeColorimetric => write!(f, "RelativeColorimetric"),
            Self::Saturation => write!(f, "Saturation"),
            Self::AbsoluteColorimetric => write!(f, "AbsoluteColorimetric"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IccProfileInfo {
    pub path: Option<PathBuf>,
    pub description: Option<String>,
    pub copyright: Option<String>,
    pub version: String,
    pub color_space: IccColorSpace,
    pub pcs: IccColorSpace,
    pub device_class: IccDeviceClass,
    pub default_intent: Intent,
    pub size_bytes: usize,
    pub moxcms_supported: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SourceSpace {
    Srgb,
    DisplayP3,
    CustomIcc(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CmykPolicy {
    #[default]
    Auto,
    PassThrough,
    Reseparate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorPipelineConfig {
    pub source_space: SourceSpace,
    /// Profilo CMYK di destinazione (.icc / .icm). Se `None`, usa separazione GCR calibrata.
    pub dest_cmyk_icc: Option<PathBuf>,
    pub intent: Intent,
    /// Mantiene il nero puro (R=G=B=0) su solo canale K (0, 0, 0, 100%).
    pub preserve_pure_black: bool,
    /// Mantiene tutti i grigi neutri (R=G=B) su solo canale K (ideale per testo e disegni tecnici).
    pub preserve_pure_gray: bool,
    /// Limite massimo copertura totale toner (TAC in %, es. 300 per carta patinata / laser).
    pub max_ink_limit_pct: Option<u16>,
}

impl Default for ColorPipelineConfig {
    fn default() -> Self {
        Self {
            source_space: SourceSpace::Srgb,
            dest_cmyk_icc: None,
            intent: Intent::RelativeColorimetric,
            preserve_pure_black: true,
            preserve_pure_gray: false,
            max_ink_limit_pct: Some(300),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CmykImage {
    pub width: u32,
    pub height: u32,
    /// Pixel CMYK interlacciati (4 byte per pixel, 0 = 0% toner, 255 = 100% toner).
    pub data: Vec<u8>,
    pub used_icc: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CmykStats {
    pub width: u32,
    pub height: u32,
    pub used_icc: bool,
    pub avg_c_pct: f32,
    pub avg_m_pct: f32,
    pub avg_y_pct: f32,
    pub avg_k_pct: f32,
    pub max_tac_pct: f32,
    pub pixels_over_300_tac_pct: f32,
}

impl CmykImage {
    pub fn stats(&self) -> CmykStats {
        let total = (self.width as usize) * (self.height as usize);
        if total == 0 {
            return CmykStats {
                width: self.width,
                height: self.height,
                used_icc: self.used_icc,
                avg_c_pct: 0.0,
                avg_m_pct: 0.0,
                avg_y_pct: 0.0,
                avg_k_pct: 0.0,
                max_tac_pct: 0.0,
                pixels_over_300_tac_pct: 0.0,
            };
        }

        let mut sum_c = 0u64;
        let mut sum_m = 0u64;
        let mut sum_y = 0u64;
        let mut sum_k = 0u64;
        let mut max_sum = 0u16;
        let mut over_300 = 0usize;

        for px in self.data.as_chunks::<4>().0 {
            let (c, m, y, k) = (px[0] as u16, px[1] as u16, px[2] as u16, px[3] as u16);
            sum_c += c as u64;
            sum_m += m as u64;
            sum_y += y as u64;
            sum_k += k as u64;
            let tac = c + m + y + k;
            if tac > max_sum {
                max_sum = tac;
            }
            if tac > 765 {
                over_300 += 1;
            }
        }

        let denom = (total as f64) * 2.55;
        CmykStats {
            width: self.width,
            height: self.height,
            used_icc: self.used_icc,
            avg_c_pct: (sum_c as f64 / denom) as f32,
            avg_m_pct: (sum_m as f64 / denom) as f32,
            avg_y_pct: (sum_y as f64 / denom) as f32,
            avg_k_pct: (sum_k as f64 / denom) as f32,
            max_tac_pct: (max_sum as f32 / 255.0) * 100.0,
            pixels_over_300_tac_pct: (over_300 as f32 / total as f32) * 100.0,
        }
    }
}

/// Analizza i metadati di un profilo ICC dai byte grezzi (compatibile ICC v2 e v4).
pub fn inspect_icc_bytes(bytes: &[u8]) -> Result<IccProfileInfo, ColorError> {
    if bytes.len() < 128 {
        return Err(ColorError::InvalidProfile(
            "file troppo corto (< 128 byte di header ICC)".to_string(),
        ));
    }
    if &bytes[36..40] != b"acsp" {
        return Err(ColorError::InvalidProfile(
            "firma magica 'acsp' mancante: non è un profilo ICC valido".to_string(),
        ));
    }

    let major = bytes[8];
    let minor = (bytes[9] >> 4) & 0x0F;
    let bugfix = bytes[9] & 0x0F;
    let version = format!("{major}.{minor}.{bugfix}");

    let device_class = parse_device_class(&bytes[12..16]);
    let color_space = parse_color_space(&bytes[16..20]);
    let pcs = parse_color_space(&bytes[20..24]);

    let intent_val = u32::from_be_bytes([bytes[64], bytes[65], bytes[66], bytes[67]]);
    let default_intent = match intent_val {
        0 => Intent::Perceptual,
        1 => Intent::RelativeColorimetric,
        2 => Intent::Saturation,
        3 => Intent::AbsoluteColorimetric,
        _ => Intent::Perceptual,
    };

    let (description, copyright) = extract_icc_text_tags(bytes);
    let moxcms_supported = ColorProfile::new_from_slice(bytes).is_ok();

    Ok(IccProfileInfo {
        path: None,
        description,
        copyright,
        version,
        color_space,
        pcs,
        device_class,
        default_intent,
        size_bytes: bytes.len(),
        moxcms_supported,
    })
}

/// Legge e analizza un file `.icc` / `.icm` da disco.
pub fn inspect_icc_file(path: &Path) -> Result<IccProfileInfo, ColorError> {
    let bytes = fs::read(path)?;
    let mut info = inspect_icc_bytes(&bytes)?;
    info.path = Some(path.to_path_buf());
    Ok(info)
}

/// Cerca automaticamente i profili `.icc` / `.icm` nelle directory di sistema
/// (Windows, macOS, Linux) e nelle cartelle extra indicate (es. `./profiles`).
pub fn discover_system_profiles(extra_dirs: &[PathBuf]) -> Vec<IccProfileInfo> {
    #[cfg_attr(not(any(target_os = "windows", target_os = "macos", target_os = "linux")), allow(unused_mut))]
    let mut search_dirs: Vec<PathBuf> = extra_dirs.to_vec();

    #[cfg(target_os = "windows")]
    {
        if let Ok(root) = std::env::var("SystemRoot") {
            search_dirs.push(PathBuf::from(root).join("System32\\spool\\drivers\\color"));
        } else {
            search_dirs.push(PathBuf::from(r"C:\Windows\System32\spool\drivers\color"));
        }
    }

    #[cfg(target_os = "macos")]
    {
        search_dirs.push(PathBuf::from("/System/Library/ColorSync/Profiles"));
        search_dirs.push(PathBuf::from("/Library/ColorSync/Profiles"));
        if let Ok(home) = std::env::var("HOME") {
            search_dirs.push(PathBuf::from(home).join("Library/ColorSync/Profiles"));
        }
    }

    #[cfg(target_os = "linux")]
    {
        search_dirs.push(PathBuf::from("/usr/share/color/icc"));
        search_dirs.push(PathBuf::from("/usr/local/share/color/icc"));
        if let Ok(home) = std::env::var("HOME") {
            search_dirs.push(PathBuf::from(home).join(".local/share/icc"));
        }
    }

    let mut seen_paths = BTreeSet::new();
    let mut found = Vec::new();

    for dir in search_dirs {
        collect_icc_in_dir(&dir, 0, &mut seen_paths, &mut found);
    }

    found.sort_by(|a, b| {
        a.color_space
            .cmp(&b.color_space)
            .then_with(|| a.description.cmp(&b.description))
            .then_with(|| a.path.cmp(&b.path))
    });
    found
}

fn collect_icc_in_dir(
    dir: &Path,
    depth: usize,
    seen: &mut BTreeSet<PathBuf>,
    out: &mut Vec<IccProfileInfo>,
) {
    if depth > 2 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_icc_in_dir(&path, depth + 1, seen, out);
            continue;
        }
        let is_icc = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("icc") || ext.eq_ignore_ascii_case("icm"));
        if is_icc
            && seen.insert(path.clone())
            && let Ok(info) = inspect_icc_file(&path)
        {
            out.push(info);
        }
    }
}

/// Converte un buffer RGB8 (3 byte/pixel) in CMYK8 (4 byte/pixel) applicando
/// profilo ICC (via `moxcms`) o separazione GCR calibrata + preservazione nero + limite TAC.
pub fn convert_rgb_to_cmyk(
    rgb: &[u8],
    width: u32,
    height: u32,
    cfg: &ColorPipelineConfig,
) -> Result<CmykImage, ColorError> {
    convert_rgb_to_cmyk_with_profile_bytes(rgb, width, height, None, cfg)
}

/// Come `convert_rgb_to_cmyk`, ma se viene fornito un profilo RGB incorporato valido
/// (`embedded_rgb_icc`) lo usa come spazio sorgente al posto del default.
pub fn convert_rgb_to_cmyk_with_profile_bytes(
    rgb: &[u8],
    width: u32,
    height: u32,
    embedded_rgb_icc: Option<&[u8]>,
    cfg: &ColorPipelineConfig,
) -> Result<CmykImage, ColorError> {
    let pixel_count = (width as usize) * (height as usize);
    let expected = pixel_count * 3;
    if rgb.len() != expected {
        return Err(ColorError::InvalidBufferLength {
            expected,
            actual: rgb.len(),
        });
    }

    let (mut cmyk, used_icc) = if let Some(ref dst_path) = cfg.dest_cmyk_icc {
        let dst_bytes = fs::read(dst_path)?;
        let dst_info = inspect_icc_bytes(&dst_bytes)?;
        if dst_info.color_space != IccColorSpace::Cmyk {
            return Err(ColorError::InvalidProfile(format!(
                "il profilo di destinazione '{}' è {}, non CMYK",
                dst_path.display(),
                dst_info.color_space
            )));
        }

        let embedded_profile = embedded_rgb_icc.and_then(|bytes| {
            let info = inspect_icc_bytes(bytes).ok()?;
            if info.color_space != IccColorSpace::Rgb {
                return None;
            }
            ColorProfile::new_from_slice(bytes).ok()
        });

        let src_profile = if let Some(prof) = embedded_profile {
            prof
        } else {
            match &cfg.source_space {
                SourceSpace::Srgb => ColorProfile::new_srgb(),
                SourceSpace::DisplayP3 => ColorProfile::new_display_p3(),
                SourceSpace::CustomIcc(path) => {
                    let bytes = fs::read(path)?;
                    ColorProfile::new_from_slice(&bytes)
                        .map_err(|e| ColorError::InvalidProfile(format!("{e:?}")))?
                }
            }
        };

        let dst_profile = ColorProfile::new_from_slice(&dst_bytes)
            .map_err(|e| ColorError::InvalidProfile(format!("{e:?}")))?;

        let opts = TransformOptions {
            rendering_intent: cfg.intent.into(),
            ..Default::default()
        };
        let transform = src_profile
            .create_transform_8bit(Layout::Rgb, &dst_profile, Layout::Rgba, opts)
            .map_err(|e| ColorError::Transform(format!("{e:?}")))?;

        let mut out = vec![0u8; pixel_count * 4];
        transform
            .transform(rgb, &mut out)
            .map_err(|e| ColorError::Transform(format!("{e:?}")))?;
        (out, true)
    } else {
        (fallback_rgb_to_cmyk_gcr(rgb, 0.85), false)
    };

    apply_prepress_rules(rgb, &mut cmyk, cfg);

    Ok(CmykImage {
        width,
        height,
        data: cmyk,
        used_icc,
    })
}

/// Elabora un buffer CMYK8 nativo: applica Pass-Through (mantenendo i canali originali)
/// oppure ri-separazione CMYK -> CMYK via `moxcms` proteggendo i pixel solo-K e il limite TAC.
pub fn convert_cmyk_to_cmyk(
    src_cmyk: &[u8],
    width: u32,
    height: u32,
    src_cmyk_icc: Option<&[u8]>,
    cfg: &ColorPipelineConfig,
    policy: CmykPolicy,
) -> Result<CmykImage, ColorError> {
    let pixel_count = (width as usize) * (height as usize);
    let expected = pixel_count * 4;
    if src_cmyk.len() != expected {
        return Err(ColorError::InvalidBufferLength {
            expected,
            actual: src_cmyk.len(),
        });
    }

    let dst_bytes_opt = match (&cfg.dest_cmyk_icc, policy) {
        (Some(p), CmykPolicy::Auto | CmykPolicy::Reseparate) => Some(fs::read(p)?),
        _ => None,
    };

    let should_passthrough = match (policy, src_cmyk_icc, dst_bytes_opt.as_deref()) {
        (CmykPolicy::PassThrough, _, _) => true,
        (_, _, None) => true,
        (CmykPolicy::Auto, Some(sb), Some(db)) => {
            if sb == db {
                true
            } else {
                match (inspect_icc_bytes(sb), inspect_icc_bytes(db)) {
                    (Ok(si), Ok(di)) => {
                        si.description.is_some() && si.description == di.description
                    }
                    _ => false,
                }
            }
        }
        (CmykPolicy::Auto, None, Some(_)) => true,
        (CmykPolicy::Reseparate, None, Some(_)) => true,
        (CmykPolicy::Reseparate, Some(_), Some(_)) => false,
    };

    let (mut out, used_icc) = if should_passthrough {
        (src_cmyk.to_vec(), false)
    } else {
        let src_bytes = src_cmyk_icc.unwrap();
        let dst_bytes = dst_bytes_opt.as_deref().unwrap();

        let src_info = inspect_icc_bytes(src_bytes)?;
        let dst_info = inspect_icc_bytes(dst_bytes)?;
        if src_info.color_space != IccColorSpace::Cmyk
            || dst_info.color_space != IccColorSpace::Cmyk
        {
            return Err(ColorError::InvalidProfile(
                "la ri-separazione CMYK richiede profili sorgente e destinazione CMYK".to_string(),
            ));
        }

        let src_profile = ColorProfile::new_from_slice(src_bytes)
            .map_err(|e| ColorError::InvalidProfile(format!("{e:?}")))?;
        let dst_profile = ColorProfile::new_from_slice(dst_bytes)
            .map_err(|e| ColorError::InvalidProfile(format!("{e:?}")))?;

        let opts = TransformOptions {
            rendering_intent: cfg.intent.into(),
            ..Default::default()
        };
        let transform = src_profile
            .create_transform_8bit(Layout::Rgba, &dst_profile, Layout::Rgba, opts)
            .map_err(|e| ColorError::Transform(format!("{e:?}")))?;

        let mut converted = vec![0u8; expected];
        transform
            .transform(src_cmyk, &mut converted)
            .map_err(|e| ColorError::Transform(format!("{e:?}")))?;
        (converted, true)
    };

    apply_cmyk_prepress_rules(src_cmyk, &mut out, cfg);

    Ok(CmykImage {
        width,
        height,
        data: out,
        used_icc,
    })
}

fn apply_cmyk_prepress_rules(src_cmyk: &[u8], dst_cmyk: &mut [u8], cfg: &ColorPipelineConfig) {
    let tac_limit_bytes = cfg
        .max_ink_limit_pct
        .map(|pct| (pct as f32 / 100.0) * 255.0);

    for (src_px, dst_px) in src_cmyk
        .as_chunks::<4>()
        .0
        .iter()
        .zip(dst_cmyk.as_chunks_mut::<4>().0)
    {
        // Protegge il nero puro solo-K (es. testi e linee vettoriali K=100%)
        if cfg.preserve_pure_black
            && src_px[0] == 0
            && src_px[1] == 0
            && src_px[2] == 0
            && src_px[3] == 255
        {
            *dst_px = [0, 0, 0, 255];
            continue;
        }
        // Protegge tutte le sfumature di grigio puro solo-K
        if cfg.preserve_pure_gray && src_px[0] == 0 && src_px[1] == 0 && src_px[2] == 0 {
            *dst_px = [0, 0, 0, src_px[3]];
            continue;
        }

        if let Some(limit) = tac_limit_bytes {
            let c = dst_px[0] as f32;
            let m = dst_px[1] as f32;
            let y = dst_px[2] as f32;
            let k = dst_px[3] as f32;
            let total = c + m + y + k;
            if total > limit {
                let cmy = c + m + y;
                let allowed_cmy = (limit - k).max(0.0);
                if cmy > 0.0 {
                    let scale = allowed_cmy / cmy;
                    dst_px[0] = (c * scale).round().clamp(0.0, 255.0) as u8;
                    dst_px[1] = (m * scale).round().clamp(0.0, 255.0) as u8;
                    dst_px[2] = (y * scale).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

/// Converte un buffer RGB8 in CMYK8 monocromatico puro (solo canale K, C=M=Y=0)
/// usando la luminanza Rec.709.
pub fn convert_rgb_to_grayscale_cmyk(
    rgb: &[u8],
    width: u32,
    height: u32,
) -> Result<CmykImage, ColorError> {
    let pixel_count = (width as usize) * (height as usize);
    let expected = pixel_count * 3;
    if rgb.len() != expected {
        return Err(ColorError::InvalidBufferLength {
            expected,
            actual: rgb.len(),
        });
    }

    let mut data = Vec::with_capacity(pixel_count * 4);
    for px in rgb.as_chunks::<3>().0 {
        let luma = (0.2126 * px[0] as f32 + 0.7152 * px[1] as f32 + 0.0722 * px[2] as f32)
            .round()
            .clamp(0.0, 255.0) as u8;
        data.extend_from_slice(&[0, 0, 0, 255 - luma]);
    }

    Ok(CmykImage {
        width,
        height,
        data,
        used_icc: false,
    })
}

/// Carica un'immagine (PNG, JPEG, TIFF, BMP, WebP) da disco e la converte in CMYK.
pub fn convert_image_file_to_cmyk(
    path: &Path,
    cfg: &ColorPipelineConfig,
) -> Result<CmykImage, ColorError> {
    let img = image::open(path)?.to_rgb8();
    let (w, h) = img.dimensions();
    convert_rgb_to_cmyk(img.as_raw(), w, h, cfg)
}

/// Separazione RGB -> CMYK con Gray Component Replacement (GCR) analitica di riserva.
fn fallback_rgb_to_cmyk_gcr(rgb: &[u8], gcr_strength: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity((rgb.len() / 3) * 4);
    let g = gcr_strength.clamp(0.0, 1.0);

    for px in rgb.as_chunks::<3>().0 {
        let r = px[0] as f32 / 255.0;
        let gr = px[1] as f32 / 255.0;
        let b = px[2] as f32 / 255.0;

        let c0 = 1.0 - r;
        let m0 = 1.0 - gr;
        let y0 = 1.0 - b;
        let k_raw = c0.min(m0).min(y0);

        if k_raw >= 0.999 {
            out.extend_from_slice(&[0, 0, 0, 255]);
            continue;
        }

        let k = k_raw * g;
        let inv_k = 1.0 - k;
        let c = ((c0 - k) / inv_k).clamp(0.0, 1.0);
        let m = ((m0 - k) / inv_k).clamp(0.0, 1.0);
        let y = ((y0 - k) / inv_k).clamp(0.0, 1.0);

        out.push((c * 255.0).round() as u8);
        out.push((m * 255.0).round() as u8);
        out.push((y * 255.0).round() as u8);
        out.push((k * 255.0).round() as u8);
    }

    out
}

fn apply_prepress_rules(rgb: &[u8], cmyk: &mut [u8], cfg: &ColorPipelineConfig) {
    let tac_limit_bytes = cfg
        .max_ink_limit_pct
        .map(|pct| (pct as f32 / 100.0) * 255.0);

    for (src_px, dst_px) in rgb
        .as_chunks::<3>()
        .0
        .iter()
        .zip(cmyk.as_chunks_mut::<4>().0)
    {
        let (r, g, b) = (src_px[0], src_px[1], src_px[2]);

        if cfg.preserve_pure_black && r == 0 && g == 0 && b == 0 {
            dst_px[0] = 0;
            dst_px[1] = 0;
            dst_px[2] = 0;
            dst_px[3] = 255;
            continue;
        }

        if cfg.preserve_pure_gray && r == g && g == b {
            dst_px[0] = 0;
            dst_px[1] = 0;
            dst_px[2] = 0;
            dst_px[3] = 255 - r;
            continue;
        }

        if let Some(limit) = tac_limit_bytes {
            let c = dst_px[0] as f32;
            let m = dst_px[1] as f32;
            let y = dst_px[2] as f32;
            let k = dst_px[3] as f32;
            let total = c + m + y + k;
            if total > limit {
                let cmy = c + m + y;
                let allowed_cmy = (limit - k).max(0.0);
                if cmy > 0.0 {
                    let scale = allowed_cmy / cmy;
                    dst_px[0] = (c * scale).round().clamp(0.0, 255.0) as u8;
                    dst_px[1] = (m * scale).round().clamp(0.0, 255.0) as u8;
                    dst_px[2] = (y * scale).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

fn parse_color_space(sig: &[u8]) -> IccColorSpace {
    match sig {
        b"RGB " => IccColorSpace::Rgb,
        b"CMYK" => IccColorSpace::Cmyk,
        b"GRAY" => IccColorSpace::Gray,
        b"Lab " => IccColorSpace::Lab,
        b"XYZ " => IccColorSpace::Xyz,
        other => IccColorSpace::Other(String::from_utf8_lossy(other).trim().to_string()),
    }
}

fn parse_device_class(sig: &[u8]) -> IccDeviceClass {
    match sig {
        b"mntr" => IccDeviceClass::Display,
        b"prtr" => IccDeviceClass::Output,
        b"scnr" => IccDeviceClass::Input,
        b"spac" => IccDeviceClass::ColorSpace,
        b"abst" => IccDeviceClass::Abstract,
        b"link" => IccDeviceClass::DeviceLink,
        b"nmcl" => IccDeviceClass::NamedColor,
        other => IccDeviceClass::Other(String::from_utf8_lossy(other).trim().to_string()),
    }
}

fn extract_icc_text_tags(bytes: &[u8]) -> (Option<String>, Option<String>) {
    if bytes.len() < 132 {
        return (None, None);
    }
    let tag_count = u32::from_be_bytes([bytes[128], bytes[129], bytes[130], bytes[131]]) as usize;
    let mut description = None;
    let mut copyright = None;

    for i in 0..tag_count.min(256) {
        let base = 132 + i * 12;
        if base + 12 > bytes.len() {
            break;
        }
        let sig = &bytes[base..base + 4];
        let offset = u32::from_be_bytes([
            bytes[base + 4],
            bytes[base + 5],
            bytes[base + 6],
            bytes[base + 7],
        ]) as usize;
        let size = u32::from_be_bytes([
            bytes[base + 8],
            bytes[base + 9],
            bytes[base + 10],
            bytes[base + 11],
        ]) as usize;

        if offset + size > bytes.len() || size < 8 {
            continue;
        }
        let tag_data = &bytes[offset..offset + size];

        if sig == b"desc" && description.is_none() {
            description = decode_icc_text_payload(tag_data);
        } else if sig == b"cprt" && copyright.is_none() {
            copyright = decode_icc_text_payload(tag_data);
        }
    }

    (description, copyright)
}

fn decode_icc_text_payload(tag: &[u8]) -> Option<String> {
    if tag.len() < 8 {
        return None;
    }
    match &tag[0..4] {
        b"desc" => {
            if tag.len() < 12 {
                return None;
            }
            let count = u32::from_be_bytes([tag[8], tag[9], tag[10], tag[11]]) as usize;
            let end = (12 + count).min(tag.len());
            let s = String::from_utf8_lossy(&tag[12..end])
                .trim_matches(|c: char| c == '\0' || c.is_whitespace())
                .to_string();
            (!s.is_empty()).then_some(s)
        }
        b"mluc" => {
            if tag.len() < 28 {
                return None;
            }
            let count = u32::from_be_bytes([tag[8], tag[9], tag[10], tag[11]]) as usize;
            if count == 0 {
                return None;
            }
            let str_len = u32::from_be_bytes([tag[20], tag[21], tag[22], tag[23]]) as usize;
            let str_off = u32::from_be_bytes([tag[24], tag[25], tag[26], tag[27]]) as usize;
            if str_off + str_len > tag.len() || str_len < 2 {
                return None;
            }
            let u16s: Vec<u16> = tag[str_off..str_off + str_len]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes(*c))
                .collect();
            let s = String::from_utf16_lossy(&u16s)
                .trim_matches(|c: char| c == '\0' || c.is_whitespace())
                .to_string();
            (!s.is_empty()).then_some(s)
        }
        b"text" => {
            let s = String::from_utf8_lossy(&tag[8..])
                .trim_matches(|c: char| c == '\0' || c.is_whitespace())
                .to_string();
            (!s.is_empty()).then_some(s)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_preserves_black_white_and_primaries() {
        // 4 pixel: Bianco, Nero, Rosso puro, Grigio 50%
        let rgb = vec![255, 255, 255, 0, 0, 0, 255, 0, 0, 128, 128, 128];
        let cfg = ColorPipelineConfig {
            preserve_pure_black: true,
            preserve_pure_gray: true,
            ..Default::default()
        };
        let out = convert_rgb_to_cmyk(&rgb, 4, 1, &cfg).unwrap();
        assert!(!out.used_icc);
        assert_eq!(&out.data[0..4], &[0, 0, 0, 0]);
        assert_eq!(&out.data[4..8], &[0, 0, 0, 255]);
        assert_eq!(&out.data[8..12], &[0, 255, 255, 0]);
        assert_eq!(&out.data[12..16], &[0, 0, 0, 127]);
    }

    #[test]
    fn tac_limit_clamps_total_ink() {
        let rgb = vec![10, 10, 10];
        let mut cmyk = vec![250, 250, 250, 200]; // 372% TAC
        let cfg = ColorPipelineConfig {
            preserve_pure_black: false,
            preserve_pure_gray: false,
            max_ink_limit_pct: Some(300),
            ..Default::default()
        };
        apply_prepress_rules(&rgb, &mut cmyk, &cfg);
        let sum: u16 = cmyk.iter().map(|&v| v as u16).sum();
        assert!(sum <= 766, "TAC oltre 300%: somma byte = {sum}");
        assert_eq!(cmyk[3], 200, "il canale K deve restare integro");
    }

    #[test]
    fn parses_minimal_cmyk_icc_header() {
        let mut hdr = vec![0u8; 132];
        hdr[8] = 4;
        hdr[9] = 0x30; // 4.3.0
        hdr[12..16].copy_from_slice(b"prtr");
        hdr[16..20].copy_from_slice(b"CMYK");
        hdr[20..24].copy_from_slice(b"Lab ");
        hdr[36..40].copy_from_slice(b"acsp");
        hdr[67] = 1; // RelativeColorimetric
        let info = inspect_icc_bytes(&hdr).unwrap();
        assert_eq!(info.version, "4.3.0");
        assert_eq!(info.color_space, IccColorSpace::Cmyk);
        assert_eq!(info.pcs, IccColorSpace::Lab);
        assert_eq!(info.device_class, IccDeviceClass::Output);
        assert_eq!(info.default_intent, Intent::RelativeColorimetric);
    }

    #[test]
    fn moxcms_srgb_to_display_p3_runs() {
        let src = ColorProfile::new_srgb();
        let dst = ColorProfile::new_display_p3();
        let tr = src
            .create_transform_8bit(Layout::Rgb, &dst, Layout::Rgb, TransformOptions::default())
            .unwrap();
        let input = vec![255u8, 0, 0, 0, 255, 0, 0, 0, 255];
        let mut output = vec![0u8; 9];
        tr.transform(&input, &mut output).unwrap();
        // In Display P3 un rosso sRGB puro deve avere un canale R più basso (gamut più ampio)
        assert!(output[0] < 255 && output[0] > 200);
    }

    #[test]
    fn cmyk_passthrough_clamps_tac_and_keeps_pure_k() {
        // Pixel 1: nero solo-K; Pixel 2: nero ricco al 372% TAC
        let src = vec![0, 0, 0, 255, 250, 250, 250, 200];
        let cfg = ColorPipelineConfig {
            preserve_pure_black: true,
            preserve_pure_gray: true,
            max_ink_limit_pct: Some(300),
            ..Default::default()
        };
        let res = convert_cmyk_to_cmyk(&src, 2, 1, None, &cfg, CmykPolicy::PassThrough).unwrap();
        assert!(!res.used_icc);
        assert_eq!(&res.data[0..4], &[0, 0, 0, 255]);
        let sum2: u16 = res.data[4..8].iter().map(|&v| v as u16).sum();
        assert!(sum2 <= 766);
        assert_eq!(res.data[7], 200);
    }
}
