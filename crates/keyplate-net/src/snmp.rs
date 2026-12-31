use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::net::UdpSocket;

#[derive(Debug, Error)]
pub enum SnmpError {
    #[error("errore I/O UDP: {0}")]
    Io(#[from] std::io::Error),
    #[error("timeout SNMP su {0}:161 (verifica che SNMP v1/v2c e community '{1}' siano attivi)")]
    Timeout(String, String),
    #[error("pacchetto SNMP malformato: {0}")]
    Protocol(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplyInfo {
    pub index: u32,
    pub name: String,
    pub supply_type: String,
    pub color: Option<String>,
    pub max_capacity: i64,
    pub level: i64,
    pub percent: Option<u8>,
    pub status_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterIdentity {
    pub sys_name: Option<String>,
    pub model: Option<String>,
    pub serial_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputTrayInfo {
    pub index: u32,
    pub name: String,
    pub media_name: Option<String>,
    pub max_capacity: i64,
    pub current_level: i64,
    pub width_mm: Option<u32>,
    pub height_mm: Option<u32>,
    pub paper_size_guess: Option<String>,
    pub status_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputTrayInfo {
    pub index: u32,
    pub name: String,
    pub max_capacity: i64,
    pub remaining_capacity: i64,
    pub remaining_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterAlert {
    pub index: u32,
    pub severity: String,
    pub description: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VendorCounterOids {
    pub total_color: Option<Vec<u32>>,
    pub total_mono: Option<Vec<u32>>,
    pub copy_total: Option<Vec<u32>>,
    pub print_total: Option<Vec<u32>>,
    pub scan_total: Option<Vec<u32>>,
}

impl VendorCounterOids {
    pub fn konica_minolta_default() -> Self {
        Self {
            total_mono: Some(vec![1, 3, 6, 1, 4, 1, 18334, 1, 1, 1, 5, 7, 2, 2, 1, 5, 1, 1]),
            total_color: Some(vec![1, 3, 6, 1, 4, 1, 18334, 1, 1, 1, 5, 7, 2, 2, 1, 5, 1, 2]),
            copy_total: Some(vec![1, 3, 6, 1, 4, 1, 18334, 1, 1, 1, 5, 7, 2, 1, 5, 0]),
            print_total: Some(vec![1, 3, 6, 1, 4, 1, 18334, 1, 1, 1, 5, 7, 2, 1, 3, 0]),
            scan_total: Some(vec![1, 3, 6, 1, 4, 1, 18334, 1, 1, 1, 5, 7, 2, 1, 9, 0]),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.total_color.is_none()
            && self.total_mono.is_none()
            && self.copy_total.is_none()
            && self.print_total.is_none()
            && self.scan_total.is_none()
    }
}

pub fn parse_oid_str(raw: &str) -> Option<Vec<u32>> {
    let trimmed = raw.trim().trim_start_matches('.');
    if trimmed.is_empty() { return None; }
    let oid: Vec<u32> = trimmed.split('.').map(|p| p.parse::<u32>().ok()).collect::<Option<Vec<_>>>()?;
    if oid.len() < 2 { None } else { Some(oid) }
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KmCounters {
    pub total_color: Option<u64>,
    pub total_mono: Option<u64>,
    pub copy_total: Option<u64>,
    pub print_total: Option<u64>,
    pub scan_total: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterTelemetry {
    pub host: String,
    pub sys_name: Option<String>,
    pub sys_descr: Option<String>,
    pub model: Option<String>,
    pub serial_number: Option<String>,
    pub uptime_seconds: Option<u64>,
    pub device_status: Option<String>,
    pub printer_status: Option<String>,
    pub display_lines: Vec<String>,
    pub total_pages: Option<u64>,
    pub km_counters: Option<KmCounters>,
    pub supplies: Vec<SupplyInfo>,
    pub input_trays: Vec<InputTrayInfo>,
    pub output_trays: Vec<OutputTrayInfo>,
    pub alerts: Vec<PrinterAlert>,
}

fn parse_snmp_target(host: &str) -> Result<SocketAddr, SnmpError> {
    if let Ok(addr) = host.parse::<SocketAddr>() {
        return Ok(addr);
    }
    format!("{host}:161")
        .parse()
        .map_err(|e| SnmpError::Protocol(format!("indirizzo IP non valido '{host}': {e}")))
}
/// Legge solo i 3 OID di identità (nome rete, modello, seriale): ideale per la discovery LAN.
pub async fn fetch_printer_identity(
    host: &str,
    community: &str,
    timeout: Duration,
) -> Result<PrinterIdentity, SnmpError> {
    let target = parse_snmp_target(host)?;

    let socket = UdpSocket::bind("0.0.0.0:0").await?;
    let mut req_id: i32 = 500;

    let model = snmp_get_one(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 25, 3, 2, 1, 3, 1],
        &mut req_id,
        timeout,
    )
    .await?
    .and_then(|v| v.as_text());
    let sys_name = snmp_get_one(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 1, 5, 0],
        &mut req_id,
        timeout,
    )
    .await
    .ok()
    .flatten()
    .and_then(|v| v.as_text());
    let serial_number = snmp_get_one(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 43, 5, 1, 1, 17, 1],
        &mut req_id,
        timeout,
    )
    .await
    .ok()
    .flatten()
    .and_then(|v| v.as_text());

    Ok(PrinterIdentity {
        sys_name,
        model,
        serial_number,
    })
}

/// Interroga via SNMPv2c (UDP 161, sola lettura) tutti i parametri principali
/// della stampante: identità, stato, display, toner/consumabili, cassetti, contatori e avvisi.
pub async fn fetch_printer_telemetry(
    host: &str,
    community: &str,
    timeout: Duration,
) -> Result<PrinterTelemetry, SnmpError> {
    fetch_printer_telemetry_with_oids(host, community, timeout, None).await
}

pub async fn fetch_printer_telemetry_with_oids(
    host: &str,
    community: &str,
    timeout: Duration,
    custom_counter_oids: Option<&VendorCounterOids>,
) -> Result<PrinterTelemetry, SnmpError> {
    let target = parse_snmp_target(host)?;

    let socket = UdpSocket::bind("0.0.0.0:0").await?;
    let mut req_id: i32 = 1000;

    // 1. Identità e stato di base (singoli OID scalari)
    let sys_descr = snmp_get_one(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 1, 1, 0],
        &mut req_id,
        timeout,
    )
    .await?
    .and_then(|v| v.as_text());
    let uptime_seconds = snmp_get_one(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 1, 3, 0],
        &mut req_id,
        timeout,
    )
    .await
    .ok()
    .flatten()
    .and_then(|v| v.as_u64())
    .map(|ticks| ticks / 100);
    let sys_name = snmp_get_one(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 1, 5, 0],
        &mut req_id,
        timeout,
    )
    .await
    .ok()
    .flatten()
    .and_then(|v| v.as_text());
    let model = snmp_get_one(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 25, 3, 2, 1, 3, 1],
        &mut req_id,
        timeout,
    )
    .await
    .ok()
    .flatten()
    .and_then(|v| v.as_text());
    let serial_number = snmp_get_one(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 43, 5, 1, 1, 17, 1],
        &mut req_id,
        timeout,
    )
    .await
    .ok()
    .flatten()
    .and_then(|v| v.as_text());

    let device_status = snmp_get_one(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 25, 3, 2, 1, 5, 1],
        &mut req_id,
        timeout,
    )
    .await
    .ok()
    .flatten()
    .and_then(|v| v.as_i64())
    .map(map_hr_device_status);
    let printer_status = snmp_get_one(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 25, 3, 5, 1, 1, 1],
        &mut req_id,
        timeout,
    )
    .await
    .ok()
    .flatten()
    .and_then(|v| v.as_i64())
    .map(map_hr_printer_status);

    let total_pages = snmp_get_one(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 43, 10, 2, 1, 4, 1, 1],
        &mut req_id,
        timeout,
    )
    .await
    .ok()
    .flatten()
    .and_then(|v| v.as_u64());

