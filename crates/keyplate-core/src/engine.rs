use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use keyplate_color::{CmykStats, ColorPipelineConfig, SourceSpace};
use keyplate_doc::{
    PdfColorMode, PdfDirectOptions, PdfInfo, PrintImageOptions, build_pdf_direct_job,
    inspect_pdf_file, prepare_image_postscript,
};
use keyplate_job::{build_ppd_setup, wrap_postscript_job};
use keyplate_net::{PrinterTelemetry, fetch_printer_telemetry, send_raw_job};
use keyplate_ppd::parse_ppd_file;
use keyplate_scan::{
    ScanColorMode, ScanFormat, ScanRequest, build_multipage_pdf_from_jpegs, discover_wsd,
    fetch_device_metadata, get_scanner_capabilities, scan_wsd, validate_scan_request,
};
use tracing::info;

use crate::config::{KeyplateConfig, PrintPreset, PrinterProfile, ScanPreset};
use crate::error::CoreError;
use crate::history::{JobHistory, JobKind, JobRecord, JobStatus, now_unix_secs};

#[derive(Debug, Clone)]
pub struct PrintImageReport {
    pub printer_name: String,
    pub preset_label: String,
    pub source_dims: (u32, u32),
    pub printed_dims: (u32, u32),
    pub rotated_90: bool,
    pub color_stats: CmykStats,
    pub job_bytes: usize,
    pub compressed_cmyk_bytes: usize,
    pub sent_to_printer: bool,
}

#[derive(Debug, Clone)]
pub struct PrintPdfReport {
    pub printer_name: String,
    pub preset_label: String,
    pub pdf_info: PdfInfo,
    pub job_bytes: usize,
    pub sent_to_printer: bool,
}

#[derive(Debug, Clone)]
pub struct ScanReport {
    pub printer_name: String,
    pub preset_label: String,
    pub pages_count: usize,
    pub saved_files: Vec<PathBuf>,
    pub total_bytes: usize,
}

pub struct KeyplateEngine {
    config: KeyplateConfig,
    history_path: Option<PathBuf>,
}

impl KeyplateEngine {
    pub fn new(config: KeyplateConfig, history_path: Option<PathBuf>) -> Self {
        Self {
            config,
            history_path,
        }
    }

    pub fn from_config_file(
        config_path: &Path,
        history_path: Option<PathBuf>,
    ) -> Result<Self, CoreError> {
        let config = KeyplateConfig::load(config_path)?;
        Ok(Self::new(config, history_path))
    }

    pub fn config(&self) -> &KeyplateConfig {
        &self.config
    }

    pub fn resolve_printer(&self, printer_id: Option<&str>) -> Result<&PrinterProfile, CoreError> {
        let target = printer_id.unwrap_or(&self.config.default_printer);
        self.config
            .printers
            .iter()
            .find(|p| p.id == target)
            .ok_or_else(|| CoreError::Config(format!("stampante '{target}' non trovata")))
    }

    pub fn resolve_print_preset(&self, preset_id: &str) -> Result<&PrintPreset, CoreError> {
        self.config
            .print_presets
            .iter()
            .find(|p| p.id == preset_id)
            .ok_or_else(|| CoreError::Config(format!("preset stampa '{preset_id}' non trovato")))
    }

    pub fn resolve_scan_preset(&self, preset_id: &str) -> Result<&ScanPreset, CoreError> {
        self.config
            .scan_presets
            .iter()
            .find(|p| p.id == preset_id)
            .ok_or_else(|| CoreError::Config(format!("preset scansione '{preset_id}' non trovato")))
    }

    pub async fn printer_status(
        &self,
        printer_id: Option<&str>,
    ) -> Result<PrinterTelemetry, CoreError> {
        let printer = self.resolve_printer(printer_id)?;
        info!(printer = %printer.id, ip = %printer.ip, "Interrogazione telemetria SNMP");
        fetch_printer_telemetry(&printer.ip, &printer.snmp_community, Duration::from_secs(4))
            .await
            .map_err(|e| CoreError::Network(e.to_string()))
    }

