use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket as StdUdpSocket};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::snmp::fetch_printer_identity;

#[derive(Debug, Error)]
pub enum DiscoveryError {
    #[error("sottorete non valida '{0}': usa un formato come 192.168.1")]
    InvalidSubnet(String),
    #[error("impossibile rilevare la sottorete locale (specifica --subnet es. 192.168.1)")]
    NoLocalSubnet,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredPrinter {
    pub ip: Ipv4Addr,
    pub port: u16,
    pub model: Option<String>,
    pub sys_name: Option<String>,
    pub serial_number: Option<String>,
    pub snmp_reachable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredSpooler {
    pub ip: Ipv4Addr,
    pub port: u16,
    pub url: String,
    pub version: Option<String>,
    pub auth_mode: String,
    pub auth_required: bool,
}

/// Rileva i primi 3 ottetti della rete IPv4 locale (senza inviare traffico esterno).
pub fn detect_local_ipv4_prefix() -> Option<[u8; 3]> {
    for probe in ["192.168.1.1:80", "10.0.0.1:80", "172.16.0.1:80", "1.1.1.1:80"] {
        if let Ok(sock) = StdUdpSocket::bind("0.0.0.0:0")
            && sock.connect(probe).is_ok()
            && let Ok(SocketAddr::V4(local)) = sock.local_addr()
            && !local.ip().is_loopback()
            && !local.ip().is_unspecified()
        {
            let o = local.ip().octets();
            return Some([o[0], o[1], o[2]]);
        }
    }
    None
}

/// Accetta formati come `"192.168.1"`, `"192.168.1.0"` oppure `"192.168.1.0/24"`.
pub fn parse_subnet_prefix(subnet: &str) -> Result<[u8; 3], DiscoveryError> {
    let base = subnet.split('/').next().unwrap_or(subnet).trim();
    let parts: Vec<&str> = base.split('.').collect();
    if parts.len() < 3 || parts.len() > 4 {
        return Err(DiscoveryError::InvalidSubnet(subnet.to_string()));
    }
    let parse_octet = |s: &str| {
        s.parse::<u8>()
            .map_err(|_| DiscoveryError::InvalidSubnet(subnet.to_string()))
    };
    Ok([
        parse_octet(parts[0])?,
        parse_octet(parts[1])?,
        parse_octet(parts[2])?,
    ])
}

/// Scopre le stampanti di rete nella sottorete `/24` verificando in parallelo
/// la porta RAW 9100 e arricchendo ogni dispositivo trovato con modello e seriale via SNMP.
pub async fn discover_printers(
    subnet: Option<&str>,
    community: &str,
) -> Result<Vec<DiscoveredPrinter>, DiscoveryError> {
    let prefix = match subnet {
        Some(s) => parse_subnet_prefix(s)?,
        None => detect_local_ipv4_prefix().ok_or(DiscoveryError::NoLocalSubnet)?,
    };

    let all_hosts: Vec<Ipv4Addr> = (1u8..=254)
        .map(|d| Ipv4Addr::new(prefix[0], prefix[1], prefix[2], d))
        .collect();

    let mut open_ips = Vec::new();
    for chunk in all_hosts.chunks(64) {
        let mut handles = Vec::with_capacity(chunk.len());
        for &ip in chunk {
            handles.push(tokio::spawn(async move {
                let addr = SocketAddr::new(IpAddr::V4(ip), 9100);
                let ok = matches!(
                    tokio::time::timeout(Duration::from_millis(350), TcpStream::connect(addr))
                        .await,
                    Ok(Ok(_))
                );
                ok.then_some(ip)
            }));
        }
        for handle in handles {
            if let Ok(Some(ip)) = handle.await {
                open_ips.push(ip);
            }
        }
    }

    let mut found = Vec::with_capacity(open_ips.len());
    for ip in open_ips {
        let ip_str = ip.to_string();
        match fetch_printer_identity(&ip_str, community, Duration::from_millis(900)).await {
            Ok(id) => found.push(DiscoveredPrinter {
                ip,
                port: 9100,
                model: id.model,
                sys_name: id.sys_name,
                serial_number: id.serial_number,
                snmp_reachable: true,
            }),
            Err(_) => found.push(DiscoveredPrinter {
                ip,
                port: 9100,
                model: None,
                sys_name: None,
                serial_number: None,
                snmp_reachable: false,
            }),
        }
    }

    found.sort_by_key(|p| p.ip);
    Ok(found)
}

fn extract_json_str_field(body: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let pos = body.find(&needle)?;
    let after_key = &body[pos + needle.len()..];
    let colon = after_key.find(':')?;
    let rest = after_key[colon + 1..].trim_start();
    let after_quote = rest.strip_prefix('"')?;
    let end = after_quote.find('"')?;
    let val = after_quote[..end].trim();
    (!val.is_empty()).then(|| val.to_string())
}

async fn probe_spooler_host(ip: Ipv4Addr, port: u16) -> Option<DiscoveredSpooler> {
    let addr = SocketAddr::new(IpAddr::V4(ip), port);
    let mut stream = tokio::time::timeout(Duration::from_millis(380), TcpStream::connect(addr))
        .await
        .ok()?
        .ok()?;

    let req = format!(
        "GET /api/health HTTP/1.1\r\nHost: {ip}:{port}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    tokio::time::timeout(Duration::from_millis(600), stream.write_all(req.as_bytes()))
        .await
        .ok()?
        .ok()?;

    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 512];
    let _ = tokio::time::timeout(Duration::from_millis(900), async {
        while buf.len() < 4096 {
            match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        }
    })
    .await;

    let raw = String::from_utf8_lossy(&buf);
    let first_line = raw.lines().next().unwrap_or("");
    let body = raw.split("\r\n\r\n").nth(1).unwrap_or("");

    if first_line.contains(" 200 ") && body.contains("\"hold_count\"") {
        let version = extract_json_str_field(body, "version");
        let auth_mode = extract_json_str_field(body, "auth_mode").unwrap_or_else(|| "open".to_string());
        let auth_required = auth_mode == "multiuser" || auth_mode == "token";
        return Some(DiscoveredSpooler {
            ip,
            port,
            url: format!("http://{ip}:{port}"),
            version,
            auth_mode,
            auth_required,
        });
    }

    if first_line.contains(" 401 ")
        && (body.to_ascii_lowercase().contains("token")
            || body.to_ascii_lowercase().contains("keyplate")
            || body.to_ascii_lowercase().contains("autentic")
            || body.to_ascii_lowercase().contains("unauthorized"))
    {
        return Some(DiscoveredSpooler {
            ip,
            port,
            url: format!("http://{ip}:{port}"),
            version: None,
            auth_mode: "token".to_string(),
            auth_required: true,
        });
    }

    None
}

/// Scopre istanze di `keyplate-spooler` nella sottorete `/24` via TCP + HTTP `/api/health`.
/// Funziona anche su Android senza richiedere socket UDP/multicast.
pub async fn discover_spoolers(
    subnet: Option<&str>,
    port: u16,
) -> Result<Vec<DiscoveredSpooler>, DiscoveryError> {
    let eff_port = if port == 0 { 8740 } else { port };
    let prefix = match subnet {
        Some(s) => parse_subnet_prefix(s)?,
        None => detect_local_ipv4_prefix().ok_or(DiscoveryError::NoLocalSubnet)?,
    };

    let mut all_hosts: Vec<Ipv4Addr> = (1u8..=254)
        .map(|d| Ipv4Addr::new(prefix[0], prefix[1], prefix[2], d))
        .collect();
    all_hosts.push(Ipv4Addr::LOCALHOST);

    let mut found = Vec::new();
    for chunk in all_hosts.chunks(64) {
        let mut handles = Vec::with_capacity(chunk.len());
        for &ip in chunk {
            handles.push(tokio::spawn(async move {
                probe_spooler_host(ip, eff_port).await
            }));
        }
        for handle in handles {
            if let Ok(Some(sp)) = handle.await {
                found.push(sp);
            }
        }
    }

    found.sort_by_key(|s| s.ip);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_subnet_formats() {
        assert_eq!(parse_subnet_prefix("192.168.1").unwrap(), [192, 168, 1]);
        assert_eq!(parse_subnet_prefix("192.168.1.0").unwrap(), [192, 168, 1]);
        assert_eq!(parse_subnet_prefix("10.0.5.0/24").unwrap(), [10, 0, 5]);
        assert!(parse_subnet_prefix("non-valida").is_err());
    }

    #[test]
    fn extracts_spooler_health_fields() {
        let json = r#"{"version":"1.1.0","hold_count":2,"auth_mode":"multiuser"}"#;
        assert_eq!(extract_json_str_field(json, "version").as_deref(), Some("1.1.0"));
        assert_eq!(extract_json_str_field(json, "auth_mode").as_deref(), Some("multiuser"));
    }
}