use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;

use image::ImageEncoder;
use keyplate_color::{CmykStats, ColorPipelineConfig, Intent, SourceSpace};
use keyplate_core::config::{
    CustomPaperSpec, DuplexCalibration, InstalledAccessories, PrinterProtocol,
};
use keyplate_core::{JobHistory, JobKind, JobRecord, JobStatus, PrintPreset};
use keyplate_doc::{
    BookletBinding, BookletConfig, CalibrationSheetOptions, FitMode, ImpositionGrid, Orientation,
    PaperSize, PdfColorMode, PdfDirectOptions, PdfDuplex, PdfPreflightInfo, PrepressAdjustments,
    PrintImageOptions, RegistrationTarget, VdpConfig, build_duplex_calibration_postscript,
    build_pdf_direct_job, inspect_pdf_file, is_pdfium_available, parse_page_range,
    prepare_image_postscript, prepare_pdf_booklet_postscript, prepare_pdf_nup_postscript,
    prepare_pdf_rip_postscript,
};
use keyplate_job::{build_ppd_setup, wrap_postscript_job};
use keyplate_net::{
    IppPrintOptions, paper_keyword_to_ipp_media, send_ipp_print_job, send_raw_job,
};
use keyplate_ppd::{parse_ppd_file, validate_selection};
use serde::{Deserialize, Serialize};

use crate::preview::{
    ImposeMode, PreviewViewMode, SoftProofParams, SoftProofResponse, build_softproof_preview,
};
use crate::spooler_cmd::submit_payload_to_spooler;
use crate::state::{
    existing_path_or_none, find_printer, history_file_path, load_or_create_config, resolve_path,
    save_config,
};

