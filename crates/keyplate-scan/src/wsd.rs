use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::net::UdpSocket;
use uuid::Uuid;

use crate::session::{ScanRequest, ScanSource, ScannedPage};

const WS_DISCOVERY_PORT: u16 = 3702;
const WS_DISCOVERY_MULTICAST: Ipv4Addr = Ipv4Addr::new(239, 255, 255, 250);
const WSA_2004: &str = "http://schemas.xmlsoap.org/ws/2004/08/addressing";
const WSA_2005: &str = "http://www.w3.org/2005/08/addressing";

#[derive(Debug, Error)]
pub enum ScanError {
    #[error("errore I/O di rete: {0}")]
    Io(#[from] std::io::Error),
    #[error("errore HTTP verso lo scanner: {0}")]
    Http(#[from] reqwest::Error),
    #[error(
        "nessuno scanner WSD trovato entro il timeout (verifica che DPWS / WSD Scan sia attivo)"
    )]
    NoDeviceFound,
    #[error("servizio WSD ScanService non presente nei metadati del dispositivo")]
    ScanServiceNotFound,
    #[error("nessun foglio trovato nell'alimentatore (o documento non rilevato)")]
    NoDocument,
    #[error(
        "scanner occupato o bloccato (verifica che non ci siano sessioni Ammin. aperte su PageScope)"
    )]
    ScannerBusy,
    #[error("parametri di scansione non validi: {0}")]
    InvalidRequest(String),
    #[error("lo scanner ha rifiutato il job (SOAP Fault): {0}")]
    SoapFault(String),
    #[error("risposta immagine MTOM non valida: {0}")]
    InvalidMtom(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsdProbeMatch {
    pub source_ip: IpAddr,
    pub endpoint_ref: Option<String>,
    pub xaddrs: Vec<String>,
    pub types: String,
    pub raw_xml: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsdDeviceInfo {
    pub http_status: u16,
    pub wsa_namespace: String,
    pub friendly_name: Option<String>,
    pub manufacturer: Option<String>,
    pub model_name: Option<String>,
    pub scan_service_url: Option<String>,
    pub raw_xml: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScannerCapabilities {
    pub http_status: u16,
    pub scan_service_url: String,
    pub scanner_name: Option<String>,
    pub state: Option<String>,
    pub has_platen: bool,
    pub has_adf: bool,
    pub has_adf_duplex: bool,
    pub color_modes: Vec<String>,
    pub formats: Vec<String>,
    pub resolutions_dpi: Vec<u32>,
    pub raw_xml: String,
}

/// Invia una WS-Discovery Probe (unicast sull'IP specificato + multicast LAN)
/// per trovare gli endpoint DPWS/WSD esposti dalla multifunzione.
pub async fn discover_wsd(
    target_ip: Option<IpAddr>,
    timeout: Duration,
) -> Result<Vec<WsdProbeMatch>, ScanError> {
    let socket = UdpSocket::bind("0.0.0.0:0").await?;

    let probes = [
        build_probe_xml(Some("wscn:ScanDeviceType")),
        build_probe_xml(Some("wsdp:Device")),
    ];

    let mut destinations = vec![SocketAddr::new(
        IpAddr::V4(WS_DISCOVERY_MULTICAST),
        WS_DISCOVERY_PORT,
    )];
    if let Some(ip) = target_ip {
        destinations.push(SocketAddr::new(ip, WS_DISCOVERY_PORT));
    }

    for dest in &destinations {
        for probe in &probes {
            let _ = socket.send_to(probe.as_bytes(), dest).await;
        }
    }

    let mut matches = Vec::new();
    let mut seen_xaddrs = BTreeSet::new();
    let mut buf = vec![0u8; 65535];
    let deadline = tokio::time::Instant::now() + timeout;

    while let Ok(remaining) = deadline
        .checked_duration_since(tokio::time::Instant::now())
        .ok_or(())
    {
        if remaining.is_zero() {
            break;
        }
        match tokio::time::timeout(remaining, socket.recv_from(&mut buf)).await {
            Ok(Ok((len, addr))) => {
                if let Some(filter_ip) = target_ip
                    && addr.ip() != filter_ip
                {
                    continue;
                }
                let xml = String::from_utf8_lossy(&buf[..len]).to_string();
                let xaddrs: Vec<String> = extract_tag_values(&xml, "XAddrs")
                    .into_iter()
                    .flat_map(|s| s.split_whitespace().map(str::to_string).collect::<Vec<_>>())
                    .collect();

                if xaddrs.is_empty() {
                    continue;
                }

                let key = xaddrs.join(" ");
                if seen_xaddrs.insert(key) {
                    let types = extract_tag_values(&xml, "Types").join(" ");
                    let endpoint_ref = extract_tag_values(&xml, "EndpointReference")
                        .into_iter()
                        .flat_map(|epr| extract_tag_values(&epr, "Address"))
                        .next()
                        .or_else(|| extract_tag_values(&xml, "Address").into_iter().next());

                    matches.push(WsdProbeMatch {
                        source_ip: addr.ip(),
                        endpoint_ref,
                        xaddrs,
                        types,
                        raw_xml: xml,
                    });
                }
            }
            Ok(Err(err)) => return Err(ScanError::Io(err)),
            Err(_) => break,
        }
    }

    if matches.is_empty() {
        return Err(ScanError::NoDeviceFound);
    }

    Ok(matches)
}

/// Interroga l'endpoint DPWS (WS-Transfer Get) provando automaticamente
/// EndpointReference + DPWS 1.0 (2004/08) e DPWS 1.1 (2005/08).
pub async fn fetch_device_metadata(
    xaddr: &str,
    endpoint_ref: Option<&str>,
) -> Result<WsdDeviceInfo, ScanError> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .build()?;

    let primary_to = endpoint_ref.unwrap_or(xaddr);
    let attempts = [
        (primary_to, WSA_2004),
        (primary_to, WSA_2005),
        (xaddr, WSA_2005),
    ];

    let mut last_status = 0;
    let mut last_ns = WSA_2004;
    let mut last_body = String::new();

    for (to_addr, wsa_ns) in attempts {
        let (status, body) = send_transfer_get(&client, xaddr, to_addr, wsa_ns).await?;
        let is_fault = body.contains(":Fault") || body.contains("<Fault");
        last_status = status;
        last_ns = wsa_ns;
        last_body = body;

        if status == 200 && !is_fault && !last_body.trim().is_empty() {
            break;
        }
    }

    let friendly_name = extract_tag_values(&last_body, "FriendlyName")
        .into_iter()
        .next();
    let manufacturer = extract_tag_values(&last_body, "Manufacturer")
        .into_iter()
        .next();
    let model_name = extract_tag_values(&last_body, "ModelName")
        .into_iter()
        .next();

    let mut scan_service_url = None;
    for hosted in extract_tag_values(&last_body, "Hosted") {
        if (hosted.contains("ScanService") || hosted.contains("wdp/scan"))
            && let Some(addr) = extract_tag_values(&hosted, "Address")
                .into_iter()
                .find(|a| a.starts_with("http://") || a.starts_with("https://"))
        {
            scan_service_url = Some(addr);
            break;
        }
    }

    Ok(WsdDeviceInfo {
        http_status: last_status,
        wsa_namespace: last_ns.to_string(),
        friendly_name,
        manufacturer,
        model_name,
        scan_service_url,
        raw_xml: last_body,
    })
}

async fn send_transfer_get(
    client: &reqwest::Client,
    xaddr: &str,
    to_addr: &str,
    wsa_ns: &str,
) -> Result<(u16, String), ScanError> {
    let msg_id = Uuid::new_v4();
    let reply_anon = format!("{wsa_ns}/role/anonymous");
    let body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://www.w3.org/2003/05/soap-envelope"
            xmlns:a="{wsa_ns}">
  <s:Header>
    <a:Action s:mustUnderstand="1">http://schemas.xmlsoap.org/ws/2004/09/transfer/Get</a:Action>
    <a:MessageID>urn:uuid:{msg_id}</a:MessageID>
    <a:ReplyTo>
      <a:Address>{reply_anon}</a:Address>
    </a:ReplyTo>
    <a:To s:mustUnderstand="1">{to_addr}</a:To>
  </s:Header>
  <s:Body/>
</s:Envelope>"#
    );

    let resp = client
        .post(xaddr)
        .header("Content-Type", "application/soap+xml; charset=utf-8")
        .body(body)
        .send()
        .await?;

    let status = resp.status().as_u16();
    let text = resp.text().await?;
    Ok((status, text))
}

/// Esegue `GetScannerElements` sullo ScanService WSD per leggere vetro, ADF,
/// ADF fronte/retro, risoluzioni DPI, modalità colore e formati supportati.
pub async fn get_scanner_capabilities(
    scan_service_url: &str,
    wsa_ns: &str,
) -> Result<ScannerCapabilities, ScanError> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .build()?;

    let msg_id = Uuid::new_v4();
    let reply_anon = format!("{wsa_ns}/role/anonymous");
    let body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://www.w3.org/2003/05/soap-envelope"
            xmlns:a="{wsa_ns}"
            xmlns:wscn="http://schemas.microsoft.com/windows/2006/08/wdp/scan">
  <s:Header>
    <a:Action s:mustUnderstand="1">http://schemas.microsoft.com/windows/2006/08/wdp/scan/GetScannerElements</a:Action>
    <a:MessageID>urn:uuid:{msg_id}</a:MessageID>
    <a:ReplyTo>
      <a:Address>{reply_anon}</a:Address>
    </a:ReplyTo>
    <a:To s:mustUnderstand="1">{scan_service_url}</a:To>
  </s:Header>
  <s:Body>
    <wscn:GetScannerElementsRequest>
      <wscn:RequestedElements>
        <wscn:Name>wscn:ScannerDescription</wscn:Name>
        <wscn:Name>wscn:ScannerConfiguration</wscn:Name>
        <wscn:Name>wscn:ScannerStatus</wscn:Name>
        <wscn:Name>wscn:DefaultScanTicket</wscn:Name>
      </wscn:RequestedElements>
    </wscn:GetScannerElementsRequest>
  </s:Body>
</s:Envelope>"#
    );

    let resp = client
        .post(scan_service_url)
        .header("Content-Type", "application/soap+xml; charset=utf-8")
        .body(body)
        .send()
        .await?;

    let http_status = resp.status().as_u16();
    let text = resp.text().await?;

    let scanner_name = extract_tag_values(&text, "ScannerName").into_iter().next();
    let state = extract_tag_values(&text, "ScannerState").into_iter().next();

    let has_platen = !extract_tag_values(&text, "Platen").is_empty();
    let has_adf = !extract_tag_values(&text, "ADF").is_empty();
    let has_adf_duplex = !extract_tag_values(&text, "ADFBack").is_empty()
        || text.contains("ADFDuplex")
        || text.contains("SupportsDuplex>true");

    let color_modes: Vec<String> = extract_tag_values(&text, "ColorEntry")
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let formats: Vec<String> = extract_tag_values(&text, "FormatValue")
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let mut dpis = BTreeSet::new();
    for res_block in extract_tag_values(&text, "PlatenResolutions")
        .into_iter()
        .chain(extract_tag_values(&text, "ADFResolutions"))
    {
        for tag in ["Width", "Height"] {
            for v in extract_tag_values(&res_block, tag) {
                if let Ok(n) = v.parse::<u32>() {
                    dpis.insert(n);
                }
            }
        }
    }

    Ok(ScannerCapabilities {
        http_status,
        scan_service_url: scan_service_url.to_string(),
        scanner_name,
        state,
        has_platen,
        has_adf,
        has_adf_duplex,
        color_modes,
        formats,
        resolutions_dpi: dpis.into_iter().collect(),
        raw_xml: text,
    })
}