    // 2. Righe del display LCD (prtConsoleDisplayBufferText)
    let display_rows = snmp_walk(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 43, 16, 5, 1, 2],
        &mut req_id,
        timeout,
    )
    .await
    .unwrap_or_default();
    let display_lines: Vec<String> = display_rows
        .into_iter()
        .filter_map(|(_, v)| v.as_text())
        .filter(|s| !s.is_empty())
        .collect();

    // 3. Consumabili (prtMarkerSuppliesTable + prtMarkerColorantValue)
    let colorants_raw = snmp_walk(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 43, 12, 1, 1, 4],
        &mut req_id,
        timeout,
    )
    .await
    .unwrap_or_default();
    let mut colorants: BTreeMap<u32, String> = BTreeMap::new();
    for (oid, val) in colorants_raw {
        if let Some(&idx) = oid.last()
            && let Some(c) = val.as_text()
        {
            colorants.insert(idx, c);
        }
    }

    let supplies_raw = snmp_walk(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 43, 11, 1, 1],
        &mut req_id,
        timeout,
    )
    .await
    .unwrap_or_default();
    let supplies = parse_supplies(&supplies_raw, &colorants);

    // 4. Cassetti carta (prtInputTable)
    let input_raw = snmp_walk(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 43, 8, 2, 1],
        &mut req_id,
        timeout,
    )
    .await
    .unwrap_or_default();
    let input_trays = parse_input_trays(&input_raw);

    // 5. Vassoi di uscita (prtOutputTable)
    let output_raw = snmp_walk(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 43, 9, 2, 1],
        &mut req_id,
        timeout,
    )
    .await
    .unwrap_or_default();
    let output_trays = parse_output_trays(&output_raw);

    // 6. Avvisi attivi (prtAlertTable)
    let alerts_raw = snmp_walk(
        &socket,
        target,
        community,
        &[1, 3, 6, 1, 2, 1, 43, 18, 1, 1],
        &mut req_id,
        timeout,
    )
    .await
    .unwrap_or_default();
    let alerts = parse_alerts(&alerts_raw);

    let fallback_km = VendorCounterOids::konica_minolta_default();
    let effective_oids = match custom_counter_oids { Some(c) if !c.is_empty() => c, _ => &fallback_km };
    let km = fetch_vendor_counters(&socket, target, community, effective_oids, &mut req_id, timeout).await;

    Ok(PrinterTelemetry {
        host: host.to_string(),
        sys_name,
        sys_descr,
        model,
        serial_number,
        uptime_seconds,
        device_status,
        printer_status,
        display_lines,
        total_pages,
        km_counters: km,
        supplies,
        input_trays,
        output_trays,
        alerts,
    })
}