#[derive(Debug, Clone, Serialize)]
pub struct PrintFileInfo {
    pub path: String,
    pub file_name: String,
    pub kind: String, // "image" | "pdf"
    pub size_bytes: u64,
    pub width_px: Option<u32>,
    pub height_px: Option<u32>,
    pub pdf_version: Option<String>,
    pub pdf_pages: Option<usize>,
    pub pdf_page_mm: Option<(f64, f64)>,
    pub pdf_encrypted: bool,
    pub pdf_preflight: Option<PdfPreflightInfo>,
    pub pdfium_available: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PpdChoiceDto {
    pub keyword: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PpdOptionDto {
    pub keyword: String,
    pub label: String,
    pub group: String,
    pub default_choice: Option<String>,
    pub choices: Vec<PpdChoiceDto>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PpdSummaryDto {
    pub model_name: String,
    pub options: Vec<PpdOptionDto>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PpdConflictDto {
    pub option1: String,
    pub value1: String,
    pub option2: String,
    pub value2: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrintPresetDto {
    pub id: String,
    pub label: String,
    pub paper: String,
    pub custom_width_mm: f64,
    pub custom_height_mm: f64,
    pub fit: String,
    pub orientation: String,
    pub margin_mm: f64,
    pub max_dpi: u32,
    pub cmyk_icc: Option<String>,
    pub intent: String,
    pub pure_gray: bool,
    pub tac_limit_pct: u16,
    pub ppd_options: HashMap<String, String>,
    pub pdf_duplex: String,
    pub pdf_grayscale: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SoftProofRequest {
    pub path: String,
    pub paper: String,
    pub custom_width_mm: Option<f64>,
    pub custom_height_mm: Option<f64>,
    pub fit: String,
    pub orientation: String,
    pub margin_mm: f64,
    pub source_space: String,
    pub cmyk_icc: Option<String>,
    pub intent: String,
    pub preserve_pure_black: bool,
    pub preserve_pure_gray: bool,
    pub tac_limit_pct: Option<u16>,
    pub tac_warn_pct: u16,
    pub view_mode: PreviewViewMode,
    #[serde(default)]
    pub pdf_page: Option<usize>,
    #[serde(default)]
    pub force_grayscale: bool,
    #[serde(default)]
    pub simulate_toner_save: bool,
    #[serde(default)]
    pub grid_cols: Option<u8>,
    #[serde(default)]
    pub grid_rows: Option<u8>,
    #[serde(default)]
    pub grid_gap_mm: Option<f64>,
    #[serde(default)]
    pub bleed_mm: Option<f64>,
    #[serde(default)]
    pub item_width_mm: Option<f64>,
    #[serde(default)]
    pub item_height_mm: Option<f64>,
    #[serde(default)]
    pub crop_marks: bool,
    #[serde(default)]
    pub prepress_brightness: i16,
    #[serde(default)]
    pub prepress_contrast: i16,
    #[serde(default)]
    pub prepress_gamma: Option<f32>,
    #[serde(default)]
    pub prepress_saturation: i16,
    #[serde(default)]
    pub auto_bleed: bool,
    #[serde(default)]
    pub reg_target: Option<String>,
    #[serde(default)]
    pub back_offset_x_mm: Option<f64>,
    #[serde(default)]
    pub back_offset_y_mm: Option<f64>,
    #[serde(default)]
    pub back_mirror_x: bool,
    #[serde(default)]
    pub back_rotate_180: bool,
    #[serde(default)]
    pub back_skip_marks: bool,
    #[serde(default)]
    pub pdf_page_range: Option<String>,
    #[serde(default)]
    pub impose_mode: Option<String>,
    #[serde(default)]
    pub booklet_binding: Option<String>,
    #[serde(default)]
    pub booklet_creep_mm: Option<f64>,
    #[serde(default)]
    pub booklet_gutter_mm: Option<f64>,
    #[serde(default)]
    pub booklet_fold_marks: Option<bool>,
    #[serde(default)]
    pub booklet_crop_marks: bool,
    #[serde(default)]
    pub vdp: VdpConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExecutePrintRequest {
    pub path: String,
    pub printer_id: Option<String>,
    pub mode: String, // "dry_run" | "export" | "print"
    pub export_path: Option<String>,
    pub paper: String,
    pub custom_width_mm: Option<f64>,
    pub custom_height_mm: Option<f64>,
    pub fit: String,
    pub orientation: String,
    pub margin_mm: f64,
    pub copies: u32,
    pub max_dpi: u32,
    pub source_space: String,
    pub cmyk_icc: Option<String>,
    pub intent: String,
    pub preserve_pure_black: bool,
    pub preserve_pure_gray: bool,
    pub tac_limit_pct: Option<u16>,
    pub ppd_options: HashMap<String, String>,
    pub force_constraints: bool,
    pub pdf_duplex: String,
    pub pdf_grayscale: bool,
    #[serde(default)]
    pub pdf_mode: Option<String>, // "direct" | "rip"
    #[serde(default)]
    pub pdf_page_range: Option<String>,
    #[serde(default)]
    pub grid_cols: Option<u8>,
    #[serde(default)]
    pub grid_rows: Option<u8>,
    #[serde(default)]
    pub grid_gap_mm: Option<f64>,
    #[serde(default)]
    pub bleed_mm: Option<f64>,
    #[serde(default)]
    pub item_width_mm: Option<f64>,
    #[serde(default)]
    pub item_height_mm: Option<f64>,
    #[serde(default)]
    pub crop_marks: bool,
    #[serde(default)]
    pub prepress_brightness: i16,
    #[serde(default)]
    pub prepress_contrast: i16,
    #[serde(default)]
    pub prepress_gamma: Option<f32>,
    #[serde(default)]
    pub prepress_saturation: i16,
    #[serde(default)]
    pub auto_bleed: bool,
    #[serde(default)]
    pub reg_target: Option<String>,
    #[serde(default)]
    pub back_offset_x_mm: Option<f64>,
    #[serde(default)]
    pub back_offset_y_mm: Option<f64>,
    #[serde(default)]
    pub back_mirror_x: bool,
    #[serde(default)]
    pub back_rotate_180: bool,
    #[serde(default)]
    pub back_skip_marks: bool,
    #[serde(default)]
    pub impose_mode: Option<String>,
    #[serde(default)]
    pub booklet_binding: Option<String>,
    #[serde(default)]
    pub booklet_creep_mm: Option<f64>,
    #[serde(default)]
    pub booklet_gutter_mm: Option<f64>,
    #[serde(default)]
    pub booklet_fold_marks: Option<bool>,
    #[serde(default)]
    pub booklet_crop_marks: bool,
    #[serde(default)]
    pub vdp: VdpConfig,
    #[serde(default)]
    pub spool_job_id: Option<String>,
    #[serde(default)]
    pub spool_paper_label: Option<String>,
    #[serde(default)]
    pub spool_engine_label: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExecutePrintResponse {
    pub mode: String,
    pub kind: String,
    pub printer_name: String,
    pub job_bytes: usize,
    pub compressed_cmyk_bytes: Option<usize>,
    pub printed_dims: Option<(u32, u32)>,
    pub rotated_90: bool,
    pub color_stats: Option<CmykStats>,
    pub exported_to: Option<String>,
    pub message: String,
}

#[tauri::command]
pub async fn inspect_print_file(path: String) -> Result<PrintFileInfo, String> {
    tokio::task::spawn_blocking(move || {
        let pb = resolve_path(&path);
        let meta = fs::metadata(&pb).map_err(|e| format!("file non accessibile: {e}"))?;
        let file_name = pb
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("documento")
            .to_string();

        let is_pdf = pb
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));

        if is_pdf {
            let (_, info) = inspect_pdf_file(&pb).map_err(|e| e.to_string())?;
            return Ok(PrintFileInfo {
                path: pb.display().to_string(),
                file_name,
                kind: "pdf".to_string(),
                size_bytes: meta.len(),
                width_px: None,
                height_px: None,
                pdf_version: Some(info.version),
                pdf_pages: Some(info.page_count),
                pdf_page_mm: info.first_page_mm,
                pdf_encrypted: info.encrypted,
                pdf_preflight: Some(info.preflight),
                pdfium_available: is_pdfium_available(),
            });
        }

        let (w, h) =
            image::image_dimensions(&pb).map_err(|e| format!("immagine non leggibile: {e}"))?;

        Ok(PrintFileInfo {
            path: pb.display().to_string(),
            file_name,
            kind: "image".to_string(),
            size_bytes: meta.len(),
            width_px: Some(w),
            height_px: Some(h),
            pdf_version: None,
            pdf_pages: None,
            pdf_page_mm: None,
            pdf_encrypted: false,
            pdf_preflight: None,
            pdfium_available: false,
        })
    })
    .await
    .map_err(|e| format!("errore ispezione file: {e}"))?
}

#[tauri::command]
pub fn get_ppd_options(ppd_path: String) -> Result<PpdSummaryDto, String> {
    if ppd_path.trim().is_empty() {
        return Ok(PpdSummaryDto {
            model_name: "IPP Everywhere (Driverless)".to_string(),
            options: Vec::new(),
        });
    }
    let pb = resolve_path(&ppd_path);
    let doc = parse_ppd_file(&pb).map_err(|e| e.to_string())?;

    let options = doc
        .options
        .into_iter()
        .filter(|opt| !opt.choices.is_empty() && opt.keyword != "PageRegion")
        .map(|opt| PpdOptionDto {
            keyword: opt.keyword,
            label: opt.translation,
            group: opt.group.unwrap_or_else(|| "Generale".to_string()),
            default_choice: opt.default_choice,
            choices: opt
                .choices
                .into_iter()
                .map(|c| PpdChoiceDto {
                    keyword: c.keyword,
                    label: c.translation,
                })
                .collect(),
        })
        .collect();

    Ok(PpdSummaryDto {
        model_name: doc
            .model_name
            .unwrap_or_else(|| "Stampante PostScript".to_string()),
        options,
    })
}

#[tauri::command]
pub fn validate_ppd_options(
    ppd_path: String,
    selected: HashMap<String, String>,
) -> Result<Vec<PpdConflictDto>, String> {
    if ppd_path.trim().is_empty() {
        return Ok(Vec::new());
    }
    let pb = resolve_path(&ppd_path);
    let doc = parse_ppd_file(&pb).map_err(|e| e.to_string())?;
    let conflicts = validate_selection(&doc, &selected);
    Ok(conflicts
        .into_iter()
        .map(|c| PpdConflictDto {
            option1: c.constraint.option1,
            value1: c.selected1,
            option2: c.constraint.option2,
            value2: c.selected2,
        })
        .collect())
}

#[tauri::command]
pub async fn render_softproof(req: SoftProofRequest) -> Result<SoftProofResponse, String> {
    let params = SoftProofParams {
        path: resolve_path(&req.path),
        paper: parse_paper(&req.paper, req.custom_width_mm, req.custom_height_mm),
        fit: parse_fit(&req.fit, 300),
        orientation: parse_orientation(&req.orientation),
        margin_mm: req.margin_mm,
        source_space: parse_source_space(&req.source_space),
        dest_cmyk_icc: existing_path_or_none(req.cmyk_icc.as_deref()),
        intent: parse_intent(&req.intent),
        preserve_pure_black: req.preserve_pure_black,
        preserve_pure_gray: req.preserve_pure_gray,
        tac_limit_pct: req.tac_limit_pct,
        tac_warn_pct: req.tac_warn_pct,
        view_mode: req.view_mode,
        max_preview_px: 1100,
        pdf_page: req.pdf_page,
        pdf_page_range: req.pdf_page_range.unwrap_or_default(),
        force_grayscale: req.force_grayscale,
        simulate_toner_save: req.simulate_toner_save,
        impose_mode: parse_impose_mode(req.impose_mode.as_deref()),
        booklet: build_booklet_config(
            req.impose_mode.as_deref(),
            req.booklet_binding.as_deref(),
            req.booklet_creep_mm,
            req.booklet_gutter_mm,
            req.booklet_fold_marks,
            req.booklet_crop_marks,
        ),
        imposition: apply_reg_to_grid(
            build_imposition_grid(
                req.grid_cols,
                req.grid_rows,
                req.grid_gap_mm,
                req.bleed_mm,
                req.item_width_mm,
                req.item_height_mm,
                req.crop_marks,
            ),
            req.reg_target.as_deref(),
            req.back_offset_x_mm,
            req.back_offset_y_mm,
            req.back_mirror_x,
            req.back_rotate_180,
            req.back_skip_marks,
        ),
        prepress: build_prepress_adjustments(
            req.prepress_brightness,
            req.prepress_contrast,
            req.prepress_gamma,
            req.prepress_saturation,
            req.auto_bleed,
        ),
        vdp: sanitize_vdp(req.vdp, parse_impose_mode(req.impose_mode.as_deref())),
    };

    tokio::task::spawn_blocking(move || build_softproof_preview(params))
        .await
        .map_err(|e| format!("errore thread anteprima: {e}"))?
}

#[tauri::command]
pub async fn execute_print_job(req: ExecutePrintRequest) -> Result<ExecutePrintResponse, String> {
    let cfg = load_or_create_config();
    let printer = find_printer(&cfg, req.printer_id.as_deref())?;
    let input_path = resolve_path(&req.path);
    let is_pdf = input_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));

    // Percorso driverless IPP Everywhere: invia PDF nativo o immagine incapsulata in PDF via IPP
    if printer.protocol == PrinterProtocol::Ipp && req.mode == "print" {
        let copies = req.copies.max(1);
        let grayscale = req.pdf_grayscale || is_ppd_grayscale(&req.ppd_options);
        let sides = match parse_pdf_duplex(&req.pdf_duplex) {
            PdfDuplex::Off => "one-sided",
            PdfDuplex::LongEdge => "two-sided-long-edge",
            PdfDuplex::ShortEdge => "two-sided-short-edge",
        };
        let job_title = input_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Keyplate Document")
            .to_string();
        let ipp_opts = IppPrintOptions {
            job_name: job_title,
            user_name: "Keyplate".to_string(),
            document_format: "application/pdf".to_string(),
            copies,
            sides: Some(sides.to_string()),
            color_mode: Some(if grayscale { "monochrome" } else { "color" }.to_string()),
            media: paper_keyword_to_ipp_media(&req.paper).map(str::to_string),
        };

        let p_clone = input_path.clone();
        let (pdf_payload, kind_enum, kind_label, printed_dims, summary) = if is_pdf {
            let (raw, info) = tokio::task::spawn_blocking(move || inspect_pdf_file(&p_clone))
                .await
                .map_err(|e| format!("errore lettura PDF: {e}"))?
                .map_err(|e| e.to_string())?;
            if info.encrypted {
                return Err("il PDF è protetto da password (/Encrypt)".to_string());
            }
            let sum = format!("IPP PDF {} pag., {} copie", info.page_count, copies);
            (raw, JobKind::PrintPdf, "ipp_pdf", None, sum)
        } else {
            let dpi = if req.max_dpi == 0 {
                300
            } else {
                req.max_dpi.clamp(150, 600)
            };
            let prepress = build_prepress_adjustments(
                req.prepress_brightness,
                req.prepress_contrast,
                req.prepress_gamma,
                req.prepress_saturation,
                false,
            );
            let (pdf_bytes, w, h) = tokio::task::spawn_blocking(move || -> Result<_, String> {
                let mut rgb = image::open(&p_clone)
                    .map_err(|e| format!("immagine non leggibile: {e}"))?
                    .to_rgb8();
                keyplate_doc::apply_tonal_adjustments(&mut rgb, prepress);
                let (w, h) = rgb.dimensions();
                let mut jpg = Vec::new();
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 92)
                    .write_image(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)
                    .map_err(|e| format!("errore codifica JPEG per IPP: {e}"))?;
                let page = keyplate_scan::ScannedPage {
                    index: 1,
                    extension: "jpg".to_string(),
                    bytes: jpg,
                };
                let pdf = keyplate_scan::build_multipage_pdf_from_jpegs(&[page], dpi)
                    .map_err(|e| format!("errore impacchettamento PDF IPP: {e}"))?;
                Ok((pdf, w, h))
            })
            .await
            .map_err(|e| format!("errore thread immagine IPP: {e}"))??;
            let sum = format!("IPP {w}x{h}px, {} copie", copies);
            (
                pdf_bytes,
                JobKind::PrintImage,
                "ipp_image",
                Some((w, h)),
                sum,
            )
        };

        let job_len = pdf_payload.len();
        let ipp_res = send_ipp_print_job(
            &printer.ip,
            printer.ipp_port,
            Some(&printer.ipp_path),
            &pdf_payload,
            &ipp_opts,
        )
        .await
        .map_err(|e| e.to_string())?;

        let _ = JobHistory::append_to_file(
            &history_file_path(),
            JobRecord {
                timestamp_unix: keyplate_core::history::now_unix_secs(),
                printer_id: printer.id.clone(),
                kind: kind_enum,
                preset_id: "ui-ipp".to_string(),
                target: input_path.display().to_string(),
                summary,
                bytes: job_len,
                status: JobStatus::Completed,
            },
        );

        return Ok(ExecutePrintResponse {
            mode: req.mode,
            kind: kind_label.to_string(),
            printer_name: printer.name,
            job_bytes: job_len,
            compressed_cmyk_bytes: None,
            printed_dims,
            rotated_90: false,
            color_stats: None,
            exported_to: None,
            message: ipp_res.message,
        });
    }

    let (
        job_bytes,
        kind_label,
        kind_enum,
        compressed_cmyk,
        printed_dims,
        rotated_90,
        stats,
        summary,
    ) = if is_pdf && req.pdf_mode.as_deref() == Some("rip") {
        let ppd_path = printer.ppd_path.clone();
        let paper = parse_paper(&req.paper, req.custom_width_mm, req.custom_height_mm);
        let rip_dpi = if req.max_dpi == 0 {
            300
        } else {
            req.max_dpi.clamp(150, 600)
        };
        let fit = parse_fit(&req.fit, rip_dpi);
        let orientation = parse_orientation(&req.orientation);
        let margin_mm = req.margin_mm;
        let copies = req.copies.max(1);
        let max_dpi = req.max_dpi;
        let source_space = parse_source_space(&req.source_space);
        let dest_cmyk_icc = existing_path_or_none(req.cmyk_icc.as_deref());
        let intent = parse_intent(&req.intent);
        let preserve_pure_black = req.preserve_pure_black;
        let preserve_pure_gray = req.preserve_pure_gray;
        let tac_limit_pct = req.tac_limit_pct;
        let force = req.force_constraints;
        let page_range = req.pdf_page_range.clone().unwrap_or_default();
        let impose_mode = parse_impose_mode(req.impose_mode.as_deref());
        let booklet = build_booklet_config(
            req.impose_mode.as_deref(),
            req.booklet_binding.as_deref(),
            req.booklet_creep_mm,
            req.booklet_gutter_mm,
            req.booklet_fold_marks,
            req.booklet_crop_marks,
        );
        let imposition = apply_reg_to_grid(
            build_imposition_grid(
                req.grid_cols,
                req.grid_rows,
                req.grid_gap_mm,
                req.bleed_mm,
                req.item_width_mm,
                req.item_height_mm,
                req.crop_marks,
            ),
            req.reg_target.as_deref(),
            req.back_offset_x_mm,
            req.back_offset_y_mm,
            req.back_mirror_x,
            req.back_rotate_180,
            req.back_skip_marks,
        );
        let prepress = build_prepress_adjustments(
            req.prepress_brightness,
            req.prepress_contrast,
            req.prepress_gamma,
            req.prepress_saturation,
            req.auto_bleed,
        );
        let vdp = sanitize_vdp(req.vdp.clone(), impose_mode);
        let vdp_active = vdp.enabled;
        let mut selected = req.ppd_options.clone();
        let p_clone = input_path.clone();

        let (bytes, prep) = tokio::task::spawn_blocking(move || -> Result<_, String> {
            let (_, info) = inspect_pdf_file(&p_clone).map_err(|e| e.to_string())?;
            let pages =
                parse_page_range(&page_range, info.page_count.max(1)).map_err(|e| e.to_string())?;
            let doc = parse_ppd_file(&ppd_path).map_err(|e| e.to_string())?;
            if !selected.contains_key("PageSize")
                && let Some(page_opt) = doc.options.iter().find(|o| o.keyword == "PageSize")
                && let Some(found) = paper.ppd_keyword_aliases().iter().find_map(|alias| {
                    page_opt
                        .choices
                        .iter()
                        .find(|c| c.keyword.eq_ignore_ascii_case(alias))
                        .map(|c| c.keyword.clone())
                })
            {
                selected.insert("PageSize".to_string(), found);
            }
            let built = build_ppd_setup(&doc, &selected, force).map_err(|e| e.to_string())?;
            let print_opts = PrintImageOptions {
                paper,
                fit,
                orientation,
                margin_mm,
                copies,
                max_dpi,
                color: ColorPipelineConfig {
                    source_space,
                    dest_cmyk_icc,
                    intent,
                    preserve_pure_black,
                    preserve_pure_gray,
                    max_ink_limit_pct: tac_limit_pct,
                },
                imposition,
                prepress,
                vdp,
            };
            let prep = match impose_mode {
                ImposeMode::Booklet => prepare_pdf_booklet_postscript(
                    &p_clone,
                    &built.setup_ps,
                    &pages,
                    &print_opts,
                    booklet,
                ),
                ImposeMode::Nup => {
                    prepare_pdf_nup_postscript(&p_clone, &built.setup_ps, &pages, &print_opts)
                }
                ImposeMode::StepRepeat => {
                    prepare_pdf_rip_postscript(&p_clone, &built.setup_ps, &pages, &print_opts)
                }
            }
            .map_err(|e| e.to_string())?;
            let title = p_clone
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Keyplate PDF RIP");
            let wrapped = wrap_postscript_job(title, &prep.ps_bytes);
            Ok((wrapped, prep))
        })
        .await
        .map_err(|e| format!("errore thread PDF RIP: {e}"))??;

        let mode_tag = match impose_mode {
            ImposeMode::Booklet => "Booklet",
            ImposeMode::Nup => "N-up",
            ImposeMode::StepRepeat if vdp_active => "VDP",
            ImposeMode::StepRepeat => "RIP",
        };
        let sum = format!(
            "{mode_tag} {} facc., TAC max {:.1}%, {} copie",
            prep.pages_printed, prep.color_stats.max_tac_pct, copies
        );
        (
            bytes,
            "pdf_rip",
            JobKind::PrintPdf,
            Some(prep.compressed_cmyk_bytes),
            Some(prep.first_page_dims),
            prep.rotated_90,
            Some(prep.color_stats),
            sum,
        )
    } else if is_pdf {
        let copies = req.copies.max(1);
        let duplex = parse_pdf_duplex(&req.pdf_duplex);
        let grayscale = req.pdf_grayscale || is_ppd_grayscale(&req.ppd_options);
        let paper = parse_paper(&req.paper, req.custom_width_mm, req.custom_height_mm);
        let ppd_opts = req.ppd_options.clone();
        let p_clone = input_path.clone();

        let (bytes, info) = tokio::task::spawn_blocking(move || -> Result<_, String> {
            let (pdf_raw, info) = inspect_pdf_file(&p_clone).map_err(|e| e.to_string())?;
            let mut opts = PdfDirectOptions {
                copies,
                duplex,
                color: if grayscale {
                    PdfColorMode::Grayscale
                } else {
                    PdfColorMode::Color
                },
                job_name: p_clone
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(str::to_string),
                ..Default::default()
            };
            opts.apply_ppd_options(paper.ppd_keyword(), &ppd_opts);
            let job = build_pdf_direct_job(&pdf_raw, &opts).map_err(|e| e.to_string())?;
            Ok((job, info))
        })
        .await
        .map_err(|e| format!("errore thread PDF: {e}"))??;

        let sum = format!("{} pag., {} copie", info.page_count, copies);
        (
            bytes,
            "pdf",
            JobKind::PrintPdf,
            None,
            None,
            false,
            None,
            sum,
        )
    } else {
        let ppd_path = printer.ppd_path.clone();
        let paper = parse_paper(&req.paper, req.custom_width_mm, req.custom_height_mm);
        let fit = parse_fit(&req.fit, 300);
        let orientation = parse_orientation(&req.orientation);
        let margin_mm = req.margin_mm;
        let copies = req.copies.max(1);
        let max_dpi = req.max_dpi;
        let source_space = parse_source_space(&req.source_space);
        let dest_cmyk_icc = existing_path_or_none(req.cmyk_icc.as_deref());
        let intent = parse_intent(&req.intent);
        let preserve_pure_black = req.preserve_pure_black;
        let preserve_pure_gray = req.preserve_pure_gray;
        let tac_limit_pct = req.tac_limit_pct;
        let force = req.force_constraints;
        let imposition = apply_reg_to_grid(
            build_imposition_grid(
                req.grid_cols,
                req.grid_rows,
                req.grid_gap_mm,
                req.bleed_mm,
                req.item_width_mm,
                req.item_height_mm,
                req.crop_marks,
            ),
            req.reg_target.as_deref(),
            req.back_offset_x_mm,
            req.back_offset_y_mm,
            req.back_mirror_x,
            req.back_rotate_180,
            req.back_skip_marks,
        );
        let prepress = build_prepress_adjustments(
            req.prepress_brightness,
            req.prepress_contrast,
            req.prepress_gamma,
            req.prepress_saturation,
            req.auto_bleed,
        );
        let vdp = sanitize_vdp(req.vdp.clone(), ImposeMode::StepRepeat);
        let mut selected = req.ppd_options.clone();
        if let Some(kw) = paper.ppd_keyword() {
            selected
                .entry("PageSize".to_string())
                .or_insert_with(|| kw.to_string());
        }
        let p_clone = input_path.clone();

        let (bytes, prep) = tokio::task::spawn_blocking(move || -> Result<_, String> {
            let doc = parse_ppd_file(&ppd_path).map_err(|e| e.to_string())?;
            let built = build_ppd_setup(&doc, &selected, force).map_err(|e| e.to_string())?;
            let print_opts = PrintImageOptions {
                paper,
                fit,
                orientation,
                margin_mm,
                copies,
                max_dpi,
                color: ColorPipelineConfig {
                    source_space,
                    dest_cmyk_icc,
                    intent,
                    preserve_pure_black,
                    preserve_pure_gray,
                    max_ink_limit_pct: tac_limit_pct,
                },
                imposition,
                prepress,
                vdp,
            };
            let prep = prepare_image_postscript(&p_clone, &built.setup_ps, &print_opts)
                .map_err(|e| e.to_string())?;
            let title = p_clone
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Keyplate Image");
            let wrapped = wrap_postscript_job(title, &prep.ps_bytes);
            Ok((wrapped, prep))
        })
        .await
        .map_err(|e| format!("errore thread PostScript: {e}"))??;

        let sum = format!(
            "{}x{}px, TAC max {:.1}%, {} copie",
            prep.printed_width, prep.printed_height, prep.color_stats.max_tac_pct, copies
        );
        (
            bytes,
            "image",
            JobKind::PrintImage,
            Some(prep.compressed_cmyk_bytes),
            Some((prep.printed_width, prep.printed_height)),
            prep.rotated_90,
            Some(prep.color_stats),
            sum,
        )
    };

    let job_len = job_bytes.len();
    let mut exported_to = None;
    let (status, message) = match req.mode.as_str() {
        "print" => {
            send_raw_job(&printer.ip, printer.raw_port, &job_bytes)
                .await
                .map_err(|e| e.to_string())?;
            (
                JobStatus::Completed,
                format!(
                    "Inviati {} KB a {}:{}",
                    job_len / 1024,
                    printer.ip,
                    printer.raw_port
                ),
            )
        }
        "spool_hold" | "spool_print" => {
            let auto_print = req.mode == "spool_print";
            let payload_ext = if kind_label == "pdf" { "pjl" } else { "ps" };
            let file_name = input_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("documento")
                .to_string();
            let paper_label = req
                .spool_paper_label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&req.paper);
            let engine_label = req
                .spool_engine_label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(kind_label);

            let submitted = submit_payload_to_spooler(
                req.spool_job_id.as_deref(),
                &file_name,
                payload_ext,
                &printer.id,
                &printer.name,
                &printer.ip,
                printer.raw_port,
                paper_label,
                engine_label,
                &summary,
                req.copies.max(1),
                auto_print,
                job_bytes,
            )
            .await?;

            if auto_print {
                (
                    JobStatus::Completed,
                    format!(
                        "Inviato in coda allo spooler ({} KB · {})",
                        job_len / 1024,
                        submitted.file_name
                    ),
                )
            } else {
                (
                    JobStatus::DryRun,
                    format!(
                        "Elaborato e trattenuto in Hold sullo spooler ({} KB · {})",
                        job_len / 1024,
                        submitted.file_name
                    ),
                )
            }
        }
        "export" => {
            let out_str = req
                .export_path
                .ok_or_else(|| "percorso di esportazione mancante".to_string())?;
            let out_pb = PathBuf::from(&out_str);
            fs::write(&out_pb, &job_bytes).map_err(|e| format!("errore salvataggio job: {e}"))?;
            exported_to = Some(out_pb.display().to_string());
            (
                JobStatus::DryRun,
                format!(
                    "Job salvato in {} ({} KB)",
                    out_pb.display(),
                    job_len / 1024
                ),
            )
        }
        _ => (
            JobStatus::DryRun,
            format!(
                "Simulazione completata ({} KB pronti, nessun foglio stampato)",
                job_len / 1024
            ),
        ),
    };

    let _ = JobHistory::append_to_file(
        &history_file_path(),
        JobRecord {
            timestamp_unix: keyplate_core::history::now_unix_secs(),
            printer_id: printer.id.clone(),
            kind: kind_enum,
            preset_id: "ui-custom".to_string(),
            target: input_path.display().to_string(),
            summary,
            bytes: job_len,
            status,
        },
    );

    Ok(ExecutePrintResponse {
        mode: req.mode,
        kind: kind_label.to_string(),
        printer_name: printer.name,
        job_bytes: job_len,
        compressed_cmyk_bytes: compressed_cmyk,
        printed_dims,
        rotated_90,
        color_stats: stats,
        exported_to,
        message,
    })
}

#[tauri::command]
pub fn list_print_presets() -> Vec<PrintPresetDto> {
    let cfg = load_or_create_config();
    cfg.print_presets.iter().map(preset_to_dto).collect()
}

#[tauri::command]
pub fn save_print_preset(preset: PrintPresetDto) -> Result<Vec<PrintPresetDto>, String> {
    let label = preset.label.trim().to_string();
    if label.is_empty() {
        return Err("inserisci un nome per il preset".to_string());
    }

    let id = if preset.id.trim().is_empty() {
        slugify_id(&label)
    } else {
        slugify_id(&preset.id)
    };

    let mut cfg = load_or_create_config();
    let converted = dto_to_preset(PrintPresetDto {
        id: id.clone(),
        label,
        ..preset
    });

    if let Some(existing) = cfg.print_presets.iter_mut().find(|p| p.id == id) {
        *existing = converted;
    } else {
        cfg.print_presets.push(converted);
    }

    save_config(&cfg)?;
    Ok(cfg.print_presets.iter().map(preset_to_dto).collect())
}

#[tauri::command]
pub fn delete_print_preset(id: String) -> Result<Vec<PrintPresetDto>, String> {
    let mut cfg = load_or_create_config();
    cfg.print_presets.retain(|p| p.id != id);
    save_config(&cfg)?;
    Ok(cfg.print_presets.iter().map(preset_to_dto).collect())
}

#[tauri::command]
pub fn get_media_aliases() -> HashMap<String, String> {
    let cfg = load_or_create_config();
    cfg.media_aliases.into_iter().collect()
}

#[tauri::command]
pub fn save_media_aliases(
    aliases: HashMap<String, String>,
) -> Result<HashMap<String, String>, String> {
    let mut cfg = load_or_create_config();
    cfg.media_aliases = aliases
        .into_iter()
        .filter_map(|(k, v)| {
            let key = k.trim().to_string();
            let val = v.trim().to_string();
            (!key.is_empty() && !val.is_empty()).then_some((key, val))
        })
        .collect();
    save_config(&cfg)?;
    Ok(cfg.media_aliases.into_iter().collect())
}

#[tauri::command]
pub fn get_custom_papers() -> Vec<CustomPaperSpec> {
    load_or_create_config().custom_papers
}

#[tauri::command]
pub fn save_custom_paper(mut paper: CustomPaperSpec) -> Result<Vec<CustomPaperSpec>, String> {
    let name = paper.name.trim().to_string();
    if name.is_empty() {
        return Err("inserisci un nome per la carta".to_string());
    }
    paper.name = name.clone();
    paper.short_name = if paper.short_name.trim().is_empty() {
        name.clone()
    } else {
        paper.short_name.trim().to_string()
    };
    paper.id = if paper.id.trim().is_empty() {
        format!("custom-{}", slugify_id(&name))
    } else {
        slugify_id(&paper.id)
    };
    if paper.weights_gsm.is_empty() {
        paper
            .weights_gsm
            .push(paper.default_weight_gsm.clamp(52, 300));
    } else {
        paper.weights_gsm.sort_unstable();
        paper.weights_gsm.dedup();
    }

    let mut cfg = load_or_create_config();
    if let Some(existing) = cfg.custom_papers.iter_mut().find(|c| c.id == paper.id) {
        *existing = paper;
    } else {
        cfg.custom_papers.push(paper);
    }
    save_config(&cfg)?;
    Ok(cfg.custom_papers)
}

#[tauri::command]
pub fn delete_custom_paper(id: String) -> Result<Vec<CustomPaperSpec>, String> {
    let mut cfg = load_or_create_config();
    cfg.custom_papers.retain(|c| c.id != id);
    save_config(&cfg)?;
    Ok(cfg.custom_papers)
}

#[tauri::command]
pub fn get_installed_accessories() -> InstalledAccessories {
    load_or_create_config().accessories
}

#[tauri::command]
pub fn save_installed_accessories(
    accessories: InstalledAccessories,
) -> Result<InstalledAccessories, String> {
    let mut cfg = load_or_create_config();
    cfg.accessories = accessories.clone();
    save_config(&cfg)?;
    Ok(accessories)
}

#[tauri::command]
pub fn get_duplex_calibration(printer_id: Option<String>) -> DuplexCalibration {
    let cfg = load_or_create_config();
    let id = printer_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cfg.default_printer);
    cfg.duplex_calibrations.get(id).copied().unwrap_or_default()
}

#[tauri::command]
pub fn save_duplex_calibration(
    printer_id: Option<String>,
    calibration: DuplexCalibration,
) -> Result<DuplexCalibration, String> {
    let mut cfg = load_or_create_config();
    let id = printer_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cfg.default_printer)
        .to_string();
    let cleaned = DuplexCalibration {
        back_offset_x_mm: if calibration.back_offset_x_mm.is_finite() {
            calibration.back_offset_x_mm.clamp(-10.0, 10.0)
        } else {
            0.0
        },
        back_offset_y_mm: if calibration.back_offset_y_mm.is_finite() {
            calibration.back_offset_y_mm.clamp(-10.0, 10.0)
        } else {
            0.0
        },
        back_mirror_x: calibration.back_mirror_x,
        back_rotate_180: calibration.back_rotate_180,
        back_skip_marks: calibration.back_skip_marks,
    };
    cfg.duplex_calibrations.insert(id, cleaned);
    save_config(&cfg)?;
    Ok(cleaned)
}

