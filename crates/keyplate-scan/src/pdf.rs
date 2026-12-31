use std::io::Write;

use crate::session::ScannedPage;
use crate::wsd::ScanError;

/// Impacchetta una sequenza di pagine JPEG in un unico documento PDF 1.4 multipagina
/// senza ricompressione, calcolando il MediaBox reale in base ai DPI.
pub fn build_multipage_pdf_from_jpegs(
    pages: &[ScannedPage],
    dpi: u32,
) -> Result<Vec<u8>, ScanError> {
    if pages.is_empty() {
        return Err(ScanError::NoDocument);
    }

    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let total_objs = 2 + pages.len() * 3;
    let mut offsets = vec![0usize; total_objs + 1];

    // Oggetto 1: Catalog
    offsets[1] = out.len();
    writeln!(out, "1 0 obj\n<</Type /Catalog /Pages 2 0 R>>\nendobj")?;

    // Oggetto 2: Albero Pages
    offsets[2] = out.len();
    let kids: String = (0..pages.len())
        .map(|i| format!("{} 0 R", 3 + i * 3))
        .collect::<Vec<_>>()
        .join(" ");
    writeln!(
        out,
        "2 0 obj\n<</Type /Pages /Count {} /Kids [ {kids} ]>>\nendobj",
        pages.len()
    )?;

    let dpi_f = dpi.max(72) as f64;

    for (i, page) in pages.iter().enumerate() {
        let (px_w, px_h, comps) = parse_jpeg_info(&page.bytes).ok_or_else(|| {
            ScanError::InvalidMtom(format!(
                "la pagina {} non contiene un flusso JPEG valido",
                page.index
            ))
        })?;

        let w_pt = px_w as f64 * 72.0 / dpi_f;
        let h_pt = px_h as f64 * 72.0 / dpi_f;
        let color_space = match comps {
            1 => "DeviceGray",
            4 => "DeviceCMYK",
            _ => "DeviceRGB",
        };

        let page_id = 3 + i * 3;
        let content_id = page_id + 1;
        let img_id = page_id + 2;

        // Oggetto Page
        offsets[page_id] = out.len();
        writeln!(
            out,
            "{page_id} 0 obj\n<</Type /Page /Parent 2 0 R /MediaBox [0 0 {w_pt:.2} {h_pt:.2}] /Resources <</XObject <</Im0 {img_id} 0 R>>>> /Contents {content_id} 0 R>>\nendobj"
        )?;

        // Oggetto Content Stream (posiziona l'immagine a piena pagina)
        let content_stream = format!("q\n{w_pt:.2} 0 0 {h_pt:.2} 0 0 cm\n/Im0 Do\nQ\n");
        offsets[content_id] = out.len();
        writeln!(
            out,
            "{content_id} 0 obj\n<</Length {}>>\nstream\n{content_stream}endstream\nendobj",
            content_stream.len()
        )?;

        // Oggetto Immagine XObject (DCTDecode = JPEG nativo senza ricodifica)
        offsets[img_id] = out.len();
        writeln!(
            out,
            "{img_id} 0 obj\n<</Type /XObject /Subtype /Image /Width {px_w} /Height {px_h} /ColorSpace /{color_space} /BitsPerComponent 8 /Filter /DCTDecode /Length {}>>\nstream",
            page.bytes.len()
        )?;
        out.extend_from_slice(&page.bytes);
        writeln!(out, "\nendstream\nendobj")?;
    }

    // Tabella xref e trailer PDF
    let xref_offset = out.len();
    writeln!(out, "xref")?;
    writeln!(out, "0 {}", total_objs + 1)?;
    writeln!(out, "0000000000 65535 f ")?;
    for &off in &offsets[1..] {
        writeln!(out, "{off:010} 00000 n ")?;
    }
    writeln!(
        out,
        "trailer\n<</Size {} /Root 1 0 R>>\nstartxref\n{xref_offset}\n%%EOF",
        total_objs + 1
    )?;

    Ok(out)
}

/// Legge larghezza, altezza e numero di canali colore dai marker SOF di un JPEG.
fn parse_jpeg_info(data: &[u8]) -> Option<(u32, u32, u8)> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }

    let mut i = 2;
    while i + 1 < data.len() {
        while i < data.len() && data[i] != 0xFF {
            i += 1;
        }
        while i < data.len() && data[i] == 0xFF {
            i += 1;
        }
        if i >= data.len() {
            break;
        }
        let marker = data[i];
        i += 1;

        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if matches!(marker, 0x00 | 0x01 | 0xD0..=0xD8) {
            continue;
        }
        if i + 2 > data.len() {
            break;
        }

        let seg_len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > data.len() {
            break;
        }

        let is_sof = matches!(
            marker,
            0xC0 | 0xC1
                | 0xC2
                | 0xC3
                | 0xC5
                | 0xC6
                | 0xC7
                | 0xC9
                | 0xCA
                | 0xCB
                | 0xCD
                | 0xCE
                | 0xCF
        );
        if is_sof && seg_len >= 8 {
            let height = u16::from_be_bytes([data[i + 3], data[i + 4]]) as u32;
            let width = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
            let components = data[i + 7];
            if width > 0 && height > 0 {
                return Some((width, height, components));
            }
        }

        i += seg_len;
    }

    None
}
