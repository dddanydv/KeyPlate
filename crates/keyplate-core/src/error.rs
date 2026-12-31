use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("errore I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("errore lettura configurazione TOML: {0}")]
    TomlRead(#[from] toml::de::Error),
    #[error("errore scrittura configurazione TOML: {0}")]
    TomlWrite(#[from] toml::ser::Error),
    #[error("configurazione non valida: {0}")]
    Config(String),
    #[error("errore PPD: {0}")]
    Ppd(String),
    #[error("errore preparazione job PostScript: {0}")]
    Job(String),
    #[error("errore rete/SNMP: {0}")]
    Network(String),
    #[error("errore motore colore: {0}")]
    Color(#[from] keyplate_color::ColorError),
    #[error("errore elaborazione documento: {0}")]
    Doc(#[from] keyplate_doc::DocError),
    #[error("errore scanner: {0}")]
    Scan(#[from] keyplate_scan::ScanError),
}
