use std::path::Path;
use std::time::Duration;

use keyplate_core::config::SpoolerConfig;
use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::state::{load_or_create_config, save_config};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpoolJobDto {
    pub id: String,
    pub file_name: String,
    pub source_ext: String,
    pub status: String,
    pub printer_id: String,
    pub printer_name: String,
    pub printer_ip: String,
    pub raw_port: u16,
    pub origin: String,
    #[serde(default)]
    pub owner_user: Option<String>,
    #[serde(default)]
    pub project_tag: Option<String>,
    pub paper_label: String,
    pub engine_label: String,
    pub summary: String,
    pub copies: u32,
    pub source_bytes: u64,
    pub payload_bytes: u64,
    pub payload_ext: Option<String>,
    pub bytes_sent: u64,
    pub has_source: bool,
    pub has_payload: bool,
    pub settings_json: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
    pub queued_at: Option<u64>,
    pub printed_at: Option<u64>,
    pub print_count: u32,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpoolHealthDto {
    pub version: String,
    pub uptime_secs: u64,
    pub data_dir: String,
    pub hold_count: usize,
    pub processed_count: usize,
    pub queued_count: usize,
    pub printing_count: usize,
    pub printed_count: usize,
    pub error_count: usize,
    pub active_job_id: Option<String>,
    #[serde(default)]
    pub auth_mode: String,
}

fn build_http_client(timeout_secs: u64) -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| format!("errore client HTTP: {e}"))
}

fn clean_base_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("URL spooler non configurato".to_string());
    }
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Ok(format!("http://{trimmed}"));
    }
    Ok(trimmed.to_string())
}

fn default_origin_name(cfg: &SpoolerConfig) -> String {
    let custom = cfg.origin_name.trim();
    if !custom.is_empty() {
        return custom.to_string();
    }
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Keyplate Desktop".to_string())
}

fn apply_token(req: reqwest::RequestBuilder, token: &str) -> reqwest::RequestBuilder {
    let t = token.trim();
    if t.is_empty() {
        req
    } else {
        req.header("x-keyplate-token", t)
    }
}

async fn check_response(resp: reqwest::Response) -> Result<reqwest::Response, String> {
    if resp.status().is_success() {
        Ok(resp)
    } else {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        Err(format!("Spooler ({code}): {}", body.trim()))
    }
}

#[tauri::command]
pub fn get_spooler_config() -> SpoolerConfig {
    load_or_create_config().spooler
}

#[tauri::command]
pub fn save_spooler_config(spooler: SpoolerConfig) -> Result<SpoolerConfig, String> {
    let mut cfg = load_or_create_config();
    let cleaned = SpoolerConfig {
        enabled: spooler.enabled,
        url: spooler.url.trim().trim_end_matches('/').to_string(),
        token: spooler.token.trim().to_string(),
        origin_name: spooler.origin_name.trim().to_string(),
    };
    cfg.spooler = cleaned.clone();
    save_config(&cfg)?;
    Ok(cleaned)
}

