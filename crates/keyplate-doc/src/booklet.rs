use std::fmt::Write as FmtWrite;
use std::io::Write;
use std::path::Path;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::imageops::{FilterType, resize};
use image::{Rgb, RgbImage};
use keyplate_color::{CmykStats, convert_rgb_to_cmyk};
use serde::{Deserialize, Serialize};

use crate::image::{DocError, PrintImageOptions, encode_ascii85};
use crate::impose::{FitMode, PT_PER_MM, PaperSize, RegistrationTarget};
use crate::pdf_render::{PreparedPdfRipJob, render_pdf_page_rgb};
use crate::prepress::apply_tonal_adjustments;

/// Direzione di lettura / rilegatura dell'opuscolo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BookletBinding {
    /// Rilegatura standard occidentale (dorso a sinistra: Fronte `N | 1`, Retro `2 | N-1`).
    #[default]
    Left,
    /// Rilegatura a destra (stile giapponese / RTL: Fronte `1 | N`, Retro `N-1 | 2`).
    Right,
}

/// Configurazione imposizione Opuscolo / Booklet (punto metallico · Saddle-Stitch).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BookletConfig {
    pub enabled: bool,
    pub binding: BookletBinding,
    /// Compensazione spessore dorso (*creep* / *shingling*) in mm sul foglio più interno (`0.0..=5.0`).
    pub creep_mm: f64,
    /// Spazio centrale extra lungo la piega (mm totali, metà per lato).
    pub gutter_mm: f64,
    /// Segni tratteggiati di piega/cordonatura al centro del foglio in nero puro K.
    pub fold_marks: bool,
    /// Crocini di taglio perimetrali esterni della segnatura.
    pub crop_marks: bool,
}

impl Default for BookletConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            binding: BookletBinding::Left,
            creep_mm: 0.0,
            gutter_mm: 0.0,
            fold_marks: true,
            crop_marks: false,
        }
    }
}

/// Singola facciata (Fronte o Retro) di un foglio fisico dell'opuscolo (2-up).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BookletSpread {
    /// Indice 1-based della facciata stampata (`1..=total_sheets*2`).
    pub spread_index_1based: usize,
    /// Indice 0-based del foglio fisico (`0` = copertina esterna, `total_sheets-1` = foglio centrale).
    pub sheet_index: usize,
    pub total_sheets: usize,
    pub is_back: bool,
    /// Pagina 1-based del PDF sorgente sulla metà sinistra (`None` = pagina bianca di padding).
    pub left_page: Option<usize>,
    /// Pagina 1-based del PDF sorgente sulla metà destra (`None` = pagina bianca di padding).
    pub right_page: Option<usize>,
}

/// Geometria calcolata (in punti PostScript) di una facciata opuscolo nel suo orientamento orizzontale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BookletSpreadGeometry {
    pub spread_w_pt: f64,
    pub spread_h_pt: f64,
    pub spread_w_mm: f64,
    pub spread_h_mm: f64,
    /// `true` se il foglio fisico del PPD è verticale (es. A4/A3/SRA3) e va ruotato di 90° in PostScript.
    pub rotate_sheet_90: bool,
    pub margin_pt: f64,
    pub fold_x_pt: f64,
    pub creep_pt: f64,
    pub left_clip: (f64, f64, f64, f64),
    pub right_clip: (f64, f64, f64, f64),
}

