use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket as StdUdpSocket};
use std::path::Path;
use std::time::Duration;

use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;
use tracing::{info, warn};

const MDNS_MULTICAST_V4: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const MDNS_PORT: u16 = 5353;

const DNS_TYPE_A: u16 = 1;
const DNS_TYPE_PTR: u16 = 12;
const DNS_TYPE_TXT: u16 = 16;
const DNS_TYPE_SRV: u16 = 33;
const DNS_TYPE_ANY: u16 = 255;

const DNS_CLASS_IN: u16 = 1;
const DNS_CLASS_IN_FLUSH: u16 = 0x8001;

const SERVICES_ENUM: &str = "_services._dns-sd._udp.local";
const IPP_SERVICE: &str = "_ipp._tcp.local";
const UNIVERSAL_IPP_SUB: &str = "_universal._sub._ipp._tcp.local";

#[derive(Debug, Clone)]
pub struct MdnsConfig {
    pub instance_name: String,
    pub host_label: String,
    pub ipv4: Ipv4Addr,
    pub port: u16,
    pub uuid: String,
}

impl MdnsConfig {
    pub fn instance_fqdn(&self) -> String {
        format!("{}.{IPP_SERVICE}", sanitize_label(&self.instance_name))
    }

    pub fn host_fqdn(&self) -> String {
        format!("{}.local", sanitize_host(&self.host_label))
    }
}

pub fn detect_lan_ipv4(bind: SocketAddr) -> Option<Ipv4Addr> {
    if let IpAddr::V4(v4) = bind.ip()
        && !v4.is_unspecified()
        && !v4.is_loopback()
    {
        return Some(v4);
    }
    for probe in ["192.168.1.1:80", "10.0.0.1:80", "1.1.1.1:80"] {
        if let Ok(sock) = StdUdpSocket::bind("0.0.0.0:0")
            && sock.connect(probe).is_ok()
            && let Ok(SocketAddr::V4(local)) = sock.local_addr()
            && !local.ip().is_loopback()
            && !local.ip().is_unspecified()
        {
            return Some(*local.ip());
        }
    }
    None
}

/// Carica o genera un UUID stabile per l'annuncio mDNS della stampante virtuale,
/// evitando duplicazioni sui client dopo ogni riavvio dello spooler.
pub fn load_or_create_persistent_uuid(data_dir: &Path) -> String {
    let path = data_dir.join("mdns-uuid.txt");
    if let Ok(raw) = std::fs::read_to_string(&path) {
        let trimmed = raw.trim();
        if trimmed.len() == 36
            && trimmed
                .chars()
                .all(|c| c.is_ascii_hexdigit() || c == '-')
        {
            return trimmed.to_string();
        }
    }
    let fresh = uuid::Uuid::new_v4().to_string();
    let _ = std::fs::write(&path, &fresh);
    fresh
}

pub fn default_host_label() -> String {
    let raw = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_else(|_| "keyplate-spooler".to_string());
    sanitize_host(&raw)
}

fn sanitize_label(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control() && *c != '.')
        .take(58)
        .collect();
    if clean.is_empty() {
        "Keyplate Studio Hold".to_string()
    } else {
        clean
    }
}

fn sanitize_host(raw: &str) -> String {
    let base = raw.split('.').next().unwrap_or(raw);
    let mut out = String::new();
    for ch in base.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch == '-' || ch == '_' || ch == ' ') && !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "keyplate-spooler".to_string()
    } else {
        trimmed
    }
}

fn build_mdns_socket() -> std::io::Result<UdpSocket> {
    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    sock.set_reuse_address(true)?;
    #[cfg(unix)]
    {
        let _ = sock.set_reuse_port(true);
    }
    let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, MDNS_PORT);
    sock.bind(&bind_addr.into())?;
    sock.join_multicast_v4(&MDNS_MULTICAST_V4, &Ipv4Addr::UNSPECIFIED)?;
    sock.set_multicast_ttl_v4(255)?;
    sock.set_multicast_loop_v4(true)?;
    sock.set_nonblocking(true)?;
    let std_sock: StdUdpSocket = sock.into();
    UdpSocket::from_std(std_sock)
}

