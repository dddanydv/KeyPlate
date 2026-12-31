use std::collections::HashSet;
use std::fmt::Write;

use serde::{Deserialize, Serialize};

pub const PT_PER_MM: f64 = 72.0 / 25.4;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PaperSize {
    A4,
    A3,
    Sra3,
    A5,
    Letter,
    Legal,
    Tabloid,
    SuperB,
    Statement,
    CustomMm { width_mm: f64, height_mm: f64 },
}

impl PaperSize {
    pub fn dimensions_mm(self) -> (f64, f64) {
        match self {
            Self::A4 => (210.0, 297.0),
            Self::A3 => (297.0, 420.0),
            Self::Sra3 => (320.0, 450.0),
            Self::A5 => (148.0, 210.0),
            Self::Letter => (215.9, 279.4),
            Self::Legal => (215.9, 355.6),
            Self::Tabloid => (279.4, 431.8),
            Self::SuperB => (330.2, 482.6),
            Self::Statement => (139.7, 215.9),
            Self::CustomMm {
                width_mm,
                height_mm,
            } => (width_mm, height_mm),
        }
    }

    pub fn dimensions_pt(self) -> (f64, f64) {
        let (w_mm, h_mm) = self.dimensions_mm();
        (w_mm * PT_PER_MM, h_mm * PT_PER_MM)
    }