fn build_probe_xml(device_type: Option<&str>) -> String {
    let msg_id = Uuid::new_v4();
    let types_block = match device_type {
        Some(t) => format!("<d:Types>{t}</d:Types>"),
        None => String::new(),
    };
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://www.w3.org/2003/05/soap-envelope"
            xmlns:a="http://schemas.xmlsoap.org/ws/2004/08/addressing"
            xmlns:d="http://schemas.xmlsoap.org/ws/2005/04/discovery"
            xmlns:wsdp="http://schemas.xmlsoap.org/ws/2006/02/devprof"
            xmlns:wscn="http://schemas.microsoft.com/windows/2006/08/wdp/scan">
  <s:Header>
    <a:Action>http://schemas.xmlsoap.org/ws/2005/04/discovery/Probe</a:Action>
    <a:MessageID>urn:uuid:{msg_id}</a:MessageID>
    <a:To>urn:schemas-xmlsoap-org:ws:2005:04:discovery</a:To>
  </s:Header>
  <s:Body>
    <d:Probe>{types_block}</d:Probe>
  </s:Body>
</s:Envelope>"#
    )
}

/// Estrae il contenuto di tutti i tag XML con un dato nome locale (ignorando il prefisso namespace).
pub fn extract_tag_values(xml: &str, local_name: &str) -> Vec<String> {
    let mut results = Vec::new();
    let bytes = xml.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let Some(rel_open) = xml[i..].find('<') else {
            break;
        };
        let open = i + rel_open;
        let Some(rel_close) = xml[open..].find('>') else {
            break;
        };
        let close = open + rel_close;
        let tag_content = xml[open + 1..close].trim();

        if !tag_content.starts_with('/')
            && !tag_content.starts_with('?')
            && !tag_content.starts_with('!')
            && !tag_content.ends_with('/')
        {
            let full_name = tag_content.split_whitespace().next().unwrap_or("");
            let local = full_name.rsplit_once(':').map_or(full_name, |(_, l)| l);
            if local == local_name {
                let body_start = close + 1;
                if let Some(end_pos) = find_closing_tag(&xml[body_start..], local_name) {
                    results.push(xml[body_start..body_start + end_pos].trim().to_string());
                    i = body_start + end_pos;
                    continue;
                }
            }
        }
        i = close + 1;
    }

    results
}

