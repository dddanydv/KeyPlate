use std::fmt::Write as FmtWrite;
use std::io::Write;
use std::path::Path;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::imageops::{FilterType, resize, rotate90, rotate180};
use image::{Rgb, RgbImage};
use keyplate_color::{CmykStats, convert_rgb_to_cmyk};

use crate::image::{DocError, PrintImageOptions, encode_ascii85};
use crate::impose::{
    CellPlacement, FitMode, SheetLayout, apply_back_registration, compute_sheet_layout,
    render_crop_marks_ps, should_rotate_90_for_grid,
};
use crate::pdf_render::{PreparedPdfRipJob, RenderedPdfPage, render_pdf_page_rgb};
use crate::prepress::{apply_tonal_adjustments, expand_with_mirror_bleed};

/// Risultato dell'anteprima live di un singolo foglio N-up.
#[derive(Debug, Clone)]
pub struct NupPreviewSheet {
    pub canvas: RgbImage,
    pub layout: SheetLayout,
    pub is_back: bool,
    pub sheet_index_1based: usize,
    pub total_sheets: usize,
    pub page_numbers: Vec<usize>,
    pub rotated_90: bool,
}

/// Raggruppa le pagine sorgente (1-based) in fogli fisici da `cols × rows` pagine ciascuno.
pub fn compute_nup_sheets(pages_1based: &[usize], cols: u8, rows: u8) -> Vec<Vec<usize>> {
    if pages_1based.is_empty() {
        return Vec::new();
    }
    let per_sheet = (cols.clamp(1, 40) as usize) * (rows.clamp(1, 40) as usize);
    pages_1based.chunks(per_sheet).map(|c| c.to_vec()).collect()
}

fn fit_in_cell(img_w: u32, img_h: u32, cell: CellPlacement, fit: FitMode) -> (f64, f64, f64, f64) {
    let img_aspect = (img_w.max(1) as f64) / (img_h.max(1) as f64);
    let box_aspect = cell.clip_w_pt / cell.clip_h_pt;
    let (dw, dh) = match fit {
        FitMode::Fill => {
            if img_aspect >= box_aspect {
                (cell.clip_h_pt * img_aspect, cell.clip_h_pt)
            } else {
                (cell.clip_w_pt, cell.clip_w_pt / img_aspect)
            }
        }
        FitMode::ActualSize { source_dpi } => {
            let dpi = source_dpi.max(72) as f64;
            (img_w as f64 * 72.0 / dpi, img_h as f64 * 72.0 / dpi)
        }
        FitMode::Fit => {
            if img_aspect >= box_aspect {
                (cell.clip_w_pt, cell.clip_w_pt / img_aspect)
            } else {
                (cell.clip_h_pt * img_aspect, cell.clip_h_pt)
            }
        }
    };
    let dx = cell.clip_x_pt + (cell.clip_w_pt - dw) * 0.5;
    let dy = cell.clip_y_pt + (cell.clip_h_pt - dh) * 0.5;
    (dx, dy, dw, dh)
}

