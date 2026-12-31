use std::collections::HashMap;
use std::fmt::Write;

use keyplate_ppd::{Conflict, PpdDocument, validate_selection};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum JobError {
    #[error("opzione PPD sconosciuta: '{0}'")]
    UnknownOption(String),
    #[error("valore '{choice}' non valido per l'opzione '{option}'")]
    UnknownChoice { option: String, choice: String },
    #[error("rilevati {0} conflitti hardware (*UIConstraints) — usa --force per ignorarli")]
    ConstraintViolation(usize),
}

pub struct BuiltFeatures {
    pub setup_ps: String,
    pub resolved_summary: Vec<(String, String)>,
    pub conflicts: Vec<Conflict>,
}

/// Risolve le opzioni richieste rispetto al PPD, verifica i vincoli e genera
/// i blocchi `%%BeginFeature` / `%%EndFeature` ordinati per `*OrderDependency`.
pub fn build_ppd_setup(
    doc: &PpdDocument,
    requested: &HashMap<String, String>,
    allow_conflicts: bool,
) -> Result<BuiltFeatures, JobError> {
    let mut entries: Vec<(f32, String, String, String)> = Vec::new();
    let mut normalized: HashMap<String, String> = HashMap::new();
    let mut summary: Vec<(String, String)> = Vec::new();

    for (opt_key, choice_key) in requested {
        let opt = doc
            .find_option(opt_key)
            .ok_or_else(|| JobError::UnknownOption(opt_key.clone()))?;
        let choice = opt
            .find_choice(choice_key)
            .ok_or_else(|| JobError::UnknownChoice {
                option: opt.keyword.clone(),
                choice: choice_key.clone(),
            })?;

        normalized.insert(opt.keyword.clone(), choice.keyword.clone());
        summary.push((
            opt.keyword.clone(),
            format!("{} ({})", choice.keyword, choice.translation),
        ));

        if !opt.is_jcl && !choice.invocation_code.trim().is_empty() {
            entries.push((
                opt.order_dependency,
                opt.keyword.clone(),
                choice.keyword.clone(),
                choice.invocation_code.clone(),
            ));
        }
    }

    let conflicts = validate_selection(doc, &normalized);
    if !conflicts.is_empty() && !allow_conflicts {
        return Err(JobError::ConstraintViolation(conflicts.len()));
    }

    entries.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    summary.sort_by(|a, b| a.0.cmp(&b.0));

    let mut setup_ps = String::new();
    for (_, opt_kw, choice_kw, code) in entries {
        let _ = writeln!(setup_ps, "[{{");
        let _ = writeln!(setup_ps, "%%BeginFeature: *{opt_kw} {choice_kw}");
        let _ = writeln!(setup_ps, "{code}");
        let _ = writeln!(setup_ps, "%%EndFeature");
        let _ = writeln!(setup_ps, "}} stopped cleartomark");
    }

    Ok(BuiltFeatures {
        setup_ps,
        resolved_summary: summary,
        conflicts,
    })
}