fn find_closing_tag(slice: &str, local_name: &str) -> Option<usize> {
    let mut pos = 0;
    while let Some(rel) = slice[pos..].find("</") {
        let start = pos + rel;
        let after = &slice[start + 2..];
        if let Some(gt) = after.find('>') {
            let close_name = after[..gt].trim();
            let local = close_name.rsplit_once(':').map_or(close_name, |(_, l)| l);
            if local == local_name {
                return Some(start);
            }
        }
        pos = start + 2;
    }
    None
}

/// Verifica i parametri di scansione prima di inviare il job allo scanner.
pub fn validate_scan_request(
    req: &ScanRequest,
    caps: Option<&ScannerCapabilities>,
) -> Result<(), ScanError> {
    if !(-1000..=1000).contains(&req.brightness) {
        return Err(ScanError::InvalidRequest(format!(
            "luminosità {} fuori intervallo (-1000..1000)",
            req.brightness
        )));
    }
    if !(-1000..=1000).contains(&req.contrast) {
        return Err(ScanError::InvalidRequest(format!(
            "contrasto {} fuori intervallo (-1000..1000)",
            req.contrast
        )));
    }

    if let Some(c) = caps {
        match req.source {
            ScanSource::Platen if !c.has_platen => {
                return Err(ScanError::InvalidRequest(
                    "vetro piano (Platen) non supportato da questo scanner".to_string(),
                ));
            }
            ScanSource::Adf if !c.has_adf => {
                return Err(ScanError::InvalidRequest(
                    "alimentatore ADF non supportato da questo scanner".to_string(),
                ));
            }
            ScanSource::AdfDuplex if !c.has_adf_duplex => {
                return Err(ScanError::InvalidRequest(
                    "ADF fronte/retro non supportato da questo scanner".to_string(),
                ));
            }
            _ => {}
        }

        if !c.resolutions_dpi.is_empty() && !c.resolutions_dpi.contains(&req.dpi) {
            return Err(ScanError::InvalidRequest(format!(
                "{} DPI non supportati (valori ammessi: {:?})",
                req.dpi, c.resolutions_dpi
            )));
        }
        let color_str = req.color.as_wsd_str();
        if !c.color_modes.is_empty() && !c.color_modes.iter().any(|m| m == color_str) {
            return Err(ScanError::InvalidRequest(format!(
                "modalità colore '{color_str}' non supportata (ammesse: {:?})",
                c.color_modes
            )));
        }
        let fmt_str = req.format.as_wsd_str();
        if !c.formats.is_empty() && !c.formats.iter().any(|f| f == fmt_str) {
            return Err(ScanError::InvalidRequest(format!(
                "formato '{fmt_str}' non supportato (ammessi: {:?})",
                c.formats
            )));
        }
    } else if !(75..=2400).contains(&req.dpi) {
        return Err(ScanError::InvalidRequest(format!(
            "{} DPI fuori intervallo ragionevole (75..2400)",
            req.dpi
        )));
    }

    Ok(())
}