struct ClipRectPx {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

fn blit_clipped(dst: &mut RgbImage, src: &RgbImage, dst_x0: i32, dst_y0: i32, clip: ClipRectPx) {
    let (sw, sh) = (src.width() as i32, src.height() as i32);
    let x_start = dst_x0.max(clip.x0);
    let y_start = dst_y0.max(clip.y0);
    let x_end = (dst_x0 + sw).min(clip.x1);
    let y_end = (dst_y0 + sh).min(clip.y1);

    if x_start >= x_end || y_start >= y_end {
        return;
    }

    let dw = dst.width() as usize;
    let sw_u = src.width() as usize;
    let dst_raw = dst.as_mut();
    let src_raw = src.as_raw();
    let copy_bytes = ((x_end - x_start) as usize) * 3;

    for y in y_start..y_end {
        let sy = (y - dst_y0) as usize;
        let sx = (x_start - dst_x0) as usize;
        let d_off = ((y as usize) * dw + (x_start as usize)) * 3;
        let s_off = (sy * sw_u + sx) * 3;
        dst_raw[d_off..d_off + copy_bytes].copy_from_slice(&src_raw[s_off..s_off + copy_bytes]);
    }
}

fn rendered_to_rgb(rendered: RenderedPdfPage) -> Result<RgbImage, DocError> {
    RgbImage::from_raw(rendered.width_px, rendered.height_px, rendered.rgb)
        .ok_or_else(|| DocError::InvalidPdf("buffer pagina PDF non coerente".to_string()))
}

/// Renderizza in RGB un singolo foglio N-up (pagine diverse nelle celle della griglia)
/// per l'anteprima Soft-Proof live.
pub fn render_pdf_nup_sheet_preview_rgb(
    path: &Path,
    all_pages_1based: &[usize],
    sheet_index_1based: usize,
    opts: &PrintImageOptions,
    max_preview_px: u32,
) -> Result<NupPreviewSheet, DocError> {
    let sheets = compute_nup_sheets(all_pages_1based, opts.imposition.cols, opts.imposition.rows);
    if sheets.is_empty() {
        return Err(DocError::InvalidPdf(
            "nessuna pagina disponibile per N-up".to_string(),
        ));
    }

    let total_sheets = sheets.len();
    let clamped_sheet = sheet_index_1based.clamp(1, total_sheets);
    let page_numbers = sheets[clamped_sheet - 1].clone();
    let is_back = opts.imposition.is_back_page(clamped_sheet);

    let grid_dim = opts.imposition.cols.max(opts.imposition.rows).max(1) as u32;
    let cell_render_limit = (max_preview_px / grid_dim).clamp(240, 1100);

    // Prima pagina del foglio per determinare la geometria della griglia
    let first_rendered = render_pdf_page_rgb(path, page_numbers[0], cell_render_limit, None)?;
    let first_rot = should_rotate_90_for_grid(
        first_rendered.width_px,
        first_rendered.height_px,
        opts.paper,
        opts.margin_mm,
        opts.orientation,
        opts.imposition,
    );
    let (base_w, base_h, layout_fit) = crate::pdf_render::pdf_physical_layout(
        first_rendered.page_width_mm,
        first_rendered.page_height_mm,
        first_rot,
        opts.fit,
    );

    let mut layout = compute_sheet_layout(
        base_w,
        base_h,
        opts.paper,
        layout_fit,
        opts.margin_mm,
        opts.imposition,
    );
    apply_back_registration(&mut layout, opts.imposition, is_back);

    let aspect = layout.page_w_pt / layout.page_h_pt;
    let limit = max_preview_px.clamp(480, 1600) as f64;
    let (canvas_w, canvas_h) = if aspect >= 1.0 {
        (
            limit.round() as u32,
            (limit / aspect).round().max(1.0) as u32,
        )
    } else {
        (
            (limit * aspect).round().max(1.0) as u32,
            limit.round() as u32,
        )
    };
    let mut canvas = RgbImage::from_pixel(canvas_w, canvas_h, Rgb([255, 255, 255]));
    let px_per_pt_x = canvas_w as f64 / layout.page_w_pt;
    let px_per_pt_y = canvas_h as f64 / layout.page_h_pt;

    let mut first_slot = Some(first_rendered);
    for (idx, &pg_num) in page_numbers.iter().enumerate() {
        let Some(&cell) = layout.cells.get(idx) else {
            break;
        };
        let rendered = if idx == 0 {
            first_slot.take().unwrap()
        } else {
            render_pdf_page_rgb(path, pg_num, cell_render_limit, None)?
        };
        let (pg_w_mm, pg_h_mm) = (rendered.page_width_mm, rendered.page_height_mm);
        let mut rgb_img = rendered_to_rgb(rendered)?;

        let rot = should_rotate_90_for_grid(
            rgb_img.width(),
            rgb_img.height(),
            opts.paper,
            opts.margin_mm,
            opts.orientation,
            opts.imposition,
        );
        if rot {
            rgb_img = rotate90(&rgb_img);
        }
        if is_back && opts.imposition.back_rotate_180 {
            rgb_img = rotate180(&rgb_img);
        }
        if opts.prepress.auto_bleed && layout.bleed_mm > 0.05 {
            rgb_img = expand_with_mirror_bleed(
                &rgb_img,
                layout.bleed_mm,
                layout.trim_w_mm,
                layout.trim_h_mm,
            );
        }

        let (fit_w, fit_h, cell_fit) = if matches!(opts.fit, FitMode::ActualSize { .. }) {
            let extra = if opts.prepress.auto_bleed && layout.bleed_mm > 0.05 {
                2.0 * layout.bleed_mm
            } else {
                0.0
            };
            let (pw, ph) = if rot {
                (pg_h_mm + extra, pg_w_mm + extra)
            } else {
                (pg_w_mm + extra, pg_h_mm + extra)
            };
            crate::pdf_render::pdf_physical_layout(pw, ph, false, opts.fit)
        } else {
            (rgb_img.width(), rgb_img.height(), opts.fit)
        };
        let (dx_pt, dy_pt, dw_pt, dh_pt) = fit_in_cell(fit_w, fit_h, cell, cell_fit);
        let dst_w = (dw_pt * px_per_pt_x).round().max(1.0) as u32;
        let dst_h = (dh_pt * px_per_pt_y).round().max(1.0) as u32;
        let scaled = resize(&rgb_img, dst_w, dst_h, FilterType::Triangle);

        let dst_x0 = (dx_pt * px_per_pt_x).round() as i32;
        let dst_y0 = ((layout.page_h_pt - (dy_pt + dh_pt)) * px_per_pt_y).round() as i32;
        let clip = ClipRectPx {
            x0: ((cell.clip_x_pt * px_per_pt_x).floor() as i32).max(0),
            y0: (((layout.page_h_pt - (cell.clip_y_pt + cell.clip_h_pt)) * px_per_pt_y).floor()
                as i32)
                .max(0),
            x1: (((cell.clip_x_pt + cell.clip_w_pt) * px_per_pt_x).ceil() as i32)
                .min(canvas_w as i32),
            y1: (((layout.page_h_pt - cell.clip_y_pt) * px_per_pt_y).ceil() as i32)
                .min(canvas_h as i32),
        };

        blit_clipped(&mut canvas, &scaled, dst_x0, dst_y0, clip);
    }

    Ok(NupPreviewSheet {
        canvas,
        layout,
        is_back,
        sheet_index_1based: clamped_sheet,
        total_sheets,
        page_numbers,
        rotated_90: first_rot,
    })
}

/// Genera uno stream PostScript Level 3 CMYK multipagina impaginando più pagine PDF diverse
/// sullo stesso foglio (`cols × rows`), con supporto a misura finita, Auto-Bleed, crocini e
/// registro Fronte/Retro (inclusa specchiatura X delle colonne sul retro).
pub fn prepare_pdf_nup_postscript(
    path: &Path,
    ppd_setup_ps: &str,
    pages_1based: &[usize],
    opts: &PrintImageOptions,
) -> Result<PreparedPdfRipJob, DocError> {
    let sheets = compute_nup_sheets(pages_1based, opts.imposition.cols, opts.imposition.rows);
    if sheets.is_empty() {
        return Err(DocError::InvalidPdf(
            "nessuna pagina selezionata per N-up".to_string(),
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
        .unwrap_or("Keyplate PDF N-up")
        .replace(['\r', '\n'], " ");
    let copies = opts.copies.max(1);
    let copies_ps = if copies > 1 {
        format!("<< /NumCopies {copies} >> setpagedevice\n")
    } else {
        String::new()
    };

    let mut ps = String::with_capacity(65_536 * sheets.len());
    ps.push_str("%!PS-Adobe-3.0\n");
    ps.push_str("%%Creator: Keyplate RIP (N-up Multi-Page Engine)\n");
    ps.push_str(&format!("%%Title: {title}\n"));
    ps.push_str(&format!("%%Pages: {}\n", sheets.len()));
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

    for (sheet_idx, chunk) in sheets.iter().enumerate() {
        let sheet_ordinal = sheet_idx + 1;
        let is_back = opts.imposition.is_back_page(sheet_ordinal);

        let first_rendered = render_pdf_page_rgb(path, chunk[0], 4800, Some(dpi))?;
        let rot0 = should_rotate_90_for_grid(
            first_rendered.width_px,
            first_rendered.height_px,
            opts.paper,
            opts.margin_mm,
            opts.orientation,
            opts.imposition,
        );
        let (base_w, base_h, layout_fit) = crate::pdf_render::pdf_physical_layout(
            first_rendered.page_width_mm,
            first_rendered.page_height_mm,
            rot0,
            opts.fit,
        );

        let mut layout = compute_sheet_layout(
            base_w,
            base_h,
            opts.paper,
            layout_fit,
            opts.margin_mm,
            opts.imposition,
        );
        apply_back_registration(&mut layout, opts.imposition, is_back);

        let _ = writeln!(ps, "%%Page: {sheet_ordinal} {sheet_ordinal}");

        let mut first_slot = Some(first_rendered);
        for (cell_idx, &pg_num) in chunk.iter().enumerate() {
            let Some(&cell) = layout.cells.get(cell_idx) else {
                break;
            };
            let rendered = if cell_idx == 0 {
                first_slot.take().unwrap()
            } else {
                render_pdf_page_rgb(path, pg_num, 4800, Some(dpi))?
            };
            let (pg_w_mm, pg_h_mm) = (rendered.page_width_mm, rendered.page_height_mm);
            let mut rgb_img = rendered_to_rgb(rendered)?;

            let rot = should_rotate_90_for_grid(
                rgb_img.width(),
                rgb_img.height(),
                opts.paper,
                opts.margin_mm,
                opts.orientation,
                opts.imposition,
            );
            if rot {
                rgb_img = rotate90(&rgb_img);
            }
            if is_back && opts.imposition.back_rotate_180 {
                rgb_img = rotate180(&rgb_img);
            }
            if opts.prepress.auto_bleed && layout.bleed_mm > 0.05 {
                rgb_img = expand_with_mirror_bleed(
                    &rgb_img,
                    layout.bleed_mm,
                    layout.trim_w_mm,
                    layout.trim_h_mm,
                );
            }

            let (fit_w, fit_h, cell_fit) = if matches!(opts.fit, FitMode::ActualSize { .. }) {
                let extra = if opts.prepress.auto_bleed && layout.bleed_mm > 0.05 {
                    2.0 * layout.bleed_mm
                } else {
                    0.0
                };
                let (pw, ph) = if rot {
                    (pg_h_mm + extra, pg_w_mm + extra)
                } else {
                    (pg_w_mm + extra, pg_h_mm + extra)
                };
                crate::pdf_render::pdf_physical_layout(pw, ph, false, opts.fit)
            } else {
                (rgb_img.width(), rgb_img.height(), opts.fit)
            };
            let (dx, dy, dw, dh) = fit_in_cell(fit_w, fit_h, cell, cell_fit);
            // Downsampling mirato alla dimensione fisica della cella N-up
            let (cur_w, cur_h) = rgb_img.dimensions();
            let target_w = ((dw / 72.0) * dpi as f64).ceil() as u32;
            let target_h = ((dh / 72.0) * dpi as f64).ceil() as u32;
            if target_w > 0
                && target_h > 0
                && (cur_w > target_w + target_w / 20 || cur_h > target_h + target_h / 20)
            {
                let scale = (target_w as f64 / cur_w as f64).min(target_h as f64 / cur_h as f64);
                let new_w = ((cur_w as f64 * scale).round() as u32).max(1);
                let new_h = ((cur_h as f64 * scale).round() as u32).max(1);
                rgb_img = resize(&rgb_img, new_w, new_h, FilterType::Lanczos3);
            }

            apply_tonal_adjustments(&mut rgb_img, opts.prepress);

            let (pw, ph) = rgb_img.dimensions();
            let cmyk = convert_rgb_to_cmyk(rgb_img.as_raw(), pw, ph, &opts.color)?;
            let stats = cmyk.stats();
            if first_stats.is_none() {
                first_dims = (pw, ph);
                first_rot = rot;
                first_stats = Some(stats);
            }

            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(&cmyk.data)?;
            let zlib_bytes = encoder.finish()?;
            total_compressed += zlib_bytes.len();
            let ascii85 = encode_ascii85(&zlib_bytes);

            ps.push_str("gsave\n");
            let _ = writeln!(
                ps,
                "newpath {:.2} {:.2} {:.2} {:.2} rectclip",
                cell.clip_x_pt, cell.clip_y_pt, cell.clip_w_pt, cell.clip_h_pt
            );
            let _ = writeln!(ps, "{dx:.2} {dy:.2} translate\n{dw:.2} {dh:.2} scale");
            ps.push_str("/DeviceCMYK setcolorspace\n");
            ps.push_str("<<\n");
            ps.push_str("  /ImageType 1\n");
            let _ = writeln!(ps, "  /Width {pw}");
            let _ = writeln!(ps, "  /Height {ph}");
            ps.push_str("  /BitsPerComponent 8\n");
            ps.push_str("  /Decode [0 1 0 1 0 1 0 1]\n");
            let _ = writeln!(ps, "  /ImageMatrix [{pw} 0 0 -{ph} 0 {ph}]");
            ps.push_str("  /DataSource currentfile /ASCII85Decode filter /FlateDecode filter\n");
            ps.push_str(">> image\n");
            ps.push_str(&ascii85);
            ps.push_str("grestore\n");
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
        pages_printed: sheets.len(),
        first_page_dims: first_dims,
        rotated_90: first_rot,
        color_stats: first_stats.unwrap(),
        compressed_cmyk_bytes: total_compressed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nup_chunks_pages_into_expected_sheets() {
        let pages: Vec<usize> = (1..=10).collect();
        let sheets = compute_nup_sheets(&pages, 2, 2);
        assert_eq!(sheets.len(), 3);
        assert_eq!(sheets[0], vec![1, 2, 3, 4]);
        assert_eq!(sheets[1], vec![5, 6, 7, 8]);
        assert_eq!(sheets[2], vec![9, 10]);
    }
}
