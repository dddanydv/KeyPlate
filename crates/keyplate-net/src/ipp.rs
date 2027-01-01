use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

const OP_PRINT_JOB: u16 = 0x0002;
const OP_GET_PRINTER_ATTRIBUTES: u16 = 0x000B;

const TAG_OPERATION_ATTRIBUTES: u8 = 0x01;
const TAG_JOB_ATTRIBUTES: u8 = 0x02;
const TAG_END_OF_ATTRIBUTES: u8 = 0x03;

const TAG_INTEGER: u8 = 0x21;
const TAG_BOOLEAN: u8 = 0x22;
const TAG_ENUM: u8 = 0x23;
const TAG_TEXT_WITHOUT_LANG: u8 = 0x41;
const TAG_NAME_WITHOUT_LANG: u8 = 0x42;
const TAG_KEYWORD: u8 = 0x44;
const TAG_URI: u8 = 0x45;
const TAG_CHARSET: u8 = 0x47;
const TAG_NATURAL_LANGUAGE: u8 = 0x48;
const TAG_MIME_MEDIA_TYPE: u8 = 0x49;

const STATUS_VERSION_NOT_SUPPORTED: u16 = 0x0503;

#[derive(Debug, Error)]
pub enum IppError {
    #[error("errore HTTP IPP verso {url}: {source}")]
    Http {
        url: String,
        #[source]
        source: reqwest::Error,
    },
    #[error("risposta HTTP IPP non riuscita ({status}) da {url}")]
    HttpStatus { url: String, status: u16 },
    #[error("risposta IPP binaria non valida o troncata")]
    MalformedResponse,
    #[error("operazione IPP rifiutata (status 0x{code:04X}): {message}")]
    Rejected { code: u16, message: String },
    #[error("nessun endpoint IPP trovato su {host}:{port}")]
    EndpointNotFound { host: String, port: u16 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IppPrinterCapabilities {
    pub endpoint_url: String,
    pub printer_uri: String,
    pub ipp_path: String,
    pub make_and_model: Option<String>,
    pub printer_name: Option<String>,
    pub state: Option<String>,
    pub document_formats: Vec<String>,
    pub color_supported: bool,
    pub duplex_supported: bool,
    pub media_supported: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct IppPrintOptions {
    pub job_name: String,
    pub user_name: String,
    pub document_format: String,
    pub copies: u32,
    /// `"one-sided"`, `"two-sided-long-edge"`, `"two-sided-short-edge"`.
    pub sides: Option<String>,
    /// `"color"` o `"monochrome"`.
    pub color_mode: Option<String>,
    /// Nome media PWG (es. `"iso_a4_210x297mm"`, `"na_letter_8.5x11in"`).
    pub media: Option<String>,
}

impl Default for IppPrintOptions {
    fn default() -> Self {
        Self {
            job_name: "Keyplate Job".to_string(),
            user_name: "Keyplate".to_string(),
            document_format: "application/pdf".to_string(),
            copies: 1,
            sides: Some("one-sided".to_string()),
            color_mode: Some("color".to_string()),
            media: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IppPrintResult {
    pub endpoint_url: String,
    pub status_code: u16,
    pub job_id: Option<i32>,
    pub job_state: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone)]
struct ParsedIppResponse {
    status_code: u16,
    attributes: BTreeMap<String, Vec<String>>,
}

/// Normalizza un path IPP garantendo lo `/` iniziale (default `/ipp/print`).
pub fn normalize_ipp_path(raw: Option<&str>) -> String {
    let trimmed = raw.unwrap_or("").trim();
    if trimmed.is_empty() {
        return "/ipp/print".to_string();
    }
    if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    }
}

/// Converte il formato carta interno di Keyplate nel nome PWG Media standard IPP Everywhere.
pub fn paper_keyword_to_ipp_media(paper: &str) -> Option<&'static str> {
    match paper.trim().to_ascii_lowercase().as_str() {
        "a4" => Some("iso_a4_210x297mm"),
        "a3" => Some("iso_a3_297x420mm"),
        "sra3" => Some("iso_sra3_320x450mm"),
        "a5" => Some("iso_a5_148x210mm"),
        "letter" => Some("na_letter_8.5x11in"),
        "legal" => Some("na_legal_8.5x14in"),
        "tabloid" | "ledger" | "11x17" => Some("na_ledger_11x17in"),
        "super_b" | "superb" | "13x19" => Some("na_super-b_13x19in"),
        "statement" | "half_letter" | "invoice" => Some("na_invoice_5.5x8.5in"),
        _ => None,
    }
}

/// Interroga una stampante di rete via IPP `Get-Printer-Attributes` (provando i path standard).
pub async fn probe_ipp_printer(
    host: &str,
    port: u16,
    preferred_path: Option<&str>,
) -> Result<IppPrinterCapabilities, IppError> {
    let clean_host = host.trim();
    let effective_port = if port == 0 { 631 } else { port };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()
        .map_err(|source| IppError::Http {
            url: format!("http://{clean_host}:{effective_port}"),
            source,
        })?;

    let mut paths: Vec<String> = Vec::new();
    if let Some(p) = preferred_path.map(str::trim).filter(|s| !s.is_empty()) {
        paths.push(normalize_ipp_path(Some(p)));
    }
    for fallback in ["/ipp/print", "/ipp/printer", "/ipp", "/"] {
        if !paths.iter().any(|p| p == fallback) {
            paths.push(fallback.to_string());
        }
    }

    for path in paths {
        let http_url = format!("http://{clean_host}:{effective_port}{path}");
        let printer_uri = format!("ipp://{clean_host}:{effective_port}{path}");
        let Ok(parsed) = execute_ipp_with_fallback(&client, &http_url, |ver| {
            encode_get_printer_attributes(ver, 1, &printer_uri)
        })
        .await
        else {
            continue;
        };

        if parsed.status_code > 0x00FF {
            continue;
        }

        let make_and_model = first_attr(&parsed.attributes, "printer-make-and-model");
        let printer_name = first_attr(&parsed.attributes, "printer-name");
        let state = first_attr(&parsed.attributes, "printer-state").map(|s| map_printer_state(&s));
        let document_formats = parsed
            .attributes
            .get("document-format-supported")
            .cloned()
            .unwrap_or_default();
        let color_supported = parsed
            .attributes
            .get("color-supported")
            .and_then(|v| v.first())
            .is_some_and(|v| v == "true");
        let duplex_supported = parsed
            .attributes
            .get("sides-supported")
            .is_some_and(|vals| vals.iter().any(|v| v.starts_with("two-sided")));
        let media_supported = parsed
            .attributes
            .get("media-supported")
            .cloned()
            .unwrap_or_default();

        return Ok(IppPrinterCapabilities {
            endpoint_url: http_url,
            printer_uri,
            ipp_path: path,
            make_and_model,
            printer_name,
            state,
            document_formats,
            color_supported,
            duplex_supported,
            media_supported,
        });
    }

    Err(IppError::EndpointNotFound {
        host: clean_host.to_string(),
        port: effective_port,
    })
}

/// Invia un job di stampa (`Print-Job`) via IPP Everywhere senza alcun driver PPD.
pub async fn send_ipp_print_job(
    host: &str,
    port: u16,
    ipp_path: Option<&str>,
    payload: &[u8],
    opts: &IppPrintOptions,
) -> Result<IppPrintResult, IppError> {
    let clean_host = host.trim();
    let effective_port = if port == 0 { 631 } else { port };
    let path = normalize_ipp_path(ipp_path);
    let http_url = format!("http://{clean_host}:{effective_port}{path}");
    let printer_uri = format!("ipp://{clean_host}:{effective_port}{path}");

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|source| IppError::Http {
            url: http_url.clone(),
            source,
        })?;

    let parsed = execute_ipp_with_fallback(&client, &http_url, |ver| {
        encode_print_job(ver, 2, &printer_uri, opts, payload)
    })
    .await?;

    if parsed.status_code > 0x00FF {
        let msg = first_attr(&parsed.attributes, "status-message")
            .unwrap_or_else(|| format!("IPP status 0x{:04X}", parsed.status_code));
        return Err(IppError::Rejected {
            code: parsed.status_code,
            message: msg,
        });
    }

    let job_id = first_attr(&parsed.attributes, "job-id").and_then(|s| s.parse::<i32>().ok());
    let job_state = first_attr(&parsed.attributes, "job-state");
    let status_msg =
        first_attr(&parsed.attributes, "status-message").unwrap_or_else(|| "OK".to_string());

    let message = match job_id {
        Some(id) => format!(
            "Job IPP #{id} inviato a {clean_host}:{effective_port}{path} ({} KB · {})",
            (payload.len() / 1024).max(1),
            opts.document_format
        ),
        None => format!(
            "Job IPP inviato a {clean_host}:{effective_port}{path} ({} KB · {status_msg})",
            (payload.len() / 1024).max(1)
        ),
    };

    Ok(IppPrintResult {
        endpoint_url: http_url,
        status_code: parsed.status_code,
        job_id,
        job_state,
        message,
    })
}

async fn execute_ipp_with_fallback<F>(
    client: &reqwest::Client,
    http_url: &str,
    build_body: F,
) -> Result<ParsedIppResponse, IppError>
where
    F: Fn((u8, u8)) -> Vec<u8>,
{
    let first = send_ipp_raw(client, http_url, build_body((2, 0))).await?;
    if first.status_code == STATUS_VERSION_NOT_SUPPORTED {
        return send_ipp_raw(client, http_url, build_body((1, 1))).await;
    }
    Ok(first)
}

async fn send_ipp_raw(
    client: &reqwest::Client,
    http_url: &str,
    body: Vec<u8>,
) -> Result<ParsedIppResponse, IppError> {
    let resp = client
        .post(http_url)
        .header("Content-Type", "application/ipp")
        .header("Accept", "application/ipp")
        .body(body)
        .send()
        .await
        .map_err(|source| IppError::Http {
            url: http_url.to_string(),
            source,
        })?;

    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(IppError::HttpStatus {
            url: http_url.to_string(),
            status,
        });
    }
    let bytes = resp.bytes().await.map_err(|source| IppError::Http {
        url: http_url.to_string(),
        source,
    })?;
    decode_ipp_response(&bytes)
}

fn encode_get_printer_attributes(version: (u8, u8), request_id: u32, printer_uri: &str) -> Vec<u8> {
    let mut buf = Vec::with_capacity(256);
    push_header(&mut buf, version, OP_GET_PRINTER_ATTRIBUTES, request_id);
    buf.push(TAG_OPERATION_ATTRIBUTES);
    push_str_attr(&mut buf, TAG_CHARSET, "attributes-charset", "utf-8");
    push_str_attr(
        &mut buf,
        TAG_NATURAL_LANGUAGE,
        "attributes-natural-language",
        "en",
    );
    push_str_attr(&mut buf, TAG_URI, "printer-uri", printer_uri);

    let requested = [
        "printer-make-and-model",
        "printer-name",
        "printer-state",
        "document-format-supported",
        "sides-supported",
        "color-supported",
        "media-supported",
    ];
    for (idx, attr) in requested.iter().enumerate() {
        let name = if idx == 0 { "requested-attributes" } else { "" };
        push_str_attr(&mut buf, TAG_KEYWORD, name, attr);
    }

    buf.push(TAG_END_OF_ATTRIBUTES);
    buf
}

fn encode_print_job(
    version: (u8, u8),
    request_id: u32,
    printer_uri: &str,
    opts: &IppPrintOptions,
    payload: &[u8],
) -> Vec<u8> {
    let mut buf = Vec::with_capacity(512 + payload.len());
    push_header(&mut buf, version, OP_PRINT_JOB, request_id);

    buf.push(TAG_OPERATION_ATTRIBUTES);
    push_str_attr(&mut buf, TAG_CHARSET, "attributes-charset", "utf-8");
    push_str_attr(
        &mut buf,
        TAG_NATURAL_LANGUAGE,
        "attributes-natural-language",
        "en",
    );
    push_str_attr(&mut buf, TAG_URI, "printer-uri", printer_uri);
    if !opts.user_name.trim().is_empty() {
        push_str_attr(
            &mut buf,
            TAG_NAME_WITHOUT_LANG,
            "requesting-user-name",
            opts.user_name.trim(),
        );
    }
    if !opts.job_name.trim().is_empty() {
        push_str_attr(
            &mut buf,
            TAG_NAME_WITHOUT_LANG,
            "job-name",
            opts.job_name.trim(),
        );
    }
    push_str_attr(
        &mut buf,
        TAG_MIME_MEDIA_TYPE,
        "document-format",
        &opts.document_format,
    );

    let has_job_attrs = opts.copies > 1
        || opts.sides.is_some()
        || opts.color_mode.is_some()
        || opts.media.is_some();
    if has_job_attrs {
        buf.push(TAG_JOB_ATTRIBUTES);
        if opts.copies > 1 {
            push_int_attr(&mut buf, "copies", opts.copies.min(999) as i32);
        }
        if let Some(ref sides) = opts.sides {
            push_str_attr(&mut buf, TAG_KEYWORD, "sides", sides);
        }
        if let Some(ref mode) = opts.color_mode {
            push_str_attr(&mut buf, TAG_KEYWORD, "print-color-mode", mode);
        }
        if let Some(ref media) = opts.media {
            push_str_attr(&mut buf, TAG_KEYWORD, "media", media);
        }
    }

    buf.push(TAG_END_OF_ATTRIBUTES);
    buf.extend_from_slice(payload);
    buf
}

fn push_header(buf: &mut Vec<u8>, version: (u8, u8), op_or_status: u16, request_id: u32) {
    buf.push(version.0);
    buf.push(version.1);
    buf.extend_from_slice(&op_or_status.to_be_bytes());
    buf.extend_from_slice(&request_id.to_be_bytes());
}

fn push_str_attr(buf: &mut Vec<u8>, tag: u8, name: &str, value: &str) {
    buf.push(tag);
    buf.extend_from_slice(&(name.len() as u16).to_be_bytes());
    buf.extend_from_slice(name.as_bytes());
    buf.extend_from_slice(&(value.len() as u16).to_be_bytes());
    buf.extend_from_slice(value.as_bytes());
}

fn push_int_attr(buf: &mut Vec<u8>, name: &str, value: i32) {
    buf.push(TAG_INTEGER);
    buf.extend_from_slice(&(name.len() as u16).to_be_bytes());
    buf.extend_from_slice(name.as_bytes());
    buf.extend_from_slice(&4u16.to_be_bytes());
    buf.extend_from_slice(&value.to_be_bytes());
}

fn decode_ipp_response(bytes: &[u8]) -> Result<ParsedIppResponse, IppError> {
    if bytes.len() < 9 {
        return Err(IppError::MalformedResponse);
    }
    let status_code = u16::from_be_bytes([bytes[2], bytes[3]]);
    let mut pos = 8usize;
    let mut attributes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current_name = String::new();

    while pos < bytes.len() {
        let tag = bytes[pos];
        pos += 1;

        if tag == TAG_END_OF_ATTRIBUTES {
            break;
        }
        if tag < 0x10 {
            current_name.clear();
            continue;
        }

        if pos + 2 > bytes.len() {
            return Err(IppError::MalformedResponse);
        }
        let name_len = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        pos += 2;
        if pos + name_len + 2 > bytes.len() {
            return Err(IppError::MalformedResponse);
        }
        let name_bytes = &bytes[pos..pos + name_len];
        pos += name_len;

        let val_len = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        pos += 2;
        if pos + val_len > bytes.len() {
            return Err(IppError::MalformedResponse);
        }
        let val_bytes = &bytes[pos..pos + val_len];
        pos += val_len;

        if name_len > 0 {
            current_name = String::from_utf8_lossy(name_bytes).to_string();
        }
        if current_name.is_empty() {
            continue;
        }

        let decoded = match tag {
            TAG_BOOLEAN if val_len == 1 => Some(if val_bytes[0] != 0 {
                "true".to_string()
            } else {
                "false".to_string()
            }),
            TAG_INTEGER | TAG_ENUM if val_len == 4 => Some(
                i32::from_be_bytes([val_bytes[0], val_bytes[1], val_bytes[2], val_bytes[3]])
                    .to_string(),
            ),
            TAG_TEXT_WITHOUT_LANG..=TAG_MIME_MEDIA_TYPE => {
                Some(String::from_utf8_lossy(val_bytes).to_string())
            }
            _ => None,
        };

        if let Some(v) = decoded {
            attributes.entry(current_name.clone()).or_default().push(v);
        }
    }

    Ok(ParsedIppResponse {
        status_code,
        attributes,
    })
}

fn first_attr(map: &BTreeMap<String, Vec<String>>, key: &str) -> Option<String> {
    map.get(key)
        .and_then(|vals| vals.first())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn map_printer_state(code: &str) -> String {
    match code {
        "3" => "idle".to_string(),
        "4" => "processing".to_string(),
        "5" => "stopped".to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_ipp_response_with_multivalue_attributes() {
        let mut raw = Vec::new();
        push_header(&mut raw, (2, 0), 0x0000, 1);
        raw.push(0x04); // printer-attributes-tag
        push_str_attr(
            &mut raw,
            TAG_TEXT_WITHOUT_LANG,
            "printer-make-and-model",
            "Brother HL-L3270CDW",
        );
        push_str_attr(
            &mut raw,
            TAG_MIME_MEDIA_TYPE,
            "document-format-supported",
            "application/pdf",
        );
        push_str_attr(&mut raw, TAG_MIME_MEDIA_TYPE, "", "image/jpeg");
        push_str_attr(&mut raw, TAG_KEYWORD, "sides-supported", "one-sided");
        push_str_attr(&mut raw, TAG_KEYWORD, "", "two-sided-long-edge");
        raw.push(TAG_BOOLEAN);
        raw.extend_from_slice(&("color-supported".len() as u16).to_be_bytes());
        raw.extend_from_slice(b"color-supported");
        raw.extend_from_slice(&1u16.to_be_bytes());
        raw.push(1);
        raw.push(TAG_END_OF_ATTRIBUTES);

        let parsed = decode_ipp_response(&raw).unwrap();
        assert_eq!(parsed.status_code, 0);
        assert_eq!(
            first_attr(&parsed.attributes, "printer-make-and-model").as_deref(),
            Some("Brother HL-L3270CDW")
        );
        assert_eq!(
            parsed.attributes.get("document-format-supported").unwrap(),
            &vec!["application/pdf".to_string(), "image/jpeg".to_string()]
        );
        assert_eq!(
            first_attr(&parsed.attributes, "color-supported").as_deref(),
            Some("true")
        );
    }

    #[test]
    fn encodes_print_job_and_maps_iso_and_ansi_media() {
        let opts = IppPrintOptions {
            job_name: "Flyer.pdf".to_string(),
            copies: 3,
            sides: Some("two-sided-long-edge".to_string()),
            color_mode: Some("color".to_string()),
            media: paper_keyword_to_ipp_media("tabloid").map(str::to_string),
            ..Default::default()
        };
        let payload = b"%PDF-1.4\n%%EOF\n";
        let frame = encode_print_job((2, 0), 7, "ipp://192.168.1.50:631/ipp/print", &opts, payload);
        assert_eq!(&frame[0..4], &[2, 0, 0, 2]);
        assert!(frame.ends_with(payload));
        assert_eq!(paper_keyword_to_ipp_media("a4"), Some("iso_a4_210x297mm"));
        assert_eq!(paper_keyword_to_ipp_media("letter"), Some("na_letter_8.5x11in"));
        assert_eq!(paper_keyword_to_ipp_media("super_b"), Some("na_super-b_13x19in"));
    }

    #[tokio::test]
    async fn reqwest_client_supports_https_scheme() {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_millis(500))
            .build()
            .expect("build client");
        let err = client
            .get("https://127.0.0.1:1/")
            .send()
            .await
            .expect_err("loopback port 1 deve fallire");
        let mut chain = err.to_string();
        let mut src = std::error::Error::source(&err);
        while let Some(s) = src {
            chain.push_str(" | ");
            chain.push_str(&s.to_string());
            src = s.source();
        }
        assert!(
            !chain.to_ascii_lowercase().contains("scheme is not http"),
            "Backend TLS mancante in keyplate-net: {chain}"
        );
    }
}