/// Avvia un job WSD-Scan (`CreateScanJob`) e scarica tutte le pagine prodotte (`RetrieveImage`).
pub async fn scan_wsd(
    scan_service_url: &str,
    wsa_ns: &str,
    request: &ScanRequest,
) -> Result<Vec<ScannedPage>, ScanError> {
    validate_scan_request(request, None)?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()?;

    let client_id = Uuid::new_v4();
    let (job_id, job_token) =
        create_scan_job(&client, scan_service_url, wsa_ns, &client_id, request).await?;

    let max_pages = match request.source {
        ScanSource::Platen => 1,
        ScanSource::Adf | ScanSource::AdfDuplex => 200,
    };

    let mut pages = Vec::new();
    for page_idx in 1..=max_pages {
        match retrieve_image(
            &client,
            scan_service_url,
            wsa_ns,
            &client_id,
            &job_id,
            &job_token,
            page_idx,
        )
        .await?
        {
            Some(bytes) => {
                pages.push(ScannedPage {
                    index: page_idx,
                    extension: request.format.extension().to_string(),
                    bytes,
                });
            }
            None => break,
        }
    }

    Ok(pages)
}

async fn create_scan_job(
    client: &reqwest::Client,
    scan_service_url: &str,
    wsa_ns: &str,
    client_id: &Uuid,
    req: &ScanRequest,
) -> Result<(String, String), ScanError> {
    let msg_id = Uuid::new_v4();
    let reply_anon = format!("{wsa_ns}/role/anonymous");

    let images_to_transfer = match req.source {
        ScanSource::Platen => 1,
        ScanSource::Adf | ScanSource::AdfDuplex => 0,
    };

    // Replica il comportamento Windows WSDAPI: InputMediaSize esplicito e ScanRegion
    // senza MustHonor su Width/Height così la C224e può fare auto-crop sul foglio reale.
    let (media_w, media_h, region_w, region_h) = match req.paper.dimensions_mils() {
        Some((w, h)) => (w, h, w.saturating_sub(3), h.saturating_sub(2)),
        None => (11693, 17008, 11690, 17006),
    };

    let side_body = format!(
        concat!(
            "<sca:ScanRegion>",
            "<sca:ScanRegionXOffset sca:MustHonor=\"true\">0</sca:ScanRegionXOffset>",
            "<sca:ScanRegionYOffset sca:MustHonor=\"true\">0</sca:ScanRegionYOffset>",
            "<sca:ScanRegionWidth>{region_w}</sca:ScanRegionWidth>",
            "<sca:ScanRegionHeight>{region_h}</sca:ScanRegionHeight>",
            "</sca:ScanRegion>",
            "<sca:ColorProcessing sca:MustHonor=\"true\">{color}</sca:ColorProcessing>",
            "<sca:Resolution sca:MustHonor=\"true\">",
            "<sca:Width>{dpi}</sca:Width><sca:Height>{dpi}</sca:Height>",
            "</sca:Resolution>"
        ),
        region_w = region_w,
        region_h = region_h,
        color = req.color.as_wsd_str(),
        dpi = req.dpi,
    );

    let media_back_xml = if req.source == ScanSource::AdfDuplex {
        format!("<sca:MediaBack>{side_body}</sca:MediaBack>")
    } else {
        String::new()
    };

    let body = format!(
        concat!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>",
            "<soap:Envelope xmlns:soap=\"http://www.w3.org/2003/05/soap-envelope\" ",
            "xmlns:wsa=\"{wsa_ns}\" ",
            "xmlns:sca=\"http://schemas.microsoft.com/windows/2006/08/wdp/scan\">",
            "<soap:Header>",
            "<wsa:To>{scan_service_url}</wsa:To>",
            "<wsa:Action>http://schemas.microsoft.com/windows/2006/08/wdp/scan/CreateScanJob</wsa:Action>",
            "<wsa:MessageID>urn:uuid:{msg_id}</wsa:MessageID>",
            "<wsa:ReplyTo><wsa:Address>{reply_anon}</wsa:Address></wsa:ReplyTo>",
            "<wsa:From><wsa:Address>urn:uuid:{client_id}</wsa:Address></wsa:From>",
            "</soap:Header>",
            "<soap:Body>",
            "<sca:CreateScanJobRequest>",
            "<sca:ScanTicket>",
            "<sca:JobDescription>",
            "<sca:JobName>Keyplate Scan</sca:JobName>",
            "<sca:JobOriginatingUserName>Keyplate</sca:JobOriginatingUserName>",
            "<sca:JobInformation>Keyplate Scan Job</sca:JobInformation>",
            "</sca:JobDescription>",
            "<sca:DocumentParameters>",
            "<sca:Format sca:MustHonor=\"true\">{format}</sca:Format>",
            "<sca:ImagesToTransfer sca:MustHonor=\"true\">{images_to_transfer}</sca:ImagesToTransfer>",
            "<sca:InputSource sca:MustHonor=\"true\">{source}</sca:InputSource>",
            "<sca:InputSize sca:MustHonor=\"true\">",
            "<sca:InputMediaSize><sca:Width>{media_w}</sca:Width><sca:Height>{media_h}</sca:Height></sca:InputMediaSize>",
            "</sca:InputSize>",
            "<sca:Exposure sca:MustHonor=\"true\">",
            "<sca:ExposureSettings><sca:Contrast>{contrast}</sca:Contrast><sca:Brightness>{brightness}</sca:Brightness></sca:ExposureSettings>",
            "</sca:Exposure>",
            "<sca:Scaling sca:MustHonor=\"true\">",
            "<sca:ScalingWidth>100</sca:ScalingWidth><sca:ScalingHeight>100</sca:ScalingHeight>",
            "</sca:Scaling>",
            "<sca:Rotation sca:MustHonor=\"true\">0</sca:Rotation>",
            "<sca:MediaSides>",
            "<sca:MediaFront>{side_body}</sca:MediaFront>",
            "{media_back_xml}",
            "</sca:MediaSides>",
            "</sca:DocumentParameters>",
            "</sca:ScanTicket>",
            "</sca:CreateScanJobRequest>",
            "</soap:Body>",
            "</soap:Envelope>"
        ),
        wsa_ns = wsa_ns,
        scan_service_url = scan_service_url,
        msg_id = msg_id,
        reply_anon = reply_anon,
        client_id = client_id,
        format = req.format.as_wsd_str(),
        images_to_transfer = images_to_transfer,
        source = req.source.as_wsd_str(),
        media_w = media_w,
        media_h = media_h,
        contrast = req.contrast,
        brightness = req.brightness,
        side_body = side_body,
        media_back_xml = media_back_xml,
    );

    let resp = client
        .post(scan_service_url)
        .header("Cache-Control", "no-cache")
        .header("Pragma", "no-cache")
        .header("Content-Type", "application/soap+xml")
        .header("User-Agent", "WSDAPI")
        .body(body)
        .send()
        .await?;

    let status = resp.status();
    let text = resp.text().await?;

    if !status.is_success() || text.contains(":Fault") || text.contains("<Fault") {
        return Err(classify_soap_fault(&text));
    }

    let job_id = extract_tag_values(&text, "JobId")
        .into_iter()
        .next()
        .ok_or_else(|| ScanError::SoapFault(format!("JobId assente nella risposta: {text}")))?;
    let job_token = extract_tag_values(&text, "JobToken")
        .into_iter()
        .next()
        .ok_or_else(|| ScanError::SoapFault(format!("JobToken assente nella risposta: {text}")))?;

    Ok((job_id, job_token))
}

