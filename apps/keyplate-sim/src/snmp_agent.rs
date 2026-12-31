use std::collections::BTreeMap;
use std::ops::Bound::{Excluded, Unbounded};

#[derive(Debug, Clone)]
pub enum SimValue {
    Integer(i64),
    Counter32(u64),
    TimeTicks(u64),
    OctetString(String),
}

pub fn build_printer_mib(
    model: &str,
    serial: &str,
    sys_name: &str,
    total_pages: u64,
    print_jobs: u64,
    uptime_secs: u64,
) -> BTreeMap<Vec<u32>, SimValue> {
    let mut m = BTreeMap::new();

    // System & Host Resources
    m.insert(vec![1, 3, 6, 1, 2, 1, 1, 1, 0], SimValue::OctetString(format!("{model} (Keyplate Simulator)")));
    m.insert(vec![1, 3, 6, 1, 2, 1, 1, 3, 0], SimValue::TimeTicks(uptime_secs * 100));
    m.insert(vec![1, 3, 6, 1, 2, 1, 1, 5, 0], SimValue::OctetString(sys_name.to_string()));
    m.insert(vec![1, 3, 6, 1, 2, 1, 25, 3, 2, 1, 3, 1], SimValue::OctetString(model.to_string()));
    m.insert(vec![1, 3, 6, 1, 2, 1, 25, 3, 2, 1, 5, 1], SimValue::Integer(2)); // Running
    m.insert(vec![1, 3, 6, 1, 2, 1, 25, 3, 5, 1, 1, 1], SimValue::Integer(3)); // Idle
    m.insert(vec![1, 3, 6, 1, 2, 1, 43, 5, 1, 1, 17, 1], SimValue::OctetString(serial.to_string()));

    // Input trays (col 3=unit(4=um), 4=feed, 5=xfeed, 9=max, 10=level, 13=name)
    let trays = [
        (1u32, "Tray 1", 210_000, 297_000, 500, 420),
        (2u32, "Tray 2", 420_000, 297_000, 500, 250),
        (3u32, "Bypass Tray", 210_000, 297_000, 150, 50),
    ];
    for (idx, name, feed, xfeed, max_c, lvl) in trays {
        m.insert(vec![1, 3, 6, 1, 2, 1, 43, 8, 2, 1, 3, 1, idx], SimValue::Integer(4));
        m.insert(vec![1, 3, 6, 1, 2, 1, 43, 8, 2, 1, 4, 1, idx], SimValue::Integer(feed));
        m.insert(vec![1, 3, 6, 1, 2, 1, 43, 8, 2, 1, 5, 1, idx], SimValue::Integer(xfeed));
        m.insert(vec![1, 3, 6, 1, 2, 1, 43, 8, 2, 1, 9, 1, idx], SimValue::Integer(max_c));
        m.insert(vec![1, 3, 6, 1, 2, 1, 43, 8, 2, 1, 10, 1, idx], SimValue::Integer(lvl));
        m.insert(vec![1, 3, 6, 1, 2, 1, 43, 8, 2, 1, 13, 1, idx], SimValue::OctetString(name.to_string()));
    }

    // Output tray
    m.insert(vec![1, 3, 6, 1, 2, 1, 43, 9, 2, 1, 4, 1, 1], SimValue::Integer(250));
    m.insert(vec![1, 3, 6, 1, 2, 1, 43, 9, 2, 1, 5, 1, 1], SimValue::Integer(250));
    m.insert(vec![1, 3, 6, 1, 2, 1, 43, 9, 2, 1, 7, 1, 1], SimValue::OctetString("Main Output Tray".to_string()));

    // Total life counter
    m.insert(vec![1, 3, 6, 1, 2, 1, 43, 10, 2, 1, 4, 1, 1], SimValue::Counter32(total_pages));

    // Colorants
    for (idx, name) in [(1u32, "cyan"), (2, "magenta"), (3, "yellow"), (4, "black")] {
        m.insert(vec![1, 3, 6, 1, 2, 1, 43, 12, 1, 1, 4, 1, idx], SimValue::OctetString(name.to_string()));
    }

    // Supplies (col 3=color_idx, 5=type, 6=desc, 8=max, 9=level)
    let supplies = [
        (1u32, Some(1i64), 3i64, "Toner (Cyan)", 100, 74),
        (2, Some(2), 3, "Toner (Magenta)", 100, 68),
        (3, Some(3), 3, "Toner (Yellow)", 100, 81),
        (4, Some(4), 3, "Toner (Black)", 100, 59),
        (5, Some(1), 9, "Drum Cartridge (Cyan)", 100, 84),
        (6, Some(4), 9, "Drum Cartridge (Black)", 100, 71),
        (7, None, 15, "Fusing Unit", 100, 90),
        (8, None, 4, "Waste Toner Box", 100, -3),
    ];
    for (idx, color_idx, stype, desc, max_c, lvl) in supplies {
        if let Some(ci) = color_idx {
            m.insert(vec![1, 3, 6, 1, 2, 1, 43, 11, 1, 1, 3, 1, idx], SimValue::Integer(ci));
        }
        m.insert(vec![1, 3, 6, 1, 2, 1, 43, 11, 1, 1, 5, 1, idx], SimValue::Integer(stype));
        m.insert(vec![1, 3, 6, 1, 2, 1, 43, 11, 1, 1, 6, 1, idx], SimValue::OctetString(desc.to_string()));
        m.insert(vec![1, 3, 6, 1, 2, 1, 43, 11, 1, 1, 8, 1, idx], SimValue::Integer(max_c));
        m.insert(vec![1, 3, 6, 1, 2, 1, 43, 11, 1, 1, 9, 1, idx], SimValue::Integer(lvl));
    }

    // Console display
    m.insert(vec![1, 3, 6, 1, 2, 1, 43, 16, 5, 1, 2, 1, 1], SimValue::OctetString("Ready to print (Simulator)".to_string()));

    // Konica Minolta enterprise counters (18334)
    let color_pages = (total_pages * 6) / 10;
    let mono_pages = total_pages.saturating_sub(color_pages);
    m.insert(vec![1, 3, 6, 1, 4, 1, 18334, 1, 1, 1, 5, 7, 2, 1, 3, 0], SimValue::Counter32(print_jobs));
    m.insert(vec![1, 3, 6, 1, 4, 1, 18334, 1, 1, 1, 5, 7, 2, 1, 5, 0], SimValue::Counter32(120));
    m.insert(vec![1, 3, 6, 1, 4, 1, 18334, 1, 1, 1, 5, 7, 2, 1, 9, 0], SimValue::Counter32(45));
    m.insert(vec![1, 3, 6, 1, 4, 1, 18334, 1, 1, 1, 5, 7, 2, 2, 1, 5, 1, 1], SimValue::Counter32(mono_pages));
    m.insert(vec![1, 3, 6, 1, 4, 1, 18334, 1, 1, 1, 5, 7, 2, 2, 1, 5, 1, 2], SimValue::Counter32(color_pages));

    m
}