async fn fetch_vendor_counters(
    socket: &UdpSocket,
    target: SocketAddr,
    community: &str,
    oids: &VendorCounterOids,
    req_id: &mut i32,
    timeout: Duration,
) -> Option<KmCounters> {
    async fn q(s: &UdpSocket, t: SocketAddr, c: &str, o: &Option<Vec<u32>>, id: &mut i32, to: Duration) -> Option<u64> {
        snmp_get_one(s, t, c, o.as_deref()?, id, to).await.ok().flatten().and_then(|v| v.as_u64())
    }
    let total_mono = q(socket, target, community, &oids.total_mono, req_id, timeout).await;
    let total_color = q(socket, target, community, &oids.total_color, req_id, timeout).await;
    let copy_total = q(socket, target, community, &oids.copy_total, req_id, timeout).await;
    let print_total = q(socket, target, community, &oids.print_total, req_id, timeout).await;
    let scan_total = q(socket, target, community, &oids.scan_total, req_id, timeout).await;
    if total_mono.is_none() && total_color.is_none() && copy_total.is_none() && print_total.is_none() && scan_total.is_none() {
        None
    } else {
        Some(KmCounters { total_color, total_mono, copy_total, print_total, scan_total })
    }
}
fn parse_supplies(
    rows: &[(Vec<u32>, SnmpValue)],
    colorants: &BTreeMap<u32, String>,
) -> Vec<SupplyInfo> {
    struct RawSupply {
        color_idx: Option<u32>,
        stype: Option<i64>,
        desc: Option<String>,
        max_cap: i64,
        level: i64,
    }

    let mut map: BTreeMap<u32, RawSupply> = BTreeMap::new();
    for (oid, val) in rows {
        if oid.len() < 13 {
            continue;
        }
        let col = oid[10];
        let idx = *oid.last().unwrap_or(&0);
        let entry = map.entry(idx).or_insert(RawSupply {
            color_idx: None,
            stype: None,
            desc: None,
            max_cap: -2,
            level: -2,
        });
        match col {
            3 => entry.color_idx = val.as_i64().map(|v| v as u32),
            5 => entry.stype = val.as_i64(),
            6 => entry.desc = val.as_text(),
            8 => entry.max_cap = val.as_i64().unwrap_or(-2),
            9 => entry.level = val.as_i64().unwrap_or(-2),
            _ => {}
        }
    }

    map.into_iter()
        .map(|(index, s)| {
            let name = s.desc.unwrap_or_else(|| format!("Consumabile #{index}"));
            let color = s.color_idx.and_then(|ci| colorants.get(&ci).cloned());
            let (percent, status_label) = compute_level_status(s.level, s.max_cap);
            let supply_type = classify_supply_type(s.stype.unwrap_or(1), &name);
            SupplyInfo {
                index,
                name,
                supply_type,
                color,
                max_capacity: s.max_cap,
                level: s.level,
                percent,
                status_label,
            }
        })
        .collect()
}