    pub async fn print_image_with_preset(
        &self,
        input: &Path,
        printer_id: Option<&str>,
        preset_id: &str,
        copies: u32,
        dry_run: bool,
        out_job: Option<&Path>,
    ) -> Result<PrintImageReport, CoreError> {
        let printer = self.resolve_printer(printer_id)?.clone();
        let preset = self.resolve_print_preset(preset_id)?.clone();

        info!(
            printer = %printer.id,
            preset = %preset.id,
            file = %input.display(),
            dry_run,
            "Preparazione job stampa immagine"
        );

        let ppd_doc =
            parse_ppd_file(&printer.ppd_path).map_err(|e| CoreError::Ppd(e.to_string()))?;

        let mut selected: HashMap<String, String> = HashMap::new();
        if let Some(kw) = preset.paper.ppd_keyword() {
            selected.insert("PageSize".to_string(), kw.to_string());
        }
        for (k, v) in &preset.ppd_options {
            selected.insert(k.clone(), v.clone());
        }

        let built = build_ppd_setup(&ppd_doc, &selected, false)
            .map_err(|e| CoreError::Job(e.to_string()))?;

        let cmyk_icc = preset
            .cmyk_icc
            .clone()
            .or_else(|| printer.default_cmyk_icc.clone())
            .filter(|p| p.exists());

        let print_opts = PrintImageOptions {
            paper: preset.paper,
            fit: preset.fit,
            orientation: preset.orientation,
            margin_mm: preset.margin_mm,
            copies: copies.max(1),
            max_dpi: preset.max_dpi,
            color: ColorPipelineConfig {
                source_space: SourceSpace::Srgb,
                dest_cmyk_icc: cmyk_icc,
                intent: preset.intent,
                preserve_pure_black: true,
                preserve_pure_gray: preset.pure_gray,
                max_ink_limit_pct: Some(preset.tac_limit_pct),
            },
            ..Default::default()
        };

        let prepared = prepare_image_postscript(input, &built.setup_ps, &print_opts)?;
        let title = input
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Keyplate Image");
        let job_bytes = wrap_postscript_job(title, &prepared.ps_bytes);

        if let Some(out_path) = out_job {
            std::fs::write(out_path, &job_bytes)?;
        }

        let sent_to_printer = if dry_run {
            false
        } else {
            send_raw_job(&printer.ip, printer.raw_port, &job_bytes)
                .await
                .map_err(|e| CoreError::Network(e.to_string()))?;
            true
        };

        self.record_history(JobRecord {
            timestamp_unix: now_unix_secs(),
            printer_id: printer.id.clone(),
            kind: JobKind::PrintImage,
            preset_id: preset.id.clone(),
            target: input.display().to_string(),
            summary: format!(
                "{}x{}px, TAC max {:.1}%, {} copie",
                prepared.printed_width,
                prepared.printed_height,
                prepared.color_stats.max_tac_pct,
                copies.max(1)
            ),
            bytes: job_bytes.len(),
            status: if sent_to_printer {
                JobStatus::Completed
            } else {
                JobStatus::DryRun
            },
        });

        Ok(PrintImageReport {
            printer_name: printer.name,
            preset_label: preset.label,
            source_dims: (prepared.source_width, prepared.source_height),
            printed_dims: (prepared.printed_width, prepared.printed_height),
            rotated_90: prepared.rotated_90,
            color_stats: prepared.color_stats,
            job_bytes: job_bytes.len(),
            compressed_cmyk_bytes: prepared.compressed_cmyk_bytes,
            sent_to_printer,
        })
    }

    pub async fn print_pdf_with_preset(
        &self,
        input: &Path,
        printer_id: Option<&str>,
        preset_id: &str,
        copies: u32,
        dry_run: bool,
        out_job: Option<&Path>,
    ) -> Result<PrintPdfReport, CoreError> {
        let printer = self.resolve_printer(printer_id)?.clone();
        let preset = self.resolve_print_preset(preset_id)?.clone();

        info!(
            printer = %printer.id,
            preset = %preset.id,
            file = %input.display(),
            dry_run,
            "Preparazione job PDF Direct"
        );

        let (pdf_bytes, pdf_info) = inspect_pdf_file(input)?;
        let mut opts = PdfDirectOptions {
            copies: copies.max(1),
            duplex: preset.pdf_duplex,
            color: if preset.pdf_grayscale {
                PdfColorMode::Grayscale
            } else {
                PdfColorMode::Color
            },
            job_name: input
                .file_name()
                .and_then(|s| s.to_str())
                .map(str::to_string),
            ..Default::default()
        };
        opts.apply_ppd_options(preset.paper.ppd_keyword(), &preset.ppd_options);
        let job_bytes = build_pdf_direct_job(&pdf_bytes, &opts)?;

        if let Some(out_path) = out_job {
            std::fs::write(out_path, &job_bytes)?;
        }

        let sent_to_printer = if dry_run {
            false
        } else {
            send_raw_job(&printer.ip, printer.raw_port, &job_bytes)
                .await
                .map_err(|e| CoreError::Network(e.to_string()))?;
            true
        };

        self.record_history(JobRecord {
            timestamp_unix: now_unix_secs(),
            printer_id: printer.id.clone(),
            kind: JobKind::PrintPdf,
            preset_id: preset.id.clone(),
            target: input.display().to_string(),
            summary: format!("{} pag., {} copie", pdf_info.page_count, copies.max(1)),
            bytes: job_bytes.len(),
            status: if sent_to_printer {
                JobStatus::Completed
            } else {
                JobStatus::DryRun
            },
        });

        Ok(PrintPdfReport {
            printer_name: printer.name,
            preset_label: preset.label,
            pdf_info,
            job_bytes: job_bytes.len(),
            sent_to_printer,
        })
    }

