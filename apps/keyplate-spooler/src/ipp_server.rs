use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, RwLock};

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use tracing::info;
use uuid::Uuid;

use crate::model::{SpoolJob, SpoolJobStatus};
use crate::store::{SpoolStore, sanitize_file_name, unix_now};

const OP_PRINT_JOB: u16 = 0x0002;
const OP_VALIDATE_JOB: u16 = 0x0004;
const OP_CREATE_JOB: u16 = 0x0005;
const OP_SEND_DOCUMENT: u16 = 0x0006;
const OP_CANCEL_JOB: u16 = 0x0008;
const OP_GET_JOB_ATTRIBUTES: u16 = 0x0009;
const OP_GET_JOBS: u16 = 0x000A;
const OP_GET_PRINTER_ATTRIBUTES: u16 = 0x000B;

const STATUS_OK: u16 = 0x0000;
const STATUS_CLIENT_BAD_REQUEST: u16 = 0x0400;
const STATUS_CLIENT_NOT_FOUND: u16 = 0x0406;
const STATUS_SERVER_OP_NOT_SUPPORTED: u16 = 0x0501;
const STATUS_SERVER_INTERNAL_ERROR: u16 = 0x0500;

const TAG_OPERATION_ATTRIBUTES: u8 = 0x01;
const TAG_JOB_ATTRIBUTES: u8 = 0x02;
const TAG_END_OF_ATTRIBUTES: u8 = 0x03;
const TAG_PRINTER_ATTRIBUTES: u8 = 0x04;

const TAG_INTEGER: u8 = 0x21;
const TAG_BOOLEAN: u8 = 0x22;
const TAG_ENUM: u8 = 0x23;
const TAG_TEXT_WITH_LANG: u8 = 0x35;
const TAG_NAME_WITH_LANG: u8 = 0x36;
const TAG_TEXT_WITHOUT_LANG: u8 = 0x41;
const TAG_NAME_WITHOUT_LANG: u8 = 0x42;
const TAG_KEYWORD: u8 = 0x44;
const TAG_URI: u8 = 0x45;
const TAG_URI_SCHEME: u8 = 0x46;
const TAG_CHARSET: u8 = 0x47;
const TAG_NATURAL_LANGUAGE: u8 = 0x48;
const TAG_MIME_MEDIA_TYPE: u8 = 0x49;

#[derive(Debug, Clone)]
struct PendingIppJob {
    job_name: String,
    user_name: String,
    copies: u32,
    media: String,
    spool_job_id: Option<String>,
}

#[derive(Clone)]
pub struct IppVirtualPrinter {
    printer_name: String,
    next_job_id: Arc<AtomicI32>,
    jobs: Arc<RwLock<HashMap<i32, PendingIppJob>>>,
}