fn parse_input_trays(rows: &[(Vec<u32>, SnmpValue)]) -> Vec<InputTrayInfo> {
    // Base OID: 1.3.6.1.2.1.43.8.2.1.<col>.<hrDeviceIndex>.<trayIndex>
    #[derive(Default)]
    struct RawTray {
        dim_unit: Option<i64>,
        feed_dim: Option<i64>,
        xfeed_dim: Option<i64>,
        max_cap: i64,
        level: i64,
        media_name: Option<String>,
        name: Option<String>,
        descr: Option<String>,
    }

    let mut map: BTreeMap<u32, RawTray> = BTreeMap::new();
    for (oid, val) in rows {
        if oid.len() < 13 {
            continue;
        }
        let col = oid[10];
        let idx = *oid.last().unwrap_or(&0);
        let entry = map.entry(idx).or_insert_with(|| RawTray {
            max_cap: -2,
            level: -2,
            ..Default::default()
        });
        match col {
            3 => entry.dim_unit = val.as_i64(),
            4 => entry.feed_dim = val.as_i64(),
            5 => entry.xfeed_dim = val.as_i64(),
            9 => entry.max_cap = val.as_i64().unwrap_or(-2),
            10 => entry.level = val.as_i64().unwrap_or(-2),
            12 => entry.media_name = val.as_text(),
            13 => entry.name = val.as_text(),
            18 => entry.descr = val.as_text(),
            _ => {}
        }
    }

    map.into_iter()
        .map(|(index, t)| {
            let name = t
                .name
                .or(t.descr)
                .unwrap_or_else(|| format!("Cassetto #{index}"));
            let (width_mm, height_mm) = convert_dims_to_mm(t.dim_unit, t.xfeed_dim, t.feed_dim);
            let paper_size_guess = guess_paper_size(width_mm, height_mm);
            let (_, status_label) = compute_level_status(t.level, t.max_cap);
            InputTrayInfo {
                index,
                name,
                media_name: t.media_name.filter(|s| !s.is_empty()),
                max_capacity: t.max_cap,
                current_level: t.level,
                width_mm,
                height_mm,
                paper_size_guess,
                status_label,
            }
        })
        .collect()
}

fn parse_output_trays(rows: &[(Vec<u32>, SnmpValue)]) -> Vec<OutputTrayInfo> {
    let mut map: BTreeMap<u32, (Option<String>, Option<String>, i64, i64)> = BTreeMap::new();
    for (oid, val) in rows {
        if oid.len() < 13 {
            continue;
        }
        let col = oid[10];
        let idx = *oid.last().unwrap_or(&0);
        let entry = map.entry(idx).or_insert((None, None, -2, -2));
        match col {
            4 => entry.2 = val.as_i64().unwrap_or(-2),
            5 => entry.3 = val.as_i64().unwrap_or(-2),
            7 => entry.0 = val.as_text(),
            12 => entry.1 = val.as_text(),
            _ => {}
        }
    }

    map.into_iter()
        .map(
            |(index, (name, descr, max_capacity, remaining_capacity))| OutputTrayInfo {
                index,
                name: name.or(descr).unwrap_or_else(|| format!("Uscita #{index}")),
                max_capacity,
                remaining_capacity,
                remaining_label: format_output_capacity(remaining_capacity),
            },
        )
        .collect()
}
fn parse_alerts(rows: &[(Vec<u32>, SnmpValue)]) -> Vec<PrinterAlert> {
    let mut map: BTreeMap<u32, (Option<i64>, Option<String>)> = BTreeMap::new();
    for (oid, val) in rows {
        if oid.len() < 13 {
            continue;
        }
        let col = oid[10];
        let idx = *oid.last().unwrap_or(&0);
        let entry = map.entry(idx).or_insert((None, None));
        match col {
            2 => entry.0 = val.as_i64(),
            8 => entry.1 = val.as_text(),
            _ => {}
        }
    }

    map.into_iter()
        .filter_map(|(index, (sev, desc))| {
            let description = desc?.trim().to_string();
            if description.is_empty() {
                return None;
            }
            let severity = match sev.unwrap_or(1) {
                3 => "Critico",
                4 => "Avviso",
                5 => "Info",
                _ => "Altro",
            }
            .to_string();
            Some(PrinterAlert {
                index,
                severity,
                description,
            })
        })
        .collect()
}