/// Calcola la sequenza completa di facciate 2-up per un opuscolo a punto metallico (*saddle-stitch*).
///
/// Completa automaticamente il numero di pagine al multiplo di 4 successivo inserendo pagine
/// bianche (`None`) in coda.
pub fn compute_booklet_spreads(
    pages_1based: &[usize],
    binding: BookletBinding,
) -> Vec<BookletSpread> {
    if pages_1based.is_empty() {
        return Vec::new();
    }

    let total_slots = pages_1based.len().div_ceil(4).max(1) * 4;
    let total_sheets = total_slots / 4;
    let slot = |idx: usize| pages_1based.get(idx).copied();

    let mut spreads = Vec::with_capacity(total_sheets * 2);
    for s in 0..total_sheets {
        // Fronte del foglio s: (N - 2s, 1 + 2s)
        let f_left = slot(total_slots - 1 - 2 * s);
        let f_right = slot(2 * s);
        let (fl, fr) = match binding {
            BookletBinding::Left => (f_left, f_right),
            BookletBinding::Right => (f_right, f_left),
        };
        spreads.push(BookletSpread {
            spread_index_1based: s * 2 + 1,
            sheet_index: s,
            total_sheets,
            is_back: false,
            left_page: fl,
            right_page: fr,
        });

        // Retro del foglio s: (2 + 2s, N - 1 - 2s)
        let b_left = slot(2 * s + 1);
        let b_right = slot(total_slots - 2 - 2 * s);
        let (bl, br) = match binding {
            BookletBinding::Left => (b_left, b_right),
            BookletBinding::Right => (b_right, b_left),
        };
        spreads.push(BookletSpread {
            spread_index_1based: s * 2 + 2,
            sheet_index: s,
            total_sheets,
            is_back: true,
            left_page: bl,
            right_page: br,
        });
    }

    spreads
}

/// Calcola la geometria esatta (margini, dorso, *creep*) di una facciata dell'opuscolo.
pub fn compute_booklet_geometry(
    paper: PaperSize,
    margin_mm: f64,
    cfg: BookletConfig,
    sheet_index: usize,
    total_sheets: usize,
) -> BookletSpreadGeometry {
    let (raw_w_mm, raw_h_mm) = paper.dimensions_mm();
    let rotate_sheet_90 = raw_w_mm < raw_h_mm;
    let (spread_w_mm, spread_h_mm) = if rotate_sheet_90 {
        (raw_h_mm, raw_w_mm)
    } else {
        (raw_w_mm, raw_h_mm)
    };

    let spread_w_pt = spread_w_mm * PT_PER_MM;
    let spread_h_pt = spread_h_mm * PT_PER_MM;
    let margin_pt = margin_mm.clamp(0.0, 40.0) * PT_PER_MM;
    let gutter_pt = cfg.gutter_mm.clamp(0.0, 30.0) * PT_PER_MM;

    let creep_frac = if total_sheets > 1 {
        (sheet_index.min(total_sheets - 1) as f64) / ((total_sheets - 1) as f64)
    } else {
        0.0
    };
    let creep_pt = cfg.creep_mm.clamp(0.0, 5.0) * creep_frac * PT_PER_MM;

    let fold_x_pt = spread_w_pt * 0.5;
    let half_w = (fold_x_pt - margin_pt - gutter_pt * 0.5).max(2.0);
    let content_h = (spread_h_pt - 2.0 * margin_pt).max(2.0);

    // Clip rigoroso di ciascuna metà entro il proprio lato del dorso
    let left_clip = (margin_pt, margin_pt, half_w, content_h);
    let right_clip = (fold_x_pt + gutter_pt * 0.5, margin_pt, half_w, content_h);

    BookletSpreadGeometry {
        spread_w_pt,
        spread_h_pt,
        spread_w_mm,
        spread_h_mm,
        rotate_sheet_90,
        margin_pt,
        fold_x_pt,
        creep_pt,
        left_clip,
        right_clip,
    }
}

/// Calcola il rettangolo `(x, y, w, h)` di una pagina dentro la sua metà del foglio,
/// applicando `FitMode` e spostamento verso il dorso (`creep_shift_x_pt`).
fn fit_page_in_half(
    img_w: u32,
    img_h: u32,
    clip: (f64, f64, f64, f64),
    fit: FitMode,
    creep_shift_x_pt: f64,
) -> (f64, f64, f64, f64) {
    let (cx, cy, cw, ch) = clip;
    let img_aspect = (img_w.max(1) as f64) / (img_h.max(1) as f64);
    let box_aspect = cw / ch;

    let (dw, dh) = match fit {
        FitMode::Fill => {
            if img_aspect >= box_aspect {
                (ch * img_aspect, ch)
            } else {
                (cw, cw / img_aspect)
            }
        }
        FitMode::ActualSize { source_dpi } => {
            let dpi = source_dpi.max(72) as f64;
            (img_w as f64 * 72.0 / dpi, img_h as f64 * 72.0 / dpi)
        }
        FitMode::Fit => {
            if img_aspect >= box_aspect {
                (cw, cw / img_aspect)
            } else {
                (ch * img_aspect, ch)
            }
        }
    };

    let dx = cx + (cw - dw) * 0.5 + creep_shift_x_pt;
    let dy = cy + (ch - dh) * 0.5;
    (dx, dy, dw, dh)
}

