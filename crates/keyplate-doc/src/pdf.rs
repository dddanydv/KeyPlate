use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::image::DocError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PdfRecommendedMode {
    Direct,
    Rip,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfPreflightCheck {
    pub code: String,
    pub severity: String, // "ok" | "info" | "warn"
    pub value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfPreflightInfo {
    pub color_spaces: Vec<String>,
    pub output_intent: Option<String>,
    pub pdfx_version: Option<String>,
    pub has_spot_colors: bool,
    pub recommended_mode: PdfRecommendedMode,
    pub summary: String,
    pub recommendation: String,
    #[serde(default)]
    pub has_trim_box: bool,
    #[serde(default)]
    pub has_bleed_box: bool,
    #[serde(default)]
    pub bleed_mm: Option<f64>,
    #[serde(default)]
    pub has_transparency: bool,
    #[serde(default)]
    pub font_count: usize,
    #[serde(default)]
    pub unembedded_fonts: usize,
    #[serde(default)]
    pub checks: Vec<PdfPreflightCheck>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfInfo {
    pub version: String,
    pub page_count: usize,
    pub first_page_mm: Option<(f64, f64)>,
    pub encrypted: bool,
    pub size_bytes: usize,
    pub preflight: PdfPreflightInfo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PdfDuplex {
    #[default]
    Off,
    LongEdge,
    ShortEdge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PdfColorMode {
    #[default]
    Color,
    Grayscale,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfDirectOptions {
    pub copies: u32,
    pub duplex: PdfDuplex,
    pub color: PdfColorMode,
    pub job_name: Option<String>,
    /// Formato carta PJL (es. "A4", "A3", "SRA3", "A5", "LETTER").
    #[serde(default)]
    pub paper_size: Option<String>,
    /// Vassoio PJL (es. "AUTO", "MANUAL", "TRAY1", "TRAY2").
    #[serde(default)]
    pub media_source: Option<String>,
    /// Tipo di carta / grammatura PJL (es. "PLAIN", "THICK1", "THICK1PLUS", "THICK2", "THICK3", "THICK4").
    #[serde(default)]
    pub media_type: Option<String>,
    /// Modalità carta lucida (Glossy) per Konica Minolta Emperon.
    #[serde(default)]
    pub glossy: bool,
    /// Fascicola copie multiple (@PJL SET QTY al posto di COPIES).
    #[serde(default)]
    pub collate: bool,
}

impl Default for PdfDirectOptions {
    fn default() -> Self {
        Self {
            copies: 1,
            duplex: PdfDuplex::Off,
            color: PdfColorMode::Color,
            job_name: None,
            paper_size: None,
            media_source: None,
            media_type: None,
            glossy: false,
            collate: false,
        }
    }
}

impl PdfDirectOptions {
    /// Traduce formato carta e opzioni PPD selezionate (Vassoio, Tipo carta, Glossy, Fascicola)
    /// nei corrispondenti comandi PJL per Konica Minolta Emperon.
    pub fn apply_ppd_options<'a, I>(&mut self, paper_keyword: Option<&str>, ppd_options: I)
    where
        I: IntoIterator<Item = (&'a String, &'a String)>,
    {
        if let Some(kw) = paper_keyword {
            self.paper_size = Some(kw.to_ascii_uppercase());
        }
        for (k, v) in ppd_options {
            let kl = k.to_ascii_lowercase();
            let vl = v.to_ascii_lowercase();
            if kl.contains("inputslot") {
                self.media_source = map_pjl_tray(&vl);
            } else if kl.contains("mediatype") {
                self.media_type = map_pjl_media_type(&vl);
            } else if kl.contains("glossy") {
                self.glossy = matches!(vl.as_str(), "true" | "on" | "1");
            } else if kl.contains("collate") {
                self.collate = matches!(vl.as_str(), "true" | "on" | "1");
            }
        }
    }
}

/// Ispeziona un PDF dai suoi byte grezzi senza dipendenze esterne.
pub fn inspect_pdf_bytes(bytes: &[u8]) -> Result<PdfInfo, DocError> {
    let header_window = &bytes[..bytes.len().min(1024)];
    let header_str = String::from_utf8_lossy(header_window);
    let Some(pos) = header_str.find("%PDF-") else {
        return Err(DocError::InvalidPdf(
            "intestazione '%PDF-' assente".to_string(),
        ));
    };

    let version: String = header_str[pos + 5..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if version.is_empty() {
        return Err(DocError::InvalidPdf(
            "versione PDF non leggibile nell'header".to_string(),
        ));
    }

    let text = String::from_utf8_lossy(bytes);
    let encrypted = text.contains("/Encrypt");
    let page_count = count_pdf_pages(&text);
    let first_page_mm = extract_first_mediabox_mm(&text);
    let preflight = analyze_pdf_preflight(&text);

    Ok(PdfInfo {
        version,
        page_count,
        first_page_mm,
        encrypted,
        size_bytes: bytes.len(),
        preflight,
    })
}

/// Carica e analizza un file `.pdf` da disco.
pub fn inspect_pdf_file(path: &Path) -> Result<(Vec<u8>, PdfInfo), DocError> {
    let bytes = fs::read(path)?;
    let info = inspect_pdf_bytes(&bytes)?;
    Ok((bytes, info))
}

/// Incapsula un PDF vettoriale in un job PJL **PDF Direct Print** nativo
/// (supportato dal controller Emperon della Konica Minolta Bizhub C224e sulla porta 9100).
pub fn build_pdf_direct_job(
    pdf_bytes: &[u8],
    opts: &PdfDirectOptions,
) -> Result<Vec<u8>, DocError> {
    let info = inspect_pdf_bytes(pdf_bytes)?;
    if info.encrypted {
        return Err(DocError::InvalidPdf(
            "il PDF è protetto/crittografato (/Encrypt): rimuovi la password prima della stampa diretta"
                .to_string(),
        ));
    }

    let job_name = opts
        .job_name
        .as_deref()
        .unwrap_or("Keyplate PDF")
        .replace(['"', '\r', '\n'], "");
    let copies = opts.copies.max(1);

    let mut header = String::new();
    header.push_str("\x1B%-12345X@PJL\r\n");
    header.push_str(&format!("@PJL JOB NAME=\"{job_name}\"\r\n"));
    if opts.collate && copies > 1 {
        header.push_str(&format!("@PJL SET QTY={copies}\r\n"));
        header.push_str("@PJL SET COPIES=1\r\n");
    } else {
        header.push_str(&format!("@PJL SET COPIES={copies}\r\n"));
    }
    if let Some(ref paper) = opts.paper_size {
        let tok = sanitize_pjl_token(paper);
        if !tok.is_empty() {
            header.push_str(&format!("@PJL SET PAPER={tok}\r\n"));
        }
    }
    if let Some(ref tray) = opts.media_source {
        let tok = sanitize_pjl_token(tray);
        if !tok.is_empty() {
            header.push_str(&format!("@PJL SET MEDIASOURCE={tok}\r\n"));
        }
    }
    if let Some(ref media) = opts.media_type {
        let tok = sanitize_pjl_token(media);
        if !tok.is_empty() {
            header.push_str(&format!("@PJL SET MEDIATYPE={tok}\r\n"));
        }
    }
    if opts.glossy {
        header.push_str("@PJL SET KMGLOSSY=ON\r\n");
    }
    match opts.duplex {
        PdfDuplex::Off => {
            header.push_str("@PJL SET DUPLEX=OFF\r\n");
        }
        PdfDuplex::LongEdge => {
            header.push_str("@PJL SET DUPLEX=ON\r\n");
            header.push_str("@PJL SET BINDING=LONGEDGE\r\n");
        }
        PdfDuplex::ShortEdge => {
            header.push_str("@PJL SET DUPLEX=ON\r\n");
            header.push_str("@PJL SET BINDING=SHORTEDGE\r\n");
        }
    }
    match opts.color {
        PdfColorMode::Color => {
            header.push_str("@PJL SET RENDERMODE=COLOR\r\n");
        }
        PdfColorMode::Grayscale => {
            header.push_str("@PJL SET RENDERMODE=GRAYSCALE\r\n");
        }
    }
    header.push_str("@PJL ENTER LANGUAGE=PDF\r\n");

    let footer = "\r\n\x1B%-12345X@PJL EOJ\r\n\x1B%-12345X";

    let mut out = Vec::with_capacity(header.len() + pdf_bytes.len() + footer.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(pdf_bytes);
    out.extend_from_slice(footer.as_bytes());
    Ok(out)
}

fn count_pdf_pages(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut count = 0usize;
    let mut i = 0usize;
    let needle = b"/Type";

    while i + needle.len() < bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let mut j = i + needle.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if bytes[j..].starts_with(b"/Page") {
                let after = bytes.get(j + 5).copied().unwrap_or(b' ');
                if !after.is_ascii_alphanumeric() && after != b'_' {
                    count += 1;
                }
            }
            i = j;
        } else {
            i += 1;
        }
    }

    if count > 0 {
        return count;
    }

    // Fallback: cerca il massimo /Count N se le pagine sono in un object stream compresso
    let mut max_count = 0usize;
    for part in text.split("/Count").skip(1) {
        let num_str: String = part
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(n) = num_str.parse::<usize>() {
            max_count = max_count.max(n);
        }
    }
    max_count
}

fn extract_first_box_pt(text: &str, key: &str) -> Option<(f64, f64, f64, f64)> {
    let pos = text.find(key)?;
    let after = &text[pos + key.len()..];
    let open = after.find('[')?;
    if open > 24 {
        return None;
    }
    let close = after[open + 1..].find(']')?;
    let nums: Vec<f64> = after[open + 1..open + 1 + close]
        .split_whitespace()
        .filter_map(|t| t.parse::<f64>().ok())
        .collect();
    if nums.len() != 4 {
        return None;
    }
    let x0 = nums[0].min(nums[2]);
    let y0 = nums[1].min(nums[3]);
    let x1 = nums[0].max(nums[2]);
    let y1 = nums[1].max(nums[3]);
    if (x1 - x0) <= 0.0 || (y1 - y0) <= 0.0 {
        return None;
    }
    Some((x0, y0, x1, y1))
}

fn extract_first_mediabox_mm(text: &str) -> Option<(f64, f64)> {
    let (x0, y0, x1, y1) = extract_first_box_pt(text, "/MediaBox")?;
    Some((
        ((x1 - x0) * 25.4 / 72.0).round(),
        ((y1 - y0) * 25.4 / 72.0).round(),
    ))
}

fn safe_prefix(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn inspect_font_embedding(text: &str) -> (usize, usize) {
    let mut total = 0usize;
    let mut unembedded = 0usize;
    for chunk in text.split("/FontDescriptor").skip(1) {
        let head = safe_prefix(chunk, 900);
        let slice = head.split("endobj").next().unwrap_or(head);
        // Conta solo i veri dizionari FontDescriptor (contengono /FontName o /Flags)
        if !slice.contains("/FontName") && !slice.contains("/Flags") {
            continue;
        }
        total += 1;
        if !slice.contains("/FontFile") {
            unembedded += 1;
        }
    }
    (total, unembedded)
}

fn sanitize_pjl_token(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn map_pjl_tray(val_lower: &str) -> Option<String> {
    if val_lower.contains("manual") || val_lower.contains("bypass") {
        Some("MANUAL".to_string())
    } else if val_lower.contains("tray1") || val_lower.contains("cassette1") {
        Some("TRAY1".to_string())
    } else if val_lower.contains("tray2") || val_lower.contains("cassette2") {
        Some("TRAY2".to_string())
    } else if val_lower.contains("tray3") || val_lower.contains("cassette3") {
        Some("TRAY3".to_string())
    } else if val_lower.contains("tray4") || val_lower.contains("cassette4") {
        Some("TRAY4".to_string())
    } else if val_lower.contains("auto") {
        Some("AUTO".to_string())
    } else {
        None
    }
}

fn map_pjl_media_type(val_lower: &str) -> Option<String> {
    if val_lower.contains("thick4") {
        Some("THICK4".to_string())
    } else if val_lower.contains("thick3") {
        Some("THICK3".to_string())
    } else if val_lower.contains("thick2") {
        Some("THICK2".to_string())
    } else if val_lower.contains("thick1plus") || val_lower.contains("thick1+") {
        Some("THICK1PLUS".to_string())
    } else if val_lower.contains("thick1") {
        Some("THICK1".to_string())
    } else if val_lower.contains("thin") {
        Some("THIN".to_string())
    } else if val_lower.contains("plain") {
        Some("PLAIN".to_string())
    } else if val_lower.contains("envelope") {
        Some("ENVELOPE".to_string())
    } else if val_lower.contains("label") {
        Some("LABELS".to_string())
    } else if val_lower.contains("ohp") || val_lower.contains("transpar") {
        Some("TRANSPARENCY".to_string())
    } else if val_lower.contains("letterhead") {
        Some("LETTERHEAD".to_string())
    } else if val_lower.contains("gloss") {
        Some("GLOSSY".to_string())
    } else {
        let cleaned = sanitize_pjl_token(val_lower);
        (!cleaned.is_empty()).then_some(cleaned)
    }
}

/// Analizza un intervallo pagine 1-based come `"1-3, 5, 8-10"`.
/// Una stringa vuota o `"all"` seleziona tutte le pagine da 1 a `total_pages`.
pub fn parse_page_range(spec: &str, total_pages: usize) -> Result<Vec<usize>, DocError> {
    if total_pages == 0 {
        return Err(DocError::InvalidPdf(
            "il PDF non contiene pagine".to_string(),
        ));
    }
    let trimmed = spec.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("all") || trimmed == "*" {
        return Ok((1..=total_pages).collect());
    }

    let mut pages = Vec::new();
    for raw_part in trimmed.split([',', ';']) {
        let part = raw_part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((a_str, b_str)) = part.split_once('-') {
            let start: usize = a_str.trim().parse().map_err(|_| {
                DocError::InvalidPdf(format!("intervallo pagine non valido: '{part}'"))
            })?;
            let end: usize = b_str.trim().parse().map_err(|_| {
                DocError::InvalidPdf(format!("intervallo pagine non valido: '{part}'"))
            })?;
            if start == 0 || end == 0 || start > end || end > total_pages {
                return Err(DocError::InvalidPdf(format!(
                    "intervallo '{part}' fuori dai limiti (1..={total_pages})"
                )));
            }
            for p in start..=end {
                if !pages.contains(&p) {
                    pages.push(p);
                }
            }
        } else {
            let p: usize = part
                .parse()
                .map_err(|_| DocError::InvalidPdf(format!("numero pagina non valido: '{part}'")))?;
            if p == 0 || p > total_pages {
                return Err(DocError::InvalidPdf(format!(
                    "pagina {p} fuori dai limiti (1..={total_pages})"
                )));
            }
            if !pages.contains(&p) {
                pages.push(p);
            }
        }
    }

    if pages.is_empty() {
        return Err(DocError::InvalidPdf(
            "nessuna pagina selezionata".to_string(),
        ));
    }
    Ok(pages)
}

fn analyze_pdf_preflight(text: &str) -> PdfPreflightInfo {
    let mut spaces = Vec::new();
    if text.contains("/DeviceCMYK") {
        spaces.push("CMYK".to_string());
    }
    if text.contains("/DeviceRGB") {
        spaces.push("RGB".to_string());
    }
    if text.contains("/DeviceGray") {
        spaces.push("Gray".to_string());
    }
    if text.contains("/ICCBased") {
        spaces.push("ICC".to_string());
    }
    let has_spot_colors = text.contains("/Separation") || text.contains("/DeviceN");
    if has_spot_colors {
        spaces.push("Spot".to_string());
    }

    let output_intent = extract_pdf_paren_string(text, "/OutputConditionIdentifier")
        .or_else(|| extract_pdf_paren_string(text, "/Info"));
    let pdfx_version = extract_pdf_paren_string(text, "/GTS_PDFXVersion");

    let has_cmyk = spaces.iter().any(|s| s == "CMYK");
    let has_rgb = spaces.iter().any(|s| s == "RGB");
    let intent_is_euro = output_intent.as_deref().is_some_and(|s| {
        let low = s.to_ascii_lowercase();
        low.contains("fogra") || low.contains("coated") || low.contains("uncoated")
    });

    let (recommended_mode, summary, recommendation) = if has_cmyk && !has_rgb && intent_is_euro {
        let oi = output_intent.as_deref().unwrap_or("CMYK");
        (
            PdfRecommendedMode::Direct,
            format!("PDF CMYK pronto per stampa · OutputIntent {oi}"),
            "Perfetto in Vettoriale Diretta (PJL) senza doppia conversione; usa RIP Calibrato ICC solo se vuoi verificare TAC/lastre o cambiare formato/margini.".to_string(),
        )
    } else if has_rgb {
        let label = if has_cmyk {
            "PDF misto RGB + CMYK"
        } else {
            "PDF in spazio RGB (es. Canva / Office / Mac)"
        };
        (
            PdfRecommendedMode::Rip,
            label.to_string(),
            "Consigliata modalità RIP Calibrato ICC per separare correttamente verso FOGRA39/29, controllare il limite TAC e usare tutte le opzioni PPD.".to_string(),
        )
    } else if has_cmyk {
        let oi = output_intent
            .as_deref()
            .map(|s| format!(" ({s})"))
            .unwrap_or_default();
        (
            PdfRecommendedMode::Direct,
            format!("PDF CMYK{oi}"),
            "Vettoriale Diretta (PJL) mantiene testi e linee nitidissimi; passa a RIP Calibrato ICC se il profilo sorgente è generico/SWOP e vuoi calibrare su FOGRA39/29.".to_string(),
        )
    } else {
        let label = if spaces.is_empty() {
            "PDF (stream compressi o scala di grigi)".to_string()
        } else {
            format!("PDF · spazi rilevati: {}", spaces.join(" / "))
        };
        (
            PdfRecommendedMode::Direct,
            label,
            "Vettoriale Diretta (PJL) per documenti veloci e testi nitidi; RIP Calibrato ICC per controllo completo colore, margini e PPD.".to_string(),
        )
    };

    let media_box = extract_first_box_pt(text, "/MediaBox");
    let trim_box = extract_first_box_pt(text, "/TrimBox");
    let bleed_box = extract_first_box_pt(text, "/BleedBox");
    let has_trim_box = trim_box.is_some();
    let has_bleed_box = bleed_box.is_some();

    let bleed_mm = match (trim_box, bleed_box.or(media_box)) {
        (Some(t), Some(outer)) => {
            let dl = (t.0 - outer.0).max(0.0);
            let db = (t.1 - outer.1).max(0.0);
            let dr = (outer.2 - t.2).max(0.0);
            let dt = (outer.3 - t.3).max(0.0);
            let min_pt = dl.min(db).min(dr).min(dt);
            let mm = (min_pt * 25.4 / 72.0 * 10.0).round() / 10.0;
            (mm > 0.05).then_some(mm)
        }
        _ => None,
    };

    let has_transparency = text.contains("/SMask")
        || text.contains("/BM /Multiply")
        || text.contains("/BM /Screen")
        || text.contains("/BM /Overlay")
        || text.contains("/CA 0.")
        || text.contains("/ca 0.");

    let (font_count, unembedded_fonts) = inspect_font_embedding(text);

    let mut checks = Vec::new();
    checks.push(PdfPreflightCheck {
        code: if has_rgb {
            "color_rgb".to_string()
        } else if has_cmyk {
            "color_cmyk".to_string()
        } else {
            "color_other".to_string()
        },
        severity: if has_rgb {
            "warn".to_string()
        } else if has_cmyk {
            "ok".to_string()
        } else {
            "info".to_string()
        },
        value: (!spaces.is_empty()).then(|| spaces.join(" / ")),
    });

    if let Some(b_mm) = bleed_mm {
        checks.push(PdfPreflightCheck {
            code: if b_mm >= 2.0 {
                "bleed_ok".to_string()
            } else {
                "bleed_small".to_string()
            },
            severity: if b_mm >= 2.0 {
                "ok".to_string()
            } else {
                "warn".to_string()
            },
            value: Some(format!("{b_mm:.1}")),
        });
    } else {
        checks.push(PdfPreflightCheck {
            code: "bleed_missing".to_string(),
            severity: "info".to_string(),
            value: None,
        });
    }

    if font_count > 0 {
        checks.push(PdfPreflightCheck {
            code: if unembedded_fonts > 0 {
                "fonts_unembedded".to_string()
            } else {
                "fonts_embedded".to_string()
            },
            severity: if unembedded_fonts > 0 {
                "warn".to_string()
            } else {
                "ok".to_string()
            },
            value: Some(if unembedded_fonts > 0 {
                unembedded_fonts.to_string()
            } else {
                font_count.to_string()
            }),
        });
    }

    if has_transparency {
        checks.push(PdfPreflightCheck {
            code: "transparency".to_string(),
            severity: "info".to_string(),
            value: None,
        });
    }

    if has_spot_colors {
        checks.push(PdfPreflightCheck {
            code: "spot_colors".to_string(),
            severity: "info".to_string(),
            value: None,
        });
    }

    if let Some(ref px) = pdfx_version {
        checks.push(PdfPreflightCheck {
            code: "pdfx".to_string(),
            severity: "ok".to_string(),
            value: Some(px.clone()),
        });
    }

    PdfPreflightInfo {
        color_spaces: spaces,
        output_intent,
        pdfx_version,
        has_spot_colors,
        recommended_mode,
        summary,
        recommendation,
        has_trim_box,
        has_bleed_box,
        bleed_mm,
        has_transparency,
        font_count,
        unembedded_fonts,
        checks,
    }
}

fn extract_pdf_paren_string(text: &str, key: &str) -> Option<String> {
    let pos = text.find(key)?;
    let after = &text[pos + key.len()..];
    let open = after.find('(')?;
    if open > 24 {
        return None;
    }
    let content = &after[open + 1..];
    let mut out = String::new();
    let mut escaped = false;
    for ch in content.chars().take(120) {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == ')' {
            break;
        }
        if ch.is_ascii_graphic() || ch == ' ' {
            out.push(ch);
        }
    }
    let clean = out.trim().to_string();
    (!clean.is_empty()).then_some(clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspects_minimal_pdf_and_builds_pjl_direct_job() {
        let sample = b"%PDF-1.4\n1 0 obj\n<</Type /Page /MediaBox [0 0 595.28 841.89]>>\nendobj\n2 0 obj\n<</Type /Pages /Count 1 /Kids [1 0 R]>>\nendobj\n%%EOF\n";
        let info = inspect_pdf_bytes(sample).unwrap();
        assert_eq!(info.version, "1.4");
        assert_eq!(info.page_count, 1);
        assert_eq!(info.first_page_mm, Some((210.0, 297.0)));
        assert!(!info.encrypted);

        let mut opts = PdfDirectOptions {
            copies: 2,
            duplex: PdfDuplex::LongEdge,
            color: PdfColorMode::Color,
            job_name: Some("Test".to_string()),
            ..Default::default()
        };
        let ppd = std::collections::HashMap::from([
            ("InputSlot".to_string(), "ManualFeed".to_string()),
            ("MediaType".to_string(), "Thick3".to_string()),
            ("KMGlossy".to_string(), "True".to_string()),
        ]);
        opts.apply_ppd_options(Some("A4"), &ppd);

        let job = build_pdf_direct_job(sample, &opts).unwrap();
        let text = String::from_utf8_lossy(&job);
        assert!(text.contains("@PJL SET COPIES=2"));
        assert!(text.contains("@PJL SET PAPER=A4"));
        assert!(text.contains("@PJL SET MEDIASOURCE=MANUAL"));
        assert!(text.contains("@PJL SET MEDIATYPE=THICK3"));
        assert!(text.contains("@PJL SET KMGLOSSY=ON"));
        assert!(text.contains("@PJL SET DUPLEX=ON"));
        assert!(text.contains("@PJL ENTER LANGUAGE=PDF"));
    }

    #[test]
    fn preflight_detects_bleed_fonts_transparency_and_rgb() {
        let sample = concat!(
            "%PDF-1.6\n",
            "1 0 obj << /Type /Page /MediaBox [0 0 612.28 858.90] ",
            "/TrimBox [8.50 8.50 603.78 850.40] /BleedBox [0 0 612.28 858.90] ",
            "/ColorSpace /DeviceRGB /SMask << >> /GTS_PDFXVersion (PDF/X-4) >> endobj\n",
            "2 0 obj << /Type /FontDescriptor /FontName /TestFont /Flags 32 >> endobj\n",
            "%%EOF\n"
        );
        let info = inspect_pdf_bytes(sample.as_bytes()).unwrap();
        let pf = info.preflight;
        assert!(pf.has_trim_box);
        assert!(pf.has_bleed_box);
        assert!((pf.bleed_mm.unwrap_or(0.0) - 3.0).abs() < 0.2);
        assert!(pf.has_transparency);
        assert_eq!(pf.font_count, 1);
        assert_eq!(pf.unembedded_fonts, 1);
        assert!(pf.checks.iter().any(|c| c.code == "bleed_ok"));
        assert!(pf.checks.iter().any(|c| c.code == "fonts_unembedded"));
        assert!(pf.checks.iter().any(|c| c.code == "transparency"));
    }

    #[test]
    fn preflight_handles_binary_bytes_across_font_descriptor_slice() {
        let mut raw = b"%PDF-1.5\n1 0 obj << /Type /Page /MediaBox [0 0 595 842] >> endobj\n2 0 obj << /Type /FontDescriptor /FontName /BinFont /Flags 32 >> stream\n".to_vec();
        raw.extend(std::iter::repeat_n(0xFFu8, 1200));
        raw.extend_from_slice(b"\nendstream endobj\n%%EOF\n");
        let info = inspect_pdf_bytes(&raw).unwrap();
        assert_eq!(info.preflight.font_count, 1);
    }
}