#[tauri::command]
pub async fn spooler_health(
    url_override: Option<String>,
    token_override: Option<String>,
) -> Result<SpoolHealthDto, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(url_override.as_deref().unwrap_or(&cfg.url))?;
    let tok = token_override.unwrap_or(cfg.token);

    let client = build_http_client(4)?;
    let resp = apply_token(client.get(format!("{base}/api/health")), &tok)
        .send()
        .await
        .map_err(|e| format!("Spooler non raggiungibile ({base}): {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<SpoolHealthDto>()
        .await
        .map_err(|e| format!("risposta spooler non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_list_jobs() -> Result<Vec<SpoolJobDto>, String> {
    let cfg = load_or_create_config().spooler;
    if !cfg.enabled {
        return Ok(Vec::new());
    }
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(5)?;
    let resp = apply_token(client.get(format!("{base}/api/jobs")), &cfg.token)
        .send()
        .await
        .map_err(|e| format!("errore lettura coda spooler: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<Vec<SpoolJobDto>>()
        .await
        .map_err(|e| format!("risposta lista job non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_upload_files(
    paths: Vec<String>,
    printer_id: Option<String>,
) -> Result<Vec<SpoolJobDto>, String> {
    let cfg = load_or_create_config();
    if !cfg.spooler.enabled {
        return Err("Attiva prima lo Spooler di rete nelle Impostazioni.".to_string());
    }
    let base = clean_base_url(&cfg.spooler.url)?;
    let origin = default_origin_name(&cfg.spooler);

    let printer = printer_id
        .as_deref()
        .and_then(|id| cfg.printers.iter().find(|p| p.id == id))
        .or_else(|| cfg.printers.iter().find(|p| p.id == cfg.default_printer))
        .or_else(|| cfg.printers.first());

    let p_id = printer.map(|p| p.id.clone()).unwrap_or_default();
    let p_name = printer
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "Stampante".to_string());
    let p_ip = printer.map(|p| p.ip.clone()).unwrap_or_default();
    let p_port = printer.map(|p| p.raw_port).unwrap_or(9100).to_string();

    let client = build_http_client(120)?;
    let mut created = Vec::with_capacity(paths.len());

    for raw_path in paths {
        let p = Path::new(&raw_path);
        let file_name = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("documento.pdf")
            .to_string();
        let bytes = tokio::fs::read(p)
            .await
            .map_err(|e| format!("impossibile leggere {file_name}: {e}"))?;

        let query = [
            ("file_name", file_name.as_str()),
            ("printer_id", p_id.as_str()),
            ("printer_name", p_name.as_str()),
            ("printer_ip", p_ip.as_str()),
            ("raw_port", p_port.as_str()),
            ("origin", origin.as_str()),
        ];

        let req = apply_token(
            client
                .post(format!("{base}/api/jobs/upload"))
                .query(&query)
                .body(bytes),
            &cfg.spooler.token,
        );
        let resp = req
            .send()
            .await
            .map_err(|e| format!("errore upload {file_name}: {e}"))?;
        let resp = check_response(resp).await?;
        let job = resp
            .json::<SpoolJobDto>()
            .await
            .map_err(|e| format!("risposta upload non valida: {e}"))?;
        created.push(job);
    }

    Ok(created)
}

#[tauri::command]
pub async fn spooler_download_source(job_id: String, file_name: String) -> Result<String, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(60)?;

    let resp = apply_token(
        client.get(format!("{base}/api/jobs/{job_id}/source")),
        &cfg.token,
    )
    .send()
    .await
    .map_err(|e| format!("errore download sorgente: {e}"))?;
    let resp = check_response(resp).await?;
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("errore lettura stream sorgente: {e}"))?;

    let cache_dir = std::env::temp_dir().join("keyplate-spool-cache");
    tokio::fs::create_dir_all(&cache_dir)
        .await
        .map_err(|e| format!("impossibile creare cartella cache: {e}"))?;

    let safe_name: String = Path::new(&file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("documento.pdf")
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();

    let dest = cache_dir.join(format!("{job_id}_{safe_name}"));
    tokio::fs::write(&dest, &bytes)
        .await
        .map_err(|e| format!("errore salvataggio locale: {e}"))?;

    Ok(dest.display().to_string())
}

#[tauri::command]
pub async fn spooler_print_job(job_id: String) -> Result<SpoolJobDto, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(10)?;
    let resp = apply_token(
        client.post(format!("{base}/api/jobs/{job_id}/print")),
        &cfg.token,
    )
    .send()
    .await
    .map_err(|e| format!("errore invio in coda stampa: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<SpoolJobDto>()
        .await
        .map_err(|e| format!("risposta spooler non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_batch_print(job_ids: Vec<String>) -> Result<usize, String> {
    let mut queued = 0usize;
    for id in job_ids {
        spooler_print_job(id).await?;
        queued += 1;
    }
    Ok(queued)
}

#[tauri::command]
pub async fn spooler_hold_job(job_id: String) -> Result<SpoolJobDto, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(10)?;
    let resp = apply_token(
        client.post(format!("{base}/api/jobs/{job_id}/hold")),
        &cfg.token,
    )
    .send()
    .await
    .map_err(|e| format!("errore spostamento in Hold: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<SpoolJobDto>()
        .await
        .map_err(|e| format!("risposta spooler non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_delete_job(job_id: String) -> Result<(), String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(10)?;
    let resp = apply_token(
        client.delete(format!("{base}/api/jobs/{job_id}")),
        &cfg.token,
    )
    .send()
    .await
    .map_err(|e| format!("errore eliminazione job: {e}"))?;
    check_response(resp).await?;
    Ok(())
}

#[tauri::command]
pub async fn spooler_clear_printed() -> Result<usize, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(10)?;
    let resp = apply_token(
        client.post(format!("{base}/api/jobs/clear-printed")),
        &cfg.token,
    )
    .send()
    .await
    .map_err(|e| format!("errore pulizia completati: {e}"))?;
    let resp = check_response(resp).await?;
    let v: serde_json::Value = resp.json().await.unwrap_or_default();
    Ok(v.get("removed").and_then(|n| n.as_u64()).unwrap_or(0) as usize)
}

/// Carica un payload PostScript/PJL elaborato sullo spooler (aggiornando un job in Hold oppure creandone uno nuovo).
#[allow(clippy::too_many_arguments)]
pub async fn submit_payload_to_spooler(
    existing_job_id: Option<&str>,
    file_name: &str,
    payload_ext: &str,
    printer_id: &str,
    printer_name: &str,
    printer_ip: &str,
    raw_port: u16,
    paper_label: &str,
    engine_label: &str,
    summary: &str,
    copies: u32,
    auto_print: bool,
    payload_bytes: Vec<u8>,
) -> Result<SpoolJobDto, String> {
    let cfg = load_or_create_config().spooler;
    if !cfg.enabled {
        return Err("Lo Spooler di rete non è attivo nelle Impostazioni.".to_string());
    }
    let base = clean_base_url(&cfg.url)?;
    let origin = default_origin_name(&cfg);
    let client = build_http_client(180)?;

    let auto_str = if auto_print { "true" } else { "false" };
    let port_str = raw_port.to_string();
    let copies_str = copies.max(1).to_string();

    let resp = if let Some(jid) = existing_job_id.filter(|s| !s.trim().is_empty()) {
        let query = [
            ("auto_print", auto_str),
            ("payload_ext", payload_ext),
            ("printer_id", printer_id),
            ("printer_name", printer_name),
            ("printer_ip", printer_ip),
            ("raw_port", port_str.as_str()),
            ("paper_label", paper_label),
            ("engine_label", engine_label),
            ("summary", summary),
            ("copies", copies_str.as_str()),
        ];
        apply_token(
            client
                .post(format!("{base}/api/jobs/{jid}/payload"))
                .query(&query)
                .body(payload_bytes),
            &cfg.token,
        )
        .send()
        .await
    } else {
        let query = [
            ("file_name", file_name),
            ("auto_print", auto_str),
            ("payload_ext", payload_ext),
            ("printer_id", printer_id),
            ("printer_name", printer_name),
            ("printer_ip", printer_ip),
            ("raw_port", port_str.as_str()),
            ("origin", origin.as_str()),
            ("paper_label", paper_label),
            ("engine_label", engine_label),
            ("summary", summary),
            ("copies", copies_str.as_str()),
        ];
        apply_token(
            client
                .post(format!("{base}/api/jobs/submit-direct"))
                .query(&query)
                .body(payload_bytes),
            &cfg.token,
        )
        .send()
        .await
    }
    .map_err(|e| format!("errore invio job allo spooler: {e}"))?;

    let resp = check_response(resp).await?;
    resp.json::<SpoolJobDto>()
        .await
        .map_err(|e| format!("risposta spooler non valida: {e}"))
}

// ============================================================================
// Multiutente (RBAC), Accounting CSV & Proxy SNMP via Spooler
// ============================================================================

fn default_active_status() -> String {
    "active".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpoolUserDto {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub role: String,
    #[serde(default = "default_active_status")]
    pub status: String,
    #[serde(default)]
    pub avatar_data_url: Option<String>,
    pub has_api_key: bool,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpoolAuthContextDto {
    pub user_id: Option<String>,
    pub username: String,
    pub display_name: String,
    pub role: String,
    #[serde(default)]
    pub avatar_data_url: Option<String>,
    pub auth_via: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpoolAuthMeDto {
    pub auth_mode: String,
    pub user: SpoolAuthContextDto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpoolAuthSessionDto {
    pub token: String,
    pub user: SpoolUserDto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpoolAccountingEntryDto {
    pub id: String,
    pub timestamp: u64,
    pub job_id: String,
    pub file_name: String,
    pub username: String,
    pub origin: String,
    pub project_tag: Option<String>,
    pub printer_id: String,
    pub printer_name: String,
    pub paper_label: String,
    pub color_mode: String,
    pub copies: u32,
    pub estimated_pages: u32,
    pub payload_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpoolBucketTotalsDto {
    pub jobs: usize,
    pub copies: u64,
    pub pages: u64,
    pub color_pages: u64,
    pub mono_pages: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpoolAccountingReportDto {
    pub total_jobs: usize,
    pub total_copies: u64,
    pub total_pages: u64,
    pub color_pages: u64,
    pub mono_pages: u64,
    pub total_bytes: u64,
    pub by_user: std::collections::BTreeMap<String, SpoolBucketTotalsDto>,
    pub by_project: std::collections::BTreeMap<String, SpoolBucketTotalsDto>,
    pub entries: Vec<SpoolAccountingEntryDto>,
}

pub async fn proxy_snmp_via_spooler(
    ip: &str,
    community: &str,
) -> Result<keyplate_net::PrinterTelemetry, String> {
    let cfg = load_or_create_config().spooler;
    if !cfg.enabled {
        return Err("Spooler non attivo".to_string());
    }
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(6)?;
    let resp = apply_token(
        client
            .get(format!("{base}/api/proxy/snmp"))
            .query(&[("ip", ip), ("community", community)]),
        &cfg.token,
    )
    .send()
    .await
    .map_err(|e| format!("proxy SNMP spooler non raggiungibile: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<keyplate_net::PrinterTelemetry>()
        .await
        .map_err(|e| format!("risposta proxy SNMP non valida: {e}"))
}

pub async fn proxy_discover_via_spooler(
    subnet: Option<&str>,
    community: &str,
) -> Result<Vec<keyplate_net::DiscoveredPrinter>, String> {
    let cfg = load_or_create_config().spooler;
    if !cfg.enabled {
        return Err("Spooler non attivo".to_string());
    }
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(18)?;
    let mut query: Vec<(&str, &str)> = vec![("community", community)];
    if let Some(sub) = subnet.map(str::trim).filter(|s| !s.is_empty()) {
        query.push(("subnet", sub));
    }
    let resp = apply_token(
        client
            .get(format!("{base}/api/proxy/discover"))
            .query(&query),
        &cfg.token,
    )
    .send()
    .await
    .map_err(|e| format!("proxy discovery spooler non raggiungibile: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<Vec<keyplate_net::DiscoveredPrinter>>()
        .await
        .map_err(|e| format!("risposta proxy discovery non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_auth_me(
    url_override: Option<String>,
    token_override: Option<String>,
) -> Result<SpoolAuthMeDto, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(url_override.as_deref().unwrap_or(&cfg.url))?;
    let tok = token_override.unwrap_or(cfg.token);
    let client = build_http_client(5)?;
    let resp = apply_token(client.get(format!("{base}/api/auth/me")), &tok)
        .send()
        .await
        .map_err(|e| format!("Spooler non raggiungibile ({base}): {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<SpoolAuthMeDto>()
        .await
        .map_err(|e| format!("risposta auth/me non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_auth_bootstrap(
    url_override: Option<String>,
    username: String,
    display_name: String,
    password: String,
    avatar_data_url: Option<String>,
) -> Result<SpoolAuthSessionDto, String> {
    let mut cfg = load_or_create_config();
    let target_url = url_override.as_deref().unwrap_or(&cfg.spooler.url);
    let base = clean_base_url(target_url)?;
    let client = build_http_client(10)?;
    let resp = client
        .post(format!("{base}/api/auth/bootstrap"))
        .json(&serde_json::json!({
            "username": username,
            "display_name": display_name,
            "password": password,
            "avatar_data_url": avatar_data_url,
        }))
        .send()
        .await
        .map_err(|e| format!("errore bootstrap admin: {e}"))?;
    let resp = check_response(resp).await?;
    let session = resp
        .json::<SpoolAuthSessionDto>()
        .await
        .map_err(|e| format!("risposta bootstrap non valida: {e}"))?;

    cfg.spooler.enabled = true;
    cfg.spooler.url = base;
    cfg.spooler.token = session.token.clone();
    save_config(&cfg)?;
    Ok(session)
}

#[tauri::command]
pub async fn spooler_auth_login(
    url_override: Option<String>,
    username: String,
    password: String,
) -> Result<SpoolAuthSessionDto, String> {
    let mut cfg = load_or_create_config();
    let target_url = url_override.as_deref().unwrap_or(&cfg.spooler.url);
    let base = clean_base_url(target_url)?;
    let client = build_http_client(10)?;
    let resp = client
        .post(format!("{base}/api/auth/login"))
        .json(&serde_json::json!({
            "username": username,
            "password": password,
        }))
        .send()
        .await
        .map_err(|e| format!("errore login spooler: {e}"))?;
    let resp = check_response(resp).await?;
    let session = resp
        .json::<SpoolAuthSessionDto>()
        .await
        .map_err(|e| format!("risposta login non valida: {e}"))?;

    cfg.spooler.enabled = true;
    cfg.spooler.url = base;
    cfg.spooler.token = session.token.clone();
    save_config(&cfg)?;
    Ok(session)
}

#[tauri::command]
pub async fn spooler_auth_logout() -> Result<(), String> {
    let mut cfg = load_or_create_config();
    if let Ok(base) = clean_base_url(&cfg.spooler.url)
        && let Ok(client) = build_http_client(5)
    {
        let _ = apply_token(client.post(format!("{base}/api/auth/logout")), &cfg.spooler.token)
            .send()
            .await;
    }
    cfg.spooler.token.clear();
    save_config(&cfg)?;
    Ok(())
}

#[tauri::command]
pub async fn spooler_list_users() -> Result<Vec<SpoolUserDto>, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(8)?;
    let resp = apply_token(client.get(format!("{base}/api/users")), &cfg.token)
        .send()
        .await
        .map_err(|e| format!("errore lettura utenti: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<Vec<SpoolUserDto>>()
        .await
        .map_err(|e| format!("risposta lista utenti non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_create_user(
    username: String,
    display_name: String,
    password: String,
    role: String,
) -> Result<SpoolUserDto, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(8)?;
    let resp = apply_token(client.post(format!("{base}/api/users")), &cfg.token)
        .json(&serde_json::json!({
            "username": username,
            "display_name": display_name,
            "password": password,
            "role": role,
        }))
        .send()
        .await
        .map_err(|e| format!("errore creazione utente: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<SpoolUserDto>()
        .await
        .map_err(|e| format!("risposta creazione utente non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_auth_register(
    url_override: Option<String>,
    username: String,
    display_name: String,
    password: String,
    avatar_data_url: Option<String>,
) -> Result<SpoolUserDto, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(url_override.as_deref().unwrap_or(&cfg.url))?;
    let client = build_http_client(10)?;
    let resp = client
        .post(format!("{base}/api/auth/register"))
        .json(&serde_json::json!({
            "username": username,
            "display_name": display_name,
            "password": password,
            "avatar_data_url": avatar_data_url,
        }))
        .send()
        .await
        .map_err(|e| format!("errore registrazione utente: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<SpoolUserDto>()
        .await
        .map_err(|e| format!("risposta registrazione non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_update_avatar(
    avatar_data_url: Option<String>,
) -> Result<SpoolUserDto, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(10)?;
    let resp = apply_token(client.put(format!("{base}/api/auth/avatar")), &cfg.token)
        .json(&serde_json::json!({ "avatar_data_url": avatar_data_url }))
        .send()
        .await
        .map_err(|e| format!("errore aggiornamento avatar: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<SpoolUserDto>()
        .await
        .map_err(|e| format!("risposta avatar non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_update_profile(
    username: Option<String>,
    display_name: Option<String>,
) -> Result<SpoolUserDto, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(10)?;
    let resp = apply_token(client.put(format!("{base}/api/auth/profile")), &cfg.token)
        .json(&serde_json::json!({
            "username": username,
            "display_name": display_name,
        }))
        .send()
        .await
        .map_err(|e| format!("errore aggiornamento profilo: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<SpoolUserDto>()
        .await
        .map_err(|e| format!("risposta profilo non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_change_password(
    current_password: String,
    new_password: String,
) -> Result<(), String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(10)?;
    let resp = apply_token(client.put(format!("{base}/api/auth/password")), &cfg.token)
        .json(&serde_json::json!({
            "current_password": current_password,
            "new_password": new_password,
        }))
        .send()
        .await
        .map_err(|e| format!("errore cambio password: {e}"))?;
    check_response(resp).await?;
    Ok(())
}

#[tauri::command]
pub async fn spooler_reset_user_password(
    user_id: String,
    new_password: Option<String>,
) -> Result<String, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(10)?;
    let resp = apply_token(
        client.post(format!("{base}/api/users/{user_id}/reset-password")),
        &cfg.token,
    )
    .json(&serde_json::json!({ "new_password": new_password }))
    .send()
    .await
    .map_err(|e| format!("errore reset password: {e}"))?;
    let resp = check_response(resp).await?;
    let val: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("risposta reset password non valida: {e}"))?;
    val.get("temporary_password")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| "temporary_password mancante nella risposta".to_string())
}

#[tauri::command]
pub async fn spooler_approve_user(
    user_id: String,
    role: Option<String>,
) -> Result<SpoolUserDto, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(8)?;
    let resp = apply_token(
        client.post(format!("{base}/api/users/{user_id}/approve")),
        &cfg.token,
    )
    .json(&serde_json::json!({ "role": role }))
    .send()
    .await
    .map_err(|e| format!("errore approvazione utente: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<SpoolUserDto>()
        .await
        .map_err(|e| format!("risposta approvazione non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_update_user_role(
    user_id: String,
    role: String,
) -> Result<SpoolUserDto, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(8)?;
    let resp = apply_token(
        client.patch(format!("{base}/api/users/{user_id}/role")),
        &cfg.token,
    )
    .json(&serde_json::json!({ "role": role }))
    .send()
    .await
    .map_err(|e| format!("errore cambio ruolo: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<SpoolUserDto>()
        .await
        .map_err(|e| format!("risposta cambio ruolo non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_delete_user(user_id: String) -> Result<(), String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(8)?;
    let resp = apply_token(
        client.delete(format!("{base}/api/users/{user_id}")),
        &cfg.token,
    )
    .send()
    .await
    .map_err(|e| format!("errore eliminazione utente: {e}"))?;
    check_response(resp).await?;
    Ok(())
}

#[tauri::command]
pub async fn spooler_rotate_api_key(user_id: String) -> Result<String, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(8)?;
    let resp = apply_token(
        client.post(format!("{base}/api/users/{user_id}/api-key")),
        &cfg.token,
    )
    .send()
    .await
    .map_err(|e| format!("errore generazione API key: {e}"))?;
    let resp = check_response(resp).await?;
    let val: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("risposta API key non valida: {e}"))?;
    val.get("api_key")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| "api_key mancante nella risposta".to_string())
}

#[tauri::command]
pub async fn spooler_get_accounting(
    user: Option<String>,
    project: Option<String>,
) -> Result<SpoolAccountingReportDto, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(10)?;
    let mut query: Vec<(&str, String)> = Vec::new();
    if let Some(u) = user.filter(|s| !s.trim().is_empty()) {
        query.push(("user", u));
    }
    if let Some(p) = project.filter(|s| !s.trim().is_empty()) {
        query.push(("project", p));
    }
    let resp = apply_token(
        client.get(format!("{base}/api/accounting")).query(&query),
        &cfg.token,
    )
    .send()
    .await
    .map_err(|e| format!("errore lettura contabilità: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<SpoolAccountingReportDto>()
        .await
        .map_err(|e| format!("risposta contabilità non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_export_accounting_csv(
    save_path: Option<String>,
) -> Result<String, String> {
    let cfg = load_or_create_config().spooler;
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(15)?;
    let resp = apply_token(
        client.get(format!("{base}/api/accounting/export.csv")),
        &cfg.token,
    )
    .send()
    .await
    .map_err(|e| format!("errore export CSV: {e}"))?;
    let resp = check_response(resp).await?;
    let csv = resp
        .text()
        .await
        .map_err(|e| format!("errore lettura CSV: {e}"))?;

    if let Some(path) = save_path.filter(|s| !s.trim().is_empty()) {
        tokio::fs::write(&path, &csv)
            .await
            .map_err(|e| format!("impossibile salvare CSV in {path}: {e}"))?;
        return Ok(path);
    }
    Ok(csv)
}

#[tauri::command]
pub async fn discover_lan_spoolers(
    subnet: Option<String>,
    port: Option<u16>,
) -> Result<Vec<keyplate_net::DiscoveredSpooler>, String> {
    let clean_sub = subnet
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    keyplate_net::discover_spoolers(clean_sub.as_deref(), port.unwrap_or(8740))
        .await
        .map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpoolerUpdateStatusDto {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_url: Option<String>,
    pub release_notes: Option<String>,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: u64,
    pub target_platform: String,
    pub exe_path: String,
    pub can_self_update: bool,
    pub cannot_update_reason: Option<String>,
    pub is_admin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpoolerUpdateApplyDto {
    pub ok: bool,
    pub previous_version: String,
    pub updated_to: String,
    pub asset_name: String,
    #[serde(default)]
    pub sha256_verified: bool,
    #[serde(default)]
    pub ui_updated: bool,
    pub restarting: bool,
    pub message: String,
}

#[tauri::command]
pub async fn spooler_check_update() -> Result<SpoolerUpdateStatusDto, String> {
    let cfg = load_or_create_config().spooler;
    if !cfg.enabled {
        return Err("Spooler non attivo".to_string());
    }
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(15)?;
    let resp = apply_token(client.get(format!("{base}/api/system/update")), &cfg.token)
        .send()
        .await
        .map_err(|e| format!("errore controllo aggiornamenti spooler: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<SpoolerUpdateStatusDto>()
        .await
        .map_err(|e| format!("risposta update spooler non valida: {e}"))
}

#[tauri::command]
pub async fn spooler_apply_update() -> Result<SpoolerUpdateApplyDto, String> {
    let cfg = load_or_create_config().spooler;
    if !cfg.enabled {
        return Err("Spooler non attivo".to_string());
    }
    let base = clean_base_url(&cfg.url)?;
    let client = build_http_client(180)?;
    let resp = apply_token(
        client.post(format!("{base}/api/system/update/apply")),
        &cfg.token,
    )
    .send()
    .await
    .map_err(|e| format!("errore aggiornamento spooler: {e}"))?;
    let resp = check_response(resp).await?;
    resp.json::<SpoolerUpdateApplyDto>()
        .await
        .map_err(|e| format!("risposta apply update spooler non valida: {e}"))
}