fn compute_level_status(level: i64, max_cap: i64) -> (Option<u8>, String) {
    match level {
        -3 => (None, "OK (presente)".to_string()),
        -2 => (None, "Sconosciuto".to_string()),
        -1 => (None, "Illimitato".to_string()),
        0 => (Some(0), "Vuoto / Esaurito (0%)".to_string()),
        l if l > 0 && max_cap > 0 => {
            let pct = ((l as f64 / max_cap as f64) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8;
            (Some(pct), format!("{pct}%"))
        }
        l if l > 0 => (None, format!("{l}")),
        _ => (None, "N/D".to_string()),
    }
}

fn convert_dims_to_mm(
    unit: Option<i64>,
    w: Option<i64>,
    h: Option<i64>,
) -> (Option<u32>, Option<u32>) {
    let (Some(w), Some(h)) = (w, h) else {
        return (None, None);
    };
    if w <= 0 || h <= 0 {
        return (None, None);
    }
    match unit.unwrap_or(4) {
        // 3 = tenThousandthsOfInches, 4 = micrometers
        3 => (
            Some((w as f64 * 0.00254).round() as u32),
            Some((h as f64 * 0.00254).round() as u32),
        ),
        4 => (
            Some((w as f64 / 1000.0).round() as u32),
            Some((h as f64 / 1000.0).round() as u32),
        ),
        _ => (None, None),
    }
}

fn map_hr_device_status(code: i64) -> String {
    match code {
        2 => "Operativo (Running)",
        3 => "Avviso (Warning)",
        4 => "Test in corso",
        5 => "Fermo / Errore (Down)",
        _ => "Sconosciuto",
    }
    .to_string()
}

fn map_hr_printer_status(code: i64) -> String {
    match code {
        3 => "Pronto (Idle)",
        4 => "Stampa in corso (Printing)",
        5 => "Riscaldamento (Warmup)",
        _ => "Altro / Sconosciuto",
    }
    .to_string()
}

fn classify_supply_type(code: i64, name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.contains("ozone") {
        return "Filtro Ozono".to_string();
    }
    if lower.contains("transfer roller") {
        return "Rullo Trasferimento".to_string();
    }
    if lower.contains("transfer belt") {
        return "Cinghia Trasferimento".to_string();
    }

    // Standard RFC 3805 (PrtMarkerSuppliesTypeTC)
    match code {
        3 => "Toner",
        4 => "Recupero Toner",
        5..=7 => "Inchiostro",
        8 => "Recupero Inchiostro",
        9 => "Tamburo / Unità Immagine (OPC)",
        10 => "Developer",
        11 => "Olio Fusore",
        15 => "Fusore",
        18 => "Filtro / Unità Pulizia",
        20 => "Unità Trasferimento",
        21 => "Cartuccia Toner",
        28 => "Punti Metallici",
        _ => "Altro",
    }
    .to_string()
}

fn guess_paper_size(width_mm: Option<u32>, height_mm: Option<u32>) -> Option<String> {
    let (w, h) = (width_mm?, height_mm?);
    let (short, long) = if w <= h { (w, h) } else { (h, w) };
    let near = |a: u32, b: u32| a.abs_diff(b) <= 4;

    let name = if near(short, 210) && near(long, 297) {
        "A4"
    } else if near(short, 297) && near(long, 420) {
        "A3"
    } else if near(short, 320) && near(long, 450) {
        "SRA3"
    } else if near(short, 148) && near(long, 210) {
        "A5"
    } else if near(short, 105) && near(long, 148) {
        "A6"
    } else if near(short, 216) && near(long, 279) {
        "Letter"
    } else if near(short, 216) && near(long, 356) {
        "Legal"
    } else if near(short, 257) && near(long, 364) {
        "B4"
    } else if near(short, 182) && near(long, 257) {
        "B5"
    } else {
        return None;
    };

    Some(name.to_string())
}

fn format_output_capacity(val: i64) -> String {
    match val {
        -3 => "OK (disponibile)".to_string(),
        -2 => "N/D".to_string(),
        -1 => "Illimitata".to_string(),
        0 => "Pieno (0)".to_string(),
        v if v > 0 => format!("{v} fogli"),
        _ => "N/D".to_string(),
    }
}

// ============================================================================
// Motore SNMPv2c / ASN.1 BER minimale in puro Rust (zero dipendenze esterne)
// ============================================================================

#[derive(Debug, Clone)]
enum SnmpValue {
    Integer(i64),
    Unsigned(u64),
    OctetString(Vec<u8>),
    #[allow(dead_code)]
    Oid(Vec<u32>),
    Null,
    NoSuchObject,
    NoSuchInstance,
    EndOfMibView,
}

impl SnmpValue {
    fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Integer(v) => Some(*v),
            Self::Unsigned(v) => i64::try_from(*v).ok(),
            _ => None,
        }
    }

    fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Unsigned(v) => Some(*v),
            Self::Integer(v) if *v >= 0 => Some(*v as u64),
            _ => None,
        }
    }

    fn as_text(&self) -> Option<String> {
        match self {
            Self::OctetString(bytes) => {
                let s = String::from_utf8_lossy(bytes)
                    .trim_matches(|c: char| c.is_control() || c.is_whitespace())
                    .to_string();
                if s.is_empty() { None } else { Some(s) }
            }
            _ => None,
        }
    }
}

