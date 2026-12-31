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

#[derive(Debug, Clone, Serialize)]
pub struct VirtualIppHostInfoDto {
    pub os: String,
    pub os_label: String,
    pub arch: String,
    pub can_auto_install: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct VirtualIppInstallResultDto {
    pub ok: bool,
    pub os: String,
    pub queue_name: String,
    pub ipp_url: String,
    pub message: String,
    pub manual_command: String,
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

#[tauri::command]
pub fn get_virtual_ipp_host_info() -> VirtualIppHostInfoDto {
    let (os, os_label, can_auto_install) = if cfg!(target_os = "windows") {
        ("windows", "Windows", true)
    } else if cfg!(target_os = "macos") {
        ("macos", "macOS", true)
    } else if cfg!(target_os = "linux") {
        ("linux", "Linux", true)
    } else if cfg!(target_os = "android") {
        ("android", "Android", false)
    } else if cfg!(target_os = "ios") {
        ("ios", "iOS / iPadOS", false)
    } else {
        (std::env::consts::OS, std::env::consts::OS, false)
    };

    VirtualIppHostInfoDto {
        os: os.to_string(),
        os_label: os_label.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        can_auto_install,
    }
}

fn sanitize_queue_display_name(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '"' | '\'' | '`' | '$' | ';' | '|' | '&' | '<' | '>'))
        .take(64)
        .collect();
    if clean.is_empty() {
        "Keyplate Studio Hold".to_string()
    } else {
        clean
    }
}

fn normalize_ipp_endpoint_url(raw: &str, as_http: bool) -> Result<String, String> {
    let mut u = raw.trim().trim_end_matches('/').to_string();
    if u.is_empty() {
        return Err("URL IPP mancante".to_string());
    }
    if !u.starts_with("http://")
        && !u.starts_with("https://")
        && !u.starts_with("ipp://")
        && !u.starts_with("ipps://")
    {
        u = format!("http://{u}");
    }
    if !u.ends_with("/ipp/print") && !u.ends_with("/ipp/printer") && !u.ends_with("/ipp") {
        u.push_str("/ipp/print");
    }
    if as_http {
        if let Some(rest) = u.strip_prefix("ipp://") {
            u = format!("http://{rest}");
        } else if let Some(rest) = u.strip_prefix("ipps://") {
            u = format!("https://{rest}");
        }
    } else if let Some(rest) = u.strip_prefix("http://") {
        u = format!("ipp://{rest}");
    } else if let Some(rest) = u.strip_prefix("https://") {
        u = format!("ipps://{rest}");
    }
    Ok(u)
}

