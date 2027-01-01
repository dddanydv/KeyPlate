use std::io::Write;
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::RgbImage;
use image::imageops::{rotate90, rotate180};
use keyplate_color::{CmykStats, convert_rgb_to_cmyk};
use pdfium_render::prelude::*;

use crate::image::{DocError, PrintImageOptions, encode_ascii85};
use crate::impose::{
    apply_back_registration, compute_sheet_layout, render_crop_marks_ps, should_rotate_90_for_grid,
};
use crate::prepress::{apply_tonal_adjustments, expand_with_mirror_bleed};
use crate::vdp::{compute_vdp_sheets, emit_vdp_ps_pages, vdp_ps_prolog};

#[derive(Debug, Clone)]
pub struct RenderedPdfPage {
    pub page_index_1based: usize,
    pub total_pages: usize,
    pub page_width_mm: f64,
    pub page_height_mm: f64,
    pub width_px: u32,
    pub height_px: u32,
    pub rgb: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct PreparedPdfRipJob {
    pub ps_bytes: Vec<u8>,
    pub pages_printed: usize,
    pub first_page_dims: (u32, u32),
    pub rotated_90: bool,
    pub color_stats: CmykStats,
    pub compressed_cmyk_bytes: usize,
}

pub(crate) fn pdf_physical_layout(
    page_w_mm: f64,
    page_h_mm: f64,
    rotated: bool,
    fit: crate::impose::FitMode,
) -> (u32, u32, crate::impose::FitMode) {
    let (rw_mm, rh_mm) = if rotated {
        (page_h_mm, page_w_mm)
    } else {
        (page_w_mm, page_h_mm)
    };
    let vw = (rw_mm * crate::impose::PT_PER_MM * 10.0).round().max(1.0) as u32;
    let vh = (rh_mm * crate::impose::PT_PER_MM * 10.0).round().max(1.0) as u32;
    let eff_fit = match fit {
        crate::impose::FitMode::ActualSize { .. } => {
            crate::impose::FitMode::ActualSize { source_dpi: 720 }
        }
        other => other,
    };
    (vw, vh, eff_fit)
}

static RESOURCE_DIR_OVERRIDE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Registra in modo thread-safe la cartella risorse dell'applicazione per trovare PDFium
/// senza ricorrere a `std::env::set_var` in ambiente multithread.
pub fn set_pdfium_resource_dir(dir: PathBuf) {
    let _ = RESOURCE_DIR_OVERRIDE.set(dir);
}

fn candidate_pdfium_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(res_dir) = RESOURCE_DIR_OVERRIDE.get() {
        dirs.push(res_dir.clone());
        dirs.push(res_dir.join("resources"));
    }
    if let Some(res_dir) = std::env::var_os("KEYPLATE_RESOURCE_DIR") {
        let p = PathBuf::from(res_dir);
        dirs.push(p.clone());
        dirs.push(p.join("resources"));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        dirs.push(parent.to_path_buf());
        dirs.push(parent.join("resources"));
        if let Some(p2) = parent.parent() {
            dirs.push(p2.to_path_buf());
            dirs.push(p2.join("Resources"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.clone());
        dirs.push(cwd.join("src-tauri"));
        dirs.push(cwd.join("apps").join("keyplate-ui").join("src-tauri"));
        if let Some(parent) = cwd.parent() {
            dirs.push(parent.to_path_buf());
            dirs.push(parent.join("apps").join("keyplate-ui").join("src-tauri"));
        }
    }
    dirs
}

fn bind_pdfium() -> Result<Pdfium, DocError> {
    for dir in candidate_pdfium_dirs() {
        let lib_path = Pdfium::pdfium_platform_library_name_at_path(&dir);
        if lib_path.exists()
            && let Ok(bindings) = Pdfium::bind_to_library(&lib_path)
        {
            return Ok(Pdfium::new(bindings));
        }
    }
    Pdfium::bind_to_system_library()
        .map(Pdfium::new)
        .map_err(|_| {
            DocError::InvalidPdf(
                "libreria pdfium.dll non trovata: posiziona pdfium.dll in apps/keyplate-ui/src-tauri/ per abilitare anteprima e RIP calibrato dei PDF"
                    .to_string(),
            )
        })
}

/// Verifica se la libreria PDFium è disponibile a runtime.
pub fn is_pdfium_available() -> bool {
    bind_pdfium().is_ok()
}

/// Renderizza una singola pagina del PDF (1-based) in RGB8 su sfondo bianco.
/// Se `target_dpi` è `Some(dpi)`, usa quella risoluzione (limitata da `max_px`);
/// altrimenti scala il lato lungo esattamente a `max_px`.
pub fn render_pdf_page_rgb(
    path: &Path,
    page_1based: usize,
    max_px: u32,
    target_dpi: Option<u32>,
) -> Result<RenderedPdfPage, DocError> {
    let pdfium = bind_pdfium()?;
    let document = pdfium
        .load_pdf_from_file(path, None)
        .map_err(|e| DocError::InvalidPdf(format!("impossibile aprire il PDF con PDFium: {e}")))?;

    let total_pages = document.pages().len() as usize;
    if total_pages == 0 {
        return Err(DocError::InvalidPdf(
            "il PDF non contiene pagine".to_string(),
        ));
    }
    let clamped_1based = page_1based.clamp(1, total_pages);
    let page = document
        .pages()
        .get((clamped_1based - 1) as u16)
        .map_err(|e| DocError::InvalidPdf(format!("pagina {clamped_1based} non leggibile: {e}")))?;

    let w_pt = (page.width().value as f64).max(1.0);
    let h_pt = (page.height().value as f64).max(1.0);
    let page_width_mm = w_pt * 25.4 / 72.0;
    let page_height_mm = h_pt * 25.4 / 72.0;

    let (raw_w, raw_h) = if let Some(dpi) = target_dpi {
        let d = dpi.clamp(72, 600) as f64;
        ((w_pt / 72.0) * d, (h_pt / 72.0) * d)
    } else {
        let limit = max_px.clamp(320, 4800) as f64;
        if w_pt >= h_pt {
            (limit, limit * (h_pt / w_pt))
        } else {
            (limit * (w_pt / h_pt), limit)
        }
    };

    let cap = max_px.clamp(320, 7200) as f64;
    let max_dim = raw_w.max(raw_h);
    let scale = if max_dim > cap { cap / max_dim } else { 1.0 };
    let target_w = ((raw_w * scale).round() as i32).max(1);

    let render_cfg = PdfRenderConfig::new()
        .set_target_width(target_w)
        .render_form_data(true);

    let bitmap = page.render_with_config(&render_cfg).map_err(|e| {
        DocError::InvalidPdf(format!("errore rendering pagina {clamped_1based}: {e}"))
    })?;

    let width_px = bitmap.width() as u32;
    let height_px = bitmap.height() as u32;
    let rgba = bitmap.as_rgba_bytes();

    // Compositing su sfondo bianco carta (gestisce eventuali trasparenze del PDF)
    let mut rgb = Vec::with_capacity((width_px as usize) * (height_px as usize) * 3);
    for px in rgba.as_chunks::<4>().0 {
        let a = px[3] as u16;
        if a == 255 {
            rgb.push(px[0]);
            rgb.push(px[1]);
            rgb.push(px[2]);
        } else {
            let inv = 255 - a;
            rgb.push(((px[0] as u16 * a + 255 * inv) / 255) as u8);
            rgb.push(((px[1] as u16 * a + 255 * inv) / 255) as u8);
            rgb.push(((px[2] as u16 * a + 255 * inv) / 255) as u8);
        }
    }

    Ok(RenderedPdfPage {
        page_index_1based: clamped_1based,
        total_pages,
        page_width_mm,
        page_height_mm,
        width_px,
        height_px,
        rgb,
    })
}

/// Modalità RIP Calibrato ICC per PDF: renderizza ogni pagina selezionata tramite PDFium
/// alla risoluzione richiesta, applica profilo ICC CMYK (`moxcms`) + limite TAC + nero puro
/// ed emette uno stream PostScript Level 3 multipagina con il setup PPD completo.
pub fn prepare_pdf_rip_postscript(
    path: &Path,
    ppd_setup_ps: &str,
    pages_1based: &[usize],
    opts: &PrintImageOptions,
) -> Result<PreparedPdfRipJob, DocError> {
    if pages_1based.is_empty() {
        return Err(DocError::InvalidPdf(
            "nessuna pagina selezionata".to_string(),
        ));
    }

    let dpi = if opts.max_dpi == 0 {
        300
    } else {
        opts.max_dpi.clamp(150, 600)
    };
    let (page_w_pt, page_h_pt) = opts.paper.dimensions_pt();
    let title = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Keyplate PDF RIP")
        .replace(['\r', '\n'], " ");
    let copies = opts.copies.max(1);
    let copies_ps = if copies > 1 {
        format!("<< /NumCopies {copies} >> setpagedevice\n")
    } else {
        String::new()
    };

    if opts.vdp.enabled {
        let rendered = render_pdf_page_rgb(path, pages_1based[0], 7200, Some(dpi))?;
        let mut rgb_img = RgbImage::from_raw(rendered.width_px, rendered.height_px, rendered.rgb)
            .ok_or_else(|| {
            DocError::InvalidPdf("buffer pagina PDF non coerente".to_string())
        })?;

        let rotated = should_rotate_90_for_grid(
            rendered.width_px,
            rendered.height_px,
            opts.paper,
            opts.margin_mm,
            opts.orientation,
            opts.imposition,
        );
        if rotated {
            rgb_img = rotate90(&rgb_img);
        }

        let (layout_w, layout_h, layout_fit) = pdf_physical_layout(
            rendered.page_width_mm,
            rendered.page_height_mm,
            rotated,
            opts.fit,
        );
        let base_layout = compute_sheet_layout(
            layout_w,
            layout_h,
            opts.paper,
            layout_fit,
            opts.margin_mm,
            opts.imposition,
        );
        if opts.prepress.auto_bleed && base_layout.bleed_mm > 0.05 {
            rgb_img = expand_with_mirror_bleed(
                &rgb_img,
                base_layout.bleed_mm,
                base_layout.trim_w_mm,
                base_layout.trim_h_mm,
            );
        }
        apply_tonal_adjustments(&mut rgb_img, opts.prepress);

        let (pw, ph) = rgb_img.dimensions();
        let cmyk = convert_rgb_to_cmyk(rgb_img.as_raw(), pw, ph, &opts.color)?;
        let stats = cmyk.stats();

        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&cmyk.data)?;
        let zlib_bytes = encoder.finish()?;
        let compressed_cmyk_bytes = zlib_bytes.len();
        let ascii85 = encode_ascii85(&zlib_bytes);

        let total_sheets = compute_vdp_sheets(&opts.vdp, base_layout.cells.len()).len();
        let mut ps = String::with_capacity(ascii85.len() + ppd_setup_ps.len() + 2048);
        ps.push_str("%!PS-Adobe-3.0\n");
        ps.push_str("%%Creator: Keyplate RIP (VDP Cut & Stack Engine)\n");
        ps.push_str(&format!("%%Title: {title}\n"));
        ps.push_str(&format!("%%Pages: {total_sheets}\n"));
        ps.push_str(&format!(
            "%%BoundingBox: 0 0 {} {}\n",
            page_w_pt.round() as i32,
            page_h_pt.round() as i32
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
        ps.push_str(vdp_ps_prolog());
        ps.push_str("%%EndSetup\n");

        let pages_printed = emit_vdp_ps_pages(
            &mut ps,
            &ascii85,
            pw,
            ph,
            &base_layout,
            opts.imposition,
            &opts.vdp,
        );
        ps.push_str("%%Trailer\n%%EOF\n");

        return Ok(PreparedPdfRipJob {
            ps_bytes: ps.into_bytes(),
            pages_printed,
            first_page_dims: (pw, ph),
            rotated_90: rotated,
            color_stats: stats,
            compressed_cmyk_bytes,
        });
    }

    let mut ps = String::with_capacity(65_536 * pages_1based.len());
    ps.push_str("%!PS-Adobe-3.0\n");
    ps.push_str("%%Creator: Keyplate RIP (PDF Calibrated Engine)\n");
    ps.push_str(&format!("%%Title: {title}\n"));
    ps.push_str(&format!("%%Pages: {}\n", pages_1based.len()));
    ps.push_str(&format!(
        "%%BoundingBox: 0 0 {} {}\n",
        page_w_pt.round() as i32,
        page_h_pt.round() as i32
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
    ps.push_str("%%EndSetup\n");

    let mut total_compressed = 0usize;
    let mut first_dims = (0u32, 0u32);
    let mut first_rot = false;
    let mut first_stats: Option<CmykStats> = None;

    for (out_idx, &pg_num) in pages_1based.iter().enumerate() {
        let rendered = render_pdf_page_rgb(path, pg_num, 7200, Some(dpi))?;
        let mut rgb_img = RgbImage::from_raw(rendered.width_px, rendered.height_px, rendered.rgb)
            .ok_or_else(|| {
            DocError::InvalidPdf("buffer pagina PDF non coerente".to_string())
        })?;

        let rotated = should_rotate_90_for_grid(
            rendered.width_px,
            rendered.height_px,
            opts.paper,
            opts.margin_mm,
            opts.orientation,
            opts.imposition,
        );
        if rotated {
            rgb_img = rotate90(&rgb_img);
        }

        let page_ordinal = out_idx + 1;
        let is_back = opts.imposition.is_back_page(page_ordinal);
        if is_back && opts.imposition.back_rotate_180 {
            rgb_img = rotate180(&rgb_img);
        }

        let (layout_w, layout_h, layout_fit) = pdf_physical_layout(
            rendered.page_width_mm,
            rendered.page_height_mm,
            rotated,
            opts.fit,
        );
        let mut layout = compute_sheet_layout(
            layout_w,
            layout_h,
            opts.paper,
            layout_fit,
            opts.margin_mm,
            opts.imposition,
        );
        apply_back_registration(&mut layout, opts.imposition, is_back);
        if opts.prepress.auto_bleed && layout.bleed_mm > 0.05 {
            rgb_img = expand_with_mirror_bleed(
                &rgb_img,
                layout.bleed_mm,
                layout.trim_w_mm,
                layout.trim_h_mm,
            );
        }
        apply_tonal_adjustments(&mut rgb_img, opts.prepress);

        let (pw, ph) = rgb_img.dimensions();
        let cmyk = convert_rgb_to_cmyk(rgb_img.as_raw(), pw, ph, &opts.color)?;
        let stats = cmyk.stats();

        if out_idx == 0 {
            first_dims = (pw, ph);
            first_rot = rotated;
            first_stats = Some(stats);
        }

        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&cmyk.data)?;
        let zlib_bytes = encoder.finish()?;
        total_compressed += zlib_bytes.len();
        let ascii85 = encode_ascii85(&zlib_bytes);

        ps.push_str(&format!("%%Page: {page_ordinal} {page_ordinal}\n"));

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
            ps.push_str(&format!("  /Width {pw}\n"));
            ps.push_str(&format!("  /Height {ph}\n"));
            ps.push_str("  /BitsPerComponent 8\n");
            ps.push_str("  /Decode [0 1 0 1 0 1 0 1]\n");
            ps.push_str(&format!("  /ImageMatrix [{pw} 0 0 -{ph} 0 {ph}]\n"));
            ps.push_str("  /DataSource currentfile /ASCII85Decode filter /FlateDecode filter\n");
            ps.push_str(">> image\n");
            ps.push_str(&ascii85);
            ps.push_str("grestore\n");
        } else {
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
                ps.push_str(&format!("  /Width {pw}\n"));
                ps.push_str(&format!("  /Height {ph}\n"));
                ps.push_str("  /BitsPerComponent 8\n");
                ps.push_str("  /Decode [0 1 0 1 0 1 0 1]\n");
                ps.push_str(&format!("  /ImageMatrix [{pw} 0 0 -{ph} 0 {ph}]\n"));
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
        ps.push_str("showpage\n");
    }

    ps.push_str("%%Trailer\n%%EOF\n");

    Ok(PreparedPdfRipJob {
        ps_bytes: ps.into_bytes(),
        pages_printed: pages_1based.len(),
        first_page_dims: first_dims,
        rotated_90: first_rot,
        color_stats: first_stats.unwrap(),
        compressed_cmyk_bytes: total_compressed,
    })
}