pub fn handle_snmp_packet(
    packet: &[u8],
    expected_community: &str,
    mib: &BTreeMap<Vec<u32>, SimValue>,
) -> Option<Vec<u8>> {
    let (tag, msg, _) = read_tlv(packet)?;
    if tag != 0x30 { return None; }
    let (_, _, rest) = read_tlv(msg)?; // version
    let (comm_tag, comm_bytes, rest) = read_tlv(rest)?;
    if comm_tag != 0x04 || std::str::from_utf8(comm_bytes).ok()? != expected_community {
        return None;
    }
    let (pdu_tag, pdu, _) = read_tlv(rest)?;
    if pdu_tag != 0xA0 && pdu_tag != 0xA1 {
        return None;
    }
    let (_, req_bytes, rest) = read_tlv(pdu)?;
    let req_id = decode_i64(req_bytes);
    let (_, _, rest) = read_tlv(rest)?; // error-status
    let (_, _, rest) = read_tlv(rest)?; // error-index
    let (_, vb_list, _) = read_tlv(rest)?;
    let (_, vb, _) = read_tlv(vb_list)?;
    let (oid_tag, oid_bytes, _) = read_tlv(vb)?;
    if oid_tag != 0x06 { return None; }
    let req_oid = decode_oid(oid_bytes);

    let (resp_oid, val_tlv) = if pdu_tag == 0xA0 {
        match mib.get(&req_oid) {
            Some(v) => (req_oid, encode_sim_value(v)),
            None => (req_oid, vec![0x81, 0x00]), // NoSuchInstance
        }
    } else {
        match mib.range((Excluded(req_oid.clone()), Unbounded)).next() {
            Some((next_oid, v)) => (next_oid.clone(), encode_sim_value(v)),
            None => (req_oid, vec![0x82, 0x00]), // EndOfMibView
        }
    };

    let mut resp_vb = Vec::new();
    resp_vb.extend_from_slice(&encode_oid(&resp_oid));
    resp_vb.extend_from_slice(&val_tlv);
    let resp_vb_list = encode_tlv(0x30, &encode_tlv(0x30, &resp_vb));

    let mut resp_pdu = Vec::new();
    resp_pdu.extend_from_slice(&encode_integer(req_id));
    resp_pdu.extend_from_slice(&encode_integer(0));
    resp_pdu.extend_from_slice(&encode_integer(0));
    resp_pdu.extend_from_slice(&resp_vb_list);

    let mut out_msg = Vec::new();
    out_msg.extend_from_slice(&encode_integer(1)); // SNMPv2c
    out_msg.extend_from_slice(&encode_tlv(0x04, expected_community.as_bytes()));
    out_msg.extend_from_slice(&encode_tlv(0xA2, &resp_pdu));
    Some(encode_tlv(0x30, &out_msg))
}

