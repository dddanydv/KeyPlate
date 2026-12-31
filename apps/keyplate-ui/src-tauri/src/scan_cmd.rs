use std::fs;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::{FilterType, resize, rotate90, rotate270};
use image::{ExtendedColorType, ImageEncoder};
use keyplate_core::{JobHistory, JobKind, JobRecord, JobStatus};
use keyplate_scan::{
    ScanColorMode, ScanFormat, ScanPaperSize, ScanRequest, ScanSource, ScannedPage,
    build_multipage_pdf_from_jpegs, discover_wsd, fetch_device_metadata, get_escl_capabilities,
    get_scanner_capabilities, probe_escl, scan_escl, scan_wsd, validate_scan_request,
};
use serde::{Deserialize, Serialize};

use crate::state::{find_printer, history_file_path, load_or_create_config};

#[derive(Debug, Clone)]
struct StoredScanPage {
    id: u64,
    dpi: u32,
    width_px: u32,
    height_px: u32,
    jpeg_bytes: Vec<u8>,
    preview_data_url: String,
}

#[derive(Default)]
struct ScanSessionState {
    next_id: u64,
    pages: Vec<StoredScanPage>,
}

static SCAN_SESSION: OnceLock<Mutex<ScanSessionState>> = OnceLock::new();

fn session_mutex() -> &'static Mutex<ScanSessionState> {
    SCAN_SESSION.get_or_init(|| Mutex::new(ScanSessionState::default()))
}