#[derive(Debug, Clone, Deserialize)]
pub struct CalibrationSheetRequest {
    pub printer_id: Option<String>,
    pub paper: String,
    pub custom_width_mm: Option<f64>,
    pub custom_height_mm: Option<f64>,
    pub back_offset_x_mm: f64,
    pub back_offset_y_mm: f64,
    pub back_rotate_180: bool,
    pub ppd_options: HashMap<String, String>,
    pub force_constraints: bool,
}

#[tauri::command]
pub async fn print_duplex_calibration_sheet(
    req: CalibrationSheetRequest,
) -> Result<String, String> {
    let cfg = load_or_create_config();
    let printer = find_printer(&cfg, req.printer_id.as_deref())?;
    let paper = parse_paper(&req.paper, req.custom_width_mm, req.custom_height_mm);
    let ppd_path = printer.ppd_path.clone();
    let mut selected = req.ppd_options;
    let force = req.force_constraints;
    let ox = if req.back_offset_x_mm.is_finite() {
        req.back_offset_x_mm.clamp(-10.0, 10.0)
    } else {
        0.0
    };
    let oy = if req.back_offset_y_mm.is_finite() {
        req.back_offset_y_mm.clamp(-10.0, 10.0)
    } else {
        0.0
    };
    let rot180 = req.back_rotate_180;

    let job_bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let doc = parse_ppd_file(&ppd_path).map_err(|e| e.to_string())?;
        if !selected.contains_key("PageSize")
            && let Some(page_opt) = doc.options.iter().find(|o| o.keyword == "PageSize")
            && let Some(found) = paper.ppd_keyword_aliases().iter().find_map(|alias| {
                page_opt
                    .choices
                    .iter()
                    .find(|c| c.keyword.eq_ignore_ascii_case(alias))
                    .map(|c| c.keyword.clone())
            })
        {
            selected.insert("PageSize".to_string(), found);
        }
        let built = build_ppd_setup(&doc, &selected, force).map_err(|e| e.to_string())?;
        let ps = build_duplex_calibration_postscript(
            &built.setup_ps,
            CalibrationSheetOptions {
                paper,
                back_offset_x_mm: ox,
                back_offset_y_mm: oy,
                back_rotate_180: rot180,
            },
        );
        Ok(wrap_postscript_job("Keyplate Target Registro F-R", &ps))
    })
    .await
    .map_err(|e| format!("errore generazione target taratura: {e}"))??;

    send_raw_job(&printer.ip, printer.raw_port, &job_bytes)
        .await
        .map_err(|e| e.to_string())?;

    Ok(format!(
        "Target di taratura F/R (2 pagine) inviato a {} ({}:{}).",
        printer.name, printer.ip, printer.raw_port
    ))
}

