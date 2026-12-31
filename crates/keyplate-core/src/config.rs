use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use keyplate_color::Intent;
use keyplate_doc::{FitMode, Orientation, PaperSize, PdfDuplex};
use keyplate_scan::{ScanColorMode, ScanFormat, ScanPaperSize, ScanSource};
use serde::{Deserialize, Serialize};

use crate::error::CoreError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrinterProtocol {
    #[default]
    Raw9100,
    Ipp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterProfile {
    pub id: String,
    pub name: String,
    pub ip: String,
    #[serde(default)]
    pub protocol: PrinterProtocol,
    #[serde(default = "default_raw_port")]
    pub raw_port: u16,
    #[serde(default = "default_ipp_port")]
    pub ipp_port: u16,
    #[serde(default = "default_ipp_path")]
    pub ipp_path: String,
    #[serde(default = "default_snmp_community")]
    pub snmp_community: String,
    #[serde(default)]
    pub ppd_path: PathBuf,
    #[serde(default)]
    pub default_cmyk_icc: Option<PathBuf>,
    #[serde(default)]
    pub model_profile: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrintPreset {
    pub id: String,
    pub label: String,
    #[serde(default = "default_paper")]
    pub paper: PaperSize,
    #[serde(default)]
    pub fit: FitMode,
    #[serde(default)]
    pub orientation: Orientation,
    #[serde(default = "default_margin_mm")]
    pub margin_mm: f64,
    #[serde(default = "default_max_dpi")]
    pub max_dpi: u32,
    #[serde(default)]
    pub cmyk_icc: Option<PathBuf>,
    #[serde(default)]
    pub intent: Intent,
    #[serde(default)]
    pub pure_gray: bool,
    #[serde(default = "default_tac_limit")]
    pub tac_limit_pct: u16,
    #[serde(default)]
    pub ppd_options: BTreeMap<String, String>,
    #[serde(default)]
    pub pdf_duplex: PdfDuplex,
    #[serde(default)]
    pub pdf_grayscale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanPreset {
    pub id: String,
    pub label: String,
    pub source: ScanSource,
    #[serde(default = "default_scan_dpi")]
    pub dpi: u32,
    pub color: ScanColorMode,
    pub format: ScanFormat,
    pub paper: ScanPaperSize,
    #[serde(default)]
    pub brightness: i32,
    #[serde(default)]
    pub contrast: i32,
    #[serde(default)]
    pub merge_pdf: bool,
}

/// Accessori fisici opzionali installati sulla stampante (tutti disattivi di default).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstalledAccessories {
    pub finisher: bool,
    pub punch_unit: bool,
    pub saddle_kit: bool,
    pub cover_inserter: bool,
    pub lct_tray: bool,
    pub hard_disk: bool,
}

/// Taratura meccanica del registro Fronte/Retro salvata per singola stampante (mm).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DuplexCalibration {
    pub back_offset_x_mm: f64,
    pub back_offset_y_mm: f64,
    pub back_mirror_x: bool,
    pub back_rotate_180: bool,
    pub back_skip_marks: bool,
}

/// Configurazione connessione allo spooler di rete (coda multidispositivo).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SpoolerConfig {
    pub enabled: bool,
    pub url: String,
    pub token: String,
    pub origin_name: String,
}

impl Default for SpoolerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            url: "http://127.0.0.1:8740".to_string(),
            token: String::new(),
            origin_name: String::new(),
        }
    }
}