impl IppVirtualPrinter {
    pub fn new(printer_name: String) -> Self {
        let clean = printer_name.trim();
        Self {
            printer_name: if clean.is_empty() {
                "Keyplate Studio Hold".to_string()
            } else {
                clean.to_string()
            },
            next_job_id: Arc::new(AtomicI32::new(1)),
            jobs: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn printer_name(&self) -> &str {
        &self.printer_name
    }
}

#[derive(Debug)]
struct ParsedIppRequest {
    version: (u8, u8),
    operation_id: u16,
    request_id: u32,
    attributes: BTreeMap<String, Vec<String>>,
    document: Vec<u8>,
}

pub async fn handle_ipp_http(
    ipp: &IppVirtualPrinter,
    store: &SpoolStore,
    headers: &HeaderMap,
    body: Body,
    max_upload_bytes: u64,
) -> Response {
    let limit = (max_upload_bytes as usize).saturating_add(64 * 1024);
    let raw = match to_bytes(body, limit).await {
        Ok(b) => b,
        Err(_) => {
            return ipp_http_response(encode_simple_status(
                (2, 0),
                STATUS_CLIENT_BAD_REQUEST,
                1,
                "request body too large or unreadable",
            ));
        }
    };

    let host_hdr = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("127.0.0.1:8740");
    let printer_uri = format!("ipp://{host_hdr}/ipp/print");

    let reply = handle_ipp_bytes(ipp, store, &printer_uri, &raw);
    ipp_http_response(reply)
}

fn ipp_http_response(bytes: Vec<u8>) -> Response {
    let mut resp = (StatusCode::OK, bytes).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/ipp"),
    );
    resp
}

pub fn handle_ipp_bytes(
    ipp: &IppVirtualPrinter,
    store: &SpoolStore,
    printer_uri: &str,
    raw: &[u8],
) -> Vec<u8> {
    let Ok(req) = decode_ipp_request(raw) else {
        return encode_simple_status(
            (2, 0),
            STATUS_CLIENT_BAD_REQUEST,
            1,
            "malformed IPP request",
        );
    };

    let ver = normalize_reply_version(req.version);

    match req.operation_id {
        OP_GET_PRINTER_ATTRIBUTES => {
            encode_printer_attributes(ver, req.request_id, printer_uri, ipp.printer_name())
        }
        OP_VALIDATE_JOB => encode_simple_status(ver, STATUS_OK, req.request_id, "successful-ok"),
        OP_PRINT_JOB => {
            if req.document.is_empty() {
                return encode_simple_status(
                    ver,
                    STATUS_CLIENT_BAD_REQUEST,
                    req.request_id,
                    "empty document payload",
                );
            }
            let meta = extract_job_meta(&req.attributes);
            let doc_fmt = first_attr(&req.attributes, "document-format");
            match save_document_to_hold(store, &meta, doc_fmt.as_deref(), &req.document) {
                Ok(spool_job) => {
                    let ipp_id = ipp.next_job_id.fetch_add(1, Ordering::Relaxed);
                    {
                        let mut guard = ipp.jobs.write().expect("lock ipp jobs");
                        guard.insert(
                            ipp_id,
                            PendingIppJob {
                                spool_job_id: Some(spool_job.id.clone()),
                                ..meta
                            },
                        );
                    }
                    info!(
                        ipp_job_id = ipp_id,
                        spool_id = %spool_job.id,
                        file = %spool_job.file_name,
                        bytes = spool_job.source_bytes,
                        "Documento ricevuto via Stampante Virtuale IPP -> Hold Queue"
                    );
                    encode_job_created_response(ver, req.request_id, printer_uri, ipp_id, 4)
                }
                Err(msg) => encode_simple_status(ver, STATUS_SERVER_INTERNAL_ERROR, req.request_id, &msg),
            }
        }
        OP_CREATE_JOB => {
            let meta = extract_job_meta(&req.attributes);
            let ipp_id = ipp.next_job_id.fetch_add(1, Ordering::Relaxed);
            {
                let mut guard = ipp.jobs.write().expect("lock ipp jobs");
                guard.insert(ipp_id, meta);
            }
            encode_job_created_response(ver, req.request_id, printer_uri, ipp_id, 4)
        }
        OP_SEND_DOCUMENT => {
            let ipp_id = first_attr(&req.attributes, "job-id")
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            let meta = {
                let guard = ipp.jobs.read().expect("lock ipp jobs");
                guard.get(&ipp_id).cloned()
            }
            .unwrap_or_else(|| extract_job_meta(&req.attributes));

            if req.document.is_empty() {
                return encode_job_created_response(ver, req.request_id, printer_uri, ipp_id.max(1), 4);
            }
            let doc_fmt = first_attr(&req.attributes, "document-format");
            match save_document_to_hold(store, &meta, doc_fmt.as_deref(), &req.document) {
                Ok(spool_job) => {
                    let final_id = if ipp_id > 0 {
                        ipp_id
                    } else {
                        ipp.next_job_id.fetch_add(1, Ordering::Relaxed)
                    };
                    {
                        let mut guard = ipp.jobs.write().expect("lock ipp jobs");
                        guard.insert(
                            final_id,
                            PendingIppJob {
                                spool_job_id: Some(spool_job.id.clone()),
                                ..meta
                            },
                        );
                    }
                    info!(
                        ipp_job_id = final_id,
                        spool_id = %spool_job.id,
                        file = %spool_job.file_name,
                        bytes = spool_job.source_bytes,
                        "Documento ricevuto via IPP Send-Document -> Hold Queue"
                    );
                    encode_job_created_response(ver, req.request_id, printer_uri, final_id, 4)
                }
                Err(msg) => encode_simple_status(ver, STATUS_SERVER_INTERNAL_ERROR, req.request_id, &msg),
            }
        }
        OP_GET_JOB_ATTRIBUTES => {
            let ipp_id = first_attr(&req.attributes, "job-id")
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            let existing = {
                let guard = ipp.jobs.read().expect("lock ipp jobs");
                guard.get(&ipp_id).cloned()
            };
            match existing {
                Some(entry) => {
                    let state = entry
                        .spool_job_id
                        .as_deref()
                        .and_then(|sid| store.get_job(sid))
                        .map(|j| spool_status_to_ipp_state(j.status))
                        .unwrap_or(9); // completed
                    encode_job_created_response(ver, req.request_id, printer_uri, ipp_id, state)
                }
                None => encode_simple_status(ver, STATUS_CLIENT_NOT_FOUND, req.request_id, "job not found"),
            }
        }
        OP_GET_JOBS => encode_get_jobs_response(ver, req.request_id, printer_uri, ipp, store),
        OP_CANCEL_JOB => {
            if let Some(ipp_id) = first_attr(&req.attributes, "job-id").and_then(|s| s.parse::<i32>().ok()) {
                let spool_id = {
                    let mut guard = ipp.jobs.write().expect("lock ipp jobs");
                    guard.remove(&ipp_id).and_then(|j| j.spool_job_id)
                };
                if let Some(sid) = spool_id {
                    let _ = store.delete_job(&sid);
                }
            }
            encode_simple_status(ver, STATUS_OK, req.request_id, "successful-ok")
        }
        _ => encode_simple_status(
            ver,
            STATUS_SERVER_OP_NOT_SUPPORTED,
            req.request_id,
            "operation not supported",
        ),
    }
}

fn extract_job_meta(attrs: &BTreeMap<String, Vec<String>>) -> PendingIppJob {
    let job_name = first_attr(attrs, "job-name").unwrap_or_else(|| "Stampa IPP".to_string());
    let user_name =
        first_attr(attrs, "requesting-user-name").unwrap_or_else(|| "LAN Client".to_string());
    let copies = first_attr(attrs, "copies")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(1)
        .clamp(1, 999);
    let media = first_attr(attrs, "media")
        .map(|m| humanize_ipp_media(&m))
        .unwrap_or_default();
    PendingIppJob {
        job_name,
        user_name,
        copies,
        media,
        spool_job_id: None,
    }
}

fn save_document_to_hold(
    store: &SpoolStore,
    meta: &PendingIppJob,
    document_format: Option<&str>,
    bytes: &[u8],
) -> Result<SpoolJob, String> {
    let ext = detect_extension(document_format, bytes);
    let raw_name = if meta
        .job_name
        .to_ascii_lowercase()
        .ends_with(&format!(".{ext}"))
    {
        meta.job_name.clone()
    } else {
        format!("{}.{ext}", meta.job_name)
    };
    let (file_name, source_ext) = sanitize_file_name(&raw_name);
    let id = Uuid::new_v4().to_string();
    let dest = store.source_path(&id, &source_ext);
    std::fs::write(&dest, bytes).map_err(|e| format!("errore scrittura file IPP su disco: {e}"))?;

    let now = unix_now();
    let job = SpoolJob {
        id,
        file_name,
        source_ext,
        status: SpoolJobStatus::Hold,
        printer_id: String::new(),
        printer_name: "Keyplate Virtual IPP".to_string(),
        printer_ip: String::new(),
        raw_port: 9100,
        origin: format!("IPP ({})", meta.user_name),
        owner_user: Some(meta.user_name.clone()),
        project_tag: None,
        paper_label: meta.media.clone(),
        engine_label: "IPP Hold".to_string(),
        summary: "Ricevuto via Stampante Virtuale IPP · pronto per Prepress".to_string(),
        copies: meta.copies,
        source_bytes: bytes.len() as u64,
        payload_bytes: 0,
        payload_ext: None,
        bytes_sent: 0,
        has_source: true,
        has_payload: false,
        settings_json: None,
        created_at: now,
        updated_at: now,
        queued_at: None,
        printed_at: None,
        print_count: 0,
        last_error: None,
    };

    store.insert_job(job).map_err(|e| e.to_string())
}

fn detect_extension(document_format: Option<&str>, bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"%PDF-") {
        return "pdf";
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return "jpg";
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1A\n") {
        return "png";
    }
    if bytes.starts_with(b"%!PS") {
        return "ps";
    }
    if let Some(ct) = document_format.map(|s| s.to_ascii_lowercase()) {
        if ct.contains("pdf") {
            return "pdf";
        }
        if ct.contains("jpeg") || ct.contains("jpg") {
            return "jpg";
        }
        if ct.contains("png") {
            return "png";
        }
        if ct.contains("postscript") {
            return "ps";
        }
    }
    "pdf"
}