fn slugify_id(label: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "preset-custom".to_string()
    } else {
        trimmed
    }
}

fn preset_to_dto(p: &PrintPreset) -> PrintPresetDto {
    let (paper, custom_width_mm, custom_height_mm) = match p.paper {
        PaperSize::A4 => ("a4".to_string(), 210.0, 297.0),
        PaperSize::A3 => ("a3".to_string(), 297.0, 420.0),
        PaperSize::Sra3 => ("sra3".to_string(), 320.0, 450.0),
        PaperSize::A5 => ("a5".to_string(), 148.0, 210.0),
        PaperSize::Letter => ("letter".to_string(), 215.9, 279.4),
        PaperSize::Legal => ("legal".to_string(), 215.9, 355.6),
        PaperSize::Tabloid => ("tabloid".to_string(), 279.4, 431.8),
        PaperSize::SuperB => ("super_b".to_string(), 330.2, 482.6),
        PaperSize::Statement => ("statement".to_string(), 139.7, 215.9),
        PaperSize::CustomMm {
            width_mm,
            height_mm,
        } => ("custom".to_string(), width_mm, height_mm),
    };

    let fit = match p.fit {
        FitMode::Fit => "fit",
        FitMode::Fill => "fill",
        FitMode::ActualSize { .. } => "actual",
    }
    .to_string();

    let orientation = match p.orientation {
        Orientation::Auto => "auto",
        Orientation::Portrait => "portrait",
        Orientation::Landscape => "landscape",
    }
    .to_string();

    let intent = match p.intent {
        Intent::Perceptual => "perceptual",
        Intent::RelativeColorimetric => "relative",
        Intent::Saturation => "saturation",
        Intent::AbsoluteColorimetric => "absolute",
    }
    .to_string();

    let pdf_duplex = match p.pdf_duplex {
        PdfDuplex::Off => "off",
        PdfDuplex::LongEdge => "long_edge",
        PdfDuplex::ShortEdge => "short_edge",
    }
    .to_string();

    PrintPresetDto {
        id: p.id.clone(),
        label: p.label.clone(),
        paper,
        custom_width_mm,
        custom_height_mm,
        fit,
        orientation,
        margin_mm: p.margin_mm,
        max_dpi: p.max_dpi,
        cmyk_icc: p.cmyk_icc.as_ref().map(|pb| pb.display().to_string()),
        intent,
        pure_gray: p.pure_gray,
        tac_limit_pct: p.tac_limit_pct,
        ppd_options: p
            .ppd_options
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        pdf_duplex,
        pdf_grayscale: p.pdf_grayscale,
    }
}

