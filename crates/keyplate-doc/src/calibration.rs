use std::fmt::Write as FmtWrite;

use crate::impose::{PT_PER_MM, PaperSize};
use crate::vdp::{escape_ps_latin1, vdp_ps_prolog};

/// Parametri per il foglio vettoriale di taratura registro Fronte/Retro (2 pagine: Fronte K + Retro M).
#[derive(Debug, Clone, Copy)]
pub struct CalibrationSheetOptions {
    pub paper: PaperSize,
    pub back_offset_x_mm: f64,
    pub back_offset_y_mm: f64,
    pub back_rotate_180: bool,
}

/// Genera un documento PostScript Level 3 di 2 pagine per la misura in controluce del registro F/R.
///
/// - **Pagina 1 (Fronte):** mirini e scala millimetrata in Nero puro (`0 0 0 1`).
/// - **Pagina 2 (Retro):** mirini sovrapponibili in Magenta puro (`0 1 0 0`) con gli offset correnti applicati.
pub fn build_duplex_calibration_postscript(
    ppd_setup_ps: &str,
    opts: CalibrationSheetOptions,
) -> Vec<u8> {
    let (w_mm, h_mm) = opts.paper.dimensions_mm();
    let (w_pt, h_pt) = opts.paper.dimensions_pt();
    let ox = opts.back_offset_x_mm.clamp(-10.0, 10.0);
    let oy = opts.back_offset_y_mm.clamp(-10.0, 10.0);

    let mut ps = String::with_capacity(8192);
    ps.push_str("%!PS-Adobe-3.0\n");
    ps.push_str("%%Creator: Keyplate RIP (Duplex Registration Target)\n");
    ps.push_str("%%Title: Keyplate Target Registro Fronte-Retro\n");
    ps.push_str("%%Pages: 2\n");
    let _ = writeln!(
        ps,
        "%%BoundingBox: 0 0 {} {}",
        w_pt.round() as i32,
        h_pt.round() as i32
    );
    ps.push_str("%%LanguageLevel: 3\n");
    ps.push_str("%%EndComments\n");
    ps.push_str("%%BeginSetup\n");
    if !ppd_setup_ps.is_empty() {
        ps.push_str(ppd_setup_ps);
        if !ppd_setup_ps.ends_with('\n') {
            ps.push('\n');
        }
    }
    ps.push_str(vdp_ps_prolog());
    ps.push_str("%%EndSetup\n");

    // === PAGINA 1: FRONTE (Nero puro K) ===
    ps.push_str("%%Page: 1 1\n");
    ps.push_str("gsave\n");
    ps.push_str("0 0 0 1 setcmykcolor\n");
    draw_target_geometry(&mut ps, w_pt, h_pt, true);
    draw_centered_text(
        &mut ps,
        w_pt * 0.5,
        h_pt - 18.0 * PT_PER_MM,
        11.0,
        "KEYPLATE — TARGET REGISTRO FRONTE / RETRO",
    );
    draw_centered_text(
        &mut ps,
        w_pt * 0.5,
        h_pt - 23.0 * PT_PER_MM,
        8.5,
        &format!(
            "PAG. 1 · FRONTE (NERO K) · Foglio {:.0}x{:.0} mm",
            w_mm, h_mm
        ),
    );
    draw_centered_text(
        &mut ps,
        w_pt * 0.5,
        16.0 * PT_PER_MM,
        7.5,
        "Guarda in controluce dal lato FRONTE: ogni tacca fine = 1 mm, tacca lunga = 5 mm.",
    );
    draw_centered_text(
        &mut ps,
        w_pt * 0.5,
        11.5 * PT_PER_MM,
        7.5,
        "Se la croce MAGENTA (retro) cade spostata, inserisci lo spostamento opposto in Offset X / Y.",
    );
    ps.push_str("grestore\nshowpage\n");

    // === PAGINA 2: RETRO (Magenta puro M, con offset & rotazione applicati) ===
    ps.push_str("%%Page: 2 2\n");
    ps.push_str("gsave\n");
    let dx_pt = ox * PT_PER_MM;
    let dy_pt = oy * PT_PER_MM;
    if dx_pt.abs() >= 0.001 || dy_pt.abs() >= 0.001 {
        let _ = writeln!(ps, "{dx_pt:.2} {dy_pt:.2} translate");
    }
    if opts.back_rotate_180 {
        let _ = writeln!(ps, "{w_pt:.2} {h_pt:.2} translate 180 rotate");
    }
    ps.push_str("0 1 0 0 setcmykcolor\n");
    draw_target_geometry(&mut ps, w_pt, h_pt, false);
    draw_centered_text(
        &mut ps,
        w_pt * 0.5,
        h_pt - 28.0 * PT_PER_MM,
        8.5,
        &format!(
            "PAG. 2 · RETRO (MAGENTA) · Offset applicato: X {ox:+.1} mm / Y {oy:+.1} mm{}",
            if opts.back_rotate_180 {
                " · Rot. 180°"
            } else {
                ""
            }
        ),
    );
    ps.push_str("grestore\nshowpage\n");
    ps.push_str("%%Trailer\n%%EOF\n");

    ps.into_bytes()
}

