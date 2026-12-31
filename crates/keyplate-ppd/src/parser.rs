use std::collections::HashMap;
use std::path::Path;

use thiserror::Error;

use crate::model::{PpdChoice, PpdDocument, PpdOption, UiConstraint, UiType};

#[derive(Debug, Error)]
pub enum PpdError {
    #[error("impossibile leggere il file PPD: {0}")]
    Io(#[from] std::io::Error),
    #[error("intestazione *PPD-Adobe mancante: il file non sembra un PPD valido")]
    InvalidHeader,
}

pub fn parse_ppd_file(path: impl AsRef<Path>) -> Result<PpdDocument, PpdError> {
    let bytes = std::fs::read(path)?;
    parse_ppd_bytes(&bytes)
}

pub fn parse_ppd_bytes(bytes: &[u8]) -> Result<PpdDocument, PpdError> {
    let decoded = if let Ok(s) = std::str::from_utf8(bytes) {
        s.to_string()
    } else {
        bytes.iter().map(|&b| char::from(b)).collect()
    };
    parse_ppd_str(&decoded)
}

pub fn parse_ppd_str(content: &str) -> Result<PpdDocument, PpdError> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut doc = PpdDocument::default();
    let mut has_ppd_header = false;
    let mut current_group: Option<String> = None;
    let mut current_option: Option<PpdOption> = None;
    let mut pending_choice: Option<(String, String, String)> = None;
    let mut defaults: HashMap<String, String> = HashMap::new();
    let mut orders: HashMap<String, f32> = HashMap::new();