/// Tipologia di carta personalizzata creata dall'utente per l'Assistente Carta.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomPaperSpec {
    pub id: String,
    pub name: String,
    pub short_name: String,
    #[serde(default)]
    pub examples: String,
    pub weights_gsm: Vec<u16>,
    pub default_weight_gsm: u16,
    pub icc_kind: String,
    pub default_intent: String,
    pub quality_profile: String,
    pub tac_pct: u16,
    pub pure_gray_default: bool,
    pub glossy_mode: bool,
    pub force_bypass: bool,
    pub allow_duplex: bool,
    pub risk: String,
    #[serde(default)]
    pub tray_tip: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub machine_notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyplateConfig {
    pub default_printer: String,
    #[serde(default)]
    pub printers: Vec<PrinterProfile>,
    #[serde(default)]
    pub print_presets: Vec<PrintPreset>,
    #[serde(default)]
    pub scan_presets: Vec<ScanPreset>,
    /// Alias umani locali per gli slot carta PPD (es. "Custom11" -> "Fedrigoni 280g Martellata")
    #[serde(default)]
    pub media_aliases: BTreeMap<String, String>,
    /// Carte personalizzate aggiunte dall'utente
    #[serde(default)]
    pub custom_papers: Vec<CustomPaperSpec>,
    /// Accessori hardware opzionali realmente installati
    #[serde(default)]
    pub accessories: InstalledAccessories,
    /// Taratura registro Fronte/Retro salvata per ID stampante
    #[serde(default)]
    pub duplex_calibrations: BTreeMap<String, DuplexCalibration>,
    /// Spooler di rete condiviso (opzionale)
    #[serde(default)]
    pub spooler: SpoolerConfig,
}

impl KeyplateConfig {
    /// Carica un file di configurazione `keyplate.toml` da disco.
    pub fn load(path: &Path) -> Result<Self, CoreError> {
        let content = fs::read_to_string(path)?;
        let cfg: Self = toml::from_str(&content)?;
        Ok(cfg)
    }

    /// Salva la configurazione in formato TOML leggibile.
    pub fn save(&self, path: &Path) -> Result<(), CoreError> {
        let text = toml::to_string_pretty(self)?;
        fs::write(path, text)?;
        Ok(())
    }