    pub async fn scan_with_preset(
        &self,
        printer_id: Option<&str>,
        preset_id: &str,
        out_base: &Path,
    ) -> Result<ScanReport, CoreError> {
        let printer = self.resolve_printer(printer_id)?.clone();
        let preset = self.resolve_scan_preset(preset_id)?.clone();

        if preset.merge_pdf && matches!(preset.color, ScanColorMode::BlackAndWhite) {
            return Err(CoreError::Config(
                "merge_pdf non è compatibile con BlackAndWhite 1-bit".to_string(),
            ));
        }

        let ip_addr: IpAddr = printer
            .ip
            .parse()
            .map_err(|e| CoreError::Config(format!("IP '{}' non valido: {e}", printer.ip)))?;

        info!(printer = %printer.id, preset = %preset.id, "Ricerca endpoint WSD-Scan");
        let mut target_endpoint = None;
        if let Ok(matches) = discover_wsd(Some(ip_addr), Duration::from_secs(3)).await {
            for m in matches {
                for xaddr in &m.xaddrs {
                    if !xaddr.starts_with("http://") {
                        continue;
                    }
                    if let Ok(info) = fetch_device_metadata(xaddr, m.endpoint_ref.as_deref()).await
                        && let Some(scan_url) = info.scan_service_url
                    {
                        target_endpoint = Some((scan_url, info.wsa_namespace));
                        break;
                    }
                }
                if target_endpoint.is_some() {
                    break;
                }
            }
        }

        let (scan_url, wsa_ns) = target_endpoint.unwrap_or_else(|| {
            (
                format!("http://{}:8080/ScannerService", printer.ip),
                "http://schemas.xmlsoap.org/ws/2004/08/addressing".to_string(),
            )
        });

        let caps = get_scanner_capabilities(&scan_url, &wsa_ns).await.ok();
        let req = ScanRequest {
            source: preset.source,
            dpi: preset.dpi,
            color: preset.color,
            format: if preset.merge_pdf {
                ScanFormat::Jpeg
            } else {
                preset.format
            },
            paper: preset.paper,
            brightness: preset.brightness,
            contrast: preset.contrast,
        };
        validate_scan_request(&req, caps.as_ref())?;

        let pages = scan_wsd(&scan_url, &wsa_ns, &req).await?;
        let parent = out_base.parent().map(PathBuf::from).unwrap_or_default();
        let stem = out_base
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("scansione");

        let mut saved_files = Vec::new();
        let mut total_bytes = 0usize;

        if preset.merge_pdf {
            let pdf_bytes = build_multipage_pdf_from_jpegs(&pages, preset.dpi)?;
            let path = join_out(&parent, format!("{stem}.pdf"));
            std::fs::write(&path, &pdf_bytes)?;
            total_bytes = pdf_bytes.len();
            saved_files.push(path);
        } else {
            let total = pages.len();
            for (i, page) in pages.iter().enumerate() {
                let filename = if total == 1 {
                    format!("{stem}.{}", page.extension)
                } else {
                    format!("{stem}_pag{:02}.{}", i + 1, page.extension)
                };
                let path = join_out(&parent, filename);
                std::fs::write(&path, &page.bytes)?;
                total_bytes += page.bytes.len();
                saved_files.push(path);
            }
        }

        self.record_history(JobRecord {
            timestamp_unix: now_unix_secs(),
            printer_id: printer.id.clone(),
            kind: JobKind::Scan,
            preset_id: preset.id.clone(),
            target: out_base.display().to_string(),
            summary: format!("{} pag., {} DPI", pages.len(), preset.dpi),
            bytes: total_bytes,
            status: JobStatus::Completed,
        });

        Ok(ScanReport {
            printer_name: printer.name,
            preset_label: preset.label,
            pages_count: pages.len(),
            saved_files,
            total_bytes,
        })
    }

    fn record_history(&self, record: JobRecord) {
        if let Some(ref path) = self.history_path {
            let _ = JobHistory::append_to_file(path, record);
        }
    }
}

fn join_out(parent: &Path, filename: String) -> PathBuf {
    if parent.as_os_str().is_empty() {
        PathBuf::from(filename)
    } else {
        parent.join(filename)
    }
}