async fn retrieve_image(
    client: &reqwest::Client,
    scan_service_url: &str,
    wsa_ns: &str,
    client_id: &Uuid,
    job_id: &str,
    job_token: &str,
    page_idx: usize,
) -> Result<Option<Vec<u8>>, ScanError> {
    let msg_id = Uuid::new_v4();
    let reply_anon = format!("{wsa_ns}/role/anonymous");

    let body = format!(
        concat!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>",
            "<soap:Envelope xmlns:soap=\"http://www.w3.org/2003/05/soap-envelope\" ",
            "xmlns:wsa=\"{wsa_ns}\" ",
            "xmlns:sca=\"http://schemas.microsoft.com/windows/2006/08/wdp/scan\">",
            "<soap:Header>",
            "<wsa:To>{scan_service_url}</wsa:To>",
            "<wsa:Action>http://schemas.microsoft.com/windows/2006/08/wdp/scan/RetrieveImage</wsa:Action>",
            "<wsa:MessageID>urn:uuid:{msg_id}</wsa:MessageID>",
            "<wsa:ReplyTo><wsa:Address>{reply_anon}</wsa:Address></wsa:ReplyTo>",
            "<wsa:From><wsa:Address>urn:uuid:{client_id}</wsa:Address></wsa:From>",
            "</soap:Header>",
            "<soap:Body>",
            "<sca:RetrieveImageRequest>",
            "<sca:JobId>{job_id}</sca:JobId>",
            "<sca:JobToken>{job_token}</sca:JobToken>",
            "<sca:DocumentDescription>",
            "<sca:DocumentName>keyplate-page-{page_idx}</sca:DocumentName>",
            "</sca:DocumentDescription>",
            "</sca:RetrieveImageRequest>",
            "</soap:Body>",
            "</soap:Envelope>"
        ),
        wsa_ns = wsa_ns,
        scan_service_url = scan_service_url,
        msg_id = msg_id,
        reply_anon = reply_anon,
        client_id = client_id,
        job_id = job_id,
        job_token = job_token,
        page_idx = page_idx,
    );

    let resp = client
        .post(scan_service_url)
        .header("Cache-Control", "no-cache")
        .header("Pragma", "no-cache")
        .header("Content-Type", "application/soap+xml")
        .header("User-Agent", "WSDAPI")
        .body(body)
        .send()
        .await?;

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    let raw_bytes = resp.bytes().await?;

    if content_type.to_ascii_lowercase().contains("multipart/") {
        return extract_mtom_page(&content_type, &raw_bytes);
    }

    let text = String::from_utf8_lossy(&raw_bytes).to_string();
    if text.contains("NoImagesAvailable") || text.contains("EndOfJob") {
        return Ok(None);
    }

    Err(ScanError::SoapFault(text))
}