pub async fn run_mdns_responder(cfg: MdnsConfig) {
    let socket = match build_mdns_socket() {
        Ok(s) => s,
        Err(e) => {
            warn!(error = %e, "mDNS responder disattivato (impossibile aprire UDP 5353)");
            return;
        }
    };

    let mcast_dest = SocketAddr::V4(SocketAddrV4::new(MDNS_MULTICAST_V4, MDNS_PORT));
    let packet = build_announcement_packet(&cfg, 120);

    info!(
        instance = %cfg.instance_fqdn(),
        host = %cfg.host_fqdn(),
        ip = %cfg.ipv4,
        port = cfg.port,
        "Annuncio mDNS/DNS-SD (_ipp._tcp, rp=ipp/print) attivo in LAN"
    );

    // Burst iniziale RFC 6762 (t=0s, t=1s, t=3s)
    let _ = socket.send_to(&packet, mcast_dest).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let _ = socket.send_to(&packet, mcast_dest).await;

    let mut recv_buf = [0u8; 2048];
    let mut refresh = tokio::time::interval(Duration::from_secs(60));
    refresh.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            _ = refresh.tick() => {
                let _ = socket.send_to(&packet, mcast_dest).await;
            }
            res = socket.recv_from(&mut recv_buf) => {
                if let Ok((n, src)) = res
                    && query_matches_service(&recv_buf[..n], &cfg)
                {
                    let target = if src.port() != MDNS_PORT { src } else { mcast_dest };
                    let _ = socket.send_to(&packet, target).await;
                }
            }
        }
    }
}

pub fn build_announcement_packet(cfg: &MdnsConfig, ttl: u32) -> Vec<u8> {
    let instance_fqdn = cfg.instance_fqdn();
    let host_fqdn = cfg.host_fqdn();

    let txt_entries = [
        "txtvers=1".to_string(),
        "qtotal=1".to_string(),
        "rp=ipp/print".to_string(),
        format!("ty={}", cfg.instance_name),
        "note=Keyplate Studio Prepress Hold Queue".to_string(),
        format!("product=({})", cfg.instance_name),
        "pdl=application/pdf,image/jpeg,image/png".to_string(),
        "Color=T".to_string(),
        "Duplex=T".to_string(),
        "Copies=T".to_string(),
        "priority=50".to_string(),
        format!("UUID={}", cfg.uuid),
    ];

    let mut out = Vec::with_capacity(512);
    // Header DNS: ID=0, QR=1 AA=1 (0x8400), QDCOUNT=0, ANCOUNT=6, NSCOUNT=0, ARCOUNT=0
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0x8400u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&6u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());

    // 1. PTR _services._dns-sd._udp.local -> _ipp._tcp.local
    let mut ptr_svc = Vec::new();
    push_dns_name(&mut ptr_svc, IPP_SERVICE);
    push_rr(&mut out, SERVICES_ENUM, DNS_TYPE_PTR, DNS_CLASS_IN, ttl, &ptr_svc);

    // 2. PTR _ipp._tcp.local -> <instance>._ipp._tcp.local
    let mut ptr_inst = Vec::new();
    push_dns_name(&mut ptr_inst, &instance_fqdn);
    push_rr(&mut out, IPP_SERVICE, DNS_TYPE_PTR, DNS_CLASS_IN, ttl, &ptr_inst);

    // 3. PTR _universal._sub._ipp._tcp.local -> <instance>._ipp._tcp.local (AirPrint / Android)
    push_rr(&mut out, UNIVERSAL_IPP_SUB, DNS_TYPE_PTR, DNS_CLASS_IN, ttl, &ptr_inst);

    // 4. SRV <instance>._ipp._tcp.local -> priority=0 weight=0 port host.local
    let mut srv_data = Vec::new();
    srv_data.extend_from_slice(&0u16.to_be_bytes());
    srv_data.extend_from_slice(&0u16.to_be_bytes());
    srv_data.extend_from_slice(&cfg.port.to_be_bytes());
    push_dns_name(&mut srv_data, &host_fqdn);
    push_rr(&mut out, &instance_fqdn, DNS_TYPE_SRV, DNS_CLASS_IN_FLUSH, ttl, &srv_data);

    // 5. TXT <instance>._ipp._tcp.local
    let mut txt_data = Vec::new();
    for kv in &txt_entries {
        let bytes = kv.as_bytes();
        if bytes.len() <= 255 {
            txt_data.push(bytes.len() as u8);
            txt_data.extend_from_slice(bytes);
        }
    }
    push_rr(&mut out, &instance_fqdn, DNS_TYPE_TXT, DNS_CLASS_IN_FLUSH, ttl, &txt_data);

    // 6. A <host>.local -> IPv4
    push_rr(&mut out, &host_fqdn, DNS_TYPE_A, DNS_CLASS_IN_FLUSH, ttl, &cfg.ipv4.octets());

    out
}

fn push_rr(out: &mut Vec<u8>, name: &str, rtype: u16, rclass: u16, ttl: u32, rdata: &[u8]) {
    push_dns_name(out, name);
    out.extend_from_slice(&rtype.to_be_bytes());
    out.extend_from_slice(&rclass.to_be_bytes());
    out.extend_from_slice(&ttl.to_be_bytes());
    out.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
    out.extend_from_slice(rdata);
}

