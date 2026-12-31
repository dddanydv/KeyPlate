use std::collections::BTreeSet;
use std::time::Duration;

use crate::session::{ScanColorMode, ScanFormat, ScanRequest, ScanSource, ScannedPage};
use crate::wsd::{ScanError, ScannerCapabilities, extract_tag_values};

/// Normalizza un URL eSCL (rimuovendo l'eventuale suffisso `/ScannerCapabilities` o `/`).
pub fn normalize_escl_base(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    trimmed
        .strip_suffix("/ScannerCapabilities")
        .unwrap_or(trimmed)
        .to_string()
}

/// Verifica se lo scanner espone il protocollo moderno eSCL / AirScan
/// e restituisce l'URL base (es. `http://192.168.1.50/eSCL`).
pub async fn probe_escl(host: &str) -> Option<String> {
    let clean_host = host.trim();
    if clean_host.is_empty() {
        return None;
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(1600))
        .build()
        .ok()?;

    let candidates = [
        format!("http://{clean_host}/eSCL"),
        format!("http://{clean_host}:8080/eSCL"),
        format!("http://{clean_host}:9095/eSCL"),
    ];

    for base in candidates {
        let caps_url = format!("{base}/ScannerCapabilities");
        if let Ok(resp) = client.get(&caps_url).send().await
            && resp.status().is_success()
            && let Ok(text) = resp.text().await
            && text.contains("ScannerCapabilities")
        {
            return Some(base);
        }
    }
    None
}

/// Legge `/eSCL/ScannerCapabilities` e lo converte in `ScannerCapabilities`.
pub async fn get_escl_capabilities(base_or_caps_url: &str) -> Result<ScannerCapabilities, ScanError> {
    let base = normalize_escl_base(base_or_caps_url);
    let caps_url = format!("{base}/ScannerCapabilities");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .build()?;

    let resp = client.get(&caps_url).send().await?;
    let status = resp.status().as_u16();
    let text = resp.text().await?;
    if !(200..300).contains(&status) || !text.contains("ScannerCapabilities") {
        return Err(ScanError::InvalidRequest(format!(
            "risposta eSCL ScannerCapabilities non valida (HTTP {status})"
        )));
    }
    Ok(parse_escl_capabilities(&base, status, text))
}

/// Avvia un job eSCL (`POST /eSCL/ScanJobs`), scarica tutte le pagine da `NextDocument`
/// e libera il job sullo scanner.
pub async fn scan_escl(
    base_or_caps_url: &str,
    request: &ScanRequest,
) -> Result<Vec<ScannedPage>, ScanError> {
    let base = normalize_escl_base(base_or_caps_url);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()?;

    let xml_body = build_escl_scan_settings_xml(request);
    let jobs_url = format!("{base}/ScanJobs");

    let resp = client
        .post(&jobs_url)
        .header("Content-Type", "text/xml; charset=utf-8")
        .body(xml_body)
        .send()
        .await?;

    let status = resp.status().as_u16();
    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    if status == 503 {
        return Err(ScanError::ScannerBusy);
    }
    if !(200..300).contains(&status) {
        let err_txt = resp.text().await.unwrap_or_default();
        return Err(ScanError::InvalidRequest(format!(
            "eSCL ScanJobs rifiutato (HTTP {status}): {}",
            err_txt.trim()
        )));
    }

    let loc = location.ok_or_else(|| {
        ScanError::InvalidRequest("header Location mancante nella risposta eSCL ScanJobs".to_string())
    })?;
    let job_url = resolve_job_url(&base, &loc);

    let max_pages = match request.source {
        ScanSource::Platen => 1,
        ScanSource::Adf | ScanSource::AdfDuplex => 200,
    };

    let mut pages = Vec::new();
    let next_doc_url = format!("{job_url}/NextDocument");

    for page_idx in 1..=max_pages {
        match fetch_next_escl_document(&client, &next_doc_url).await {
            Ok(Some((bytes, content_type))) => {
                let ext = extension_for_content_type(&content_type, request.format);
                pages.push(ScannedPage {
                    index: page_idx,
                    extension: ext.to_string(),
                    bytes,
                });
            }
            Ok(None) => break,
            Err(err) => {
                let _ = client.delete(&job_url).send().await;
                return Err(err);
            }
        }
    }

    let _ = client.delete(&job_url).send().await;

    if pages.is_empty() {
        return Err(ScanError::NoDocument);
    }
    Ok(pages)
}