/// Renderizza una singola facciata opuscolo (sinistra + destra su sfondo carta bianco)
/// per l'anteprima Soft-Proof live.
pub fn render_booklet_spread_preview_rgb(
    path: &Path,
    spread: BookletSpread,
    paper: PaperSize,
    margin_mm: f64,
    fit: FitMode,
    cfg: BookletConfig,
    max_preview_px: u32,
) -> Result<(RgbImage, BookletSpreadGeometry), DocError> {
    let geom = compute_booklet_geometry(
        paper,
        margin_mm,
        cfg,
        spread.sheet_index,
        spread.total_sheets,
    );

    let canvas_w = max_preview_px.clamp(480, 1600);
    let canvas_h = ((canvas_w as f64) * (geom.spread_h_pt / geom.spread_w_pt))
        .round()
        .max(1.0) as u32;
    let mut canvas = RgbImage::from_pixel(canvas_w, canvas_h, Rgb([255, 255, 255]));

    let px_per_pt_x = canvas_w as f64 / geom.spread_w_pt;
    let px_per_pt_y = canvas_h as f64 / geom.spread_h_pt;
    let page_render_limit = (canvas_w / 2).clamp(320, 1000);

    let sides = [
        (spread.left_page, geom.left_clip, geom.creep_pt),
        (spread.right_page, geom.right_clip, -geom.creep_pt),
    ];

    for (page_opt, clip, creep_shift) in sides {
        let Some(pg_num) = page_opt else { continue };
        let rendered = render_pdf_page_rgb(path, pg_num, page_render_limit, None)?;
        let src = RgbImage::from_raw(rendered.width_px, rendered.height_px, rendered.rgb)
            .ok_or_else(|| DocError::InvalidPdf("buffer pagina PDF non coerente".to_string()))?;

        let (fit_w, fit_h, eff_fit) = crate::pdf_render::pdf_physical_layout(
            rendered.page_width_mm,
            rendered.page_height_mm,
            false,
            fit,
        );
        let (dx_pt, dy_pt, dw_pt, dh_pt) =
            fit_page_in_half(fit_w, fit_h, clip, eff_fit, creep_shift);

        let dst_w = (dw_pt * px_per_pt_x).round().max(1.0) as u32;
        let dst_h = (dh_pt * px_per_pt_y).round().max(1.0) as u32;
        let scaled = resize(&src, dst_w, dst_h, FilterType::Triangle);

        // Coordinate immagine: Y=0 in alto (PostScript ha Y=0 in basso)
        let dst_x0 = (dx_pt * px_per_pt_x).round() as i32;
        let dst_y0 = ((geom.spread_h_pt - (dy_pt + dh_pt)) * px_per_pt_y).round() as i32;

        let clip_x0 = (clip.0 * px_per_pt_x).floor() as i32;
        let clip_x1 = ((clip.0 + clip.2) * px_per_pt_x).ceil() as i32;
        let clip_y0 = ((geom.spread_h_pt - (clip.1 + clip.3)) * px_per_pt_y).floor() as i32;
        let clip_y1 = ((geom.spread_h_pt - clip.1) * px_per_pt_y).ceil() as i32;

        blit_clipped(
            &mut canvas,
            &scaled,
            dst_x0,
            dst_y0,
            clip_x0.max(0),
            clip_y0.max(0),
            clip_x1.min(canvas_w as i32),
            clip_y1.min(canvas_h as i32),
        );
    }

    Ok((canvas, geom))
}