fn push_dns_name(out: &mut Vec<u8>, fqdn: &str) {
    for label in fqdn.trim_end_matches('.').split('.') {
        let b = label.as_bytes();
        if b.is_empty() || b.len() > 63 {
            continue;
        }
        out.push(b.len() as u8);
        out.extend_from_slice(b);
    }
    out.push(0);
}

pub fn query_matches_service(packet: &[u8], cfg: &MdnsConfig) -> bool {
    if packet.len() < 12 {
        return false;
    }
    let flags = u16::from_be_bytes([packet[2], packet[3]]);
    // QR bit = 0 -> query
    if (flags & 0x8000) != 0 {
        return false;
    }
    let qdcount = u16::from_be_bytes([packet[4], packet[5]]) as usize;
    if qdcount == 0 {
        return false;
    }

    let inst_low = cfg.instance_fqdn().to_ascii_lowercase();
    let host_low = cfg.host_fqdn().to_ascii_lowercase();

    let mut pos = 12usize;
    for _ in 0..qdcount {
        let Some((qname, next_pos)) = read_dns_name(packet, pos) else {
            break;
        };
        if next_pos + 4 > packet.len() {
            break;
        }
        let qtype = u16::from_be_bytes([packet[next_pos], packet[next_pos + 1]]);
        pos = next_pos + 4;

        let q = qname.to_ascii_lowercase();
        let wanted_type = matches!(
            qtype,
            DNS_TYPE_PTR | DNS_TYPE_SRV | DNS_TYPE_TXT | DNS_TYPE_A | DNS_TYPE_ANY
        );
        if wanted_type
            && (q == IPP_SERVICE
                || q == UNIVERSAL_IPP_SUB
                || q == SERVICES_ENUM
                || q == inst_low
                || q == host_low)
        {
            return true;
        }
    }
    false
}

fn read_dns_name(packet: &[u8], start: usize) -> Option<(String, usize)> {
    let mut labels = Vec::new();
    let mut pos = start;
    let mut jumped = false;
    let mut end_pos = start;
    let mut hops = 0usize;

    while pos < packet.len() && hops < 32 {
        hops += 1;
        let len = packet[pos];
        if len == 0 {
            if !jumped {
                end_pos = pos + 1;
            }
            return Some((labels.join("."), end_pos));
        }
        if (len & 0xC0) == 0xC0 {
            if pos + 1 >= packet.len() {
                return None;
            }
            let offset = (((len & 0x3F) as usize) << 8) | (packet[pos + 1] as usize);
            if !jumped {
                end_pos = pos + 2;
                jumped = true;
            }
            pos = offset;
            continue;
        }
        let l = len as usize;
        pos += 1;
        if pos + l > packet.len() {
            return None;
        }
        labels.push(String::from_utf8_lossy(&packet[pos..pos + l]).into_owned());
        pos += l;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_cfg() -> MdnsConfig {
        MdnsConfig {
            instance_name: "Keyplate Studio Hold".to_string(),
            host_label: "print-server".to_string(),
            ipv4: Ipv4Addr::new(192, 168, 1, 205),
            port: 8740,
            uuid: "12345678-1234-4123-8123-123456789abc".to_string(),
        }
    }

    #[test]
    fn announcement_contains_ipp_service_and_rp_txt() {
        let cfg = sample_cfg();
        let pkt = build_announcement_packet(&cfg, 120);
        assert_eq!(&pkt[2..4], &0x8400u16.to_be_bytes());
        assert_eq!(u16::from_be_bytes([pkt[6], pkt[7]]), 6);
        let text = String::from_utf8_lossy(&pkt);
        assert!(text.contains("_ipp"));
        assert!(text.contains("rp=ipp/print"));
        assert!(text.contains("application/pdf"));
        assert!(text.contains("print-server"));
    }

    #[test]
    fn query_matcher_recognizes_ipp_ptr_queries() {
        let cfg = sample_cfg();
        let mut query = Vec::new();
        query.extend_from_slice(&0u16.to_be_bytes());
        query.extend_from_slice(&0x0000u16.to_be_bytes()); // standard query
        query.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT=1
        query.extend_from_slice(&[0u8; 6]);
        push_dns_name(&mut query, "_ipp._tcp.local");
        query.extend_from_slice(&DNS_TYPE_PTR.to_be_bytes());
        query.extend_from_slice(&DNS_CLASS_IN.to_be_bytes());

        assert!(query_matches_service(&query, &cfg));

        let mut other = Vec::new();
        other.extend_from_slice(&[0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        push_dns_name(&mut other, "_http._tcp.local");
        other.extend_from_slice(&DNS_TYPE_PTR.to_be_bytes());
        other.extend_from_slice(&DNS_CLASS_IN.to_be_bytes());
        assert!(!query_matches_service(&other, &cfg));
    }
}