use std::fmt::Write as FmtWrite;

use serde::{Deserialize, Serialize};

use crate::impose::{
    CellPlacement, ImpositionGrid, PT_PER_MM, SheetLayout, apply_back_registration,
    render_crop_marks_ps,
};

/// Ordine di distribuzione dei numeri progressivi sui fogli.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VdpOrder {
    /// Taglia e impila: i numeri scorrono in verticale tra i fogli (mazzetti già ordinati dopo il taglio).
    #[default]
    CutAndStack,
    /// Sequenziale foglio per foglio (1..K sul Foglio 1, K+1..2K sul Foglio 2).
    Sequential,
}

/// Famiglia tipografica PostScript standard per la numerazione vettoriale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VdpFont {
    #[default]
    HelveticaBold,
    CourierBold,
    TimesBold,
}

impl VdpFont {
    pub fn ps_name(self) -> &'static str {
        match self {
            Self::HelveticaBold => "/KPFont-HelvB",
            Self::CourierBold => "/KPFont-CourB",
            Self::TimesBold => "/KPFont-TimeB",
        }
    }
}

/// Colore CMYK puro per la numerazione vettoriale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VdpColor {
    /// Nero puro 100% K (`0 0 0 1`).
    #[default]
    PureBlackK,
    /// Rosso tipografico puro (`0 1 1 0` — classico timbro numeratore).
    Red,
}

impl VdpColor {
    pub fn ps_cmyk(self) -> &'static str {
        match self {
            Self::PureBlackK => "0 0 0 1",
            Self::Red => "0 1 1 0",
        }
    }

    pub fn preview_hex(self) -> &'static str {
        match self {
            Self::PureBlackK => "#111111",
            Self::Red => "#c81e1e",
        }
    }
}

/// Colore e attenuazione per la linea di perforazione / strappo VDP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VdpPerfColor {
    #[default]
    PureBlackK,
    GrayK,
    Red,
}

impl VdpPerfColor {
    pub fn preview_hex(self) -> &'static str {
        match self {
            Self::PureBlackK => "#111111",
            Self::GrayK => "#6b7280",
            Self::Red => "#c81e1e",
        }
    }

    /// PostScript Level 3 CMYK (canali puri per evitare trasparenze non standard nel RIP).
    pub fn ps_cmyk(self, opacity_pct: u8) -> String {
        let a = (opacity_pct.clamp(10, 100) as f32) / 100.0;
        match self {
            Self::PureBlackK => format!("0 0 0 {a:.3}"),
            Self::GrayK => format!("0 0 0 {:.3}", 0.55 * a),
            Self::Red => format!("0 {a:.3} {a:.3} 0"),
        }
    }
}

fn normalize_deg(deg: i16) -> i16 {
    match deg.rem_euclid(360) {
        45..=134 => 90,
        135..=224 => 180,
        225..=314 => 270,
        _ => 0,
    }
}

/// Configurazione Numerazione VDP (*Variable Data Printing*) per biglietti, matrice/figlia e blocchetti.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VdpConfig {
    pub enabled: bool,
    pub prefix: String,
    pub suffix: String,
    pub start_number: u32,
    pub end_number: u32,
    /// Cifre minime con zeri iniziali (`1..=8`, es. `4` -> `0001`).
    pub pad_digits: u8,
    pub order: VdpOrder,
    pub font: VdpFont,
    pub font_size_pt: f64,
    pub color: VdpColor,
    /// Rotazione testo Posizione 1 (`0`, `90`, `180`, `270` gradi).
    pub rotation_deg: i16,
    /// Posizione 1 (principale / figlia): coordinate centro in mm dall'angolo alto-sinistra del Trim Box.
    pub pos1_x_mm: f64,
    pub pos1_y_mm: f64,
    /// Posizione 2 (matrice / talloncino, opzionale).
    pub pos2_enabled: bool,
    pub pos2_x_mm: f64,
    pub pos2_y_mm: f64,
    /// Rotazione indipendente per Posizione 2 (`0`, `90`, `180`, `270` gradi).
    pub pos2_rotation_deg: i16,
    /// Linea tratteggiata di perforazione/strappo dentro il Trim Box.
    pub perf_line_enabled: bool,
    /// `false` = linea verticale (mm da sinistra), `true` = linea orizzontale (mm dall'alto).
    pub perf_line_horizontal: bool,
    /// Distanza in mm dal bordo sinistro (verticale) o superiore (orizzontale).
    pub perf_line_x_mm: f64,
    /// Colore della linea di perforazione.
    pub perf_line_color: VdpPerfColor,
    /// Spessore in punti tipografici (`0.15..=3.0 pt`).
    pub perf_line_width_pt: f64,
    /// Opacità / attenuazione (`10..=100%`).
    pub perf_line_opacity_pct: u8,
}