fn humanize_ipp_media(raw: &str) -> String {
    let low = raw.to_ascii_lowercase();
    if low.contains("sra3") {
        "SRA3".to_string()
    } else if low.contains("iso_a3") {
        "A3".to_string()
    } else if low.contains("iso_a4") {
        "A4".to_string()
    } else if low.contains("iso_a5") {
        "A5".to_string()
    } else if low.contains("na_letter") {
        "Letter".to_string()
    } else if low.contains("na_legal") {
        "Legal".to_string()
    } else if low.contains("na_ledger") || low.contains("11x17") {
        "Tabloid".to_string()
    } else {
        raw.to_string()
    }
}

fn spool_status_to_ipp_state(status: SpoolJobStatus) -> i32 {
    match status {
        SpoolJobStatus::Hold | SpoolJobStatus::Processed => 4, // pending-held
        SpoolJobStatus::Queued => 3,                           // pending
        SpoolJobStatus::Printing => 5,                         // processing
        SpoolJobStatus::Printed => 9,                          // completed
        SpoolJobStatus::Error => 8,                            // aborted
    }
}

fn normalize_reply_version(v: (u8, u8)) -> (u8, u8) {
    match v {
        (1, 0) | (1, 1) => v,
        _ => (2, 0),
    }
}

fn decode_ipp_request(bytes: &[u8]) -> Result<ParsedIppRequest, ()> {
    if bytes.len() < 9 {
        return Err(());
    }
    let version = (bytes[0], bytes[1]);
    let operation_id = u16::from_be_bytes([bytes[2], bytes[3]]);
    let request_id = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);

    let mut pos = 8usize;
    let mut attributes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current_name = String::new();
    let mut found_end = false;

    while pos < bytes.len() {
        let tag = bytes[pos];
        pos += 1;

        if tag == TAG_END_OF_ATTRIBUTES {
            found_end = true;
            break;
        }
        if tag < 0x10 {
            current_name.clear();
            continue;
        }

        if pos + 2 > bytes.len() {
            return Err(());
        }
        let name_len = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        pos += 2;
        if pos + name_len + 2 > bytes.len() {
            return Err(());
        }
        let name_bytes = &bytes[pos..pos + name_len];
        pos += name_len;

        let val_len = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        pos += 2;
        if pos + val_len > bytes.len() {
            return Err(());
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
            TAG_TEXT_WITH_LANG | TAG_NAME_WITH_LANG => decode_with_language(val_bytes),
            TAG_TEXT_WITHOUT_LANG..=TAG_MIME_MEDIA_TYPE => {
                Some(String::from_utf8_lossy(val_bytes).to_string())
            }
            _ => None,
        };

        if let Some(v) = decoded {
            attributes.entry(current_name.clone()).or_default().push(v);
        }
    }

    if !found_end {
        return Err(());
    }

    Ok(ParsedIppRequest {
        version,
        operation_id,
        request_id,
        attributes,
        document: bytes[pos..].to_vec(),
    })
}