#[tauri::command]
pub async fn install_virtual_ipp_printer(
    queue_name: String,
    ipp_url: String,
) -> Result<VirtualIppInstallResultDto, String> {
    let clean_name = sanitize_queue_display_name(&queue_name);
    #[allow(unused_variables)]
    let http_url = normalize_ipp_endpoint_url(&ipp_url, true)?;
    #[allow(unused_variables)]
    let ipp_proto_url = normalize_ipp_endpoint_url(&ipp_url, false)?;

    #[cfg(target_os = "windows")]
    {
        let manual_command = format!(
            "Add-Printer -Name \"{clean_name}\" -PortName \"{http_url}\" -DriverName \"Microsoft IPP Class Driver\""
        );
        let name_ps = clean_name.clone();
        let url_ps = http_url.clone();
        let manual_clone = manual_command.clone();

        tokio::task::spawn_blocking(move || {
            let script = format!(
                concat!(
                    "$ErrorActionPreference = 'Stop'; ",
                    "$name = '{name}'; $url = '{url}'; ",
                    "$existing = Get-Printer -Name $name -ErrorAction SilentlyContinue; ",
                    "if ($existing) {{ Remove-Printer -Name $name -ErrorAction SilentlyContinue }}; ",
                    "try {{ ",
                    "  if (-not (Get-PrinterDriver -Name 'Microsoft IPP Class Driver' -ErrorAction SilentlyContinue)) {{ ",
                    "    Add-PrinterDriver -Name 'Microsoft IPP Class Driver' -ErrorAction SilentlyContinue | Out-Null ",
                    "  }}; ",
                    "  Add-Printer -Name $name -PortName $url -DriverName 'Microsoft IPP Class Driver' | Out-Null; ",
                    "  Write-Output 'OK_CLASS_DRIVER' ",
                    "}} catch {{ ",
                    "  try {{ ",
                    "    Add-Printer -IppURL $url | Out-Null; ",
                    "    Write-Output 'OK_IPP_URL' ",
                    "  }} catch {{ ",
                    "    Write-Error $_.Exception.Message; exit 1 ",
                    "  }} ",
                    "}}"
                ),
                name = name_ps.replace('\'', "''"),
                url = url_ps.replace('\'', "''")
            );

            let out = std::process::Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
                .output()
                .map_err(|e| format!("impossibile avviare PowerShell: {e}"))?;

            if out.status.success() {
                Ok(VirtualIppInstallResultDto {
                    ok: true,
                    os: "windows".to_string(),
                    queue_name: name_ps.clone(),
                    ipp_url: url_ps,
                    message: format!("Stampante virtuale '{name_ps}' installata su Windows."),
                    manual_command: manual_clone,
                })
            } else {
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let detail = if !stderr.is_empty() { stderr } else { stdout };
                Ok(VirtualIppInstallResultDto {
                    ok: false,
                    os: "windows".to_string(),
                    queue_name: name_ps,
                    ipp_url: url_ps,
                    message: format!(
                        "Installazione non completata (esegui PowerShell come Amministratore se richiesto): {detail}"
                    ),
                    manual_command: manual_clone,
                })
            }
        })
        .await
        .map_err(|e| format!("errore thread installazione IPP: {e}"))?
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let os = if cfg!(target_os = "macos") { "macos" } else { "linux" };
        let cups_id = slugify(&clean_name).replace('-', "_");
        let manual_command = format!(
            "lpadmin -p {cups_id} -E -v \"{ipp_proto_url}\" -m everywhere -D \"{clean_name}\" -L \"Keyplate LAN Spooler\""
        );
        let name_c = clean_name.clone();
        let url_c = ipp_proto_url.clone();
        let manual_clone = manual_command.clone();

        tokio::task::spawn_blocking(move || {
            let out = std::process::Command::new("lpadmin")
                .args([
                    "-p",
                    &cups_id,
                    "-E",
                    "-v",
                    &url_c,
                    "-m",
                    "everywhere",
                    "-D",
                    &name_c,
                    "-L",
                    "Keyplate LAN Spooler",
                ])
                .output()
                .map_err(|e| format!("lpadmin (CUPS) non disponibile: {e}"))?;

            if out.status.success() {
                Ok(VirtualIppInstallResultDto {
                    ok: true,
                    os: os.to_string(),
                    queue_name: name_c.clone(),
                    ipp_url: url_c,
                    message: format!("Stampante virtuale '{name_c}' installata in CUPS ({cups_id})."),
                    manual_command: manual_clone,
                })
            } else {
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                Ok(VirtualIppInstallResultDto {
                    ok: false,
                    os: os.to_string(),
                    queue_name: name_c,
                    ipp_url: url_c,
                    message: format!(
                        "CUPS ha rifiutato il comando (prova con sudo dal terminale): {stderr}"
                    ),
                    manual_command: format!("sudo {manual_clone}"),
                })
            }
        })
        .await
        .map_err(|e| format!("errore thread lpadmin: {e}"))?
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Ok(VirtualIppInstallResultDto {
            ok: false,
            os: std::env::consts::OS.to_string(),
            queue_name: clean_name,
            ipp_url: ipp_proto_url.clone(),
            message: format!(
                "Su mobile aggiungi '{ipp_proto_url}' dal Servizio di stampa predefinito (oppure usa la scoperta mDNS automatica / Condividi con Keyplate)."
            ),
            manual_command: http_url,
        })
    }
}
