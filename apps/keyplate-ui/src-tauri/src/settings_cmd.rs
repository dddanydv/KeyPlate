use std::path::PathBuf;
use std::time::Duration;

use keyplate_color::discover_system_profiles;
use keyplate_core::{JobHistory, KeyplateConfig, PrinterProfile, PrinterProtocol};
use keyplate_doc::is_pdfium_available;
use keyplate_net::{
    DiscoveredPrinter, discover_printers, fetch_printer_telemetry, normalize_ipp_path,
    probe_ipp_printer,
};
use keyplate_ppd::parse_ppd_file;
use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;

use crate::state::{
    config_file_path, history_file_path, load_or_create_config, resolve_path,
    resolve_workspace_root, save_config,
};

#[derive(Debug, Clone, Deserialize)]
pub struct PrinterProfileInput {
    pub id: Option<String>,
    pub name: String,
    pub ip: String,
    #[serde(default)]
    pub protocol: Option<String>,
    pub raw_port: u16,
    #[serde(default)]
    pub ipp_port: Option<u16>,
    #[serde(default)]
    pub ipp_path: Option<String>,
    pub snmp_community: String,
    #[serde(default)]
    pub ppd_path: String,
    pub default_cmyk_icc: Option<String>,
    #[serde(default)]
    pub model_profile: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConnectionTestDto {
    pub ip: String,
    pub raw_port: u16,
    pub tcp_ok: bool,
    pub snmp_ok: bool,
    pub ipp_ok: bool,
    pub ipp_formats: Vec<String>,
    pub ipp_duplex: bool,
    pub ipp_color: bool,
    pub model: Option<String>,
    pub serial_number: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PpdMetaDto {
    pub path: String,
    pub exists: bool,
    pub model_name: Option<String>,
    pub options_count: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppDiagnosticsDto {
    pub workspace_root: String,
    pub config_path: String,
    pub history_path: String,
    pub pdfium_available: bool,
    pub icc_profiles_count: usize,
    pub printers_count: usize,
}

#[tauri::command]
pub fn save_printer_profile(
    profile: PrinterProfileInput,
    set_default: bool,
) -> Result<KeyplateConfig, String> {
    let name = profile.name.trim().to_string();
    if name.is_empty() {
        return Err("inserisci un nome per la stampante".to_string());
    }
    let ip = profile.ip.trim().to_string();
    if ip.is_empty() {
        return Err("inserisci l'indirizzo IP o hostname della stampante".to_string());
    }
    let protocol = match profile
        .protocol
        .as_deref()
        .unwrap_or("raw9100")
        .to_ascii_lowercase()
        .as_str()
    {
        "ipp" => PrinterProtocol::Ipp,
        _ => PrinterProtocol::Raw9100,
    };

    let ppd_raw = profile.ppd_path.trim().to_string();
    if protocol == PrinterProtocol::Raw9100 && ppd_raw.is_empty() {
        return Err("seleziona o indica il percorso di un file .ppd".to_string());
    }

    let raw_port = if profile.raw_port == 0 {
        9100
    } else {
        profile.raw_port
    };
    let ipp_port = match profile.ipp_port.unwrap_or(631) {
        0 => 631,
        p => p,
    };
    let ipp_path = normalize_ipp_path(profile.ipp_path.as_deref());
    let snmp_community = {
        let c = profile.snmp_community.trim();
        if c.is_empty() {
            "public".to_string()
        } else {
            c.to_string()
        }
    };
    let default_cmyk_icc = profile
        .default_cmyk_icc
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);

    let mut cfg = load_or_create_config();

    let requested_id = profile
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let final_id = if let Some(ref existing_id) = requested_id
        && cfg.printers.iter().any(|p| p.id == *existing_id)
    {
        existing_id.clone()
    } else {
        unique_printer_id(&cfg, requested_id.as_deref().unwrap_or(&name))
    };

    let existing_model_profile = requested_id
        .as_deref()
        .and_then(|eid| cfg.printers.iter().find(|p| p.id == eid))
        .and_then(|p| p.model_profile.clone());
    let model_profile = profile
        .model_profile
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or(existing_model_profile)
        .or_else(|| {
            let cat = keyplate_core::catalog::builtin_catalog();
            keyplate_core::catalog::match_model_by_snmp(&cat, &name).map(|m| m.id.clone())
        });

    let entry = PrinterProfile {
        id: final_id.clone(),
        name,
        ip,
        protocol,
        raw_port,
        ipp_port,
        ipp_path,
        snmp_community,
        ppd_path: PathBuf::from(ppd_raw),
        default_cmyk_icc,
        model_profile,
    };

    if let Some(slot) = cfg.printers.iter_mut().find(|p| p.id == final_id) {
        *slot = entry;
    } else {
        cfg.printers.push(entry);
    }

    if set_default || cfg.default_printer.trim().is_empty() || cfg.printers.len() == 1 {
        cfg.default_printer = final_id;
    }

    save_config(&cfg)?;
    Ok(load_or_create_config())
}

#[tauri::command]
pub fn delete_printer_profile(id: String) -> Result<KeyplateConfig, String> {
    let mut cfg = load_or_create_config();
    if cfg.printers.len() <= 1 {
        return Err("deve rimanere almeno una stampante configurata".to_string());
    }
    let before = cfg.printers.len();
    cfg.printers.retain(|p| p.id != id);
    if cfg.printers.len() == before {
        return Err(format!("stampante '{id}' non trovata"));
    }
    if cfg.default_printer == id {
        cfg.default_printer = cfg.printers[0].id.clone();
    }
    save_config(&cfg)?;
    Ok(load_or_create_config())
}

#[tauri::command]
pub fn set_default_printer(id: String) -> Result<KeyplateConfig, String> {
    let mut cfg = load_or_create_config();
    if !cfg.printers.iter().any(|p| p.id == id) {
        return Err(format!("stampante '{id}' non trovata"));
    }
    cfg.default_printer = id;
    save_config(&cfg)?;
    Ok(load_or_create_config())
}

#[tauri::command]
pub async fn test_printer_connection(
    ip: String,
    raw_port: u16,
    snmp_community: String,
    protocol: Option<String>,
    ipp_port: Option<u16>,
    ipp_path: Option<String>,
) -> Result<ConnectionTestDto, String> {
    let ip_trim = ip.trim().to_string();
    if ip_trim.is_empty() {
        return Err("inserisci un indirizzo IP da verificare".to_string());
    }
    let is_ipp = protocol
        .as_deref()
        .is_some_and(|p| p.eq_ignore_ascii_case("ipp"));
    let port = if raw_port == 0 { 9100 } else { raw_port };
    let eff_ipp_port = match ipp_port.unwrap_or(631) {
        0 => 631,
        p => p,
    };
    let comm = {
        let c = snmp_community.trim();
        if c.is_empty() { "public" } else { c }
    };

    let sp = load_or_create_config().spooler;
    let snmp_tel = {
        #[cfg(target_os = "android")]
        {
            if sp.enabled {
                match crate::spooler_cmd::proxy_snmp_via_spooler(&ip_trim, comm).await {
                    Ok(t) => Ok(t),
                    Err(_) => fetch_printer_telemetry(&ip_trim, comm, Duration::from_secs(3))
                        .await
                        .map_err(|e| e.to_string()),
                }
            } else {
                fetch_printer_telemetry(&ip_trim, comm, Duration::from_secs(3))
                    .await
                    .map_err(|e| e.to_string())
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            match fetch_printer_telemetry(&ip_trim, comm, Duration::from_secs(3)).await {
                Ok(t) => Ok(t),
                Err(e) => {
                    if sp.enabled {
                        crate::spooler_cmd::proxy_snmp_via_spooler(&ip_trim, comm).await
                    } else {
                        Err(e.to_string())
                    }
                }
            }
        }
    };

    let (snmp_ok, mut model, serial_number) = match snmp_tel {
        Ok(t) => (true, t.model, t.serial_number),
        Err(_) => (false, None, None),
    };

    if is_ipp {
        match probe_ipp_printer(&ip_trim, eff_ipp_port, ipp_path.as_deref()).await {
            Ok(caps) => {
                if model.is_none() {
                    model = caps.make_and_model.clone().or(caps.printer_name.clone());
                }
                let label = model.as_deref().unwrap_or("stampante IPP");
                let fmts = if caps.document_formats.is_empty() {
                    "PDF/JPEG".to_string()
                } else {
                    caps.document_formats
                        .iter()
                        .take(4)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let message = format!(
                    "IPP Everywhere OK ({label}) su {} · formati: {fmts}.",
                    caps.ipp_path
                );
                return Ok(ConnectionTestDto {
                    ip: ip_trim,
                    raw_port: eff_ipp_port,
                    tcp_ok: true,
                    snmp_ok,
                    ipp_ok: true,
                    ipp_formats: caps.document_formats,
                    ipp_duplex: caps.duplex_supported,
                    ipp_color: caps.color_supported,
                    model,
                    serial_number,
                    message,
                });
            }
            Err(e) => {
                return Ok(ConnectionTestDto {
                    ip: ip_trim,
                    raw_port: eff_ipp_port,
                    tcp_ok: false,
                    snmp_ok,
                    ipp_ok: false,
                    ipp_formats: Vec::new(),
                    ipp_duplex: false,
                    ipp_color: false,
                    model,
                    serial_number,
                    message: format!("Endpoint IPP non raggiungibile: {e}"),
                });
            }
        }
    }

    let tcp_ok = matches!(
        tokio::time::timeout(
            Duration::from_secs(2),
            TcpStream::connect((ip_trim.as_str(), port)),
        )
        .await,
        Ok(Ok(_))
    );

    let message = match (tcp_ok, snmp_ok) {
        (true, true) => {
            let label = model.as_deref().unwrap_or("stampante di rete");
            format!("Connessione OK: porta RAW {port} aperta e SNMP attivo ({label}).")
        }
        (true, false) => format!(
            "Porta RAW {port} raggiungibile (stampa possibile), ma SNMP non risponde con community '{comm}'."
        ),
        (false, true) => format!(
            "SNMP attivo, ma porta RAW {port} chiusa o filtrata: verifica la porta di stampa."
        ),
        (false, false) => {
            format!("Nessuna risposta da {ip_trim} (né porta {port} né SNMP). Verifica IP e rete.")
        }
    };

    Ok(ConnectionTestDto {
        ip: ip_trim,
        raw_port: port,
        tcp_ok,
        snmp_ok,
        ipp_ok: false,
        ipp_formats: Vec::new(),
        ipp_duplex: false,
        ipp_color: false,
        model,
        serial_number,
        message,
    })
}

#[tauri::command]
pub async fn discover_printers_in_subnet(
    subnet: Option<String>,
    community: String,
) -> Result<Vec<DiscoveredPrinter>, String> {
    let clean_subnet = subnet
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let comm = {
        let c = community.trim();
        if c.is_empty() { "public" } else { c }
    };

    let sp = load_or_create_config().spooler;
    #[cfg(target_os = "android")]
    if sp.enabled
        && let Ok(found) =
            crate::spooler_cmd::proxy_discover_via_spooler(clean_subnet.as_deref(), comm).await
    {
        return Ok(found);
    }

    match discover_printers(clean_subnet.as_deref(), comm).await {
        Ok(found) => Ok(found),
        Err(direct_err) => {
            #[cfg(not(target_os = "android"))]
            if sp.enabled
                && let Ok(found) =
                    crate::spooler_cmd::proxy_discover_via_spooler(clean_subnet.as_deref(), comm)
                        .await
            {
                return Ok(found);
            }
            Err(direct_err.to_string())
        }
    }
}

#[tauri::command]
pub fn inspect_ppd_meta(ppd_path: String) -> PpdMetaDto {
    let resolved = resolve_path(ppd_path.trim());
    if !resolved.exists() {
        return PpdMetaDto {
            path: resolved.display().to_string(),
            exists: false,
            model_name: None,
            options_count: 0,
            error: Some("file PPD non trovato al percorso indicato".to_string()),
        };
    }

    match parse_ppd_file(&resolved) {
        Ok(doc) => PpdMetaDto {
            path: resolved.display().to_string(),
            exists: true,
            model_name: doc.model_name,
            options_count: doc.options.len(),
            error: None,
        },
        Err(e) => PpdMetaDto {
            path: resolved.display().to_string(),
            exists: true,
            model_name: None,
            options_count: 0,
            error: Some(e.to_string()),
        },
    }
}

#[tauri::command]
pub fn get_app_diagnostics() -> AppDiagnosticsDto {
    let root = resolve_workspace_root();
    let cfg = load_or_create_config();
    let icc_count = discover_system_profiles(&[root.join("profiles")]).len();
    AppDiagnosticsDto {
        workspace_root: root.display().to_string(),
        config_path: config_file_path().display().to_string(),
        history_path: history_file_path().display().to_string(),
        pdfium_available: is_pdfium_available(),
        icc_profiles_count: icc_count,
        printers_count: cfg.printers.len(),
    }
}

#[tauri::command]
pub fn list_printer_catalog() -> Vec<keyplate_core::catalog::PrinterModelSpec> {
    let extra = crate::state::data_dir().join("profiles/printers");
    keyplate_core::catalog::load_merged_catalog(Some(&extra))
}

#[tauri::command]
pub fn clear_job_history() -> Result<JobHistory, String> {
    let empty = JobHistory::default();
    empty
        .save(&history_file_path())
        .map_err(|e| e.to_string())?;
    Ok(empty)
}

fn unique_printer_id(cfg: &KeyplateConfig, seed: &str) -> String {
    let base = slugify(seed);
    if !cfg.printers.iter().any(|p| p.id == base) {
        return base;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base}-{n}");
        if !cfg.printers.iter().any(|p| p.id == candidate) {
            return candidate;
        }
        n += 1;
    }
}

fn slugify(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.chars() {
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
        "printer".to_string()
    } else {
        trimmed
    }
}