#[allow(clippy::too_many_arguments)]
fn blit_clipped(
    dst: &mut RgbImage,
    src: &RgbImage,
    dst_x0: i32,
    dst_y0: i32,
    clip_x0: i32,
    clip_y0: i32,
    clip_x1: i32,
    clip_y1: i32,
) {
    let (sw, sh) = (src.width() as i32, src.height() as i32);
    let x_start = dst_x0.max(clip_x0);
    let y_start = dst_y0.max(clip_y0);
    let x_end = (dst_x0 + sw).min(clip_x1);
    let y_end = (dst_y0 + sh).min(clip_y1);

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

/// Genera uno stream PostScript Level 3 CMYK multipagina per un opuscolo a punto metallico.
///
/// Ogni facciata viene ruotata di 90° sul foglio fisico verticale (`A4`/`A3`/`SRA3`),
/// con supporto a `creep`, segni di piega centrali tratteggiati in nero puro `K`,
/// crocini perimetrali opzionali e registro Fronte/Retro (`back_offset_x_mm`, `back_offset_y_mm`,
/// `back_rotate_180`) applicato alle facciate retro.
pub fn prepare_pdf_booklet_postscript(
    path: &Path,
    ppd_setup_ps: &str,
    pages_1based: &[usize],
    opts: &PrintImageOptions,
    booklet: BookletConfig,
) -> Result<PreparedPdfRipJob, DocError> {
    let spreads = compute_booklet_spreads(pages_1based, booklet.binding);
    if spreads.is_empty() {
        return Err(DocError::InvalidPdf(
            "nessuna pagina selezionata per l'opuscolo".to_string(),
        ));
    }

    let dpi = if opts.max_dpi == 0 {
        300
    } else {
        opts.max_dpi.clamp(150, 600)
    };
    let (phys_w_pt, phys_h_pt) = opts.paper.dimensions_pt();
    let title = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Keyplate Booklet")
        .replace(['\r', '\n'], " ");
    let copies = opts.copies.max(1);
    let copies_ps = if copies > 1 {
        format!("<< /NumCopies {copies} >> setpagedevice\n")
    } else {
        String::new()
    };

    let mut ps = String::with_capacity(65_536 * spreads.len());
    ps.push_str("%!PS-Adobe-3.0\n");
    ps.push_str("%%Creator: Keyplate RIP (Saddle-Stitch Booklet Engine)\n");
    ps.push_str(&format!("%%Title: {title}\n"));
    ps.push_str(&format!("%%Pages: {}\n", spreads.len()));
    ps.push_str(&format!(
        "%%BoundingBox: 0 0 {} {}\n",
        phys_w_pt.round() as i32,
        phys_h_pt.round() as i32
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
    let mut first_stats: Option<CmykStats> = None;

    for spread in &spreads {
        let geom = compute_booklet_geometry(
            opts.paper,
            opts.margin_mm,
            booklet,
            spread.sheet_index,
            spread.total_sheets,
        );

        let _ = writeln!(
            ps,
            "%%Page: {} {}",
            spread.spread_index_1based, spread.spread_index_1based
        );
        ps.push_str("gsave\n");

        // Allinea lo spread orizzontale sul foglio fisico (es. A4/A3/SRA3 verticale -> +90° CCW)
        if geom.rotate_sheet_90 {
            let _ = writeln!(ps, "{phys_w_pt:.2} 0 translate 90 rotate");
        }

        // Registro Fronte/Retro sul lato retro (se abilitato dall'utente)
        let apply_reg = spread.is_back && opts.imposition.reg_target != RegistrationTarget::Off;
        if apply_reg {
            let dx_pt = opts.imposition.back_offset_x_mm.clamp(-10.0, 10.0) * PT_PER_MM;
            let dy_pt = opts.imposition.back_offset_y_mm.clamp(-10.0, 10.0) * PT_PER_MM;
            if dx_pt.abs() >= 0.001 || dy_pt.abs() >= 0.001 {
                let _ = writeln!(ps, "{dx_pt:.2} {dy_pt:.2} translate");
            }
            if opts.imposition.back_rotate_180 {
                let _ = writeln!(
                    ps,
                    "{:.2} {:.2} translate 180 rotate",
                    geom.spread_w_pt, geom.spread_h_pt
                );
            }
        }

        let sides = [
            (spread.left_page, geom.left_clip, geom.creep_pt),
            (spread.right_page, geom.right_clip, -geom.creep_pt),
        ];

        for (page_opt, clip, creep_shift) in sides {
            let Some(pg_num) = page_opt else { continue };
            let rendered = render_pdf_page_rgb(path, pg_num, 7200, Some(dpi))?;
            let (pg_w_mm, pg_h_mm) = (rendered.page_width_mm, rendered.page_height_mm);
            let mut rgb_img =
                RgbImage::from_raw(rendered.width_px, rendered.height_px, rendered.rgb)
                    .ok_or_else(|| {
                        DocError::InvalidPdf("buffer pagina PDF non coerente".to_string())
                    })?;

            apply_tonal_adjustments(&mut rgb_img, opts.prepress);

            let (pw, ph) = rgb_img.dimensions();
            let cmyk = convert_rgb_to_cmyk(rgb_img.as_raw(), pw, ph, &opts.color)?;
            let stats = cmyk.stats();
            if first_stats.is_none() {
                first_dims = (pw, ph);
                first_stats = Some(stats);
            }

            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(&cmyk.data)?;
            let zlib_bytes = encoder.finish()?;
            total_compressed += zlib_bytes.len();
            let ascii85 = encode_ascii85(&zlib_bytes);

            let (fit_w, fit_h, eff_fit) =
             crate::pdf_render::pdf_physical_layout(pg_w_mm, pg_h_mm, false, opts.fit);
         let (dx, dy, dw, dh) = fit_page_in_half(fit_w, fit_h, clip, eff_fit, creep_shift);
            ps.push_str("gsave\n");
            let _ = writeln!(
                ps,
                "newpath {:.2} {:.2} {:.2} {:.2} rectclip",
                clip.0, clip.1, clip.2, clip.3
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

        // Segni di piega centrali e crocini perimetrali (rispettando back_skip_marks sul retro)
        if !(apply_reg && opts.imposition.back_skip_marks) {
            let marks = render_booklet_marks_ps(&geom, booklet);
            if !marks.is_empty() {
                ps.push_str(&marks);
            }
        }

        ps.push_str("grestore\n");
        ps.push_str("showpage\n");
    }

    ps.push_str("%%Trailer\n%%EOF\n");

    Ok(PreparedPdfRipJob {
        ps_bytes: ps.into_bytes(),
        pages_printed: spreads.len(),
        first_page_dims: first_dims,
        rotated_90: opts.paper.dimensions_mm().0 < opts.paper.dimensions_mm().1,
        color_stats: first_stats.unwrap_or(CmykStats {
            width: 0,
            height: 0,
            used_icc: false,
            avg_c_pct: 0.0,
            avg_m_pct: 0.0,
            avg_y_pct: 0.0,
            avg_k_pct: 0.0,
            max_tac_pct: 0.0,
            pixels_over_300_tac_pct: 0.0,
        }),
        compressed_cmyk_bytes: total_compressed,
    })
}

fn render_booklet_marks_ps(geom: &BookletSpreadGeometry, cfg: BookletConfig) -> String {
    if !cfg.fold_marks && !cfg.crop_marks {
        return String::new();
    }

    let len = 4.0 * PT_PER_MM;
    let off = 1.5 * PT_PER_MM;
    let w = geom.spread_w_pt;
    let h = geom.spread_h_pt;
    let m = geom.margin_pt;

    let mut ps = String::with_capacity(512);
    ps.push_str("gsave\n");
    ps.push_str("0 0 0 1 setcmykcolor 0.35 setlinewidth 0 setlinecap\n");

    // Segno di piega/cordonatura centrale (linea tratteggiata sopra e sotto il dorso)
    if cfg.fold_marks {
        let fx = geom.fold_x_pt;
        let bot_y1 = (m - off).max(1.0);
        let bot_y0 = (bot_y1 - len).max(0.5);
        let top_y0 = (h - m + off).min(h - 1.0);
        let top_y1 = (top_y0 + len).min(h - 0.5);

        ps.push_str("[2.0 1.5] 0 setdash\n");
        if bot_y1 - bot_y0 >= 1.2 {
            let _ = writeln!(
                ps,
                "newpath {fx:.2} {bot_y0:.2} moveto {fx:.2} {bot_y1:.2} lineto stroke"
            );
        }
        if top_y1 - top_y0 >= 1.2 {
            let _ = writeln!(
                ps,
                "newpath {fx:.2} {top_y0:.2} moveto {fx:.2} {top_y1:.2} lineto stroke"
            );
        }
        ps.push_str("[] 0 setdash\n");
    }

    // Crocini perimetrali della segnatura (4 angoli esterni)
    if cfg.crop_marks {
        let x0 = m;
        let x1 = w - m;
        let y0 = m;
        let y1 = h - m;
        let mut draw = |ax: f64, ay: f64, bx: f64, by: f64| {
            let cx1 = ax.clamp(0.5, w - 0.5);
            let cy1 = ay.clamp(0.5, h - 0.5);
            let cx2 = bx.clamp(0.5, w - 0.5);
            let cy2 = by.clamp(0.5, h - 0.5);
            if (cx1 - cx2).hypot(cy1 - cy2) >= 1.2 {
                let _ = writeln!(
                    ps,
                    "newpath {cx1:.2} {cy1:.2} moveto {cx2:.2} {cy2:.2} lineto stroke"
                );
            }
        };

        draw(x0 - off - len, y0, x0 - off, y0);
        draw(x0 - off - len, y1, x0 - off, y1);
        draw(x1 + off, y0, x1 + off + len, y0);
        draw(x1 + off, y1, x1 + off + len, y1);
        draw(x0, y0 - off - len, x0, y0 - off);
        draw(x1, y0 - off - len, x1, y0 - off);
        draw(x0, y1 + off, x0, y1 + off + len);
        draw(x1, y1 + off, x1, y1 + off + len);
    }

    ps.push_str("grestore\n");
    ps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saddle_stitch_8_pages_produces_canonical_order() {
        let pages: Vec<usize> = (1..=8).collect();
        let spreads = compute_booklet_spreads(&pages, BookletBinding::Left);
        assert_eq!(spreads.len(), 4);
        assert_eq!(
            (spreads[0].left_page, spreads[0].right_page),
            (Some(8), Some(1))
        );
        assert!(!spreads[0].is_back);
        assert_eq!(
            (spreads[1].left_page, spreads[1].right_page),
            (Some(2), Some(7))
        );
        assert!(spreads[1].is_back);
        assert_eq!(
            (spreads[2].left_page, spreads[2].right_page),
            (Some(6), Some(3))
        );
        assert_eq!(
            (spreads[3].left_page, spreads[3].right_page),
            (Some(4), Some(5))
        );
    }

    #[test]
    fn saddle_stitch_6_pages_pads_to_multiple_of_4_with_blanks() {
        let pages: Vec<usize> = (1..=6).collect();
        let spreads = compute_booklet_spreads(&pages, BookletBinding::Left);
        assert_eq!(spreads.len(), 4);
        assert_eq!(
            (spreads[0].left_page, spreads[0].right_page),
            (None, Some(1))
        );
        assert_eq!(
            (spreads[1].left_page, spreads[1].right_page),
            (Some(2), None)
        );
        assert_eq!(
            (spreads[2].left_page, spreads[2].right_page),
            (Some(6), Some(3))
        );
        assert_eq!(
            (spreads[3].left_page, spreads[3].right_page),
            (Some(4), Some(5))
        );
    }

    #[test]
    fn creep_increases_linearly_from_cover_to_centerfold() {
        let cfg = BookletConfig {
            enabled: true,
            creep_mm: 2.0,
            ..Default::default()
        };
        let outer = compute_booklet_geometry(PaperSize::A4, 5.0, cfg, 0, 3);
        let middle = compute_booklet_geometry(PaperSize::A4, 5.0, cfg, 1, 3);
        let inner = compute_booklet_geometry(PaperSize::A4, 5.0, cfg, 2, 3);
        assert!(outer.creep_pt.abs() < 1e-6);
        assert!((middle.creep_pt / PT_PER_MM - 1.0).abs() < 1e-4);
        assert!((inner.creep_pt / PT_PER_MM - 2.0).abs() < 1e-4);
    }
}