    for raw_line in content.lines() {
        let line = raw_line.trim_end_matches('\r');

        if let Some((kw, tr, mut code)) = pending_choice.take() {
            if let Some(end_idx) = line.find('"') {
                if !code.is_empty() {
                    code.push('\n');
                }
                code.push_str(&line[..end_idx]);
                if let Some(opt) = current_option.as_mut() {
                    opt.choices.push(PpdChoice {
                        keyword: kw,
                        translation: tr,
                        invocation_code: code,
                    });
                }
            } else {
                if !code.is_empty() {
                    code.push('\n');
                }
                code.push_str(line);
                pending_choice = Some((kw, tr, code));
            }
            continue;
        }

        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("*%") || !trimmed.starts_with('*') {
            continue;
        }

        if trimmed.starts_with("*PPD-Adobe:") {
            has_ppd_header = true;
            continue;
        }

        if trimmed.starts_with("*CloseUI:") || trimmed.starts_with("*JCLCloseUI:") {
            if let Some(opt) = current_option.take() {
                doc.options.push(opt);
            }
            continue;
        }

        if trimmed.starts_with("*CloseGroup:") {
            current_group = None;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("*OpenGroup:") {
            let (_, label) = split_keyword_translation(rest.trim());
            current_group = Some(label);
            continue;
        }

        if let Some((is_jcl, rest)) = trimmed
            .strip_prefix("*OpenUI")
            .map(|r| (false, r))
            .or_else(|| trimmed.strip_prefix("*JCLOpenUI").map(|r| (true, r)))
        {
            if let Some(opt) = current_option.take() {
                doc.options.push(opt);
            }
            if let Some(opt) = parse_open_ui(rest, is_jcl, current_group.clone()) {
                current_option = Some(opt);
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("*OrderDependency:") {
            let mut parts = rest.split_whitespace();
            if let (Some(num_str), Some(_section), Some(opt_token)) =
                (parts.next(), parts.next(), parts.next())
                && let (Ok(order), Some(opt_kw)) =
                    (num_str.parse::<f32>(), opt_token.strip_prefix('*'))
            {
                orders.insert(opt_kw.to_string(), order);
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("*UIConstraints:") {
            if let Some(c) = parse_constraint(rest) {
                doc.constraints.push(c);
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("*Default") {
            if let Some((key, val)) = rest.split_once(':') {
                let key = key.trim();
                let val = val.trim().trim_matches('"');
                if key == "ColorSpace" {
                    doc.default_color_space = Some(val.to_string());
                } else if key == "Resolution" {
                    doc.default_resolution = Some(val.to_string());
                }
                defaults.insert(key.to_string(), val.to_string());
            }
            continue;
        }

        if let Some(opt) = current_option.as_mut() {
            let prefix = format!("*{}", opt.keyword);
            if let Some(after_key) = trimmed.strip_prefix(&prefix)
                && after_key.starts_with(char::is_whitespace)
                && let Some((lhs, rhs)) = after_key.trim_start().split_once(':')
            {
                let (choice_kw, choice_tr) = split_keyword_translation(lhs.trim());
                let rhs = rhs.trim_start();
                if let Some(after_quote) = rhs.strip_prefix('"') {
                    if let Some(end_idx) = after_quote.find('"') {
                        opt.choices.push(PpdChoice {
                            keyword: choice_kw,
                            translation: choice_tr,
                            invocation_code: after_quote[..end_idx].to_string(),
                        });
                    } else {
                        pending_choice = Some((choice_kw, choice_tr, after_quote.to_string()));
                    }
                } else {
                    opt.choices.push(PpdChoice {
                        keyword: choice_kw,
                        translation: choice_tr,
                        invocation_code: rhs.to_string(),
                    });
                }
                continue;
            }
        }

        if let Some((key, val)) = trimmed.split_once(':') {
            let val = val.trim().trim_matches('"');
            match key.trim() {
                "*Manufacturer" => doc.manufacturer = Some(val.to_string()),
                "*ModelName" => doc.model_name = Some(val.to_string()),
                "*NickName" => doc.nick_name = Some(val.to_string()),
                "*LanguageLevel" => doc.language_level = val.parse().ok(),
                "*ColorDevice" => doc.color_device = val.eq_ignore_ascii_case("true"),
                _ => {}
            }
        }
    }

    if !has_ppd_header {
        return Err(PpdError::InvalidHeader);
    }

    if let Some(opt) = current_option.take() {
        doc.options.push(opt);
    }

    for opt in &mut doc.options {
        if let Some(def) = defaults.get(&opt.keyword) {
            opt.default_choice = Some(def.clone());
        }
        if let Some(&ord) = orders.get(&opt.keyword) {
            opt.order_dependency = ord;
        }
    }

    Ok(doc)
}

fn parse_open_ui(rest: &str, is_jcl: bool, group: Option<String>) -> Option<PpdOption> {
    let rest = rest.trim().strip_prefix('*')?;
    let (lhs, rhs) = rest.split_once(':')?;
    let (keyword, translation) = split_keyword_translation(lhs.trim());
    Some(PpdOption {
        keyword,
        translation,
        ui_type: UiType::from_str_lossy(rhs),
        is_jcl,
        group,
        order_dependency: 100.0,
        default_choice: None,
        choices: Vec::new(),
    })
}

fn split_keyword_translation(s: &str) -> (String, String) {
    if let Some((kw, tr)) = s.split_once('/') {
        (kw.trim().to_string(), decode_ppd_hex(tr.trim()))
    } else {
        let clean = s.trim().to_string();
        (clean.clone(), clean)
    }
}

/// Decodifica sequenze PPD esadecimali come `<E0>` (à), `<EC>` (ì), `<3C>` (<).
fn decode_ppd_hex(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('>') {
            let hex = &after[..end];
            if !hex.is_empty()
                && hex.len().is_multiple_of(2)
                && hex.bytes().all(|b| b.is_ascii_hexdigit())
            {
                for pair in hex.as_bytes().as_chunks::<2>().0 {
                    if let Ok(s) = std::str::from_utf8(pair)
                        && let Ok(byte) = u8::from_str_radix(s, 16)
                    {
                        out.push(char::from(byte));
                    }
                }
                rest = &after[end + 1..];
                continue;
            }
        }
        out.push('<');
        rest = after;
    }

    out.push_str(rest);
    out
}

fn parse_constraint(rest: &str) -> Option<UiConstraint> {
    let mut parts = Vec::new();
    let mut tokens = rest.split_whitespace().peekable();
    while let Some(tok) = tokens.next() {
        if let Some(opt) = tok.strip_prefix('*') {
            let choice = match tokens.peek() {
                Some(next) if !next.starts_with('*') => tokens.next().map(str::to_string),
                _ => None,
            };
            parts.push((opt.to_string(), choice));
        }
    }
    if parts.len() >= 2 {
        let (option1, choice1) = parts.remove(0);
        let (option2, choice2) = parts.remove(0);
        Some(UiConstraint {
            option1,
            choice1,
            option2,
            choice2,
        })
    } else {
        None
    }
}