    /// Genera una configurazione iniziale completa per la Konica Minolta bizhub C224e.
    pub fn bizhub_c224e_starter() -> Self {
        let fogra39 = PathBuf::from(r"C:\Windows\System32\spool\drivers\color\CoatedFOGRA39.icc");
        let fogra29 = PathBuf::from(r"C:\Windows\System32\spool\drivers\color\UncoatedFOGRA29.icc");

        let mut photo_opts = BTreeMap::new();
        photo_opts.insert("MediaType".to_string(), "Thick1".to_string());

        let mut plain_opts = BTreeMap::new();
        plain_opts.insert("MediaType".to_string(), "Plain".to_string());

        Self {
            default_printer: "c224e".to_string(),
            printers: vec![PrinterProfile {
                id: "c224e".to_string(),
                name: "Konica Minolta bizhub C224e".to_string(),
                ip: "192.168.1.252".to_string(),
                protocol: PrinterProtocol::Raw9100,
                raw_port: 9100,
                ipp_port: 631,
                ipp_path: "/ipp/print".to_string(),
                snmp_community: "public".to_string(),
                ppd_path: PathBuf::from("tests/fixtures/bizhub-c224e.ppd"),
                default_cmyk_icc: Some(fogra39.clone()),
                model_profile: Some("konica-minolta/bizhub-c224e".to_string()),
            }],
            print_presets: vec![
                PrintPreset {
                    id: "foto-patinata".to_string(),
                    label: "Foto Patinata A4 (FOGRA39, Percettivo, TAC 300%)".to_string(),
                    paper: PaperSize::A4,
                    fit: FitMode::Fit,
                    orientation: Orientation::Auto,
                    margin_mm: 5.0,
                    max_dpi: 300,
                    cmyk_icc: Some(fogra39),
                    intent: Intent::Perceptual,
                    pure_gray: false,
                    tac_limit_pct: 300,
                    ppd_options: photo_opts,
                    pdf_duplex: PdfDuplex::Off,
                    pdf_grayscale: false,
                },
                PrintPreset {
                    id: "carta-normale".to_string(),
                    label: "Grafica Carta Normale A4 (FOGRA29, Grigi K puro)".to_string(),
                    paper: PaperSize::A4,
                    fit: FitMode::Fit,
                    orientation: Orientation::Auto,
                    margin_mm: 6.0,
                    max_dpi: 300,
                    cmyk_icc: Some(fogra29),
                    intent: Intent::RelativeColorimetric,
                    pure_gray: true,
                    tac_limit_pct: 280,
                    ppd_options: plain_opts,
                    pdf_duplex: PdfDuplex::Off,
                    pdf_grayscale: false,
                },
                PrintPreset {
                    id: "pdf-duplex-bn".to_string(),
                    label: "Documenti PDF Fronte/Retro B&N".to_string(),
                    paper: PaperSize::A4,
                    fit: FitMode::Fit,
                    orientation: Orientation::Auto,
                    margin_mm: 5.0,
                    max_dpi: 300,
                    cmyk_icc: None,
                    intent: Intent::RelativeColorimetric,
                    pure_gray: true,
                    tac_limit_pct: 280,
                    ppd_options: BTreeMap::new(),
                    pdf_duplex: PdfDuplex::LongEdge,
                    pdf_grayscale: true,
                },
                PrintPreset {
                    id: "pdf-colore".to_string(),
                    label: "Documenti PDF Colore Solo Fronte".to_string(),
                    paper: PaperSize::A4,
                    fit: FitMode::Fit,
                    orientation: Orientation::Auto,
                    margin_mm: 5.0,
                    max_dpi: 300,
                    cmyk_icc: None,
                    intent: Intent::Perceptual,
                    pure_gray: false,
                    tac_limit_pct: 300,
                    ppd_options: BTreeMap::new(),
                    pdf_duplex: PdfDuplex::Off,
                    pdf_grayscale: false,
                },
            ],
            scan_presets: vec![
                ScanPreset {
                    id: "adf-duplex-pdf".to_string(),
                    label: "Fascicolo ADF Fronte/Retro 300 DPI (PDF unico)".to_string(),
                    source: ScanSource::AdfDuplex,
                    dpi: 300,
                    color: ScanColorMode::Color,
                    format: ScanFormat::Jpeg,
                    paper: ScanPaperSize::Auto,
                    brightness: 0,
                    contrast: 0,
                    merge_pdf: true,
                },
                ScanPreset {
                    id: "vetro-foto-600".to_string(),
                    label: "Foto dal Vetro 600 DPI (JPEG alta qualità)".to_string(),
                    source: ScanSource::Platen,
                    dpi: 600,
                    color: ScanColorMode::Color,
                    format: ScanFormat::Jpeg,
                    paper: ScanPaperSize::Auto,
                    brightness: 0,
                    contrast: 0,
                    merge_pdf: false,
                },
            ],
            media_aliases: BTreeMap::new(),
            custom_papers: Vec::new(),
            accessories: InstalledAccessories::default(),
            duplex_calibrations: BTreeMap::new(),
            spooler: SpoolerConfig::default(),
        }
    }
}

fn default_raw_port() -> u16 {
    9100
}
fn default_ipp_port() -> u16 {
    631
}
fn default_ipp_path() -> String {
    "/ipp/print".to_string()
}
fn default_snmp_community() -> String {
    "public".to_string()
}
fn default_paper() -> PaperSize {
    PaperSize::A4
}
fn default_margin_mm() -> f64 {
    5.0
}
fn default_max_dpi() -> u32 {
    300
}
fn default_tac_limit() -> u16 {
    300
}
fn default_scan_dpi() -> u32 {
    300
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_config_roundtrips_via_toml() {
        let cfg = KeyplateConfig::bizhub_c224e_starter();
        let serialized = toml::to_string_pretty(&cfg).unwrap();
        let parsed: KeyplateConfig = toml::from_str(&serialized).unwrap();
        assert_eq!(parsed.default_printer, "c224e");
        assert_eq!(parsed.printers.len(), 1);
        assert_eq!(parsed.print_presets.len(), 4);
        assert_eq!(parsed.scan_presets.len(), 2);
    }
}