async fn snmp_get_one(
    socket: &UdpSocket,
    target: SocketAddr,
    community: &str,
    oid: &[u32],
    req_id: &mut i32,
    timeout: Duration,
) -> Result<Option<SnmpValue>, SnmpError> {
    *req_id += 1;
    let pkt = build_snmp_packet(community, 0xA0, *req_id, oid);
    let pairs = send_and_recv(socket, target, community, &pkt, *req_id, timeout).await?;
    Ok(pairs.into_iter().next().map(|(_, v)| v).filter(|v| {
        !matches!(
            v,
            SnmpValue::NoSuchObject
                | SnmpValue::NoSuchInstance
                | SnmpValue::EndOfMibView
                | SnmpValue::Null
        )
    }))
}

async fn snmp_walk(
    socket: &UdpSocket,
    target: SocketAddr,
    community: &str,
    base_oid: &[u32],
    req_id: &mut i32,
    timeout: Duration,
) -> Result<Vec<(Vec<u32>, SnmpValue)>, SnmpError> {
    let mut results = Vec::new();
    let mut current_oid = base_oid.to_vec();

    for _ in 0..512 {
        *req_id += 1;
        let pkt = build_snmp_packet(community, 0xA1, *req_id, &current_oid);
        let pairs = send_and_recv(socket, target, community, &pkt, *req_id, timeout).await?;
        let Some((next_oid, val)) = pairs.into_iter().next() else {
            break;
        };
        if matches!(val, SnmpValue::EndOfMibView)
            || !next_oid.starts_with(base_oid)
            || next_oid == current_oid
        {
            break;
        }
        current_oid = next_oid.clone();
        results.push((next_oid, val));
    }

    Ok(results)
}

async fn send_and_recv(
    socket: &UdpSocket,
    target: SocketAddr,
    community: &str,
    pkt: &[u8],
    expected_req_id: i32,
    timeout: Duration,
) -> Result<Vec<(Vec<u32>, SnmpValue)>, SnmpError> {
    let mut buf = vec![0u8; 4096];
    let per_try = (timeout / 2).max(Duration::from_millis(250));

    for _attempt in 0..2 {
        socket.send_to(pkt, target).await?;
        let deadline = tokio::time::Instant::now() + per_try;

        loop {
            let remaining = deadline
                .checked_duration_since(tokio::time::Instant::now())
                .unwrap_or_default();
            if remaining.is_zero() {
                break;
            }

            let len = match tokio::time::timeout(remaining, socket.recv_from(&mut buf)).await {
                Ok(Ok((n, _))) => n,
                Ok(Err(e)) => return Err(SnmpError::Io(e)),
                Err(_) => break,
            };

            if let Ok((resp_id, varbinds)) = parse_snmp_response(&buf[..len])
                && resp_id == expected_req_id
            {
                return Ok(varbinds);
            }
        }
    }

    Err(SnmpError::Timeout(
        target.ip().to_string(),
        community.to_string(),
    ))
}