fn dto_to_preset(d: PrintPresetDto) -> PrintPreset {
    let ppd_options: BTreeMap<String, String> = d.ppd_options.into_iter().collect();
    PrintPreset {
        id: d.id,
        label: d.label,
        paper: parse_paper(&d.paper, Some(d.custom_width_mm), Some(d.custom_height_mm)),
        fit: parse_fit(&d.fit, d.max_dpi),
        orientation: parse_orientation(&d.orientation),
        margin_mm: d.margin_mm,
        max_dpi: d.max_dpi,
        cmyk_icc: d
            .cmyk_icc
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from),
        intent: parse_intent(&d.intent),
        pure_gray: d.pure_gray,
        tac_limit_pct: d.tac_limit_pct,
        ppd_options,
        pdf_duplex: parse_pdf_duplex(&d.pdf_duplex),
        pdf_grayscale: d.pdf_grayscale,
    }
}

fn parse_paper(s: &str, custom_w: Option<f64>, custom_h: Option<f64>) -> PaperSize {
    match s.to_ascii_lowercase().as_str() {
        "a3" => PaperSize::A3,
        "sra3" => PaperSize::Sra3,
        "a5" => PaperSize::A5,
        "letter" => PaperSize::Letter,
        "legal" => PaperSize::Legal,
        "tabloid" | "ledger" | "11x17" => PaperSize::Tabloid,
        "super_b" | "superb" | "13x19" | "a3plus" => PaperSize::SuperB,
        "statement" | "half_letter" | "invoice" => PaperSize::Statement,
        "custom" => PaperSize::CustomMm {
            width_mm: custom_w.unwrap_or(210.0).clamp(50.0, 335.0),
            height_mm: custom_h.unwrap_or(297.0).clamp(50.0, 1200.0),
        },
        _ => PaperSize::A4,
    }
}