impl Default for VdpConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            prefix: "N° ".to_string(),
            suffix: String::new(),
            start_number: 1,
            end_number: 100,
            pad_digits: 4,
            order: VdpOrder::CutAndStack,
            font: VdpFont::HelveticaBold,
            font_size_pt: 12.0,
            color: VdpColor::PureBlackK,
            rotation_deg: 0,
            pos1_x_mm: 14.0,
            pos1_y_mm: 10.0,
            pos2_enabled: false,
            pos2_x_mm: 48.0,
            pos2_y_mm: 10.0,
            pos2_rotation_deg: 0,
            perf_line_enabled: false,
            perf_line_horizontal: false,
            perf_line_x_mm: 30.0,
            perf_line_color: VdpPerfColor::PureBlackK,
            perf_line_width_pt: 0.45,
            perf_line_opacity_pct: 100,
        }
    }
}

impl VdpConfig {
    /// Numero totale di biglietti validi (limitato a 10.000 per sicurezza).
    pub fn total_items(&self) -> usize {
        if self.end_number < self.start_number {
            return 1;
        }
        let span = (self.end_number - self.start_number) as usize + 1;
        span.clamp(1, 10_000)
    }

    pub fn format_number(&self, number: u32) -> String {
        let width = self.pad_digits.clamp(1, 8) as usize;
        format!("{}{:0width$}{}", self.prefix, number, self.suffix)
    }

    pub fn normalized_rotation(&self) -> i16 {
        normalize_deg(self.rotation_deg)
    }

    pub fn normalized_pos2_rotation(&self) -> i16 {
        normalize_deg(self.pos2_rotation_deg)
    }
}

/// Singola cella popolata su un foglio VDP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VdpCellEntry {
    pub cell_index: usize,
    pub number: u32,
    pub text: String,
}

/// Foglio fisico VDP con l'elenco delle celle numerate presenti su quel foglio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VdpSheet {
    pub sheet_index_1based: usize,
    pub total_sheets: usize,
    pub entries: Vec<VdpCellEntry>,
}

/// Overlay vettoriale pronto per l'anteprima SVG (coordinate in mm dall'angolo alto-sinistra del foglio).
#[derive(Debug, Clone, Serialize)]
pub struct VdpTextOverlayMm {
    pub target: &'static str,
    pub x_mm: f64,
    pub y_mm: f64,
    pub text: String,
    pub font_size_mm: f64,
    pub font_family: &'static str,
    pub color_hex: &'static str,
    pub rotation_deg: i16,
}

/// Segmento linea di perforazione per l'anteprima SVG (coordinate in mm dall'angolo alto-sinistra del foglio).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct VdpPerfLineMm {
    pub x1_mm: f64,
    pub y1_mm: f64,
    pub x2_mm: f64,
    pub y2_mm: f64,
    pub horizontal: bool,
    pub color_hex: &'static str,
    pub stroke_width_pt: f64,
    pub opacity: f64,
}

/// Calcola tutti i fogli fisici e l'assegnazione dei numeri per ogni cella della griglia.
pub fn compute_vdp_sheets(cfg: &VdpConfig, per_sheet: usize) -> Vec<VdpSheet> {
    let k = per_sheet.max(1);
    let total_items = cfg.total_items();
    let total_sheets = total_items.div_ceil(k).max(1);

    let mut sheets = Vec::with_capacity(total_sheets);
    for s in 0..total_sheets {
        let mut entries = Vec::with_capacity(k);
        for c in 0..k {
            let logical_idx = match cfg.order {
                VdpOrder::CutAndStack => c * total_sheets + s,
                VdpOrder::Sequential => s * k + c,
            };
            if logical_idx < total_items {
                let number = cfg.start_number + logical_idx as u32;
                entries.push(VdpCellEntry {
                    cell_index: c,
                    number,
                    text: cfg.format_number(number),
                });
            }
        }
        sheets.push(VdpSheet {
            sheet_index_1based: s + 1,
            total_sheets,
            entries,
        });
    }
    sheets
}