fn encode_sim_value(v: &SimValue) -> Vec<u8> {
    match v {
        SimValue::Integer(n) => encode_integer(*n),
        SimValue::Counter32(n) => encode_unsigned(0x41, *n),
        SimValue::TimeTicks(n) => encode_unsigned(0x43, *n),
        SimValue::OctetString(s) => encode_tlv(0x04, s.as_bytes()),
    }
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

fn encode_unsigned(tag: u8, val: u64) -> Vec<u8> {
    let bytes = val.to_be_bytes();
    let first_nz = bytes.iter().position(|&b| b != 0).unwrap_or(7);
    let slice = &bytes[first_nz..];
    if (slice[0] & 0x80) != 0 {
        let mut padded = Vec::with_capacity(slice.len() + 1);
        padded.push(0);
        padded.extend_from_slice(slice);
        encode_tlv(tag, &padded)
    } else {
        encode_tlv(tag, slice)
    }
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

fn read_tlv(data: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    if data.len() < 2 { return None; }
    let tag = data[0];
    let first_len = data[1];
    let (len, header_len) = if first_len < 128 {
        (first_len as usize, 2)
    } else {
        let num_bytes = (first_len & 0x7F) as usize;
        if num_bytes == 0 || num_bytes > 4 || data.len() < 2 + num_bytes {
            return None;
        }
        let mut l = 0usize;
        for &b in &data[2..2 + num_bytes] {
            l = (l << 8) | (b as usize);
        }
        (l, 2 + num_bytes)
    };
    if data.len() < header_len + len { return None; }
    Some((tag, &data[header_len..header_len + len], &data[header_len + len..]))
}

fn decode_i64(bytes: &[u8]) -> i64 {
    if bytes.is_empty() { return 0; }
    let mut val: i64 = if (bytes[0] & 0x80) != 0 { -1 } else { 0 };
    for &b in bytes {
        val = (val << 8) | (b as i64);
    }
    val
}

fn decode_oid(bytes: &[u8]) -> Vec<u32> {
    if bytes.is_empty() { return Vec::new(); }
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