fn parse_fit(s: &str, dpi: u32) -> FitMode {
    match s.to_ascii_lowercase().as_str() {
        "fill" => FitMode::Fill,
        "actual" => FitMode::ActualSize {
            source_dpi: dpi.max(72),
        },
        _ => FitMode::Fit,
    }
}

fn parse_orientation(s: &str) -> Orientation {
    match s.to_ascii_lowercase().as_str() {
        "portrait" => Orientation::Portrait,
        "landscape" => Orientation::Landscape,
        _ => Orientation::Auto,
    }
}

fn parse_source_space(s: &str) -> SourceSpace {
    match s.to_ascii_lowercase().as_str() {
        "p3" | "display_p3" | "display-p3" => SourceSpace::DisplayP3,
        "srgb" => SourceSpace::Srgb,
        other => SourceSpace::CustomIcc(resolve_path(other)),
    }
}

fn parse_intent(s: &str) -> Intent {
    match s.to_ascii_lowercase().as_str() {
        "relative" | "relative_colorimetric" => Intent::RelativeColorimetric,
        "saturation" => Intent::Saturation,
        "absolute" | "absolute_colorimetric" => Intent::AbsoluteColorimetric,
        _ => Intent::Perceptual,
    }
}

fn parse_pdf_duplex(s: &str) -> PdfDuplex {
    match s.to_ascii_lowercase().as_str() {
        "long_edge" | "long-edge" => PdfDuplex::LongEdge,
        "short_edge" | "short-edge" => PdfDuplex::ShortEdge,
        _ => PdfDuplex::Off,
    }
}
fn is_ppd_grayscale(ppd: &HashMap<String, String>) -> bool {
    ppd.iter().any(|(k, v)| {
        let kl = k.to_ascii_lowercase();
        let vl = v.to_ascii_lowercase();
        (kl.contains("selectcolor") || kl.contains("colormodel"))
            && (vl.contains("gray") || vl.contains("mono") || vl.contains("black"))
    })
}