    /// Keyword `*PageSize` standard per PPD PostScript (ISO + ANSI/US).
    pub fn ppd_keyword(self) -> Option<&'static str> {
        match self {
            Self::A4 => Some("A4"),
            Self::A3 => Some("A3"),
            Self::Sra3 => Some("SRA3"),
            Self::A5 => Some("A5"),
            Self::Letter => Some("Letter"),
            Self::Legal => Some("Legal"),
            Self::Tabloid => Some("Tabloid"),
            Self::SuperB => Some("SuperB"),
            Self::Statement => Some("Statement"),
            Self::CustomMm { .. } => None,
        }
    }

    /// Alias comuni delle keyword `*PageSize` nei PPD di marche diverse.
    pub fn ppd_keyword_aliases(self) -> &'static [&'static str] {
        match self {
            Self::A4 => &["A4"],
            Self::A3 => &["A3"],
            Self::Sra3 => &["SRA3", "Sra3"],
            Self::A5 => &["A5"],
            Self::Letter => &["Letter"],
            Self::Legal => &["Legal"],
            Self::Tabloid => &["Tabloid", "11x17", "Ledger"],
            Self::SuperB => &["SuperB", "13x19", "ArchB", "A3Extra"],
            Self::Statement => &["Statement", "Invoice", "HalfLetter"],
            Self::CustomMm { .. } => &[],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FitMode {
    /// Adatta l'intera immagine dentro i margini/cella preservando le proporzioni.
    #[default]
    Fit,
    /// Riempie l'intera area/cella ritagliando l'eventuale eccesso.
    Fill,
    /// Dimensione fisica reale in base ai DPI dichiarati dell'immagine.
    ActualSize { source_dpi: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Orientation {
    /// Ruota di 90° se l'orientamento dell'immagine è opposto a quello della cella/foglio.
    #[default]
    Auto,
    /// Nessuna rotazione (mantiene l'immagine verticale sul foglio).
    Portrait,
    /// Forza la rotazione di 90° in senso orario.
    Landscape,
}

/// A quali pagine applicare la calibrazione del lato retro (offset X/Y, specchiatura, rotazione 180°).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RegistrationTarget {
    #[default]
    Off,
    /// Applica il registro solo alle pagine pari (2, 4, 6...) — Fronte/Retro automatico su PDF.
    EvenPages,
    /// Applica il registro a tutte le pagine — Retro manuale (es. cartoncino 300g dal Bypass).
    AllPages,
}

/// Configurazione Step & Repeat, abbondanza (bleed), misura finita, crocini e registro Fronte/Retro.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ImpositionGrid {
    pub cols: u8,
    pub rows: u8,
    pub gap_mm: f64,
    /// Abbondanza per lato (mm): i crocini rientrano verso l'interno di `bleed_mm`
    /// lasciando il colore sbordare oltre il taglio.
    pub bleed_mm: f64,
    /// Larghezza finita del singolo pezzo dopo il taglio (mm). `None` = calcolo automatico su griglia.
    pub item_width_mm: Option<f64>,
    /// Altezza finita del singolo pezzo dopo il taglio (mm). `None` = calcolo automatico su griglia.
    pub item_height_mm: Option<f64>,
    pub crop_marks: bool,
    pub mark_length_mm: f64,
    pub mark_offset_mm: f64,
    /// Modalità di applicazione del registro del lato retro.
    #[serde(default)]
    pub reg_target: RegistrationTarget,
    /// Spostamento orizzontale del lato retro in mm (+ destra, - sinistra).
    #[serde(default)]
    pub back_offset_x_mm: f64,
    /// Spostamento verticale del lato retro in mm (+ alto, - basso).
    #[serde(default)]
    pub back_offset_y_mm: f64,
    /// Specchia la posizione orizzontale delle celle sul retro (utile per griglie asimmetriche/F-R).
    #[serde(default)]
    pub back_mirror_x: bool,
    /// Ruota la grafica del retro di 180° (ribaltamento manuale sul lato corto).
    #[serde(default)]
    pub back_rotate_180: bool,
    /// Omette i crocini di taglio sul lato retro (taglio pulito dal fronte).
    #[serde(default)]
    pub back_skip_marks: bool,
}

impl Default for ImpositionGrid {
    fn default() -> Self {
        Self {
            cols: 1,
            rows: 1,
            gap_mm: 0.0,
            bleed_mm: 0.0,
            item_width_mm: None,
            item_height_mm: None,
            crop_marks: false,
            mark_length_mm: 4.0,
            mark_offset_mm: 1.5,
            reg_target: RegistrationTarget::Off,
            back_offset_x_mm: 0.0,
            back_offset_y_mm: 0.0,
            back_mirror_x: false,
            back_rotate_180: false,
            back_skip_marks: false,
        }
    }
}

impl ImpositionGrid {
    /// Restituisce `true` se la pagina di uscita (1-based) va trattata come lato retro.
    pub fn is_back_page(self, page_ordinal_1based: usize) -> bool {
        match self.reg_target {
            RegistrationTarget::Off => false,
            RegistrationTarget::EvenPages => page_ordinal_1based.is_multiple_of(2),
            RegistrationTarget::AllPages => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub page_w_pt: f64,
    pub page_h_pt: f64,
    pub clip_x_pt: f64,
    pub clip_y_pt: f64,
    pub clip_w_pt: f64,
    pub clip_h_pt: f64,
    pub draw_x_pt: f64,
    pub draw_y_pt: f64,
    pub draw_w_pt: f64,
    pub draw_h_pt: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellPlacement {
    pub col: u8,
    pub row: u8,
    /// Rettangolo esterno visibile della cella (grafica + eventuale abbondanza).
    pub clip_x_pt: f64,
    pub clip_y_pt: f64,
    pub clip_w_pt: f64,
    pub clip_h_pt: f64,
    /// Rettangolo di disegno dell'immagine dentro la cella (può eccedere `clip` in modalità Fill).
    pub draw_x_pt: f64,
    pub draw_y_pt: f64,
    pub draw_w_pt: f64,
    pub draw_h_pt: f64,
    /// Rettangolo di taglio finito (rientrato di `bleed_mm` rispetto a `clip`).
    pub trim_x_pt: f64,
    pub trim_y_pt: f64,
    pub trim_w_pt: f64,
    pub trim_h_pt: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SheetLayout {
    pub page_w_pt: f64,
    pub page_h_pt: f64,
    pub margin_x_pt: f64,
    pub margin_y_pt: f64,
    pub margin_w_pt: f64,
    pub margin_h_pt: f64,
    pub cols: u8,
    pub rows: u8,
    pub gap_x_pt: f64,
    pub gap_y_pt: f64,
    pub trim_w_mm: f64,
    pub trim_h_mm: f64,
    pub bleed_mm: f64,
    pub fits_on_sheet: bool,
    pub cells: Vec<CellPlacement>,
}

pub fn should_rotate_90(
    img_w: u32,
    img_h: u32,
    paper: PaperSize,
    orientation: Orientation,
) -> bool {
    let (page_w, page_h) = paper.dimensions_mm();
    match orientation {
        Orientation::Portrait => false,
        Orientation::Landscape => true,
        Orientation::Auto => (img_w > img_h) != (page_w > page_h),
    }
}

/// Determina se ruotare l'immagine di 90° confrontandola con le dimensioni reali della singola cella
/// (o con la misura fissa del pezzo richiesta dal grafico).
pub fn should_rotate_90_for_grid(
    img_w: u32,
    img_h: u32,
    paper: PaperSize,
    margin_mm: f64,
    orientation: Orientation,
    grid: ImpositionGrid,
) -> bool {
    match orientation {
        Orientation::Portrait => false,
        Orientation::Landscape => true,
        Orientation::Auto => {
            if let (Some(w), Some(h)) = (grid.item_width_mm, grid.item_height_mm)
                && w > 0.0
                && h > 0.0
            {
                return (img_w > img_h) != (w > h);
            }
            let cols = grid.cols.clamp(1, 40);
            let rows = grid.rows.clamp(1, 40);
            if cols == 1 && rows == 1 {
                return should_rotate_90(img_w, img_h, paper, orientation);
            }
            let (pw, ph) = paper.dimensions_mm();
            let m = margin_mm.max(0.0).min(pw.min(ph) * 0.45);
            let gap = grid.gap_mm.max(0.0);
            let cell_w = ((pw - 2.0 * m - gap * (cols - 1) as f64) / cols as f64).max(1.0);
            let cell_h = ((ph - 2.0 * m - gap * (rows - 1) as f64) / rows as f64).max(1.0);
            (img_w > img_h) != (cell_w > cell_h)
        }
    }
}

/// Calcola il posizionamento esatto (in punti PostScript) di una singola immagine sul foglio.
pub fn compute_placement(
    img_w: u32,
    img_h: u32,
    paper: PaperSize,
    fit: FitMode,
    margin_mm: f64,
) -> Placement {
    let layout = compute_sheet_layout(
        img_w,
        img_h,
        paper,
        fit,
        margin_mm,
        ImpositionGrid::default(),
    );
    let c = layout.cells[0];
    Placement {
        page_w_pt: layout.page_w_pt,
        page_h_pt: layout.page_h_pt,
        clip_x_pt: layout.margin_x_pt,
        clip_y_pt: layout.margin_y_pt,
        clip_w_pt: layout.margin_w_pt,
        clip_h_pt: layout.margin_h_pt,
        draw_x_pt: c.draw_x_pt,
        draw_y_pt: c.draw_y_pt,
        draw_w_pt: c.draw_w_pt,
        draw_h_pt: c.draw_h_pt,
    }
}

/// Calcola il layout compatto e centrato del foglio (1×1 oppure griglia Step & Repeat `cols × rows`),
/// con supporto a misura fissa di taglio e abbondanza (`bleed_mm`).
pub fn compute_sheet_layout(
    img_w: u32,
    img_h: u32,
    paper: PaperSize,
    fit: FitMode,
    margin_mm: f64,
    grid: ImpositionGrid,
) -> SheetLayout {
    let cols = grid.cols.clamp(1, 40);
    let rows = grid.rows.clamp(1, 40);

    let (page_w_pt, page_h_pt) = paper.dimensions_pt();
    let margin_pt = (margin_mm.max(0.0) * PT_PER_MM).min(page_w_pt.min(page_h_pt) * 0.45);

    let margin_x_pt = margin_pt;
    let margin_y_pt = margin_pt;
    let margin_w_pt = (page_w_pt - 2.0 * margin_pt).max(1.0);
    let margin_h_pt = (page_h_pt - 2.0 * margin_pt).max(1.0);

    let bleed_mm = grid.bleed_mm.clamp(0.0, 15.0);
    let bleed_pt = bleed_mm * PT_PER_MM;

    let img_aspect = (img_w.max(1) as f64) / (img_h.max(1) as f64);

    let fixed_w = grid.item_width_mm.filter(|v| v.is_finite() && *v >= 5.0);
    let fixed_h = grid.item_height_mm.filter(|v| v.is_finite() && *v >= 5.0);
    let is_fixed_size = fixed_w.is_some() || fixed_h.is_some();

    let req_gap_pt = grid.gap_mm.clamp(0.0, 40.0) * PT_PER_MM;
    let gap_x_pt = if cols > 1 {
        if is_fixed_size {
            req_gap_pt
        } else {
            req_gap_pt.min((margin_w_pt * 0.5) / (cols - 1) as f64)
        }
    } else {
        0.0
    };
    let gap_y_pt = if rows > 1 {
        if is_fixed_size {
            req_gap_pt
        } else {
            req_gap_pt.min((margin_h_pt * 0.5) / (rows - 1) as f64)
        }
    } else {
        0.0
    };

    // Dimensioni della singola cella visibile (vis_w_pt × vis_h_pt) e del disegno interno (draw_w_pt × draw_h_pt)
    let (vis_w_pt, vis_h_pt, draw_w_pt, draw_h_pt) = if is_fixed_size {
        let (cell_w_pt, cell_h_pt) = match (fixed_w, fixed_h) {
            (Some(w), Some(h)) => (
                w * PT_PER_MM + 2.0 * bleed_pt,
                h * PT_PER_MM + 2.0 * bleed_pt,
            ),
            (Some(w), None) => {
                let cw = w * PT_PER_MM + 2.0 * bleed_pt;
                (cw, (cw / img_aspect).max(2.0))
            }
            (None, Some(h)) => {
                let ch = h * PT_PER_MM + 2.0 * bleed_pt;
                ((ch * img_aspect).max(2.0), ch)
            }
            (None, None) => unreachable!(),
        };

        let box_aspect = cell_w_pt / cell_h_pt;
        let (dw, dh) = match fit {
            FitMode::Fit => {
                if img_aspect >= box_aspect {
                    (cell_w_pt, cell_w_pt / img_aspect)
                } else {
                    (cell_h_pt * img_aspect, cell_h_pt)
                }
            }
            FitMode::Fill => {
                if img_aspect >= box_aspect {
                    (cell_h_pt * img_aspect, cell_h_pt)
                } else {
                    (cell_w_pt, cell_w_pt / img_aspect)
                }
            }
            FitMode::ActualSize { source_dpi } => {
                let dpi = source_dpi.max(72) as f64;
                (img_w as f64 * 72.0 / dpi, img_h as f64 * 72.0 / dpi)
            }
        };
        (cell_w_pt, cell_h_pt, dw, dh)
    } else {
        let max_cell_w = ((margin_w_pt - gap_x_pt * (cols - 1) as f64) / cols as f64).max(1.0);
        let max_cell_h = ((margin_h_pt - gap_y_pt * (rows - 1) as f64) / rows as f64).max(1.0);
        let box_aspect = max_cell_w / max_cell_h;

        let (dw, dh) = match fit {
            FitMode::Fit => {
                if img_aspect >= box_aspect {
                    (max_cell_w, max_cell_w / img_aspect)
                } else {
                    (max_cell_h * img_aspect, max_cell_h)
                }
            }
            FitMode::Fill => {
                if img_aspect >= box_aspect {
                    (max_cell_h * img_aspect, max_cell_h)
                } else {
                    (max_cell_w, max_cell_w / img_aspect)
                }
            }
            FitMode::ActualSize { source_dpi } => {
                let dpi = source_dpi.max(72) as f64;
                (img_w as f64 * 72.0 / dpi, img_h as f64 * 72.0 / dpi)
            }
        };

        // Impacchettamento compatto: ogni cella ha esattamente la dimensione reale del pezzo visibile
        let vw = dw.min(max_cell_w).max(1.0);
        let vh = dh.min(max_cell_h).max(1.0);
        (vw, vh, dw, dh)
    };

    // Blocco totale Step & Repeat centrato nell'area stampabile del foglio
    let block_w_pt = cols as f64 * vis_w_pt + (cols - 1) as f64 * gap_x_pt;
    let block_h_pt = rows as f64 * vis_h_pt + (rows - 1) as f64 * gap_y_pt;
    let fits_on_sheet = block_w_pt <= margin_w_pt + 0.5 && block_h_pt <= margin_h_pt + 0.5;

    let origin_x_pt = margin_x_pt + (margin_w_pt - block_w_pt) / 2.0;
    let origin_y_pt = margin_y_pt + (margin_h_pt - block_h_pt) / 2.0;

    let eff_bleed_x = bleed_pt.min((vis_w_pt - 2.0).max(0.0) / 2.0);
    let eff_bleed_y = bleed_pt.min((vis_h_pt - 2.0).max(0.0) / 2.0);

    let mut cells = Vec::with_capacity((cols as usize) * (rows as usize));
    for row in 0..rows {
        let clip_y_pt = origin_y_pt + (rows - 1 - row) as f64 * (vis_h_pt + gap_y_pt);
        for col in 0..cols {
            let clip_x_pt = origin_x_pt + col as f64 * (vis_w_pt + gap_x_pt);
            let draw_x_pt = clip_x_pt + (vis_w_pt - draw_w_pt) / 2.0;
            let draw_y_pt = clip_y_pt + (vis_h_pt - draw_h_pt) / 2.0;

            let trim_x_pt = clip_x_pt + eff_bleed_x;
            let trim_y_pt = clip_y_pt + eff_bleed_y;
            let trim_w_pt = (vis_w_pt - 2.0 * eff_bleed_x).max(0.5);
            let trim_h_pt = (vis_h_pt - 2.0 * eff_bleed_y).max(0.5);

            cells.push(CellPlacement {
                col,
                row,
                clip_x_pt,
                clip_y_pt,
                clip_w_pt: vis_w_pt,
                clip_h_pt: vis_h_pt,
                draw_x_pt,
                draw_y_pt,
                draw_w_pt,
                draw_h_pt,
                trim_x_pt,
                trim_y_pt,
                trim_w_pt,
                trim_h_pt,
            });
        }
    }

    let first = cells[0];
    SheetLayout {
        page_w_pt,
        page_h_pt,
        margin_x_pt,
        margin_y_pt,
        margin_w_pt,
        margin_h_pt,
        cols,
        rows,
        gap_x_pt,
        gap_y_pt,
        trim_w_mm: first.trim_w_pt / PT_PER_MM,
        trim_h_mm: first.trim_h_pt / PT_PER_MM,
        bleed_mm: eff_bleed_x.min(eff_bleed_y) / PT_PER_MM,
        fits_on_sheet,
        cells,
    }
}

/// Applica al layout del lato retro l'eventuale specchiatura orizzontale delle celle
/// e la compensazione meccanica di registro X/Y (in millimetri).
pub fn apply_back_registration(layout: &mut SheetLayout, grid: ImpositionGrid, is_back: bool) {
    if !is_back {
        return;
    }

    if grid.back_mirror_x {
        let page_w = layout.page_w_pt;
        let cols = layout.cols;
        for c in &mut layout.cells {
            c.col = cols.saturating_sub(1).saturating_sub(c.col);
            c.clip_x_pt = page_w - (c.clip_x_pt + c.clip_w_pt);
            c.draw_x_pt = page_w - (c.draw_x_pt + c.draw_w_pt);
            c.trim_x_pt = page_w - (c.trim_x_pt + c.trim_w_pt);
        }
    }

    let dx_pt = grid.back_offset_x_mm.clamp(-10.0, 10.0) * PT_PER_MM;
    let dy_pt = grid.back_offset_y_mm.clamp(-10.0, 10.0) * PT_PER_MM;
    if dx_pt.abs() >= 0.001 || dy_pt.abs() >= 0.001 {
        for c in &mut layout.cells {
            c.clip_x_pt += dx_pt;
            c.clip_y_pt += dy_pt;
            c.draw_x_pt += dx_pt;
            c.draw_y_pt += dy_pt;
            c.trim_x_pt += dx_pt;
            c.trim_y_pt += dy_pt;
        }
    }
}

/// Genera i tracciati vettoriali PostScript 3 per i crocini di taglio in nero puro
/// (`0 0 0 1 setcmykcolor`, spessore `0.35 pt`).
///
/// - I segni sono allineati al **Trim Box** (`trim_*`, rientrato di `bleed_mm`), ma partono
///   sempre **fuori dal Bleed** (`clip_* ± offset`) così non sporcano mai l'abbondanza.
/// - Sul perimetro esterno del blocco i segni hanno lunghezza piena; nei canali interni
///   vengono disegnati solo se c'è spazio sufficiente senza sovrapporsi tra celle adiacenti.
/// - Le coordinate coincidenti (es. `gap = 0` e `bleed = 0`) vengono deduplicate per un tratto pulito.
pub fn render_crop_marks_ps(layout: &SheetLayout, grid: ImpositionGrid) -> String {
    if !grid.crop_marks {
        return String::new();
    }

    let len = grid.mark_length_mm.clamp(1.5, 10.0) * PT_PER_MM;
    let off = grid.mark_offset_mm.clamp(0.5, 5.0) * PT_PER_MM;

    // Nei canali interni tra celle adiacenti ogni lato ha a disposizione metà canale meno offset
    let inner_x_len = if layout.cols > 1 {
        (layout.gap_x_pt * 0.5 - off - 0.5).clamp(0.0, len)
    } else {
        len
    };
    let inner_y_len = if layout.rows > 1 {
        (layout.gap_y_pt * 0.5 - off - 0.5).clamp(0.0, len)
    } else {
        len
    };

    let mut seen: HashSet<(i32, i32, i32, i32)> = HashSet::new();
    let mut ps = String::with_capacity(layout.cells.len() * 220 + 128);
    let _ = writeln!(ps, "gsave");
    let _ = writeln!(ps, "0 0 0 1 setcmykcolor 0.35 setlinewidth 0 setlinecap");

    let page_w = layout.page_w_pt;
    let page_h = layout.page_h_pt;

    let mut add_line = |x1: f64, y1: f64, x2: f64, y2: f64| {
        let cx1 = x1.clamp(0.5, page_w - 0.5);
        let cy1 = y1.clamp(0.5, page_h - 0.5);
        let cx2 = x2.clamp(0.5, page_w - 0.5);
        let cy2 = y2.clamp(0.5, page_h - 0.5);
        if (cx1 - cx2).hypot(cy1 - cy2) < 1.2 {
            return;
        }
        let p1 = ((cx1 * 10.0).round() as i32, (cy1 * 10.0).round() as i32);
        let p2 = ((cx2 * 10.0).round() as i32, (cy2 * 10.0).round() as i32);
        let key = if p1 <= p2 {
            (p1.0, p1.1, p2.0, p2.1)
        } else {
            (p2.0, p2.1, p1.0, p1.1)
        };
        if seen.insert(key) {
            let _ = writeln!(
                ps,
                "newpath {cx1:.2} {cy1:.2} moveto {cx2:.2} {cy2:.2} lineto stroke"
            );
        }
    };

    for c in &layout.cells {
        // Coordinate di taglio (Trim)
        let tx0 = c.trim_x_pt;
        let ty0 = c.trim_y_pt;
        let tx1 = c.trim_x_pt + c.trim_w_pt;
        let ty1 = c.trim_y_pt + c.trim_h_pt;

        // Coordinate esterne con abbondanza (Bleed / Clip) da cui far partire i segni
        let bx0 = c.clip_x_pt;
        let by0 = c.clip_y_pt;
        let bx1 = c.clip_x_pt + c.clip_w_pt;
        let by1 = c.clip_y_pt + c.clip_h_pt;

        let left_len = if c.col == 0 { len } else { inner_x_len };
        let right_len = if c.col + 1 == layout.cols {
            len
        } else {
            inner_x_len
        };
        let top_len = if c.row == 0 { len } else { inner_y_len };
        let bot_len = if c.row + 1 == layout.rows {
            len
        } else {
            inner_y_len
        };

        if left_len >= 1.5 {
            add_line(bx0 - off - left_len, ty0, bx0 - off, ty0);
            add_line(bx0 - off - left_len, ty1, bx0 - off, ty1);
        }
        if right_len >= 1.5 {
            add_line(bx1 + off, ty0, bx1 + off + right_len, ty0);
            add_line(bx1 + off, ty1, bx1 + off + right_len, ty1);
        }
        if bot_len >= 1.5 {
            add_line(tx0, by0 - off - bot_len, tx0, by0 - off);
            add_line(tx1, by0 - off - bot_len, tx1, by0 - off);
        }
        if top_len >= 1.5 {
            add_line(tx0, by1 + off, tx0, by1 + off + top_len);
            add_line(tx1, by1 + off, tx1, by1 + off + top_len);
        }
    }

    let _ = writeln!(ps, "grestore");
    ps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_rotates_landscape_photo_for_portrait_a4() {
        assert!(should_rotate_90(
            2256,
            1496,
            PaperSize::A4,
            Orientation::Auto
        ));
        assert!(!should_rotate_90(
            1496,
            2256,
            PaperSize::A4,
            Orientation::Auto
        ));
        assert!(!should_rotate_90(
            2256,
            1496,
            PaperSize::A4,
            Orientation::Portrait
        ));
    }

    #[test]
    fn fit_preserves_aspect_and_centers_within_margins() {
        let p = compute_placement(1000, 1000, PaperSize::A4, FitMode::Fit, 10.0);
        assert!((p.draw_w_pt - p.draw_h_pt).abs() < 0.01);
        assert!((p.draw_w_pt - p.clip_w_pt).abs() < 0.01);
        assert!(p.draw_y_pt > p.clip_y_pt);
    }

    #[test]
    fn fill_covers_entire_printable_box() {
        let p = compute_placement(1000, 1000, PaperSize::A4, FitMode::Fill, 5.0);
        assert!(p.draw_w_pt >= p.clip_w_pt - 0.01);
        assert!(p.draw_h_pt >= p.clip_h_pt - 0.01);
    }

    #[test]
    fn compact_grid_packs_square_items_tightly_and_honors_bleed() {
        let grid = ImpositionGrid {
            cols: 3,
            rows: 3,
            gap_mm: 4.0,
            bleed_mm: 2.0,
            crop_marks: true,
            ..Default::default()
        };
        let layout = compute_sheet_layout(1000, 1000, PaperSize::A4, FitMode::Fit, 8.0, grid);
        assert_eq!(layout.cells.len(), 9);
        assert!(layout.fits_on_sheet);

        // Verifica che la distanza verticale tra riga 0 e riga 1 sia esattamente gap_mm (4 mm), non esplosa
        let row0 = layout.cells[0];
        let row1 = layout.cells[3];
        let actual_v_gap_mm = (row0.clip_y_pt - (row1.clip_y_pt + row1.clip_h_pt)) / PT_PER_MM;
        assert!((actual_v_gap_mm - 4.0).abs() < 0.05);

        // Verifica rientro trim = 2 mm per lato
        let inset_mm = (row0.trim_x_pt - row0.clip_x_pt) / PT_PER_MM;
        assert!((inset_mm - 2.0).abs() < 0.05);

        let ps = render_crop_marks_ps(&layout, grid);
        assert!(ps.contains("0 0 0 1 setcmykcolor 0.35 setlinewidth"));
        assert!(ps.contains("lineto stroke"));
    }

    #[test]
    fn fixed_business_card_size_computes_exact_trim() {
        let grid = ImpositionGrid {
            cols: 2,
            rows: 4,
            gap_mm: 4.0,
            bleed_mm: 2.0,
            item_width_mm: Some(85.0),
            item_height_mm: Some(55.0),
            crop_marks: true,
            ..Default::default()
        };
        let layout = compute_sheet_layout(1051, 697, PaperSize::A4, FitMode::Fill, 8.0, grid);
        assert!(layout.fits_on_sheet);
        assert!((layout.trim_w_mm - 85.0).abs() < 0.05);
        assert!((layout.trim_h_mm - 55.0).abs() < 0.05);
    }

    #[test]
    fn back_registration_shifts_and_mirrors_only_back_side() {
        let grid = ImpositionGrid {
            cols: 2,
            rows: 2,
            gap_mm: 4.0,
            reg_target: RegistrationTarget::EvenPages,
            back_offset_x_mm: 1.5,
            back_offset_y_mm: -0.8,
            back_mirror_x: true,
            ..Default::default()
        };
        assert!(!grid.is_back_page(1));
        assert!(grid.is_back_page(2));

        let front = compute_sheet_layout(1000, 1000, PaperSize::A4, FitMode::Fit, 8.0, grid);
        let mut back = front.clone();
        apply_back_registration(&mut back, grid, true);

        // La colonna 0 del fronte (sinistra) finisce nella posizione della colonna 1 (destra) + 1.5 mm
        let expected_x = front.cells[1].clip_x_pt + 1.5 * PT_PER_MM;
        let expected_y = front.cells[0].clip_y_pt - 0.8 * PT_PER_MM;
        assert!((back.cells[0].clip_x_pt - expected_x).abs() < 0.02);
        assert!((back.cells[0].clip_y_pt - expected_y).abs() < 0.02);
        assert_eq!(back.cells[0].col, 1);
    }

    #[test]
    fn ansi_paper_sizes_convert_to_exact_postscript_points() {
        let (lw, lh) = PaperSize::Letter.dimensions_pt();
        assert!((lw - 612.0).abs() < 0.05 && (lh - 792.0).abs() < 0.05);

        let (gw, gh) = PaperSize::Legal.dimensions_pt();
        assert!((gw - 612.0).abs() < 0.05 && (gh - 1008.0).abs() < 0.05);

        let (tw, th) = PaperSize::Tabloid.dimensions_pt();
        assert!((tw - 792.0).abs() < 0.05 && (th - 1224.0).abs() < 0.05);

        let (sbw, sbh) = PaperSize::SuperB.dimensions_pt();
        assert!((sbw - 936.0).abs() < 0.05 && (sbh - 1368.0).abs() < 0.05);

        let (sw, sh) = PaperSize::Statement.dimensions_pt();
        assert!((sw - 396.0).abs() < 0.05 && (sh - 612.0).abs() < 0.05);
    }
}