fn build_snmp_packet(community: &str, pdu_tag: u8, req_id: i32, oid: &[u32]) -> Vec<u8> {
    let mut varbind = Vec::new();
    varbind.extend_from_slice(&encode_oid(oid));
    varbind.extend_from_slice(&[0x05, 0x00]); // NULL
    let varbind_seq = encode_tlv(0x30, &varbind);
    let varbind_list = encode_tlv(0x30, &varbind_seq);

    let mut pdu = Vec::new();
    pdu.extend_from_slice(&encode_integer(req_id as i64));
    pdu.extend_from_slice(&encode_integer(0)); // error-status
    pdu.extend_from_slice(&encode_integer(0)); // error-index
    pdu.extend_from_slice(&varbind_list);
    let pdu_tlv = encode_tlv(pdu_tag, &pdu);

    let mut msg = Vec::new();
    msg.extend_from_slice(&encode_integer(1)); // SNMPv2c
    msg.extend_from_slice(&encode_tlv(0x04, community.as_bytes()));
    msg.extend_from_slice(&pdu_tlv);
    encode_tlv(0x30, &msg)
}

fn encode_tlv(tag: u8, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(value.len() + 5);
    out.push(tag);
    let len = value.len();
    if len < 128 {
        out.push(len as u8);
    } else if len <= 0xFF {
        out.push(0x81);
        out.push(len as u8);
    } else {
        out.push(0x82);
        out.push(((len >> 8) & 0xFF) as u8);
        out.push((len & 0xFF) as u8);
    }
    out.extend_from_slice(value);
    out
}

fn encode_integer(val: i64) -> Vec<u8> {
    let bytes = val.to_be_bytes();
    let mut start = 0;
    while start < 7 {
        let cur = bytes[start];
        let next = bytes[start + 1];
        if (cur == 0x00 && (next & 0x80) == 0) || (cur == 0xFF && (next & 0x80) != 0) {
            start += 1;
        } else {
            break;
        }
    }
    encode_tlv(0x02, &bytes[start..])
}

fn encode_oid(oid: &[u32]) -> Vec<u8> {
    let mut buf = Vec::new();
    if oid.len() >= 2 {
        buf.push((oid[0] * 40 + oid[1]) as u8);
        for &arc in &oid[2..] {
            if arc < 128 {
                buf.push(arc as u8);
            } else {
                let mut tmp = Vec::new();
                let mut v = arc;
                tmp.push((v & 0x7F) as u8);
                v >>= 7;
                while v > 0 {
                    tmp.push(((v & 0x7F) as u8) | 0x80);
                    v >>= 7;
                }
                tmp.reverse();
                buf.extend_from_slice(&tmp);
            }
        }
    }
    encode_tlv(0x06, &buf)
}

type VarBind = (Vec<u32>, SnmpValue);

fn parse_snmp_response(data: &[u8]) -> Result<(i32, Vec<VarBind>), SnmpError> {
    let (tag, msg, _) = read_tlv(data)?;
    if tag != 0x30 {
        return Err(SnmpError::Protocol("sequenza radice mancante".to_string()));
    }
    let (_, _, rest) = read_tlv(msg)?; // version
    let (_, _, rest) = read_tlv(rest)?; // community
    let (pdu_tag, pdu, _) = read_tlv(rest)?;
    if pdu_tag != 0xA2 {
        return Err(SnmpError::Protocol(format!(
            "PDU inatteso: 0x{pdu_tag:02X}"
        )));
    }

    let (_, req_bytes, rest) = read_tlv(pdu)?;
    let req_id = decode_i64(req_bytes) as i32;
    let (_, _, rest) = read_tlv(rest)?; // error-status
    let (_, _, rest) = read_tlv(rest)?; // error-index
    let (_, mut vb_list, _) = read_tlv(rest)?;

    let mut out = Vec::new();
    while !vb_list.is_empty() {
        let (_, vb, next) = read_tlv(vb_list)?;
        vb_list = next;
        let (oid_tag, oid_bytes, val_slice) = read_tlv(vb)?;
        if oid_tag != 0x06 {
            continue;
        }
        let oid = decode_oid(oid_bytes);
        let (val_tag, val_bytes, _) = read_tlv(val_slice)?;
        let value = match val_tag {
            0x02 => SnmpValue::Integer(decode_i64(val_bytes)),
            0x04 => SnmpValue::OctetString(val_bytes.to_vec()),
            0x05 => SnmpValue::Null,
            0x06 => SnmpValue::Oid(decode_oid(val_bytes)),
            0x41 | 0x42 | 0x43 | 0x46 => SnmpValue::Unsigned(decode_u64(val_bytes)),
            0x80 => SnmpValue::NoSuchObject,
            0x81 => SnmpValue::NoSuchInstance,
            0x82 => SnmpValue::EndOfMibView,
            _ => SnmpValue::OctetString(val_bytes.to_vec()),
        };
        out.push((oid, value));
    }

    Ok((req_id, out))
}