fn build_imposition_grid(
    cols: Option<u8>,
    rows: Option<u8>,
    gap_mm: Option<f64>,
    bleed_mm: Option<f64>,
    item_width_mm: Option<f64>,
    item_height_mm: Option<f64>,
    crop_marks: bool,
) -> ImpositionGrid {
    ImpositionGrid {
        cols: cols.unwrap_or(1).clamp(1, 40),
        rows: rows.unwrap_or(1).clamp(1, 40),
        gap_mm: gap_mm.unwrap_or(0.0).clamp(0.0, 40.0),
        bleed_mm: bleed_mm.unwrap_or(0.0).clamp(0.0, 15.0),
        item_width_mm: item_width_mm.filter(|v| v.is_finite() && *v >= 5.0),
        item_height_mm: item_height_mm.filter(|v| v.is_finite() && *v >= 5.0),
        crop_marks,
        ..Default::default()
    }
}
fn build_prepress_adjustments(
    brightness: i16,
    contrast: i16,
    gamma: Option<f32>,
    saturation: i16,
    auto_bleed: bool,
) -> PrepressAdjustments {
    PrepressAdjustments {
        brightness: brightness.clamp(-50, 50),
        contrast: contrast.clamp(-50, 50),
        gamma: gamma.unwrap_or(1.0).clamp(0.60, 1.60),
        saturation: saturation.clamp(-50, 50),
        auto_bleed,
    }
}
fn apply_reg_to_grid(
    mut grid: ImpositionGrid,
    target: Option<&str>,
    offset_x_mm: Option<f64>,
    offset_y_mm: Option<f64>,
    mirror_x: bool,
    rotate_180: bool,
    skip_marks: bool,
) -> ImpositionGrid {
    grid.reg_target = match target.unwrap_or("off").to_ascii_lowercase().as_str() {
        "even" | "even_pages" => RegistrationTarget::EvenPages,
        "all" | "all_pages" => RegistrationTarget::AllPages,
        _ => RegistrationTarget::Off,
    };
    grid.back_offset_x_mm = offset_x_mm
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
        .clamp(-10.0, 10.0);
    grid.back_offset_y_mm = offset_y_mm
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
        .clamp(-10.0, 10.0);
    grid.back_mirror_x = mirror_x;
    grid.back_rotate_180 = rotate_180;
    grid.back_skip_marks = skip_marks;
    grid
}
fn parse_impose_mode(raw: Option<&str>) -> ImposeMode {
    match raw.unwrap_or("step_repeat").to_ascii_lowercase().as_str() {
        "nup" | "n_up" => ImposeMode::Nup,
        "booklet" => ImposeMode::Booklet,
        _ => ImposeMode::StepRepeat,
    }
}