fn extract_mtom_page(content_type: &str, body: &[u8]) -> Result<Option<Vec<u8>>, ScanError> {
    let boundary = parse_boundary(content_type)
        .ok_or_else(|| ScanError::InvalidMtom(format!("boundary mancante in '{content_type}'")))?;
    let marker = format!("--{boundary}");
    let marker_bytes = marker.as_bytes();

    let positions: Vec<usize> = body
        .windows(marker_bytes.len())
        .enumerate()
        .filter_map(|(idx, win)| (win == marker_bytes).then_some(idx))
        .collect();

    let mut soap_xml = String::new();

    for pair in positions.windows(2) {
        let mut start = pair[0] + marker_bytes.len();
        let end = pair[1];
        if start >= end || body[start..end].starts_with(b"--") {
            continue;
        }
        if body[start..end].starts_with(b"\r\n") {
            start += 2;
        } else if body[start..end].starts_with(b"\n") {
            start += 1;
        }

        let part = &body[start..end];
        let (headers_bytes, payload_raw) = if let Some(pos) = find_subslice(part, b"\r\n\r\n") {
            (&part[..pos], &part[pos + 4..])
        } else if let Some(pos) = find_subslice(part, b"\n\n") {
            (&part[..pos], &part[pos + 2..])
        } else {
            continue;
        };

        let headers_lower = String::from_utf8_lossy(headers_bytes).to_ascii_lowercase();
        if headers_lower.contains("xop+xml")
            || headers_lower.contains("soap+xml")
            || headers_lower.contains("text/xml")
        {
            soap_xml = String::from_utf8_lossy(payload_raw).to_string();
            continue;
        }

        let payload = payload_raw
            .strip_suffix(b"\r\n")
            .or_else(|| payload_raw.strip_suffix(b"\n"))
            .unwrap_or(payload_raw);

        if !payload.is_empty() {
            return Ok(Some(payload.to_vec()));
        }
    }

    if soap_xml.contains("NoImagesAvailable") || soap_xml.contains("EndOfJob") {
        return Ok(None);
    }
    if soap_xml.contains(":Fault") || soap_xml.contains("<Fault") {
        return Err(ScanError::SoapFault(soap_xml));
    }

    Err(ScanError::InvalidMtom(
        "nessun payload binario trovato nella risposta MTOM".to_string(),
    ))
}

fn parse_boundary(content_type: &str) -> Option<String> {
    for part in content_type.split(';') {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=')
            && k.trim().eq_ignore_ascii_case("boundary")
        {
            let b = v.trim().trim_matches('"');
            if !b.is_empty() {
                return Some(b.to_string());
            }
        }
    }
    None
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn classify_soap_fault(xml: &str) -> ScanError {
    if xml.contains("ClientErrorNoImagesAvailable") {
        return ScanError::NoDocument;
    }
    if xml.contains("ServerErrorNotAcceptingJobs") || xml.contains("ServerErrorDeviceBusy") {
        return ScanError::ScannerBusy;
    }

    let subcode = extract_tag_values(xml, "Subcode")
        .into_iter()
        .flat_map(|s| extract_tag_values(&s, "Value"))
        .next();
    let reason = extract_tag_values(xml, "Text").into_iter().next();

    match (subcode, reason) {
        (Some(code), Some(msg)) => ScanError::SoapFault(format!("{code}: {msg}")),
        (Some(code), None) => ScanError::SoapFault(code),
        (None, Some(msg)) => ScanError::SoapFault(msg),
        (None, None) => ScanError::SoapFault(xml.to_string()),
    }
}