fn read_tlv(data: &[u8]) -> Result<(u8, &[u8], &[u8]), SnmpError> {
    if data.len() < 2 {
        return Err(SnmpError::Protocol("TLV troncato".to_string()));
    }
    let tag = data[0];
    let first_len = data[1];
    let (len, header_len) = if first_len < 128 {
        (first_len as usize, 2)
    } else {
        let num_bytes = (first_len & 0x7F) as usize;
        if num_bytes == 0 || num_bytes > 4 || data.len() < 2 + num_bytes {
            return Err(SnmpError::Protocol("lunghezza BER non valida".to_string()));
        }
        let mut l = 0usize;
        for &b in &data[2..2 + num_bytes] {
            l = (l << 8) | (b as usize);
        }
        (l, 2 + num_bytes)
    };

    if data.len() < header_len + len {
        return Err(SnmpError::Protocol("payload BER troncato".to_string()));
    }
    Ok((
        tag,
        &data[header_len..header_len + len],
        &data[header_len + len..],
    ))
}

fn decode_i64(bytes: &[u8]) -> i64 {
    if bytes.is_empty() {
        return 0;
    }
    let mut val: i64 = if (bytes[0] & 0x80) != 0 { -1 } else { 0 };
    for &b in bytes {
        val = (val << 8) | (b as i64);
    }
    val
}

fn decode_u64(bytes: &[u8]) -> u64 {
    let mut val: u64 = 0;
    for &b in bytes {
        val = (val << 8) | (b as u64);
    }
    val
}

fn decode_oid(bytes: &[u8]) -> Vec<u32> {
    if bytes.is_empty() {
        return Vec::new();
    }
    let mut oid = vec![(bytes[0] / 40) as u32, (bytes[0] % 40) as u32];
    let mut cur: u32 = 0;
    for &b in &bytes[1..] {
        cur = (cur << 7) | ((b & 0x7F) as u32);
        if (b & 0x80) == 0 {
            oid.push(cur);
            cur = 0;
        }
    }
    oid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oid_ber_roundtrip() {
        let oid = vec![1, 3, 6, 1, 4, 1, 18334, 1, 1, 1, 5, 7, 2, 1, 3, 0];
        let encoded = encode_oid(&oid);
        let (tag, payload, rest) = read_tlv(&encoded).unwrap();
        assert_eq!(tag, 0x06);
        assert!(rest.is_empty());
        assert_eq!(decode_oid(payload), oid);
    }

    #[test]
    fn supply_classification_is_accurate() {
        assert_eq!(classify_supply_type(18, "Ozone Filter"), "Filtro Ozono");
        assert_eq!(
            classify_supply_type(20, "Transfer Roller Unit"),
            "Rullo Trasferimento"
        );
        assert_eq!(
            classify_supply_type(20, "Image Transfer Belt Unit"),
            "Cinghia Trasferimento"
        );
        assert_eq!(classify_supply_type(3, "Toner (Cyan)"), "Toner");
        assert_eq!(classify_supply_type(28, "Staples"), "Punti Metallici");
    }

    #[test]
    fn paper_size_detection_handles_rotations() {
        assert_eq!(
            guess_paper_size(Some(297), Some(210)).as_deref(),
            Some("A4")
        );
        assert_eq!(
            guess_paper_size(Some(210), Some(297)).as_deref(),
            Some("A4")
        );
        assert_eq!(
            guess_paper_size(Some(297), Some(420)).as_deref(),
            Some("A3")
        );
        assert_eq!(
            guess_paper_size(Some(320), Some(450)).as_deref(),
            Some("SRA3")
        );
        assert_eq!(guess_paper_size(Some(123), Some(456)), None);
    }

    #[test]
    fn level_and_output_status_labels() {
        assert_eq!(compute_level_status(34, 100), (Some(34), "34%".to_string()));
        assert_eq!(
            compute_level_status(-3, 100),
            (None, "OK (presente)".to_string())
        );
        assert_eq!(format_output_capacity(-2), "N/D");
        assert_eq!(format_output_capacity(250), "250 fogli");
    }
}
