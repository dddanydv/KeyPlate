use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket as StdUdpSocket};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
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

/// Rileva i primi 3 ottetti della rete IPv4 locale (senza inviare traffico esterno).
pub fn detect_local_ipv4_prefix() -> Option<[u8; 3]> {
    let sock = StdUdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("1.1.1.1:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(v4) if !v4.is_loopback() => {
            let o = v4.octets();
            Some([o[0], o[1], o[2]])
        }
        _ => None,
    }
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
}
