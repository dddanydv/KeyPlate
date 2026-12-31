use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpoolJobStatus {
    /// File sorgente caricato in attesa di configurazione in Prepress.
    Hold,
    /// Job già elaborato (stream .ps / .pjl su disco), pronto per stampa immediata.
    Processed,
    /// In coda in attesa del worker di invio alla stampante.
    Queued,
    /// Trasferimento TCP 9100 in corso verso la stampante.
    Printing,
    /// Inviato con successo (conservato per ristampa rapida).
    Printed,
    /// Invio fallito (stampante spenta o irraggiungibile).
    Error,
}

impl SpoolJobStatus {
    pub fn sort_rank(self) -> u8 {
        match self {
            Self::Printing => 0,
            Self::Queued => 1,
            Self::Hold => 2,
            Self::Processed => 3,
            Self::Error => 4,
            Self::Printed => 5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpoolJob {
    pub id: String,
    pub file_name: String,
    pub source_ext: String,
    pub status: SpoolJobStatus,
    pub printer_id: String,
    pub printer_name: String,
    pub printer_ip: String,
    pub raw_port: u16,
    /// Dispositivo o utente di origine (es. "Windows · Studio", "Mac mini", "iPad").
    pub origin: String,
    #[serde(default)]
    pub owner_user: Option<String>,
    #[serde(default)]
    pub project_tag: Option<String>,
    pub paper_label: String,
    pub engine_label: String,
    pub summary: String,
    pub copies: u32,
    pub source_bytes: u64,
    pub payload_bytes: u64,
    pub payload_ext: Option<String>,
    pub bytes_sent: u64,
    pub has_source: bool,
    pub has_payload: bool,
    /// Snapshot opzionale delle impostazioni UI (JSON serializzato) per riaprire il job in Prepress.
    pub settings_json: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
    pub queued_at: Option<u64>,
    pub printed_at: Option<u64>,
    pub print_count: u32,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpoolHealth {
    pub version: String,
    pub uptime_secs: u64,
    pub data_dir: String,
    pub hold_count: usize,
    pub processed_count: usize,
    pub queued_count: usize,
    pub printing_count: usize,
    pub printed_count: usize,
    pub error_count: usize,
    pub active_job_id: Option<String>,
    #[serde(default)]
    pub auth_mode: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SpoolEvent {
    JobsChanged,
    JobProgress { id: String, bytes_sent: u64 },
}