/// Genera una pagina diagnostica PostScript 3 nativa in spazio DeviceCMYK
/// per verificare cassetti, temperatura fusore (cartoncino), nero puro e canali CMYK.
pub fn generate_diagnostic_ps(
    printer_name: &str,
    setup_ps: &str,
    summary: &[(String, String)],
) -> String {
    let mut ps = String::with_capacity(4096);
    let _ = writeln!(ps, "%!PS-Adobe-3.0");
    let _ = writeln!(ps, "%%Creator: Keyplate RIP Engine");
    let _ = writeln!(ps, "%%Title: Keyplate Diagnostic Target");
    let _ = writeln!(ps, "%%LanguageLevel: 3");
    let _ = writeln!(ps, "%%Pages: 1");
    let _ = writeln!(ps, "%%EndComments");
    let _ = writeln!(ps, "%%BeginSetup");
    ps.push_str(setup_ps);
    let _ = writeln!(ps, "%%EndSetup");
    let _ = writeln!(ps, "%%Page: 1 1");

    // Intestazione in Nero Puro (0 0 0 1 setcmykcolor)
    let _ = writeln!(ps, "0 0 0 1 setcmykcolor");
    let _ = writeln!(ps, "/Helvetica-Bold findfont 22 scalefont setfont");
    let _ = writeln!(
        ps,
        "48 775 moveto (KEYPLATE // Diagnostic & CMYK Target) show"
    );

    let _ = writeln!(ps, "/Helvetica findfont 11 scalefont setfont");
    let safe_printer = escape_ps_string(printer_name);
    let _ = writeln!(ps, "48 755 moveto (Target PPD: {safe_printer}) show");

    // Linea separatrice nitida
    let _ = writeln!(ps, "0.75 setlinewidth 48 744 moveto 547 744 lineto stroke");

    // Riepilogo opzioni inviate al controller Emperon
    let _ = writeln!(ps, "/Helvetica-Bold findfont 11 scalefont setfont");
    let _ = writeln!(ps, "48 724 moveto (Opzioni PPD applicate:) show");
    let _ = writeln!(ps, "/Courier findfont 10 scalefont setfont");

    let mut y = 706;
    if summary.is_empty() {
        let _ = writeln!(ps, "56 {y} moveto ((default stampante)) show");
    } else {
        for (k, v) in summary {
            let line = escape_ps_string(&format!("{k} = {v}"));
            let _ = writeln!(ps, "56 {y} moveto ({line}) show");
            y -= 14;
            if y < 520 {
                break;
            }
        }
    }

    // Scale tonali pure CMYK (100%, 75%, 50%, 25%, 10%)
    let _ = writeln!(ps, "/Helvetica-Bold findfont 11 scalefont setfont");
    let _ = writeln!(
        ps,
        "48 485 moveto (Scale tonali DeviceCMYK pure - 100% / 75% / 50% / 25% / 10%) show"
    );

    let channels: [(&str, [f32; 4]); 4] = [
        ("C", [1.0, 0.0, 0.0, 0.0]),
        ("M", [0.0, 1.0, 0.0, 0.0]),
        ("Y", [0.0, 0.0, 1.0, 0.0]),
        ("K", [0.0, 0.0, 0.0, 1.0]),
    ];
    let steps = [1.0_f32, 0.75, 0.50, 0.25, 0.10];

    for (row_idx, (label, base)) in channels.iter().enumerate() {
        let row_y = 435 - (row_idx as i32) * 52;
        let _ = writeln!(ps, "0 0 0 1 setcmykcolor");
        let _ = writeln!(ps, "/Helvetica-Bold findfont 12 scalefont setfont");
        let _ = writeln!(ps, "48 {} moveto ({label}) show", row_y + 14);

        for (col_idx, &pct) in steps.iter().enumerate() {
            let x = 75 + (col_idx as i32) * 92;
            let c = base[0] * pct;
            let m = base[1] * pct;
            let y_val = base[2] * pct;
            let k = base[3] * pct;
            let _ = writeln!(
                ps,
                "{c:.2} {m:.2} {y_val:.2} {k:.2} setcmykcolor {x} {row_y} 82 36 rectfill"
            );
            let _ = writeln!(
                ps,
                "0 0 0 0.4 setcmykcolor 0.5 setlinewidth {x} {row_y} 82 36 rectstroke"
            );
        }
    }

    // Test nitidezza testo nero puro (verifica assenza aloni CMY)
    let _ = writeln!(ps, "0 0 0 1 setcmykcolor");
    let _ = writeln!(ps, "/Helvetica-Bold findfont 10 scalefont setfont");
    let _ = writeln!(
        ps,
        "48 215 moveto (Test nitidezza Nero Puro K=100% \\(0 0 0 1 setcmykcolor\\):) show"
    );
    for (i, pt) in [12, 9, 7, 5].iter().enumerate() {
        let ty = 195 - (i as i32) * 16;
        let _ = writeln!(ps, "/Helvetica findfont {pt} scalefont setfont");
        let _ = writeln!(
            ps,
            "48 {ty} moveto ({pt}pt - Keyplate PostScript 3 native output — verifica fusione toner e allineamento tamburi 0123456789) show"
        );
    }

    // Crocini di registro negli angoli (verifica squadro carta)
    let _ = writeln!(ps, "0 0 0 1 setcmykcolor 0.5 setlinewidth");
    for (cx, cy) in [(32, 32), (563, 32), (32, 810), (563, 810)] {
        let _ = writeln!(
            ps,
            "{} {cy} moveto {} {cy} lineto stroke {cx} {} moveto {cx} {} lineto stroke",
            cx - 10,
            cx + 10,
            cy - 10,
            cy + 10
        );
    }

    let _ = writeln!(ps, "showpage");
    let _ = writeln!(ps, "%%Trailer");
    let _ = writeln!(ps, "%%EOF");
    ps
}

fn escape_ps_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            c if c.is_ascii() && !c.is_control() => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}
