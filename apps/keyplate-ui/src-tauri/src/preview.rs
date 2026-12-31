use std::path::PathBuf;

use image::codecs::png::PngEncoder;
use image::imageops::{FilterType, resize, rotate90, rotate180};
use image::{ExtendedColorType, ImageEncoder, RgbImage};
use keyplate_color::{
    CmykStats, ColorPipelineConfig, IccColorSpace, ImageColorMode, ImagePreflightReport, Intent,
    PreflightSeverity, SourceSpace, cmyk_to_srgb_preview, convert_rgb_to_cmyk_with_profile_bytes,
    convert_rgb_to_grayscale_cmyk, extract_embedded_icc_from_image, inspect_image_preflight,
};
use keyplate_doc::impose::PT_PER_MM;
use keyplate_doc::{
    BookletConfig, FitMode, ImpositionGrid, Orientation, PaperSize, PdfRecommendedMode,
    PrepressAdjustments, PrintImageOptions, RegistrationTarget, VdpConfig, VdpPerfLineMm,
    VdpTextOverlayMm, apply_back_registration, apply_tonal_adjustments, build_vdp_preview_overlays,
    compute_booklet_spreads, compute_sheet_layout, compute_vdp_sheets, expand_with_mirror_bleed,
    inspect_pdf_file, parse_page_range, render_booklet_spread_preview_rgb,
    render_pdf_nup_sheet_preview_rgb, render_pdf_page_rgb, should_rotate_90_for_grid,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImposeMode {
    #[default]
    StepRepeat,
    Nup,
    Booklet,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewViewMode {
    Softproof,
    Original,
    TacAlert,
    PlateC,
    PlateM,
    PlateY,
    PlateK,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SoftProofParams {
    pub path: PathBuf,
    pub paper: PaperSize,
    pub fit: FitMode,
    pub orientation: Orientation,
    pub margin_mm: f64,
    pub source_space: SourceSpace,
    pub dest_cmyk_icc: Option<PathBuf>,
    pub intent: Intent,
    pub preserve_pure_black: bool,
    pub preserve_pure_gray: bool,
    pub tac_limit_pct: Option<u16>,
    pub tac_warn_pct: u16,
    pub view_mode: PreviewViewMode,
    pub max_preview_px: u32,
    pub pdf_page: Option<usize>,
    pub pdf_page_range: String,
    pub force_grayscale: bool,
    pub simulate_toner_save: bool,
    pub impose_mode: ImposeMode,
    pub imposition: ImpositionGrid,
    pub booklet: BookletConfig,
    pub prepress: PrepressAdjustments,
    pub vdp: VdpConfig,
}

#[derive(Debug, Clone, Serialize)]
pub struct CellGeometry {
    pub col: u8,
    pub row: u8,
    pub clip_x_pct: f64,
    pub clip_y_pct: f64,
    pub clip_w_pct: f64,
    pub clip_h_pct: f64,
    pub draw_x_pct: f64,
    pub draw_y_pct: f64,
    pub draw_w_pct: f64,
    pub draw_h_pct: f64,
    pub trim_x_pct: f64,
    pub trim_y_pct: f64,
    pub trim_w_pct: f64,
    pub trim_h_pct: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SheetGeometry {
    pub page_w_mm: f64,
    pub page_h_mm: f64,
    pub clip_x_pct: f64,
    pub clip_y_pct: f64,
    pub clip_w_pct: f64,
    pub clip_h_pct: f64,
    pub draw_x_pct: f64,
    pub draw_y_pct: f64,
    pub draw_w_pct: f64,
    pub draw_h_pct: f64,
    pub cols: u8,
    pub rows: u8,
    pub gap_x_pct: f64,
    pub gap_y_pct: f64,
    pub trim_w_mm: f64,
    pub trim_h_mm: f64,
    pub bleed_mm: f64,
    pub fits_on_sheet: bool,
    pub crop_marks: bool,
    pub fold_marks: bool,
    pub full_sheet_rendered: bool,
    pub is_back_side: bool,
    pub sheet_label: Option<String>,
    pub cells: Vec<CellGeometry>,
    pub vdp_texts: Vec<VdpTextOverlayMm>,
    pub vdp_perf_lines: Vec<VdpPerfLineMm>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SoftProofResponse {
    pub data_url: String,
    pub source_width: u32,
    pub source_height: u32,
    pub preview_width: u32,
    pub preview_height: u32,
    pub rotated_90: bool,
    pub effective_dpi: f64,
    pub stats: CmykStats,
    pub pixels_over_warn_tac_pct: f32,
    pub geometry: SheetGeometry,
    pub preflight: ImagePreflightReport,
    pub pdf_page: Option<usize>,
    pub pdf_total_pages: Option<usize>,
}

fn build_pdf_preflight_report(
    pdf_info: &keyplate_doc::PdfInfo,
    width: u32,
    height: u32,
) -> ImagePreflightReport {
    let has_cmyk = pdf_info.preflight.color_spaces.iter().any(|s| s == "CMYK");
    let has_rgb = pdf_info.preflight.color_spaces.iter().any(|s| s == "RGB");
    ImagePreflightReport {
        width,
        height,
        color_mode: if has_cmyk && !has_rgb {
            ImageColorMode::Cmyk
        } else {
            ImageColorMode::Rgb
        },
        embedded_profile: None,
        embedded_icc_used: false,
        same_as_destination: pdf_info.preflight.recommended_mode == PdfRecommendedMode::Direct
            && has_cmyk
            && !has_rgb,
        severity: if has_rgb {
            PreflightSeverity::Warn
        } else {
            PreflightSeverity::Ok
        },
        summary: pdf_info.preflight.summary.clone(),
        recommendation: pdf_info.preflight.recommendation.clone(),
    }
}

fn resolve_preview_pages(range_str: &str, total_pages: usize) -> Vec<usize> {
    let total = total_pages.max(1);
    parse_page_range(range_str, total).unwrap_or_else(|_| (1..=total).collect())
}

fn format_nup_label(pages: &[usize]) -> String {
    match pages {
        [] => "Vuoto".to_string(),
        [only] => format!("Pag. {only}"),
        [first, .., last] => {
            let contiguous = pages.windows(2).all(|w| w[1] == w[0] + 1);
            if contiguous {
                format!("Pag. {first}–{last}")
            } else {
                format!("Pag. {first}…{last} ({})", pages.len())
            }
        }
    }
}

pub fn build_softproof_preview(params: SoftProofParams) -> Result<SoftProofResponse, String> {
    let is_pdf = params
        .path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));

    let (
        mut rgb_img,
        source_width,
        source_height,
        rotated_90,
        effective_dpi,
        embedded_rgb_icc,
        preflight,
        geometry,
        pdf_page,
        pdf_total_pages,
    ) = if is_pdf && params.impose_mode == ImposeMode::Booklet {
        let (_, pdf_info) =
            inspect_pdf_file(&params.path).map_err(|e| format!("errore lettura PDF: {e}"))?;
        let pages = resolve_preview_pages(&params.pdf_page_range, pdf_info.page_count);
        let spreads = compute_booklet_spreads(&pages, params.booklet.binding);
        if spreads.is_empty() {
            return Err("nessuna pagina disponibile per l'opuscolo".to_string());
        }
        let total_spreads = spreads.len();
        let clamped = params.pdf_page.unwrap_or(1).clamp(1, total_spreads);
        let spread = spreads[clamped - 1];

        let (mut canvas, geom) = render_booklet_spread_preview_rgb(
            &params.path,
            spread,
            params.paper,
            params.margin_mm,
            params.fit,
            params.booklet,
            params.max_preview_px.clamp(480, 1400),
        )
        .map_err(|e| e.to_string())?;

        let apply_reg = spread.is_back && params.imposition.reg_target != RegistrationTarget::Off;
        if apply_reg && params.imposition.back_rotate_180 {
            canvas = rotate180(&canvas);
        }
        let (dx_pct, dy_pct) = if apply_reg {
            let dx_pt = params.imposition.back_offset_x_mm.clamp(-10.0, 10.0) * PT_PER_MM;
            let dy_pt = params.imposition.back_offset_y_mm.clamp(-10.0, 10.0) * PT_PER_MM;
            (
                (dx_pt / geom.spread_w_pt) * 100.0,
                (dy_pt / geom.spread_h_pt) * 100.0,
            )
        } else {
            (0.0, 0.0)
        };

        let (cw, ch) = canvas.dimensions();
        let pf = build_pdf_preflight_report(&pdf_info, cw, ch);

        let mx_pct = (geom.margin_pt / geom.spread_w_pt) * 100.0;
        let my_pct = (geom.margin_pt / geom.spread_h_pt) * 100.0;
        let mw_pct = (100.0 - 2.0 * mx_pct).max(1.0);
        let mh_pct = (100.0 - 2.0 * my_pct).max(1.0);

        let left_str = spread
            .left_page
            .map_or_else(|| "—".to_string(), |n| n.to_string());
        let right_str = spread
            .right_page
            .map_or_else(|| "—".to_string(), |n| n.to_string());
        let side_char = if spread.is_back { "R" } else { "F" };
        let label = format!(
            "Foglio {} {side_char} · {left_str} | {right_str}",
            spread.sheet_index + 1
        );

        let skip_marks = apply_reg && params.imposition.back_skip_marks;
        let outer_cell = CellGeometry {
            col: 0,
            row: 0,
            clip_x_pct: mx_pct + dx_pct,
            clip_y_pct: my_pct + dy_pct,
            clip_w_pct: mw_pct,
            clip_h_pct: mh_pct,
            draw_x_pct: dx_pct,
            draw_y_pct: dy_pct,
            draw_w_pct: 100.0,
            draw_h_pct: 100.0,
            trim_x_pct: mx_pct + dx_pct,
            trim_y_pct: my_pct + dy_pct,
            trim_w_pct: mw_pct,
            trim_h_pct: mh_pct,
        };

        let geometry = SheetGeometry {
            page_w_mm: geom.spread_w_mm,
            page_h_mm: geom.spread_h_mm,
            clip_x_pct: mx_pct,
            clip_y_pct: my_pct,
            clip_w_pct: mw_pct,
            clip_h_pct: mh_pct,
            draw_x_pct: dx_pct,
            draw_y_pct: dy_pct,
            draw_w_pct: 100.0,
            draw_h_pct: 100.0,
            cols: 1,
            rows: 1,
            gap_x_pct: 0.0,
            gap_y_pct: 0.0,
            trim_w_mm: geom.spread_w_mm * 0.5,
            trim_h_mm: geom.spread_h_mm,
            bleed_mm: 0.0,
            fits_on_sheet: true,
            crop_marks: params.booklet.crop_marks && !skip_marks,
            fold_marks: params.booklet.fold_marks && !skip_marks,
            full_sheet_rendered: true,
            is_back_side: spread.is_back,
            sheet_label: Some(label),
            cells: vec![outer_cell],
            vdp_texts: Vec::new(),
            vdp_perf_lines: Vec::new(),
        };

        (
            canvas,
            cw,
            ch,
            geom.rotate_sheet_90,
            300.0,
            None,
            pf,
            geometry,
            Some(clamped),
            Some(total_spreads),
        )
    } else if is_pdf && params.impose_mode == ImposeMode::Nup {
        let (_, pdf_info) =
            inspect_pdf_file(&params.path).map_err(|e| format!("errore lettura PDF: {e}"))?;
        let pages = resolve_preview_pages(&params.pdf_page_range, pdf_info.page_count);
        let nup_opts = PrintImageOptions {
            paper: params.paper,
            fit: params.fit,
            orientation: params.orientation,
            margin_mm: params.margin_mm,
            imposition: params.imposition,
            prepress: params.prepress,
            ..Default::default()
        };
        let nup = render_pdf_nup_sheet_preview_rgb(
            &params.path,
            &pages,
            params.pdf_page.unwrap_or(1),
            &nup_opts,
            params.max_preview_px.clamp(480, 1400),
        )
        .map_err(|e| e.to_string())?;

        let (cw, ch) = nup.canvas.dimensions();
        let pf = build_pdf_preflight_report(&pdf_info, cw, ch);
        let (page_w_mm, page_h_mm) = params.paper.dimensions_mm();
        let pw_pt = nup.layout.page_w_pt;
        let ph_pt = nup.layout.page_h_pt;
        let cells: Vec<CellGeometry> = nup
            .layout
            .cells
            .iter()
            .map(|c| CellGeometry {
                col: c.col,
                row: c.row,
                clip_x_pct: (c.clip_x_pt / pw_pt) * 100.0,
                clip_y_pct: (c.clip_y_pt / ph_pt) * 100.0,
                clip_w_pct: (c.clip_w_pt / pw_pt) * 100.0,
                clip_h_pct: (c.clip_h_pt / ph_pt) * 100.0,
                draw_x_pct: (c.draw_x_pt / pw_pt) * 100.0,
                draw_y_pct: (c.draw_y_pt / ph_pt) * 100.0,
                draw_w_pct: (c.draw_w_pt / pw_pt) * 100.0,
                draw_h_pct: (c.draw_h_pt / ph_pt) * 100.0,
                trim_x_pct: (c.trim_x_pt / pw_pt) * 100.0,
                trim_y_pct: (c.trim_y_pt / ph_pt) * 100.0,
                trim_w_pct: (c.trim_w_pt / pw_pt) * 100.0,
                trim_h_pct: (c.trim_h_pt / ph_pt) * 100.0,
            })
            .collect();

        let geometry = SheetGeometry {
            page_w_mm,
            page_h_mm,
            clip_x_pct: (nup.layout.margin_x_pt / pw_pt) * 100.0,
            clip_y_pct: (nup.layout.margin_y_pt / ph_pt) * 100.0,
            clip_w_pct: (nup.layout.margin_w_pt / pw_pt) * 100.0,
            clip_h_pct: (nup.layout.margin_h_pt / ph_pt) * 100.0,
            draw_x_pct: 0.0,
            draw_y_pct: 0.0,
            draw_w_pct: 100.0,
            draw_h_pct: 100.0,
            cols: nup.layout.cols,
            rows: nup.layout.rows,
            gap_x_pct: (nup.layout.gap_x_pt / pw_pt) * 100.0,
            gap_y_pct: (nup.layout.gap_y_pt / ph_pt) * 100.0,
            trim_w_mm: nup.layout.trim_w_mm,
            trim_h_mm: nup.layout.trim_h_mm,
            bleed_mm: nup.layout.bleed_mm,
            fits_on_sheet: nup.layout.fits_on_sheet,
            crop_marks: params.imposition.crop_marks
                && !(nup.is_back && params.imposition.back_skip_marks),
            fold_marks: false,
            full_sheet_rendered: true,
            is_back_side: nup.is_back,
            sheet_label: Some(format_nup_label(&nup.page_numbers)),
            cells,
            vdp_texts: Vec::new(),
            vdp_perf_lines: Vec::new(),
        };

        (
            nup.canvas,
            cw,
            ch,
            nup.rotated_90,
            300.0,
            None,
            pf,
            geometry,
            Some(nup.sheet_index_1based),
            Some(nup.total_sheets),
        )
    } else {
        // Flusso standard: Immagine singola o PDF in modalità Step & Repeat
        let (mut img, sw, sh, pdf_phys_mm, emb_icc, pf, pg_idx, pg_tot) = if is_pdf {
            let (_, pdf_info) =
                inspect_pdf_file(&params.path).map_err(|e| format!("errore lettura PDF: {e}"))?;
            let src_page = if params.vdp.enabled {
                resolve_preview_pages(&params.pdf_page_range, pdf_info.page_count)
                    .first()
                    .copied()
                    .unwrap_or(1)
            } else {
                params.pdf_page.unwrap_or(1)
            };
            let rendered = render_pdf_page_rgb(
                &params.path,
                src_page,
                params.max_preview_px.clamp(320, 1800),
                None,
            )
            .map_err(|e| e.to_string())?;
            let img = RgbImage::from_raw(rendered.width_px, rendered.height_px, rendered.rgb)
                .ok_or_else(|| "buffer pagina PDF non coerente".to_string())?;
            let pf = build_pdf_preflight_report(&pdf_info, rendered.width_px, rendered.height_px);
            (
                img,
                rendered.width_px,
                rendered.height_px,
                Some((rendered.page_width_mm, rendered.page_height_mm)),
                None,
                pf,
                Some(rendered.page_index_1based),
                Some(rendered.total_pages),
            )
        } else {
            let mut pf = inspect_image_preflight(&params.path, params.dest_cmyk_icc.as_deref())
                .map_err(|e| format!("errore preflight immagine: {e}"))?;
            let emb = if matches!(params.source_space, SourceSpace::Srgb)
                && pf
                    .embedded_profile
                    .as_ref()
                    .is_some_and(|p| p.color_space == IccColorSpace::Rgb && p.moxcms_supported)
            {
                extract_embedded_icc_from_image(&params.path).ok().flatten()
            } else {
                pf.embedded_icc_used = false;
                None
            };
            let img = image::open(&params.path)
                .map_err(|e| format!("impossibile aprire l'immagine: {e}"))?
                .to_rgb8();
            let (sw, sh) = img.dimensions();
            (img, sw, sh, None, emb, pf, None, None)
        };

        let rotated = should_rotate_90_for_grid(
            sw,
            sh,
            params.paper,
            params.margin_mm,
            params.orientation,
            params.imposition,
        );
        if rotated {
            img = rotate90(&img);
        }

        let vdp_total_sheets = if params.vdp.enabled {
            let per_sheet = (params.imposition.cols.clamp(1, 40) as usize)
                * (params.imposition.rows.clamp(1, 40) as usize);
            params.vdp.total_items().div_ceil(per_sheet).max(1)
        } else {
            0
        };
        let page_ordinal = if params.vdp.enabled {
            params.pdf_page.unwrap_or(1).clamp(1, vdp_total_sheets)
        } else {
            pg_idx.unwrap_or(1)
        };
        let is_back_side = params.imposition.is_back_page(page_ordinal);
        if is_back_side && params.imposition.back_rotate_180 {
            img = rotate180(&img);
        }

        let (rot_w, rot_h) = img.dimensions();
        let (layout_w, layout_h, layout_fit) = if let Some((pw_mm, ph_mm)) = pdf_phys_mm {
            let (rw_mm, rh_mm) = if rotated {
                (ph_mm, pw_mm)
            } else {
                (pw_mm, ph_mm)
            };
            let vw = (rw_mm * PT_PER_MM * 10.0).round().max(1.0) as u32;
            let vh = (rh_mm * PT_PER_MM * 10.0).round().max(1.0) as u32;
            let f = match params.fit {
                FitMode::ActualSize { .. } => FitMode::ActualSize { source_dpi: 720 },
                other => other,
            };
            (vw, vh, f)
        } else {
            (rot_w, rot_h, params.fit)
        };
        let mut layout = compute_sheet_layout(
            layout_w,
            layout_h,
            params.paper,
            layout_fit,
            params.margin_mm,
            params.imposition,
        );
        apply_back_registration(&mut layout, params.imposition, is_back_side);

        let (vdp_texts, vdp_perf_lines, vdp_label, final_pg_idx, final_pg_tot) =
            if params.vdp.enabled {
                let sheets = compute_vdp_sheets(&params.vdp, layout.cells.len());
                let sheet = &sheets[page_ordinal - 1];
                let (texts, perf) = build_vdp_preview_overlays(&layout, sheet, &params.vdp);
                let label = match (sheet.entries.first(), sheet.entries.last()) {
                    (Some(a), Some(b)) if a.number == b.number => format!("VDP · {}", a.text),
                    (Some(a), Some(b)) => format!("VDP · {} … {}", a.text, b.text),
                    _ => "VDP".to_string(),
                };
                let active_cells: Vec<_> = sheet
                    .entries
                    .iter()
                    .filter_map(|e| layout.cells.get(e.cell_index).copied())
                    .collect();
                if !active_cells.is_empty() {
                    layout.cells = active_cells;
                }
                (
                    texts,
                    perf,
                    Some(label),
                    Some(sheet.sheet_index_1based),
                    Some(sheet.total_sheets),
                )
            } else {
                (Vec::new(), Vec::new(), None, pg_idx, pg_tot)
            };

        let first_cell = layout.cells[0];
        let (page_w_mm, page_h_mm) = params.paper.dimensions_mm();

        let (ref_w_in, ref_h_in) = if params.prepress.auto_bleed && layout.bleed_mm > 0.05 {
            (
                (layout.trim_w_mm / 25.4).max(0.01),
                (layout.trim_h_mm / 25.4).max(0.01),
            )
        } else {
            (
                (first_cell.draw_w_pt / 72.0).max(0.01),
                (first_cell.draw_h_pt / 72.0).max(0.01),
            )
        };
        let eff_dpi = if is_pdf {
            300.0
        } else {
            (rot_w as f64 / ref_w_in).min(rot_h as f64 / ref_h_in)
        };

        if params.prepress.auto_bleed && layout.bleed_mm > 0.05 {
            img =
                expand_with_mirror_bleed(&img, layout.bleed_mm, layout.trim_w_mm, layout.trim_h_mm);
        }

        let pw_pt = layout.page_w_pt;
        let ph_pt = layout.page_h_pt;
        let cells: Vec<CellGeometry> = layout
            .cells
            .iter()
            .map(|c| CellGeometry {
                col: c.col,
                row: c.row,
                clip_x_pct: (c.clip_x_pt / pw_pt) * 100.0,
                clip_y_pct: (c.clip_y_pt / ph_pt) * 100.0,
                clip_w_pct: (c.clip_w_pt / pw_pt) * 100.0,
                clip_h_pct: (c.clip_h_pt / ph_pt) * 100.0,
                draw_x_pct: (c.draw_x_pt / pw_pt) * 100.0,
                draw_y_pct: (c.draw_y_pt / ph_pt) * 100.0,
                draw_w_pct: (c.draw_w_pt / pw_pt) * 100.0,
                draw_h_pct: (c.draw_h_pt / ph_pt) * 100.0,
                trim_x_pct: (c.trim_x_pt / pw_pt) * 100.0,
                trim_y_pct: (c.trim_y_pt / ph_pt) * 100.0,
                trim_w_pct: (c.trim_w_pt / pw_pt) * 100.0,
                trim_h_pct: (c.trim_h_pt / ph_pt) * 100.0,
            })
            .collect();

        let geometry = SheetGeometry {
            page_w_mm,
            page_h_mm,
            clip_x_pct: (layout.margin_x_pt / pw_pt) * 100.0,
            clip_y_pct: (layout.margin_y_pt / ph_pt) * 100.0,
            clip_w_pct: (layout.margin_w_pt / pw_pt) * 100.0,
            clip_h_pct: (layout.margin_h_pt / ph_pt) * 100.0,
            draw_x_pct: (first_cell.draw_x_pt / pw_pt) * 100.0,
            draw_y_pct: (first_cell.draw_y_pt / ph_pt) * 100.0,
            draw_w_pct: (first_cell.draw_w_pt / pw_pt) * 100.0,
            draw_h_pct: (first_cell.draw_h_pt / ph_pt) * 100.0,
            cols: layout.cols,
            rows: layout.rows,
            gap_x_pct: (layout.gap_x_pt / pw_pt) * 100.0,
            gap_y_pct: (layout.gap_y_pt / ph_pt) * 100.0,
            trim_w_mm: layout.trim_w_mm,
            trim_h_mm: layout.trim_h_mm,
            bleed_mm: layout.bleed_mm,
            fits_on_sheet: layout.fits_on_sheet,
            crop_marks: params.imposition.crop_marks
                && !(is_back_side && params.imposition.back_skip_marks),
            fold_marks: false,
            full_sheet_rendered: false,
            is_back_side,
            sheet_label: vdp_label,
            cells,
            vdp_texts,
            vdp_perf_lines,
        };

        let limit = params.max_preview_px.clamp(320, 1800);
        let max_side = img.width().max(img.height());
        if max_side > limit {
            let scale = limit as f64 / max_side as f64;
            let new_w = ((img.width() as f64 * scale).round() as u32).max(1);
            let new_h = ((img.height() as f64 * scale).round() as u32).max(1);
            img = resize(&img, new_w, new_h, FilterType::Triangle);
        }

        (
            img,
            sw,
            sh,
            rotated,
            eff_dpi,
            emb_icc,
            pf,
            geometry,
            final_pg_idx,
            final_pg_tot,
        )
    };

    let (pw, ph) = rgb_img.dimensions();
    let cfg = ColorPipelineConfig {
        source_space: params.source_space,
        dest_cmyk_icc: params.dest_cmyk_icc.clone(),
        intent: params.intent,
        preserve_pure_black: params.preserve_pure_black,
        preserve_pure_gray: params.preserve_pure_gray,
        max_ink_limit_pct: params.tac_limit_pct,
    };

    apply_tonal_adjustments(&mut rgb_img, params.prepress);

    let mut cmyk = if params.force_grayscale {
        convert_rgb_to_grayscale_cmyk(rgb_img.as_raw(), pw, ph)
            .map_err(|e| format!("errore conversione scala di grigi: {e}"))?
    } else {
        convert_rgb_to_cmyk_with_profile_bytes(
            rgb_img.as_raw(),
            pw,
            ph,
            embedded_rgb_icc.as_deref(),
            &cfg,
        )
        .map_err(|e| format!("errore conversione CMYK: {e}"))?
    };

    if params.simulate_toner_save {
        for v in &mut cmyk.data {
            *v = ((*v as f32) * 0.72).round().clamp(0.0, 255.0) as u8;
        }
    }
    let stats = cmyk.stats();
    let warn_pct = (params.tac_warn_pct as f32).clamp(180.0, 380.0);
    let warn_limit_bytes = ((warn_pct / 100.0) * 255.0).round() as u16;
    let total_px = (cmyk.data.len() / 4).max(1) as f32;
    let over_warn_px = cmyk
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| {
            (px[0] as u16 + px[1] as u16 + px[2] as u16 + px[3] as u16) > warn_limit_bytes
        })
        .count() as f32;
    let pixels_over_warn_tac_pct = (over_warn_px * 100.0) / total_px;

    let display_rgb = match params.view_mode {
        PreviewViewMode::Original => rgb_img.into_raw(),
        PreviewViewMode::Softproof => {
            cmyk_to_srgb_preview(&cmyk, params.dest_cmyk_icc.as_deref(), params.intent)
                .map_err(|e| format!("errore soft-proof: {e}"))?
        }
        PreviewViewMode::TacAlert => {
            let mut rgb =
                cmyk_to_srgb_preview(&cmyk, params.dest_cmyk_icc.as_deref(), params.intent)
                    .map_err(|e| format!("errore soft-proof: {e}"))?;
            let approach_bytes = (((warn_pct - 30.0).max(120.0) / 100.0) * 255.0).round() as u16;
            let crit_bytes = (((warn_pct + 25.0).min(395.0) / 100.0) * 255.0).round() as u16;

            for (c_px, r_px) in cmyk
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .zip(rgb.as_chunks_mut::<3>().0)
            {
                let sum = c_px[0] as u16 + c_px[1] as u16 + c_px[2] as u16 + c_px[3] as u16;
                let lum = 0.299 * r_px[0] as f32 + 0.587 * r_px[1] as f32 + 0.114 * r_px[2] as f32;
                let base = (242.0 - (255.0 - lum) * 0.48).clamp(95.0, 246.0);

                if sum > crit_bytes {
                    // Sovraccarico critico (> soglia + 25%): Magenta pieno
                    r_px[0] = 230;
                    r_px[1] = 0;
                    r_px[2] = 126;
                } else if sum > warn_limit_bytes {
                    // Oltre soglia TAC: Rosso-arancio ad alto contrasto
                    r_px[0] = 235;
                    r_px[1] = 56;
                    r_px[2] = 48;
                } else if sum > approach_bytes {
                    // Zona di avvicinamento (soglia - 30% .. soglia): Ambra sfumato sulla base
                    let t = ((sum - approach_bytes) as f32)
                        / ((warn_limit_bytes.saturating_sub(approach_bytes)).max(1) as f32);
                    let a = 0.35 + 0.45 * t;
                    r_px[0] = (base * (1.0 - a) + 245.0 * a).round().clamp(0.0, 255.0) as u8;
                    r_px[1] = (base * (1.0 - a) + 165.0 * a).round().clamp(0.0, 255.0) as u8;
                    r_px[2] = (base * (1.0 - a) + 15.0 * a).round().clamp(0.0, 255.0) as u8;
                } else {
                    let g = base.round() as u8;
                    r_px[0] = g;
                    r_px[1] = g;
                    r_px[2] = g;
                }
            }
            rgb
        }
        PreviewViewMode::PlateC => render_ink_plate(&cmyk.data, 0),
        PreviewViewMode::PlateM => render_ink_plate(&cmyk.data, 1),
        PreviewViewMode::PlateY => render_ink_plate(&cmyk.data, 2),
        PreviewViewMode::PlateK => render_ink_plate(&cmyk.data, 3),
    };

    let mut png_bytes = Vec::with_capacity((pw as usize * ph as usize) / 2);
    PngEncoder::new(&mut png_bytes)
        .write_image(&display_rgb, pw, ph, ExtendedColorType::Rgb8)
        .map_err(|e| format!("errore codifica PNG anteprima: {e}"))?;

    Ok(SoftProofResponse {
        data_url: format!("data:image/png;base64,{}", encode_base64(&png_bytes)),
        source_width,
        source_height,
        preview_width: pw,
        preview_height: ph,
        rotated_90,
        effective_dpi,
        stats,
        pixels_over_warn_tac_pct,
        geometry,
        preflight,
        pdf_page,
        pdf_total_pages,
    })
}

fn render_ink_plate(cmyk: &[u8], channel: usize) -> Vec<u8> {
    let mut rgb = Vec::with_capacity((cmyk.len() / 4) * 3);
    for px in cmyk.as_chunks::<4>().0 {
        let v = px[channel] as f32 / 255.0;
        let (r, g, b) = match channel {
            0 => (255.0 - 245.0 * v, 255.0 - 95.0 * v, 255.0 - 45.0 * v),
            1 => (255.0 - 45.0 * v, 255.0 - 225.0 * v, 255.0 - 135.0 * v),
            2 => (255.0 - 25.0 * v, 255.0 - 70.0 * v, 255.0 - 240.0 * v),
            _ => (255.0 - 240.0 * v, 255.0 - 240.0 * v, 255.0 - 240.0 * v),
        };
        rgb.push(r.round().clamp(0.0, 255.0) as u8);
        rgb.push(g.round().clamp(0.0, 255.0) as u8);
        rgb.push(b.round().clamp(0.0, 255.0) as u8);
    }
    rgb
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);

    let (chunks, rem) = input.as_chunks::<3>();
    for &[a, b, c] in chunks {
        let n = ((a as u32) << 16) | ((b as u32) << 8) | (c as u32);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
        out.push(TABLE[(n & 63) as usize] as char);
    }

    match *rem {
        [a] => {
            let n = (a as u32) << 16;
            out.push(TABLE[((n >> 18) & 63) as usize] as char);
            out.push(TABLE[((n >> 12) & 63) as usize] as char);
            out.push('=');
            out.push('=');
        }
        [a, b] => {
            let n = ((a as u32) << 16) | ((b as u32) << 8);
            out.push(TABLE[((n >> 18) & 63) as usize] as char);
            out.push(TABLE[((n >> 12) & 63) as usize] as char);
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}