#[derive(Debug, Clone, Serialize)]
pub struct ScannerProbeDto {
    pub printer_name: String,
    pub ip: String,
    pub online: bool,
    pub discovered_via_wsd: bool,
    pub endpoint_url: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanPageDto {
    pub id: u64,
    pub index: usize,
    pub dpi: u32,
    pub width_px: u32,
    pub height_px: u32,
    pub size_bytes: usize,
    pub preview_data_url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanSessionSnapshot {
    pub pages: Vec<ScanPageDto>,
    pub total_bytes: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AcquireScanRequest {
    pub printer_id: Option<String>,
    pub source: String, // "platen" | "adf" | "adf_duplex"
    pub dpi: u32,
    pub color: String, // "color" | "grayscale" | "bw"
    pub paper: String, // "a4" | "a3" | "a5" | "letter" | "auto"
    pub brightness: i32,
    pub contrast: i32,
    #[serde(default)]
    pub replace_session: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExportScanRequest {
    pub printer_id: Option<String>,
    pub format: String, // "pdf" | "jpeg" | "png"
    pub export_path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportScanResponse {
    pub format: String,
    pub pages_count: usize,
    pub saved_files: Vec<String>,
    pub total_bytes: usize,
    pub message: String,
}

fn build_snapshot(state: &ScanSessionState) -> ScanSessionSnapshot {
    let total_bytes = state.pages.iter().map(|p| p.jpeg_bytes.len()).sum();
    let pages = state
        .pages
        .iter()
        .enumerate()
        .map(|(idx, p)| ScanPageDto {
            id: p.id,
            index: idx + 1,
            dpi: p.dpi,
            width_px: p.width_px,
            height_px: p.height_px,
            size_bytes: p.jpeg_bytes.len(),
            preview_data_url: p.preview_data_url.clone(),
        })
        .collect();
    ScanSessionSnapshot { pages, total_bytes }
}

async fn resolve_wsd_endpoint(ip: &str) -> (String, String, bool) {
    if let Ok(ip_addr) = ip.parse::<IpAddr>()
        && let Ok(matches) = discover_wsd(Some(ip_addr), Duration::from_secs(3)).await
    {
        for m in matches {
            for xaddr in &m.xaddrs {
                if !xaddr.starts_with("http://") {
                    continue;
                }
                if let Ok(info) = fetch_device_metadata(xaddr, m.endpoint_ref.as_deref()).await
                    && let Some(scan_url) = info.scan_service_url
                {
                    return (scan_url, info.wsa_namespace, true);
                }
            }
        }
    }

    (
        format!("http://{ip}:8080/ScannerService"),
        "http://schemas.xmlsoap.org/ws/2004/08/addressing".to_string(),
        false,
    )
}

#[tauri::command]
pub async fn probe_wsd_scanner(printer_id: Option<String>) -> Result<ScannerProbeDto, String> {
    let cfg = load_or_create_config();
    let printer = find_printer(&cfg, printer_id.as_deref())?;

    if let Some(escl_base) = probe_escl(&printer.ip).await
        && let Ok(caps) = get_escl_capabilities(&escl_base).await
    {
        let label = caps
            .scanner_name
            .unwrap_or_else(|| "eSCL / AirScan".to_string());
        return Ok(ScannerProbeDto {
            printer_name: printer.name,
            ip: printer.ip,
            online: true,
            discovered_via_wsd: false,
            endpoint_url: escl_base,
            message: format!("Scanner eSCL / AirScan pronto ({label})"),
        });
    }

    let (scan_url, wsa_ns, discovered) = resolve_wsd_endpoint(&printer.ip).await;

    match get_scanner_capabilities(&scan_url, &wsa_ns).await {
        Ok(_) => Ok(ScannerProbeDto {
            printer_name: printer.name,
            ip: printer.ip,
            online: true,
            discovered_via_wsd: discovered,
            endpoint_url: scan_url,
            message: if discovered {
                "Scanner WSD-Scan rilevato e pronto".to_string()
            } else {
                "Endpoint WSD-Scan raggiungibile su porta 8080".to_string()
            },
        }),
        Err(e) => Ok(ScannerProbeDto {
            printer_name: printer.name,
            ip: printer.ip,
            online: false,
            discovered_via_wsd: discovered,
            endpoint_url: scan_url,
            message: format!("Scanner WSD non raggiungibile: {e}"),
        }),
    }
}

#[tauri::command]
pub fn get_scan_session() -> ScanSessionSnapshot {
    let guard = session_mutex().lock().unwrap_or_else(|e| e.into_inner());
    build_snapshot(&guard)
}

#[tauri::command]
pub async fn acquire_scan_pages(req: AcquireScanRequest) -> Result<ScanSessionSnapshot, String> {
    let cfg = load_or_create_config();
    let printer = find_printer(&cfg, req.printer_id.as_deref())?;

    let source = parse_source(&req.source);
    let color = parse_color(&req.color);
    let paper = parse_paper(&req.paper);
    let dpi = req.dpi.clamp(75, 600);

    let scan_req = ScanRequest {
        source,
        dpi,
        color,
        format: if matches!(color, ScanColorMode::BlackAndWhite) {
            ScanFormat::Tiff
        } else {
            ScanFormat::Jpeg
        },
        paper,
        brightness: req.brightness.clamp(-1000, 1000),
        contrast: req.contrast.clamp(-1000, 1000),
    };

    let raw_pages = if let Some(escl_base) = probe_escl(&printer.ip).await {
        scan_escl(&escl_base, &scan_req)
            .await
            .map_err(|e| e.to_string())?
    } else {
        let (scan_url, wsa_ns, _) = resolve_wsd_endpoint(&printer.ip).await;
        let caps = get_scanner_capabilities(&scan_url, &wsa_ns).await.ok();
        validate_scan_request(&scan_req, caps.as_ref()).map_err(|e| e.to_string())?;
        scan_wsd(&scan_url, &wsa_ns, &scan_req)
            .await
            .map_err(|e| e.to_string())?
    };

    if raw_pages.is_empty() {
        return Err("nessuna pagina acquisita dallo scanner".to_string());
    }

    let processed = tokio::task::spawn_blocking(move || -> Result<Vec<StoredScanPage>, String> {
        let mut out = Vec::with_capacity(raw_pages.len());
        for page in raw_pages {
            out.push(process_raw_page(page.bytes, dpi)?);
        }
        Ok(out)
    })
    .await
    .map_err(|e| format!("errore elaborazione pagine acquisite: {e}"))??;

    let mut guard = session_mutex().lock().unwrap_or_else(|e| e.into_inner());
    if req.replace_session {
        guard.pages.clear();
    }
    for mut page in processed {
        guard.next_id += 1;
        page.id = guard.next_id;
        guard.pages.push(page);
    }

    Ok(build_snapshot(&guard))
}

#[tauri::command]
pub async fn rotate_scan_page(
    page_id: u64,
    clockwise: bool,
) -> Result<ScanSessionSnapshot, String> {
    let raw_pair = {
        let guard = session_mutex().lock().unwrap_or_else(|e| e.into_inner());
        guard
            .pages
            .iter()
            .find(|p| p.id == page_id)
            .map(|p| (p.jpeg_bytes.clone(), p.dpi))
    };

    let Some((bytes, dpi)) = raw_pair else {
        return Err("pagina non trovata nella sessione".to_string());
    };

    let updated = tokio::task::spawn_blocking(move || -> Result<StoredScanPage, String> {
        let rgb = image::load_from_memory(&bytes)
            .map_err(|e| format!("errore decodifica pagina: {e}"))?
            .to_rgb8();
        let rotated = if clockwise {
            rotate90(&rgb)
        } else {
            rotate270(&rgb)
        };
        let (w, h) = rotated.dimensions();

        let mut jpeg_bytes = Vec::with_capacity(bytes.len());
        JpegEncoder::new_with_quality(&mut jpeg_bytes, 92)
            .write_image(rotated.as_raw(), w, h, ExtendedColorType::Rgb8)
            .map_err(|e| format!("errore codifica JPEG ruotato: {e}"))?;

        let preview_data_url = encode_preview_from_rgb(&rotated)?;
        Ok(StoredScanPage {
            id: page_id,
            dpi,
            width_px: w,
            height_px: h,
            jpeg_bytes,
            preview_data_url,
        })
    })
    .await
    .map_err(|e| format!("errore thread rotazione: {e}"))??;

    let mut guard = session_mutex().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(slot) = guard.pages.iter_mut().find(|p| p.id == page_id) {
        *slot = updated;
    }
    Ok(build_snapshot(&guard))
}

#[tauri::command]
pub fn reorder_scan_page(page_id: u64, delta: i32) -> ScanSessionSnapshot {
    let mut guard = session_mutex().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(idx) = guard.pages.iter().position(|p| p.id == page_id) {
        let target = (idx as isize + delta as isize)
            .clamp(0, guard.pages.len().saturating_sub(1) as isize) as usize;
        if target != idx {
            let item = guard.pages.remove(idx);
            guard.pages.insert(target, item);
        }
    }
    build_snapshot(&guard)
}

#[tauri::command]
pub fn delete_scan_page(page_id: u64) -> ScanSessionSnapshot {
    let mut guard = session_mutex().lock().unwrap_or_else(|e| e.into_inner());
    guard.pages.retain(|p| p.id != page_id);
    build_snapshot(&guard)
}

#[tauri::command]
pub fn clear_scan_session() -> ScanSessionSnapshot {
    let mut guard = session_mutex().lock().unwrap_or_else(|e| e.into_inner());
    guard.pages.clear();
    build_snapshot(&guard)
}

#[tauri::command]
pub async fn export_scan_session(req: ExportScanRequest) -> Result<ExportScanResponse, String> {
    let cfg = load_or_create_config();
    let printer = find_printer(&cfg, req.printer_id.as_deref())?;

    let pages_snapshot: Vec<StoredScanPage> = {
        let guard = session_mutex().lock().unwrap_or_else(|e| e.into_inner());
        if guard.pages.is_empty() {
            return Err("nessuna pagina nella sessione da esportare".to_string());
        }
        guard.pages.clone()
    };

    let format = req.format.to_ascii_lowercase();
    let out_base = PathBuf::from(&req.export_path);
    let pages_count = pages_snapshot.len();
    let first_dpi = pages_snapshot[0].dpi;

    let (saved_files, total_bytes) =
        tokio::task::spawn_blocking(move || -> Result<(Vec<String>, usize), String> {
            let mut saved = Vec::new();
            let mut total = 0usize;

            if format == "pdf" {
                let scanned: Vec<ScannedPage> = pages_snapshot
                    .into_iter()
                    .enumerate()
                    .map(|(i, p)| ScannedPage {
                        index: i + 1,
                        extension: "jpg".to_string(),
                        bytes: p.jpeg_bytes,
                    })
                    .collect();
                let pdf_bytes = build_multipage_pdf_from_jpegs(&scanned, first_dpi)
                    .map_err(|e| format!("errore generazione PDF multipagina: {e}"))?;
                let mut target = out_base;
                if !target
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
                {
                    target.set_extension("pdf");
                }
                fs::write(&target, &pdf_bytes)
                    .map_err(|e| format!("errore salvataggio PDF: {e}"))?;
                total = pdf_bytes.len();
                saved.push(target.display().to_string());
            } else {
                let ext = if format == "png" { "png" } else { "jpg" };
                let parent = out_base.parent().map(PathBuf::from).unwrap_or_default();
                let stem = out_base
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("scansione");

                for (idx, p) in pages_snapshot.iter().enumerate() {
                    let file_name = if pages_count == 1 {
                        format!("{stem}.{ext}")
                    } else {
                        format!("{stem}_pag{:02}.{ext}", idx + 1)
                    };
                    let target = if parent.as_os_str().is_empty() {
                        PathBuf::from(file_name)
                    } else {
                        parent.join(file_name)
                    };

                    let bytes_to_write = if ext == "png" {
                        let rgb = image::load_from_memory(&p.jpeg_bytes)
                            .map_err(|e| format!("errore decodifica pagina: {e}"))?
                            .to_rgb8();
                        let (w, h) = rgb.dimensions();
                        let mut png_bytes = Vec::new();
                        PngEncoder::new(&mut png_bytes)
                            .write_image(rgb.as_raw(), w, h, ExtendedColorType::Rgb8)
                            .map_err(|e| format!("errore codifica PNG: {e}"))?;
                        png_bytes
                    } else {
                        p.jpeg_bytes.clone()
                    };

                    fs::write(&target, &bytes_to_write)
                        .map_err(|e| format!("errore salvataggio {}: {e}", target.display()))?;
                    total += bytes_to_write.len();
                    saved.push(target.display().to_string());
                }
            }

            Ok((saved, total))
        })
        .await
        .map_err(|e| format!("errore thread esportazione: {e}"))??;

    let _ = JobHistory::append_to_file(
        &history_file_path(),
        JobRecord {
            timestamp_unix: keyplate_core::history::now_unix_secs(),
            printer_id: printer.id.clone(),
            kind: JobKind::Scan,
            preset_id: "ui-scan".to_string(),
            target: saved_files.first().cloned().unwrap_or_default(),
            summary: format!("{pages_count} pag., {first_dpi} DPI ({})", req.format),
            bytes: total_bytes,
            status: JobStatus::Completed,
        },
    );

    let message = if saved_files.len() == 1 {
        format!(
            "Salvato {} ({} KB)",
            saved_files[0],
            (total_bytes / 1024).max(1)
        )
    } else {
        format!(
            "Salvate {} pagine ({} KB totali)",
            saved_files.len(),
            (total_bytes / 1024).max(1)
        )
    };

    Ok(ExportScanResponse {
        format: req.format,
        pages_count,
        saved_files,
        total_bytes,
        message,
    })
}

fn process_raw_page(raw_bytes: Vec<u8>, dpi: u32) -> Result<StoredScanPage, String> {
    let is_jpeg = raw_bytes.len() >= 3 && raw_bytes[0] == 0xFF && raw_bytes[1] == 0xD8;
    let rgb = image::load_from_memory(&raw_bytes)
        .map_err(|e| format!("errore decodifica immagine dallo scanner: {e}"))?
        .to_rgb8();
    let (w, h) = rgb.dimensions();

    let jpeg_bytes = if is_jpeg {
        raw_bytes
    } else {
        let mut buf = Vec::new();
        JpegEncoder::new_with_quality(&mut buf, 92)
            .write_image(rgb.as_raw(), w, h, ExtendedColorType::Rgb8)
            .map_err(|e| format!("errore conversione pagina in JPEG: {e}"))?;
        buf
    };

    let preview_data_url = encode_preview_from_rgb(&rgb)?;
    Ok(StoredScanPage {
        id: 0,
        dpi,
        width_px: w,
        height_px: h,
        jpeg_bytes,
        preview_data_url,
    })
}

fn encode_preview_from_rgb(rgb: &image::RgbImage) -> Result<String, String> {
    let (w, h) = rgb.dimensions();
    let max_side = w.max(h);
    let preview_img;
    let src = if max_side > 1100 {
        let scale = 1100.0 / max_side as f64;
        let nw = ((w as f64 * scale).round() as u32).max(1);
        let nh = ((h as f64 * scale).round() as u32).max(1);
        preview_img = resize(rgb, nw, nh, FilterType::Triangle);
        &preview_img
    } else {
        rgb
    };
    let (pw, ph) = src.dimensions();
    let mut jpg = Vec::with_capacity((pw as usize * ph as usize) / 4);
    JpegEncoder::new_with_quality(&mut jpg, 84)
        .write_image(src.as_raw(), pw, ph, ExtendedColorType::Rgb8)
        .map_err(|e| format!("errore generazione anteprima scansione: {e}"))?;

    Ok(format!("data:image/jpeg;base64,{}", encode_base64(&jpg)))
}

fn parse_source(s: &str) -> ScanSource {
    match s.to_ascii_lowercase().as_str() {
        "adf" => ScanSource::Adf,
        "adf_duplex" | "duplex" => ScanSource::AdfDuplex,
        _ => ScanSource::Platen,
    }
}

fn parse_color(s: &str) -> ScanColorMode {
    match s.to_ascii_lowercase().as_str() {
        "grayscale" | "gray" => ScanColorMode::Grayscale,
        "bw" | "black_and_white" | "mono" => ScanColorMode::BlackAndWhite,
        _ => ScanColorMode::Color,
    }
}

fn parse_paper(s: &str) -> ScanPaperSize {
    match s.to_ascii_lowercase().as_str() {
        "a3" => ScanPaperSize::A3,
        "a5" => ScanPaperSize::A5,
        "letter" => ScanPaperSize::Letter,
        "auto" => ScanPaperSize::Auto,
        _ => ScanPaperSize::A4,
    }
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