/// Genera gli overlay vettoriali (numeri e linee di perforazione) in mm per l'anteprima di un foglio VDP.
pub fn build_vdp_preview_overlays(
    layout: &SheetLayout,
    sheet: &VdpSheet,
    cfg: &VdpConfig,
) -> (Vec<VdpTextOverlayMm>, Vec<VdpPerfLineMm>) {
    let page_h_mm = layout.page_h_pt / PT_PER_MM;
    let font_size_mm = cfg.font_size_pt.clamp(5.0, 72.0) * 25.4 / 72.0;
    let rot1 = cfg.normalized_rotation();
    let rot2 = cfg.normalized_pos2_rotation();
    let font_family = match cfg.font {
        VdpFont::HelveticaBold => "Helvetica, Arial, sans-serif",
        VdpFont::CourierBold => "'Courier New', Courier, monospace",
        VdpFont::TimesBold => "Georgia, 'Times New Roman', serif",
    };
    let color_hex = cfg.color.preview_hex();

    let mut texts = Vec::with_capacity(sheet.entries.len() * if cfg.pos2_enabled { 2 } else { 1 });
    let mut perf_lines = Vec::new();

    for entry in &sheet.entries {
        let Some(&cell) = layout.cells.get(entry.cell_index) else {
            continue;
        };
        let trim_left_mm = cell.trim_x_pt / PT_PER_MM;
        let trim_top_mm = page_h_mm - (cell.trim_y_pt + cell.trim_h_pt) / PT_PER_MM;
        let trim_w_mm = cell.trim_w_pt / PT_PER_MM;
        let trim_h_mm = cell.trim_h_pt / PT_PER_MM;

        texts.push(VdpTextOverlayMm {
            target: "pos1",
            x_mm: trim_left_mm + cfg.pos1_x_mm.clamp(0.0, trim_w_mm),
            y_mm: trim_top_mm + cfg.pos1_y_mm.clamp(0.0, trim_h_mm),
            text: entry.text.clone(),
            font_size_mm,
            font_family,
            color_hex,
            rotation_deg: rot1,
        });

        if cfg.pos2_enabled {
            texts.push(VdpTextOverlayMm {
                target: "pos2",
                x_mm: trim_left_mm + cfg.pos2_x_mm.clamp(0.0, trim_w_mm),
                y_mm: trim_top_mm + cfg.pos2_y_mm.clamp(0.0, trim_h_mm),
                text: entry.text.clone(),
                font_size_mm,
                font_family,
                color_hex,
                rotation_deg: rot2,
            });
        }

        if cfg.perf_line_enabled {
            let perf_hex = cfg.perf_line_color.preview_hex();
            let perf_w = cfg.perf_line_width_pt.clamp(0.15, 3.0);
            let perf_op = (cfg.perf_line_opacity_pct.clamp(10, 100) as f64) / 100.0;
            if cfg.perf_line_horizontal {
                let py = trim_top_mm + cfg.perf_line_x_mm.clamp(1.0, (trim_h_mm - 1.0).max(1.0));
                perf_lines.push(VdpPerfLineMm {
                    x1_mm: trim_left_mm,
                    y1_mm: py,
                    x2_mm: trim_left_mm + trim_w_mm,
                    y2_mm: py,
                    horizontal: true,
                    color_hex: perf_hex,
                    stroke_width_pt: perf_w,
                    opacity: perf_op,
                });
            } else {
                let px = trim_left_mm + cfg.perf_line_x_mm.clamp(1.0, (trim_w_mm - 1.0).max(1.0));
                perf_lines.push(VdpPerfLineMm {
                    x1_mm: px,
                    y1_mm: trim_top_mm,
                    x2_mm: px,
                    y2_mm: trim_top_mm + trim_h_mm,
                    horizontal: false,
                    color_hex: perf_hex,
                    stroke_width_pt: perf_w,
                    opacity: perf_op,
                });
            }
        }
    }

    (texts, perf_lines)
}

/// Prologo PostScript per ricodificare i 3 font standard in `ISOLatin1Encoding` (supporto `°` e accenti).
pub fn vdp_ps_prolog() -> &'static str {
    "/KPReencodeISO {\n\
      findfont dup length dict begin\n\
        { 1 index /FID ne { def } { pop pop } ifelse } forall\n\
        /Encoding ISOLatin1Encoding def\n\
        currentdict\n\
      end\n\
      definefont pop\n\
    } bind def\n\
    /KPFont-HelvB /Helvetica-Bold KPReencodeISO\n\
    /KPFont-CourB /Courier-Bold KPReencodeISO\n\
    /KPFont-TimeB /Times-Bold KPReencodeISO\n"
}

