use std::io::Write;
use std::path::Path;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::imageops::{FilterType, resize, rotate90, rotate180};
use keyplate_color::{
    CmykStats, ColorError, ColorPipelineConfig, IccColorSpace, SourceSpace,
    convert_rgb_to_cmyk_with_profile_bytes, extract_embedded_icc_from_image, inspect_icc_bytes,
};
use thiserror::Error;

use crate::impose::{
    FitMode, ImpositionGrid, Orientation, PaperSize, apply_back_registration, compute_sheet_layout,
    render_crop_marks_ps, should_rotate_90_for_grid,
};
use crate::prepress::{PrepressAdjustments, apply_tonal_adjustments, expand_with_mirror_bleed};
use crate::vdp::{VdpConfig, compute_vdp_sheets, emit_vdp_ps_pages, vdp_ps_prolog};

#[derive(Debug, Error)]
pub enum DocError {
    #[error("errore I/O sul documento: {0}")]
    Io(#[from] std::io::Error),
    #[error("errore apertura immagine: {0}")]
    Image(#[from] image::ImageError),
    #[error("errore pipeline colore: {0}")]
    Color(#[from] ColorError),
    #[error("documento PDF non valido o non supportato: {0}")]
    InvalidPdf(String),
}

#[derive(Debug, Clone)]
pub struct PrintImageOptions {
    pub paper: PaperSize,
    pub fit: FitMode,
    pub orientation: Orientation,
    pub margin_mm: f64,
    pub copies: u32,
    /// Risoluzione massima effettiva inviata alla stampante (default 300 DPI; 0 = nessun downsampling).
    pub max_dpi: u32,
    pub color: ColorPipelineConfig,
    /// Griglia Step & Repeat e crocini di taglio vettoriali.
    pub imposition: ImpositionGrid,
    /// Ritocco tonale prestampa non distruttivo e Auto-Bleed specchiato.
    pub prepress: PrepressAdjustments,
    /// Numerazione progressiva VDP e imposizione Cut & Stack.
    pub vdp: VdpConfig,
}

impl Default for PrintImageOptions {
    fn default() -> Self {
        Self {
            paper: PaperSize::A4,
            fit: FitMode::Fit,
            orientation: Orientation::Auto,
            margin_mm: 5.0,
            copies: 1,
            max_dpi: 300,
            color: ColorPipelineConfig::default(),
            imposition: ImpositionGrid::default(),
            prepress: PrepressAdjustments::default(),
            vdp: VdpConfig::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PreparedImageJob {
    pub ps_bytes: Vec<u8>,
    pub source_width: u32,
    pub source_height: u32,
    pub printed_width: u32,
    pub printed_height: u32,
    pub rotated_90: bool,
    pub color_stats: CmykStats,
    pub compressed_cmyk_bytes: usize,
}

/// Prepara un'immagine (PNG, JPEG, TIFF, BMP, WebP) come stream PostScript Level 3
/// in spazio `/DeviceCMYK` compresso (`/FlateDecode` + `/ASCII85Decode`), con il setup PPD integrato.
pub fn prepare_image_postscript(
    path: &Path,
    ppd_setup_ps: &str,
    opts: &PrintImageOptions,
) -> Result<PreparedImageJob, DocError> {
    let mut rgb_img = image::open(path)?.to_rgb8();
    let (source_width, source_height) = rgb_img.dimensions();

    let rotated_90 = should_rotate_90_for_grid(
        source_width,
        source_height,
        opts.paper,
        opts.margin_mm,
        opts.orientation,
        opts.imposition,
    );
    if rotated_90 {
        rgb_img = rotate90(&rgb_img);
    }

    let is_back = opts.imposition.is_back_page(1);
    if is_back && opts.imposition.back_rotate_180 {
        rgb_img = rotate180(&rgb_img);
    }

    let (rot_w, rot_h) = rgb_img.dimensions();
    let mut layout = compute_sheet_layout(
        rot_w,
        rot_h,
        opts.paper,
        opts.fit,
        opts.margin_mm,
        opts.imposition,
    );
    apply_back_registration(&mut layout, opts.imposition, is_back);
    let first_cell = layout.cells[0];

    if opts.prepress.auto_bleed && layout.bleed_mm > 0.05 {
        rgb_img = expand_with_mirror_bleed(
            &rgb_img,
            layout.bleed_mm,
            layout.trim_w_mm,
            layout.trim_h_mm,
        );
    }

    let (cur_w, cur_h) = rgb_img.dimensions();

    // Downsampling intelligente Lanczos3 tarato sulla dimensione fisica della singola cella
    if opts.max_dpi > 0 {
        let target_w = ((first_cell.draw_w_pt / 72.0) * opts.max_dpi as f64).ceil() as u32;
        let target_h = ((first_cell.draw_h_pt / 72.0) * opts.max_dpi as f64).ceil() as u32;
        if target_w > 0
            && target_h > 0
            && (cur_w > target_w + target_w / 20 || cur_h > target_h + target_h / 20)
        {
            let scale = (target_w as f64 / cur_w as f64).min(target_h as f64 / cur_h as f64);
            let new_w = ((cur_w as f64 * scale).round() as u32).max(1);
            let new_h = ((cur_h as f64 * scale).round() as u32).max(1);
            rgb_img = resize(&rgb_img, new_w, new_h, FilterType::Lanczos3);
        }
    }

    let embedded_rgb_icc = if matches!(opts.color.source_space, SourceSpace::Srgb) {
        extract_embedded_icc_from_image(path)
            .ok()
            .flatten()
            .filter(|bytes| {
                inspect_icc_bytes(bytes).is_ok_and(|info| {
                    info.color_space == IccColorSpace::Rgb && info.moxcms_supported
                })
            })
    } else {
        None
    };

    apply_tonal_adjustments(&mut rgb_img, opts.prepress);

    let (printed_width, printed_height) = rgb_img.dimensions();
    let cmyk = convert_rgb_to_cmyk_with_profile_bytes(
        rgb_img.as_raw(),
        printed_width,
        printed_height,
        embedded_rgb_icc.as_deref(),
        &opts.color,
    )?;
    let color_stats = cmyk.stats();

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&cmyk.data)?;
    let zlib_bytes = encoder.finish()?;
    let compressed_cmyk_bytes = zlib_bytes.len();
    let ascii85 = encode_ascii85(&zlib_bytes);

    let title = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Keyplate Image")
        .replace(['\r', '\n'], " ");
    let copies = opts.copies.max(1);
    let copies_ps = if copies > 1 {
        format!("<< /NumCopies {copies} >> setpagedevice\n")
    } else {
        String::new()
    };

    let vdp_sheet_count = if opts.vdp.enabled {
        compute_vdp_sheets(&opts.vdp, layout.cells.len()).len()
    } else {
        1
    };

    let mut ps = String::with_capacity(ascii85.len() + ppd_setup_ps.len() + 2048);
    ps.push_str("%!PS-Adobe-3.0\n");
    ps.push_str("%%Creator: Keyplate RIP\n");
    ps.push_str(&format!("%%Title: {title}\n"));
    ps.push_str(&format!("%%Pages: {vdp_sheet_count}\n"));
    ps.push_str(&format!(
        "%%BoundingBox: 0 0 {} {}\n",
        layout.page_w_pt.round() as i32,
        layout.page_h_pt.round() as i32
    ));
    ps.push_str("%%LanguageLevel: 3\n");
    ps.push_str("%%EndComments\n");
    ps.push_str("%%BeginSetup\n");
    if !ppd_setup_ps.is_empty() {
        ps.push_str(ppd_setup_ps);
        if !ppd_setup_ps.ends_with('\n') {
            ps.push('\n');
        }
    }
    ps.push_str(&copies_ps);
    if opts.vdp.enabled {
        ps.push_str(vdp_ps_prolog());
    }
    ps.push_str("%%EndSetup\n");

    if opts.vdp.enabled {
        let base_layout = compute_sheet_layout(
            rot_w,
            rot_h,
            opts.paper,
            opts.fit,
            opts.margin_mm,
            opts.imposition,
        );
        emit_vdp_ps_pages(
            &mut ps,
            &ascii85,
            printed_width,
            printed_height,
            &base_layout,
            opts.imposition,
            &opts.vdp,
        );
        ps.push_str("%%Trailer\n%%EOF\n");

        return Ok(PreparedImageJob {
            ps_bytes: ps.into_bytes(),
            source_width,
            source_height,
            printed_width,
            printed_height,
            rotated_90,
            color_stats,
            compressed_cmyk_bytes,
        });
    }

    ps.push_str("%%Page: 1 1\n");

    if layout.cells.len() == 1 {
        let cell = layout.cells[0];
        ps.push_str("gsave\n");
        ps.push_str(&format!(
            "newpath {:.2} {:.2} {:.2} {:.2} rectclip\n",
            cell.clip_x_pt, cell.clip_y_pt, cell.clip_w_pt, cell.clip_h_pt
        ));
        ps.push_str(&format!(
            "{:.2} {:.2} translate\n{:.2} {:.2} scale\n",
            cell.draw_x_pt, cell.draw_y_pt, cell.draw_w_pt, cell.draw_h_pt
        ));
        ps.push_str("/DeviceCMYK setcolorspace\n");
        ps.push_str("<<\n");
        ps.push_str("  /ImageType 1\n");
        ps.push_str(&format!("  /Width {printed_width}\n"));
        ps.push_str(&format!("  /Height {printed_height}\n"));
        ps.push_str("  /BitsPerComponent 8\n");
        ps.push_str("  /Decode [0 1 0 1 0 1 0 1]\n");
        ps.push_str(&format!(
            "  /ImageMatrix [{printed_width} 0 0 -{printed_height} 0 {printed_height}]\n"
        ));
        ps.push_str("  /DataSource currentfile /ASCII85Decode filter /FlateDecode filter\n");
        ps.push_str(">> image\n");
        ps.push_str(&ascii85);
        ps.push_str("grestore\n");
    } else {
        // Step & Repeat: carica lo stream zlib una sola volta in RAM della stampante e lo riutilizza in ogni cella
        ps.push_str(
            "/KPStream currentfile /ASCII85Decode filter /ReusableStreamDecode filter def\n",
        );
        ps.push_str(&ascii85);
        for cell in &layout.cells {
            ps.push_str("gsave\n");
            ps.push_str(&format!(
                "newpath {:.2} {:.2} {:.2} {:.2} rectclip\n",
                cell.clip_x_pt, cell.clip_y_pt, cell.clip_w_pt, cell.clip_h_pt
            ));
            ps.push_str(&format!(
                "{:.2} {:.2} translate\n{:.2} {:.2} scale\n",
                cell.draw_x_pt, cell.draw_y_pt, cell.draw_w_pt, cell.draw_h_pt
            ));
            ps.push_str("KPStream 0 setfileposition\n");
            ps.push_str("/DeviceCMYK setcolorspace\n");
            ps.push_str("<<\n");
            ps.push_str("  /ImageType 1\n");
            ps.push_str(&format!("  /Width {printed_width}\n"));
            ps.push_str(&format!("  /Height {printed_height}\n"));
            ps.push_str("  /BitsPerComponent 8\n");
            ps.push_str("  /Decode [0 1 0 1 0 1 0 1]\n");
            ps.push_str(&format!(
                "  /ImageMatrix [{printed_width} 0 0 -{printed_height} 0 {printed_height}]\n"
            ));
            ps.push_str("  /DataSource KPStream /FlateDecode filter\n");
            ps.push_str(">> image\n");
            ps.push_str("grestore\n");
        }
        ps.push_str("KPStream closefile\n");
    }

    if !(is_back && opts.imposition.back_skip_marks) {
        let marks_ps = render_crop_marks_ps(&layout, opts.imposition);
        if !marks_ps.is_empty() {
            ps.push_str(&marks_ps);
        }
    }

    ps.push_str("showpage\n%%Trailer\n%%EOF\n");

    Ok(PreparedImageJob {
        ps_bytes: ps.into_bytes(),
        source_width,
        source_height,
        printed_width,
        printed_height,
        rotated_90,
        color_stats,
        compressed_cmyk_bytes,
    })
}

/// Codifica binaria Adobe ASCII85 con abbreviazione `'z'`, wrapping a 76 colonne e terminatore `~>`.
pub fn encode_ascii85(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() * 5) / 4 + data.len() / 60 + 8);
    let mut col = 0usize;

    let mut push_ch = |out: &mut String, ch: char| {
        out.push(ch);
        col += 1;
        if col >= 76 {
            out.push('\n');
            col = 0;
        }
    };

    let (chunks, rem) = data.as_chunks::<4>();
    for chunk in chunks {
        let mut v = u32::from_be_bytes(*chunk);
        if v == 0 {
            push_ch(&mut out, 'z');
            continue;
        }
        let mut digits = [0u8; 5];
        for d in (0..5).rev() {
            digits[d] = (v % 85) as u8 + b'!';
            v /= 85;
        }
        for b in digits {
            push_ch(&mut out, b as char);
        }
    }
    if !rem.is_empty() {
        let mut buf = [0u8; 4];
        buf[..rem.len()].copy_from_slice(rem);
        let mut v = u32::from_be_bytes(buf);
        let mut digits = [0u8; 5];
        for d in (0..5).rev() {
            digits[d] = (v % 85) as u8 + b'!';
            v /= 85;
        }
        for &b in &digits[..rem.len() + 1] {
            push_ch(&mut out, b as char);
        }
    }

    out.push_str("~>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii85_matches_adobe_standard_vectors() {
        assert_eq!(encode_ascii85(&[0, 0, 0, 0]), "z~>\n");
        assert_eq!(encode_ascii85(b"Man "), "9jqo^~>\n");
        assert_eq!(encode_ascii85(b"Man"), "9jqo~>\n");
        assert_eq!(encode_ascii85(b"M"), "9`~>\n");
    }
}