fn build_booklet_config(
    impose_mode: Option<&str>,
    binding: Option<&str>,
    creep_mm: Option<f64>,
    gutter_mm: Option<f64>,
    fold_marks: Option<bool>,
    crop_marks: bool,
) -> BookletConfig {
    BookletConfig {
        enabled: parse_impose_mode(impose_mode) == ImposeMode::Booklet,
        binding: match binding.unwrap_or("left").to_ascii_lowercase().as_str() {
            "right" => BookletBinding::Right,
            _ => BookletBinding::Left,
        },
        creep_mm: creep_mm
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .clamp(0.0, 5.0),
        gutter_mm: gutter_mm
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .clamp(0.0, 30.0),
        fold_marks: fold_marks.unwrap_or(true),
        crop_marks,
    }
}
fn sanitize_vdp(mut vdp: VdpConfig, impose_mode: ImposeMode) -> VdpConfig {
    if impose_mode != ImposeMode::StepRepeat {
        vdp.enabled = false;
    }
    if vdp.end_number < vdp.start_number {
        vdp.end_number = vdp.start_number;
    }
    vdp.pad_digits = vdp.pad_digits.clamp(1, 8);
    vdp.font_size_pt = if vdp.font_size_pt.is_finite() {
        vdp.font_size_pt.clamp(5.0, 72.0)
    } else {
        12.0
    };
    vdp.pos1_x_mm = if vdp.pos1_x_mm.is_finite() {
        vdp.pos1_x_mm.max(0.0)
    } else {
        14.0
    };
    vdp.pos1_y_mm = if vdp.pos1_y_mm.is_finite() {
        vdp.pos1_y_mm.max(0.0)
    } else {
        10.0
    };
    vdp.pos2_x_mm = if vdp.pos2_x_mm.is_finite() {
        vdp.pos2_x_mm.max(0.0)
    } else {
        48.0
    };
    vdp.pos2_y_mm = if vdp.pos2_y_mm.is_finite() {
        vdp.pos2_y_mm.max(0.0)
    } else {
        10.0
    };
    vdp.perf_line_x_mm = if vdp.perf_line_x_mm.is_finite() {
        vdp.perf_line_x_mm.max(1.0)
    } else {
        30.0
    };
    vdp
}