async fn fetch_next_escl_document(
    client: &reqwest::Client,
    next_doc_url: &str,
) -> Result<Option<(Vec<u8>, String)>, ScanError> {
    for attempt in 0..8u8 {
        let resp = client.get(next_doc_url).send().await?;
        let status = resp.status().as_u16();
        if status == 404 {
            return Ok(None);
        }
        if status == 503 {
            if attempt >= 7 {
                return Err(ScanError::ScannerBusy);
            }
            tokio::time::sleep(Duration::from_millis(650)).await;
            continue;
        }
        if !(200..300).contains(&status) {
            let txt = resp.text().await.unwrap_or_default();
            return Err(ScanError::InvalidRequest(format!(
                "eSCL NextDocument errore HTTP {status}: {}",
                txt.trim()
            )));
        }
        let ct = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("image/jpeg")
            .to_string();
        let bytes = resp.bytes().await?.to_vec();
        if bytes.is_empty() {
            return Ok(None);
        }
        return Ok(Some((bytes, ct)));
    }
    Err(ScanError::ScannerBusy)
}

pub fn parse_escl_capabilities(
    base_url: &str,
    http_status: u16,
    raw_xml: String,
) -> ScannerCapabilities {
    let scanner_name = extract_tag_values(&raw_xml, "MakeAndModel")
        .into_iter()
        .next();
    let has_platen = !extract_tag_values(&raw_xml, "Platen").is_empty()
        || raw_xml.contains("PlatenInputCaps");
    let has_adf = !extract_tag_values(&raw_xml, "Adf").is_empty()
        || raw_xml.contains("AdfSimplexInputCaps")
        || raw_xml.contains("AdfDuplexInputCaps");
    let has_adf_duplex = !extract_tag_values(&raw_xml, "AdfDuplexInputCaps").is_empty()
        || raw_xml.contains("AdfDuplexInputCaps")
        || raw_xml.contains("Duplex>true");

    let color_modes: Vec<String> = extract_tag_values(&raw_xml, "ColorMode")
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let formats: Vec<String> = extract_tag_values(&raw_xml, "DocumentFormat")
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let mut dpis = BTreeSet::new();
    for v in extract_tag_values(&raw_xml, "XResolution") {
        if let Ok(n) = v.parse::<u32>() {
            dpis.insert(n);
        }
    }

    ScannerCapabilities {
        http_status,
        scan_service_url: base_url.to_string(),
        scanner_name,
        state: Some("Idle".to_string()),
        has_platen,
        has_adf,
        has_adf_duplex,
        color_modes,
        formats,
        resolutions_dpi: dpis.into_iter().collect(),
        raw_xml,
    }
}

pub fn build_escl_scan_settings_xml(req: &ScanRequest) -> String {
    let input_source = match req.source {
        ScanSource::Platen => "Platen",
        ScanSource::Adf | ScanSource::AdfDuplex => "Feeder",
    };
    let duplex_tag = match req.source {
        ScanSource::AdfDuplex => "<scan:Duplex>true</scan:Duplex>",
        ScanSource::Adf => "<scan:Duplex>false</scan:Duplex>",
        ScanSource::Platen => "",
    };
    let color_mode = match req.color {
        ScanColorMode::Color => "RGB24",
        ScanColorMode::Grayscale => "Grayscale8",
        ScanColorMode::BlackAndWhite => "BlackAndWhite1",
    };
    let doc_format = match req.format {
        ScanFormat::PdfA => "application/pdf",
        ScanFormat::Tiff => "image/png",
        ScanFormat::Jpeg => "image/jpeg",
    };

    let region_xml = match req.paper.dimensions_three_hundredths() {
        Some((w, h)) => format!(
            "<pwg:ScanRegions><pwg:ScanRegion>\
             <pwg:ContentRegionUnits>escl:ThreeHundredthsOfInches</pwg:ContentRegionUnits>\
             <pwg:Height>{h}</pwg:Height><pwg:Width>{w}</pwg:Width>\
             <pwg:XOffset>0</pwg:XOffset><pwg:YOffset>0</pwg:YOffset>\
             </pwg:ScanRegion></pwg:ScanRegions>"
        ),
        None => String::new(),
    };

    let brightness_tag = if req.brightness != 0 {
        format!("<scan:Brightness>{}</scan:Brightness>", req.brightness)
    } else {
        String::new()
    };
    let contrast_tag = if req.contrast != 0 {
        format!("<scan:Contrast>{}</scan:Contrast>", req.contrast)
    } else {
        String::new()
    };

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <scan:ScanSettings xmlns:pwg=\"http://www.pwg.org/schemas/2010/12/sm\" \
         xmlns:scan=\"http://schemas.hp.com/imaging/escl/2011/05/03\">\
         <pwg:Version>2.0</pwg:Version>\
         {region_xml}\
         <pwg:InputSource>{input_source}</pwg:InputSource>\
         {duplex_tag}\
         <scan:ColorMode>{color_mode}</scan:ColorMode>\
         <pwg:DocumentFormat>{doc_format}</pwg:DocumentFormat>\
         <scan:XResolution>{dpi}</scan:XResolution>\
         <scan:YResolution>{dpi}</scan:YResolution>\
         {brightness_tag}{contrast_tag}\
         </scan:ScanSettings>",
        dpi = req.dpi,
    )
}

