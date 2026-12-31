use std::collections::HashMap;

use crate::model::{PpdDocument, UiConstraint};

#[derive(Debug, Clone)]
pub struct Conflict {
    pub constraint: UiConstraint,
    pub selected1: String,
    pub selected2: String,
}

/// Verifica se una selezione di opzioni viola le regole `*UIConstraints` del PPD.
pub fn validate_selection(doc: &PpdDocument, selection: &HashMap<String, String>) -> Vec<Conflict> {
    let mut effective: HashMap<&str, &str> = HashMap::new();

    for opt in &doc.options {
        if let Some(def) = opt.default_choice.as_deref() {
            effective.insert(opt.keyword.as_str(), def);
        }
    }
    for (k, v) in selection {
        effective.insert(k.as_str(), v.as_str());
    }

    let mut conflicts = Vec::new();
    for c in &doc.constraints {
        let Some(&val1) = effective.get(c.option1.as_str()) else {
            continue;
        };
        let Some(&val2) = effective.get(c.option2.as_str()) else {
            continue;
        };

        if matches_constraint(val1, c.choice1.as_deref())
            && matches_constraint(val2, c.choice2.as_deref())
        {
            conflicts.push(Conflict {
                constraint: c.clone(),
                selected1: val1.to_string(),
                selected2: val2.to_string(),
            });
        }
    }

    conflicts
}

fn matches_constraint(selected: &str, rule_choice: Option<&str>) -> bool {
    match rule_choice {
        Some(expected) => selected.eq_ignore_ascii_case(expected),
        None => !matches!(selected, "None" | "False" | "Off"),
    }
}
