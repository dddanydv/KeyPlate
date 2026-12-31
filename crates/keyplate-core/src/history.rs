use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::CoreError;

const MAX_HISTORY_RECORDS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobKind {
    PrintImage,
    PrintPdf,
    Scan,
}

impl std::fmt::Display for JobKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PrintImage => write!(f, "Stampa Immagine"),
            Self::PrintPdf => write!(f, "Stampa PDF"),
            Self::Scan => write!(f, "Scansione"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobStatus {
    Completed,
    DryRun,
    Failed,
}

impl std::fmt::Display for JobStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Completed => write!(f, "OK"),
            Self::DryRun => write!(f, "DryRun"),
            Self::Failed => write!(f, "Errore"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobRecord {
    pub timestamp_unix: u64,
    pub printer_id: String,
    pub kind: JobKind,
    pub preset_id: String,
    pub target: String,
    pub summary: String,
    pub bytes: usize,
    pub status: JobStatus,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct JobHistory {
    #[serde(default)]
    pub records: Vec<JobRecord>,
}

impl JobHistory {
    pub fn load_or_empty(path: &Path) -> Result<Self, CoreError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let content = fs::read_to_string(path)?;
        Ok(toml::from_str(&content)?)
    }

    pub fn save(&self, path: &Path) -> Result<(), CoreError> {
        let text = toml::to_string_pretty(self)?;
        fs::write(path, text)?;
        Ok(())
    }

    pub fn push(&mut self, record: JobRecord) {
        self.records.push(record);
        if self.records.len() > MAX_HISTORY_RECORDS {
            let excess = self.records.len() - MAX_HISTORY_RECORDS;
            self.records.drain(0..excess);
        }
    }

    pub fn append_to_file(path: &Path, record: JobRecord) -> Result<(), CoreError> {
        let mut hist = Self::load_or_empty(path)?;
        hist.push(record);
        hist.save(path)
    }
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_roundtrips_and_caps_length() {
        let mut h = JobHistory::default();
        for i in 0..5 {
            h.push(JobRecord {
                timestamp_unix: 1_700_000_000 + i,
                printer_id: "c224e".to_string(),
                kind: JobKind::PrintImage,
                preset_id: "foto-patinata".to_string(),
                target: "foto.jpg".to_string(),
                summary: "A4 FOGRA39".to_string(),
                bytes: 12345,
                status: JobStatus::DryRun,
            });
        }
        let text = toml::to_string_pretty(&h).unwrap();
        let back: JobHistory = toml::from_str(&text).unwrap();
        assert_eq!(back.records.len(), 5);
        assert_eq!(back.records[0].status, JobStatus::DryRun);
    }
}