fn decode_with_language(val: &[u8]) -> Option<String> {
    if val.len() < 4 {
        return None;
    }
    let lang_len = u16::from_be_bytes([val[0], val[1]]) as usize;
    let text_len_pos = 2 + lang_len;
    if text_len_pos + 2 > val.len() {
        return None;
    }
    let text_len = u16::from_be_bytes([val[text_len_pos], val[text_len_pos + 1]]) as usize;
    let text_start = text_len_pos + 2;
    if text_start + text_len > val.len() {
        return None;
    }
    Some(String::from_utf8_lossy(&val[text_start..text_start + text_len]).to_string())
}

fn first_attr(map: &BTreeMap<String, Vec<String>>, key: &str) -> Option<String> {
    map.get(key)
        .and_then(|vals| vals.first())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn encode_simple_status(version: (u8, u8), status: u16, request_id: u32, msg: &str) -> Vec<u8> {
    let mut buf = Vec::with_capacity(128);
    push_header(&mut buf, version, status, request_id);
    buf.push(TAG_OPERATION_ATTRIBUTES);
    push_str_attr(&mut buf, TAG_CHARSET, "attributes-charset", "utf-8");
    push_str_attr(&mut buf, TAG_NATURAL_LANGUAGE, "attributes-natural-language", "en");
    push_str_attr(&mut buf, TAG_TEXT_WITHOUT_LANG, "status-message", msg);
    buf.push(TAG_END_OF_ATTRIBUTES);
    buf
}

fn encode_job_created_response(
    version: (u8, u8),
    request_id: u32,
    printer_uri: &str,
    job_id: i32,
    job_state: i32,
) -> Vec<u8> {
    let mut buf = Vec::with_capacity(256);
    push_header(&mut buf, version, STATUS_OK, request_id);
    buf.push(TAG_OPERATION_ATTRIBUTES);
    push_str_attr(&mut buf, TAG_CHARSET, "attributes-charset", "utf-8");
    push_str_attr(&mut buf, TAG_NATURAL_LANGUAGE, "attributes-natural-language", "en");
    push_str_attr(&mut buf, TAG_TEXT_WITHOUT_LANG, "status-message", "successful-ok");

    buf.push(TAG_JOB_ATTRIBUTES);
    let job_uri = format!("{printer_uri}/jobs/{job_id}");
    push_str_attr(&mut buf, TAG_URI, "job-uri", &job_uri);
    push_int_attr(&mut buf, TAG_INTEGER, "job-id", job_id);
    push_int_attr(&mut buf, TAG_ENUM, "job-state", job_state);
    push_str_attr(&mut buf, TAG_KEYWORD, "job-state-reasons", "job-hold-until-specified");
    buf.push(TAG_END_OF_ATTRIBUTES);
    buf
}

fn encode_get_jobs_response(
    version: (u8, u8),
    request_id: u32,
    printer_uri: &str,
    ipp: &IppVirtualPrinter,
    store: &SpoolStore,
) -> Vec<u8> {
    let mut buf = Vec::with_capacity(512);
    push_header(&mut buf, version, STATUS_OK, request_id);
    buf.push(TAG_OPERATION_ATTRIBUTES);
    push_str_attr(&mut buf, TAG_CHARSET, "attributes-charset", "utf-8");
    push_str_attr(&mut buf, TAG_NATURAL_LANGUAGE, "attributes-natural-language", "en");
    push_str_attr(&mut buf, TAG_TEXT_WITHOUT_LANG, "status-message", "successful-ok");

    let snapshot: Vec<(i32, PendingIppJob)> = {
        let guard = ipp.jobs.read().expect("lock ipp jobs");
        guard.iter().map(|(id, j)| (*id, j.clone())).collect()
    };

    for (job_id, entry) in snapshot {
        let Some(sid) = entry.spool_job_id.as_deref() else {
            continue;
        };
        let Some(sj) = store.get_job(sid) else {
            continue;
        };
        buf.push(TAG_JOB_ATTRIBUTES);
        let job_uri = format!("{printer_uri}/jobs/{job_id}");
        push_str_attr(&mut buf, TAG_URI, "job-uri", &job_uri);
        push_int_attr(&mut buf, TAG_INTEGER, "job-id", job_id);
        push_str_attr(&mut buf, TAG_NAME_WITHOUT_LANG, "job-name", &sj.file_name);
        push_int_attr(&mut buf, TAG_ENUM, "job-state", spool_status_to_ipp_state(sj.status));
    }

    buf.push(TAG_END_OF_ATTRIBUTES);
    buf
}

fn encode_printer_attributes(
    version: (u8, u8),
    request_id: u32,
    printer_uri: &str,
    printer_name: &str,
) -> Vec<u8> {
    let mut buf = Vec::with_capacity(1024);
    push_header(&mut buf, version, STATUS_OK, request_id);

    buf.push(TAG_OPERATION_ATTRIBUTES);
    push_str_attr(&mut buf, TAG_CHARSET, "attributes-charset", "utf-8");
    push_str_attr(&mut buf, TAG_NATURAL_LANGUAGE, "attributes-natural-language", "en");
    push_str_attr(&mut buf, TAG_TEXT_WITHOUT_LANG, "status-message", "successful-ok");

    buf.push(TAG_PRINTER_ATTRIBUTES);
    push_str_attr(&mut buf, TAG_URI, "printer-uri-supported", printer_uri);
    push_str_attr(&mut buf, TAG_KEYWORD, "uri-security-supported", "none");
    push_str_attr(&mut buf, TAG_KEYWORD, "uri-authentication-supported", "none");
    push_str_attr(&mut buf, TAG_NAME_WITHOUT_LANG, "printer-name", printer_name);
    push_str_attr(
        &mut buf,
        TAG_TEXT_WITHOUT_LANG,
        "printer-make-and-model",
        "Keyplate Virtual IPP Hold Queue",
    );
    push_str_attr(
        &mut buf,
        TAG_TEXT_WITHOUT_LANG,
        "printer-info",
        "Keyplate Studio Prepress Hold Queue",
    );
    push_int_attr(&mut buf, TAG_ENUM, "printer-state", 3); // idle
    push_str_attr(&mut buf, TAG_KEYWORD, "printer-state-reasons", "none");
    push_bool_attr(&mut buf, "printer-is-accepting-jobs", true);
    push_bool_attr(&mut buf, "color-supported", true);
    push_int_attr(&mut buf, TAG_INTEGER, "queued-job-count", 0);
    push_str_attr(&mut buf, TAG_KEYWORD, "pdl-override-supported", "attempted");

    push_str_list(
        &mut buf,
        TAG_KEYWORD,
        "ipp-versions-supported",
        &["1.1", "2.0"],
    );
    push_enum_list(
        &mut buf,
        "operations-supported",
        &[
            OP_PRINT_JOB as i32,
            OP_VALIDATE_JOB as i32,
            OP_CREATE_JOB as i32,
            OP_SEND_DOCUMENT as i32,
            OP_CANCEL_JOB as i32,
            OP_GET_JOB_ATTRIBUTES as i32,
            OP_GET_JOBS as i32,
            OP_GET_PRINTER_ATTRIBUTES as i32,
        ],
    );
    push_str_attr(&mut buf, TAG_CHARSET, "charset-configured", "utf-8");
    push_str_attr(&mut buf, TAG_CHARSET, "charset-supported", "utf-8");
    push_str_attr(
        &mut buf,
        TAG_NATURAL_LANGUAGE,
        "natural-language-configured",
        "en",
    );
    push_str_attr(
        &mut buf,
        TAG_NATURAL_LANGUAGE,
        "generated-natural-language-supported",
        "en",
    );
    push_str_attr(
        &mut buf,
        TAG_MIME_MEDIA_TYPE,
        "document-format-default",
        "application/pdf",
    );
    push_str_list(
        &mut buf,
        TAG_MIME_MEDIA_TYPE,
        "document-format-supported",
        &[
            "application/pdf",
            "image/jpeg",
            "image/png",
            "application/octet-stream",
        ],
    );
    push_str_attr(&mut buf, TAG_KEYWORD, "compression-supported", "none");
    push_str_attr(&mut buf, TAG_KEYWORD, "sides-default", "one-sided");
    push_str_list(
        &mut buf,
        TAG_KEYWORD,
        "sides-supported",
        &["one-sided", "two-sided-long-edge", "two-sided-short-edge"],
    );
    push_str_attr(&mut buf, TAG_KEYWORD, "print-color-mode-default", "color");
    push_str_list(
        &mut buf,
        TAG_KEYWORD,
        "print-color-mode-supported",
        &["color", "monochrome", "auto"],
    );
    push_str_attr(&mut buf, TAG_KEYWORD, "media-default", "iso_a4_210x297mm");
    push_str_list(
        &mut buf,
        TAG_KEYWORD,
        "media-supported",
        &[
            "iso_a4_210x297mm",
            "iso_a3_297x420mm",
            "iso_sra3_320x450mm",
            "iso_a5_148x210mm",
            "na_letter_8.5x11in",
            "na_legal_8.5x14in",
            "na_ledger_11x17in",
        ],
    );
    push_str_attr(&mut buf, TAG_URI_SCHEME, "reference-uri-schemes-supported", "ipp");

    buf.push(TAG_END_OF_ATTRIBUTES);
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

fn push_str_list(buf: &mut Vec<u8>, tag: u8, name: &str, values: &[&str]) {
    for (idx, val) in values.iter().enumerate() {
        push_str_attr(buf, tag, if idx == 0 { name } else { "" }, val);
    }
}

fn push_int_attr(buf: &mut Vec<u8>, tag: u8, name: &str, value: i32) {
    buf.push(tag);
    buf.extend_from_slice(&(name.len() as u16).to_be_bytes());
    buf.extend_from_slice(name.as_bytes());
    buf.extend_from_slice(&4u16.to_be_bytes());
    buf.extend_from_slice(&value.to_be_bytes());
}

fn push_enum_list(buf: &mut Vec<u8>, name: &str, values: &[i32]) {
    for (idx, val) in values.iter().enumerate() {
        push_int_attr(buf, TAG_ENUM, if idx == 0 { name } else { "" }, *val);
    }
}

fn push_bool_attr(buf: &mut Vec<u8>, name: &str, value: bool) {
    buf.push(TAG_BOOLEAN);
    buf.extend_from_slice(&(name.len() as u16).to_be_bytes());
    buf.extend_from_slice(name.as_bytes());
    buf.extend_from_slice(&1u16.to_be_bytes());
    buf.push(u8::from(value));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_test_req(op: u16, attrs: &[(&str, u8, &str)], doc: &[u8]) -> Vec<u8> {
        let mut buf = Vec::new();
        push_header(&mut buf, (2, 0), op, 42);
        buf.push(TAG_OPERATION_ATTRIBUTES);
        push_str_attr(&mut buf, TAG_CHARSET, "attributes-charset", "utf-8");
        push_str_attr(&mut buf, TAG_NATURAL_LANGUAGE, "attributes-natural-language", "en");
        for (name, tag, val) in attrs {
            push_str_attr(&mut buf, *tag, name, val);
        }
        buf.push(TAG_END_OF_ATTRIBUTES);
        buf.extend_from_slice(doc);
        buf
    }

    #[test]
    fn ipp_virtual_printer_handles_attributes_and_print_job_to_hold() {
        let dir = std::env::temp_dir().join(format!("kp_ipp_srv_{}", Uuid::new_v4()));
        let store = SpoolStore::open(dir.clone()).unwrap();
        let ipp = IppVirtualPrinter::new("Keyplate Virtual".to_string());
        let uri = "ipp://127.0.0.1:8740/ipp/print";

        // 1. Get-Printer-Attributes
        let get_req = build_test_req(OP_GET_PRINTER_ATTRIBUTES, &[("printer-uri", TAG_URI, uri)], &[]);
        let get_resp = handle_ipp_bytes(&ipp, &store, uri, &get_req);
        assert_eq!(&get_resp[0..4], &[2, 0, 0, 0]);
        assert!(String::from_utf8_lossy(&get_resp).contains("application/pdf"));

        // 2. Print-Job -> salva PDF in Hold Queue
        let pdf = b"%PDF-1.4\n1 0 obj << >> endobj\n%%EOF\n";
        let print_req = build_test_req(
            OP_PRINT_JOB,
            &[
                ("printer-uri", TAG_URI, uri),
                ("requesting-user-name", TAG_NAME_WITHOUT_LANG, "daniele"),
                ("job-name", TAG_NAME_WITHOUT_LANG, "Brochure Estate"),
                ("document-format", TAG_MIME_MEDIA_TYPE, "application/pdf"),
            ],
            pdf,
        );
        let print_resp = handle_ipp_bytes(&ipp, &store, uri, &print_req);
        assert_eq!(&print_resp[2..4], &[0, 0]);

        let jobs = store.list_jobs();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].status, SpoolJobStatus::Hold);
        assert_eq!(jobs[0].file_name, "Brochure Estate.pdf");
        assert_eq!(jobs[0].origin, "IPP (daniele)");
        assert!(jobs[0].has_source);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ipp_create_job_and_send_document_flow_stores_in_hold() {
        let dir = std::env::temp_dir().join(format!("kp_ipp_2step_{}", Uuid::new_v4()));
        let store = SpoolStore::open(dir.clone()).unwrap();
        let ipp = IppVirtualPrinter::new("Keyplate Studio".to_string());
        let uri = "ipp://127.0.0.1:8740/ipp/print";

        let create_req = build_test_req(
            OP_CREATE_JOB,
            &[
                ("printer-uri", TAG_URI, uri),
                ("requesting-user-name", TAG_NAME_WITHOUT_LANG, "macbook"),
                ("job-name", TAG_NAME_WITHOUT_LANG, "Locandina"),
            ],
            &[],
        );
        let create_resp = handle_ipp_bytes(&ipp, &store, uri, &create_req);
        assert_eq!(&create_resp[2..4], &[0, 0]);

        let mut send_req = Vec::new();
        push_header(&mut send_req, (2, 0), OP_SEND_DOCUMENT, 43);
        send_req.push(TAG_OPERATION_ATTRIBUTES);
        push_str_attr(&mut send_req, TAG_CHARSET, "attributes-charset", "utf-8");
        push_str_attr(&mut send_req, TAG_NATURAL_LANGUAGE, "attributes-natural-language", "en");
        push_str_attr(&mut send_req, TAG_URI, "printer-uri", uri);
        push_int_attr(&mut send_req, TAG_INTEGER, "job-id", 1);
        push_str_attr(&mut send_req, TAG_MIME_MEDIA_TYPE, "document-format", "application/pdf");
        send_req.push(TAG_END_OF_ATTRIBUTES);
        send_req.extend_from_slice(b"%PDF-1.7\n%%EOF\n");

        let send_resp = handle_ipp_bytes(&ipp, &store, uri, &send_req);
        assert_eq!(&send_resp[2..4], &[0, 0]);

        let jobs = store.list_jobs();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].file_name, "Locandina.pdf");
        assert_eq!(jobs[0].status, SpoolJobStatus::Hold);

        let _ = std::fs::remove_dir_all(dir);
    }
}