/// Emette tutte le pagine PostScript Level 3 di un job VDP riutilizzando una sola volta lo stream CMYK.
pub fn emit_vdp_ps_pages(
    ps: &mut String,
    ascii85: &str,
    img_w: u32,
    img_h: u32,
    base_layout: &SheetLayout,
    imposition: ImpositionGrid,
    vdp: &VdpConfig,
) -> usize {
    let sheets = compute_vdp_sheets(vdp, base_layout.cells.len());
    if sheets.is_empty() {
        return 0;
    }

    // Carica lo stream immagine compresso una sola volta in RAM del controller PostScript
    ps.push_str("/KPStream currentfile /ASCII85Decode filter /ReusableStreamDecode filter def\n");
    ps.push_str(ascii85);

    let font_name = vdp.font.ps_name();
    let font_sz = vdp.font_size_pt.clamp(5.0, 72.0);
    let cmyk_col = vdp.color.ps_cmyk();
    let rot1_ccw = (-vdp.normalized_rotation()).rem_euclid(360);
    let rot2_ccw = (-vdp.normalized_pos2_rotation()).rem_euclid(360);

    for sheet in &sheets {
        let mut sheet_layout = base_layout.clone();
        let is_back = imposition.is_back_page(sheet.sheet_index_1based);
        apply_back_registration(&mut sheet_layout, imposition, is_back);

        let _ = writeln!(
            ps,
            "%%Page: {} {}",
            sheet.sheet_index_1based, sheet.sheet_index_1based
        );

        let mut active_cells: Vec<CellPlacement> = Vec::with_capacity(sheet.entries.len());

        for entry in &sheet.entries {
            let Some(&cell) = sheet_layout.cells.get(entry.cell_index) else {
                continue;
            };
            active_cells.push(cell);

            // 1. Disegno grafica del biglietto dallo stream riutilizzabile
            ps.push_str("gsave\n");
            let _ = writeln!(
                ps,
                "newpath {:.2} {:.2} {:.2} {:.2} rectclip",
                cell.clip_x_pt, cell.clip_y_pt, cell.clip_w_pt, cell.clip_h_pt
            );
            let _ = writeln!(
                ps,
                "{:.2} {:.2} translate\n{:.2} {:.2} scale",
                cell.draw_x_pt, cell.draw_y_pt, cell.draw_w_pt, cell.draw_h_pt
            );
            ps.push_str("KPStream 0 setfileposition\n");
            ps.push_str("/DeviceCMYK setcolorspace\n");
            ps.push_str("<<\n");
            ps.push_str("  /ImageType 1\n");
            let _ = writeln!(ps, "  /Width {img_w}");
            let _ = writeln!(ps, "  /Height {img_h}");
            ps.push_str("  /BitsPerComponent 8\n");
            ps.push_str("  /Decode [0 1 0 1 0 1 0 1]\n");
            let _ = writeln!(ps, "  /ImageMatrix [{img_w} 0 0 -{img_h} 0 {img_h}]");
            ps.push_str("  /DataSource KPStream /FlateDecode filter\n");
            ps.push_str(">> image\n");
            ps.push_str("grestore\n");

            // 2. Linea di perforazione opzionale (verticale o orizzontale in nero puro K)
            let trim_w_mm = cell.trim_w_pt / PT_PER_MM;
            let trim_h_mm = cell.trim_h_pt / PT_PER_MM;

            if vdp.perf_line_enabled {
                let perf_w = vdp.perf_line_width_pt.clamp(0.15, 3.0);
                let perf_cmyk = vdp.perf_line_color.ps_cmyk(vdp.perf_line_opacity_pct);
                ps.push_str("gsave\n");
                let _ = writeln!(
                    ps,
                    "{perf_cmyk} setcmykcolor {perf_w:.2} setlinewidth [2.5 2.0] 0 setdash"
                );
                if vdp.perf_line_horizontal {
                    let py_pt = (cell.trim_y_pt + cell.trim_h_pt)
                        - vdp.perf_line_x_mm.clamp(1.0, (trim_h_mm - 1.0).max(1.0)) * PT_PER_MM;
                    let _ = writeln!(
                        ps,
                        "newpath {:.2} {:.2} moveto {:.2} {:.2} lineto stroke",
                        cell.trim_x_pt,
                        py_pt,
                        cell.trim_x_pt + cell.trim_w_pt,
                        py_pt
                    );
                } else {
                    let px_pt = cell.trim_x_pt
                        + vdp.perf_line_x_mm.clamp(1.0, (trim_w_mm - 1.0).max(1.0)) * PT_PER_MM;
                    let _ = writeln!(
                        ps,
                        "newpath {:.2} {:.2} moveto {:.2} {:.2} lineto stroke",
                        px_pt,
                        cell.trim_y_pt,
                        px_pt,
                        cell.trim_y_pt + cell.trim_h_pt
                    );
                }
                ps.push_str("grestore\n");
            }

            // 3. Numerazione vettoriale (Posizione 1 e Posizione 2 con rotazioni indipendenti)
            let escaped = escape_ps_latin1(&entry.text);

            let mut draw_num = |x_mm: f64, y_mm: f64, rot_ccw: i16| {
                let cx = cell.trim_x_pt + x_mm.clamp(0.0, trim_w_mm) * PT_PER_MM;
                let cy = (cell.trim_y_pt + cell.trim_h_pt) - y_mm.clamp(0.0, trim_h_mm) * PT_PER_MM;
                ps.push_str("gsave\n");
                let _ = writeln!(ps, "{cx:.2} {cy:.2} translate");
                if rot_ccw != 0 {
                    let _ = writeln!(ps, "{rot_ccw} rotate");
                }
                let _ = writeln!(ps, "{font_name} findfont {font_sz:.2} scalefont setfont");
                let _ = writeln!(ps, "{cmyk_col} setcmykcolor");
                let _ = writeln!(
                    ps,
                    "({escaped}) dup stringwidth pop -0.5 mul {:.2} moveto show",
                    -font_sz * 0.34
                );
                ps.push_str("grestore\n");
            };

            draw_num(vdp.pos1_x_mm, vdp.pos1_y_mm, rot1_ccw);
            if vdp.pos2_enabled {
                draw_num(vdp.pos2_x_mm, vdp.pos2_y_mm, rot2_ccw);
            }
        }

        // 4. Crocini vettoriali solo attorno alle celle popolate su questo foglio
        if !(is_back && imposition.back_skip_marks) {
            sheet_layout.cells = active_cells;
            let marks_ps = render_crop_marks_ps(&sheet_layout, imposition);
            if !marks_ps.is_empty() {
                ps.push_str(&marks_ps);
            }
        }

        ps.push_str("showpage\n");
    }

    ps.push_str("KPStream closefile\n");
    sheets.len()
}