fn draw_target_geometry(ps: &mut String, w_pt: f64, h_pt: f64, is_front: bool) {
    let m = 12.0 * PT_PER_MM;
    let corner_inset = 25.0 * PT_PER_MM;
    let cx = w_pt * 0.5;
    let cy = h_pt * 0.5;

    // Cornice perimetrale di riferimento (tratteggiata sul retro per distinguersi subito)
    let _ = writeln!(ps, "0.4 setlinewidth");
    if !is_front {
        ps.push_str("[3 2] 0 setdash\n");
    }
    let _ = writeln!(
        ps,
        "newpath {:.2} {:.2} {:.2} {:.2} rectstroke",
        m,
        m,
        (w_pt - 2.0 * m).max(10.0),
        (h_pt - 2.0 * m).max(10.0)
    );
    if !is_front {
        ps.push_str("[] 0 setdash\n");
    }

    // 4 mirini d'angolo simmetrici (raggio 6 mm + croce 10 mm)
    let corners = [
        (corner_inset, corner_inset),
        (w_pt - corner_inset, corner_inset),
        (corner_inset, h_pt - corner_inset),
        (w_pt - corner_inset, h_pt - corner_inset),
    ];
    let arm = 8.0 * PT_PER_MM;
    let rad = if is_front {
        4.0 * PT_PER_MM
    } else {
        2.5 * PT_PER_MM
    };
    let _ = writeln!(ps, "0.35 setlinewidth");
    for (x, y) in corners {
        let _ = writeln!(
            ps,
            "newpath {:.2} {:.2} moveto {:.2} {:.2} lineto stroke",
            x - arm,
            y,
            x + arm,
            y
        );
        let _ = writeln!(
            ps,
            "newpath {:.2} {:.2} moveto {:.2} {:.2} lineto stroke",
            x,
            y - arm,
            x,
            y + arm
        );
        let _ = writeln!(ps, "newpath {x:.2} {y:.2} {rad:.2} 0 360 arc stroke");
    }

    // Croce centrale con righello graduato da -10 mm a +10 mm su entrambi gli assi
    let span = 20.0 * PT_PER_MM;
    let _ = writeln!(ps, "0.45 setlinewidth");
    let _ = writeln!(
        ps,
        "newpath {:.2} {:.2} moveto {:.2} {:.2} lineto stroke",
        cx - span,
        cy,
        cx + span,
        cy
    );
    let _ = writeln!(
        ps,
        "newpath {:.2} {:.2} moveto {:.2} {:.2} lineto stroke",
        cx,
        cy - span,
        cx,
        cy + span
    );

    if is_front {
        // Tacche millimetriche ogni 1 mm (più lunghe a ±5 e ±10 mm) sul lato Fronte
        let _ = writeln!(ps, "0.3 setlinewidth");
        for mm in -10..=10 {
            if mm == 0 {
                continue;
            }
            let tick = if mm % 5 == 0 {
                3.2 * PT_PER_MM
            } else {
                1.6 * PT_PER_MM
            };
            let off = mm as f64 * PT_PER_MM;
            let _ = writeln!(
                ps,
                "newpath {:.2} {:.2} moveto {:.2} {:.2} lineto stroke",
                cx + off,
                cy - tick,
                cx + off,
                cy + tick
            );
            let _ = writeln!(
                ps,
                "newpath {:.2} {:.2} moveto {:.2} {:.2} lineto stroke",
                cx - tick,
                cy + off,
                cx + tick,
                cy + off
            );
        }
        // Cerchio centrale da 5 mm e 10 mm
        let _ = writeln!(
            ps,
            "newpath {cx:.2} {cy:.2} {:.2} 0 360 arc stroke",
            5.0 * PT_PER_MM
        );
        let _ = writeln!(
            ps,
            "newpath {cx:.2} {cy:.2} {:.2} 0 360 arc stroke",
            10.0 * PT_PER_MM
        );
        draw_centered_text(ps, cx + span + 7.0 * PT_PER_MM, cy, 8.0, "+X");
        draw_centered_text(ps, cx - span - 7.0 * PT_PER_MM, cy, 8.0, "-X");
        draw_centered_text(ps, cx, cy + span + 4.5 * PT_PER_MM, 8.0, "+Y (ALTO)");
        draw_centered_text(ps, cx, cy - span - 4.5 * PT_PER_MM, 8.0, "-Y");
    } else {
        // Sul retro disegna un bersaglio a diamante da 3 mm centrato per lettura immediata in controluce
        let d = 3.0 * PT_PER_MM;
        let _ = writeln!(
            ps,
            "0.5 setlinewidth newpath {:.2} {:.2} moveto {:.2} {:.2} lineto {:.2} {:.2} lineto {:.2} {:.2} lineto closepath stroke",
            cx,
            cy + d,
            cx + d,
            cy,
            cx,
            cy - d,
            cx - d,
            cy
        );
    }
}

fn draw_centered_text(ps: &mut String, cx: f64, cy: f64, font_pt: f64, text: &str) {
    let esc = escape_ps_latin1(text);
    let _ = writeln!(ps, "/KPFont-HelvB findfont {font_pt:.1} scalefont setfont");
    let _ = writeln!(
        ps,
        "{cx:.2} {cy:.2} moveto ({esc}) dup stringwidth pop -0.5 mul {:.2} rmoveto show",
        -font_pt * 0.34
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calibration_sheet_emits_two_pages_with_back_offset() {
        let bytes = build_duplex_calibration_postscript(
            "",
            CalibrationSheetOptions {
                paper: PaperSize::A4,
                back_offset_x_mm: 1.0,
                back_offset_y_mm: -0.5,
                back_rotate_180: false,
            },
        );
        let ps = String::from_utf8(bytes).unwrap();
        assert!(ps.contains("%%Pages: 2"));
        assert!(ps.contains("%%Page: 1 1"));
        assert!(ps.contains("%%Page: 2 2"));
        assert!(ps.contains("0 1 0 0 setcmykcolor"));
        assert!(ps.contains("2.83 -1.42 translate"));
    }
}
