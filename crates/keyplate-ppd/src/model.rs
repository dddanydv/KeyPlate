use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PpdDocument {
    pub manufacturer: Option<String>,
    pub model_name: Option<String>,
    pub nick_name: Option<String>,
    pub language_level: Option<u8>,
    pub color_device: bool,
    pub default_color_space: Option<String>,
    pub default_resolution: Option<String>,
    pub options: Vec<PpdOption>,
    pub constraints: Vec<UiConstraint>,
}

impl PpdDocument {
    pub fn find_option(&self, keyword: &str) -> Option<&PpdOption> {
        self.options
            .iter()
            .find(|opt| opt.keyword.eq_ignore_ascii_case(keyword))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiType {
    PickOne,
    PickMany,
    Boolean,
    Unknown(String),
}

impl UiType {
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim() {
            "PickOne" => Self::PickOne,
            "PickMany" => Self::PickMany,
            "Boolean" => Self::Boolean,
            other => Self::Unknown(other.to_string()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PpdOption {
    pub keyword: String,
    pub translation: String,
    pub ui_type: UiType,
    pub is_jcl: bool,
    pub group: Option<String>,
    pub order_dependency: f32,
    pub default_choice: Option<String>,
    pub choices: Vec<PpdChoice>,
}

impl PpdOption {
    pub fn find_choice(&self, keyword: &str) -> Option<&PpdChoice> {
        self.choices
            .iter()
            .find(|c| c.keyword.eq_ignore_ascii_case(keyword))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PpdChoice {
    pub keyword: String,
    pub translation: String,
    pub invocation_code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiConstraint {
    pub option1: String,
    pub choice1: Option<String>,
    pub option2: String,
    pub choice2: Option<String>,
}