pub fn resolve_job_url(base_url: &str, location: &str) -> String {
    let loc = location.trim().trim_end_matches('/');
    if loc.starts_with("http://") || loc.starts_with("https://") {
        return loc.to_string();
    }
    let origin = extract_origin(base_url);
    if loc.starts_with('/') {
        format!("{origin}{loc}")
    } else {
        format!("{}/{loc}", base_url.trim_end_matches('/'))
    }
}

fn extract_origin(url: &str) -> String {
    if let Some(scheme_end) = url.find("://") {
        let after_scheme = &url[scheme_end + 3..];
        if let Some(slash) = after_scheme.find('/') {
            return url[..scheme_end + 3 + slash].to_string();
        }
    }
    url.trim_end_matches('/').to_string()
}

fn extension_for_content_type(ct: &str, fallback: ScanFormat) -> &'static str {
    let low = ct.to_ascii_lowercase();
    if low.contains("png") {
        "png"
    } else if low.contains("pdf") {
        "pdf"
    } else if low.contains("tiff") {
        "tif"
    } else if low.contains("jpeg") || low.contains("jpg") {
        "jpg"
    } else {
        fallback.extension()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::ScanPaperSize;

    #[test]
    fn builds_escl_xml_for_a4_platen_and_adf_duplex() {
        let req = ScanRequest {
            source: ScanSource::Platen,
            dpi: 300,
            color: ScanColorMode::Color,
            format: ScanFormat::Jpeg,
            paper: ScanPaperSize::A4,
            brightness: 0,
            contrast: 0,
        };
        let xml = build_escl_scan_settings_xml(&req);
        assert!(xml.contains("<pwg:InputSource>Platen</pwg:InputSource>"));
        assert!(xml.contains("<pwg:Width>2480</pwg:Width>"));
        assert!(xml.contains("<pwg:Height>3508</pwg:Height>"));
        assert!(xml.contains("<scan:ColorMode>RGB24</scan:ColorMode>"));
        assert!(xml.contains("<pwg:DocumentFormat>image/jpeg</pwg:DocumentFormat>"));

        let adf = ScanRequest {
            source: ScanSource::AdfDuplex,
            dpi: 200,
            color: ScanColorMode::Grayscale,
            format: ScanFormat::Jpeg,
            paper: ScanPaperSize::Auto,
            brightness: 50,
            contrast: -20,
        };
        let xml_adf = build_escl_scan_settings_xml(&adf);
        assert!(xml_adf.contains("<pwg:InputSource>Feeder</pwg:InputSource>"));
        assert!(xml_adf.contains("<scan:Duplex>true</scan:Duplex>"));
        assert!(!xml_adf.contains("ScanRegions"));
        assert!(xml_adf.contains("<scan:Brightness>50</scan:Brightness>"));
    }

    #[test]
    fn parses_escl_capabilities_and_resolves_location() {
        let xml = r#"
          <scan:ScannerCapabilities>
            <pwg:MakeAndModel>Brother MFC-L3770CDW</pwg:MakeAndModel>
            <scan:Platen><scan:PlatenInputCaps>
              <scan:ColorMode>RGB24</scan:ColorMode>
              <scan:ColorMode>Grayscale8</scan:ColorMode>
              <scan:DocumentFormat>image/jpeg</scan:DocumentFormat>
              <scan:XResolution>300</scan:XResolution>
              <scan:XResolution>600</scan:XResolution>
            </scan:PlatenInputCaps></scan:Platen>
            <scan:Adf><scan:AdfDuplexInputCaps/></scan:Adf>
          </scan:ScannerCapabilities>
        "#;
        let caps = parse_escl_capabilities("http://192.168.1.50/eSCL", 200, xml.to_string());
        assert_eq!(caps.scanner_name.as_deref(), Some("Brother MFC-L3770CDW"));
        assert!(caps.has_platen);
        assert!(caps.has_adf);
        assert!(caps.has_adf_duplex);
        assert_eq!(caps.resolutions_dpi, vec![300, 600]);

        assert_eq!(
            resolve_job_url("http://192.168.1.50:8080/eSCL", "/eSCL/ScanJobs/42"),
            "http://192.168.1.50:8080/eSCL/ScanJobs/42"
        );
        assert_eq!(
            resolve_job_url("http://192.168.1.50/eSCL", "http://192.168.1.50/eSCL/ScanJobs/99/"),
            "http://192.168.1.50/eSCL/ScanJobs/99"
        );
    }
}