/// Codifica una stringa UTF-8 come letterale PostScript compatibile con `ISOLatin1Encoding`.
pub fn escape_ps_latin1(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            '№' => out.push_str("N\\260"),
            c if (' '..='~').contains(&c) => out.push(c),
            c if (0xA0..=0xFF).contains(&(c as u32)) => {
                let _ = write!(out, "\\{:03o}", c as u32);
            }
            _ => out.push('?'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_and_stack_orders_vertical_stacks_correctly() {
        let cfg = VdpConfig {
            enabled: true,
            prefix: "N° ".to_string(),
            start_number: 1,
            end_number: 10,
            pad_digits: 3,
            order: VdpOrder::CutAndStack,
            ..Default::default()
        };
        let sheets = compute_vdp_sheets(&cfg, 4);
        assert_eq!(sheets.len(), 3);

        assert_eq!(
            sheets[0]
                .entries
                .iter()
                .map(|e| e.number)
                .collect::<Vec<_>>(),
            vec![1, 4, 7, 10]
        );
        assert_eq!(
            sheets[1]
                .entries
                .iter()
                .map(|e| e.number)
                .collect::<Vec<_>>(),
            vec![2, 5, 8]
        );
        assert_eq!(
            sheets[2]
                .entries
                .iter()
                .map(|e| e.number)
                .collect::<Vec<_>>(),
            vec![3, 6, 9]
        );
        assert_eq!(sheets[0].entries[0].text, "N° 001");
    }

    #[test]
    fn sequential_orders_row_by_row_per_sheet() {
        let cfg = VdpConfig {
            enabled: true,
            prefix: String::new(),
            start_number: 101,
            end_number: 106,
            pad_digits: 4,
            order: VdpOrder::Sequential,
            ..Default::default()
        };
        let sheets = compute_vdp_sheets(&cfg, 4);
        assert_eq!(sheets.len(), 2);
        assert_eq!(
            sheets[0]
                .entries
                .iter()
                .map(|e| e.number)
                .collect::<Vec<_>>(),
            vec![101, 102, 103, 104]
        );
        assert_eq!(
            sheets[1]
                .entries
                .iter()
                .map(|e| e.number)
                .collect::<Vec<_>>(),
            vec![105, 106]
        );
    }

    #[test]
    fn latin1_escape_handles_degree_and_parens() {
        assert_eq!(escape_ps_latin1("N° (001)"), "N\\260 \\(001\\)");
        assert_eq!(escape_ps_latin1("№ 12"), "N\\260 12");
    }
}
