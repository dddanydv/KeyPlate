use std::time::Duration;

use thiserror::Error;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

#[derive(Debug, Error)]
pub enum NetError {
    #[error("timeout di connessione verso {0}")]
    ConnectTimeout(String),
    #[error("errore di rete verso {target}: {source}")]
    Io {
        target: String,
        #[source]
        source: std::io::Error,
    },
}

/// Invia un job grezzo (PJL + PostScript/PDF) sulla porta TCP 9100 (AppSocket).
pub async fn send_raw_job(host: &str, port: u16, payload: &[u8]) -> Result<usize, NetError> {
    let target = format!("{host}:{port}");
    let mut stream = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(&target))
        .await
        .map_err(|_| NetError::ConnectTimeout(target.clone()))?
        .map_err(|source| NetError::Io {
            target: target.clone(),
            source,
        })?;

    stream
        .write_all(payload)
        .await
        .map_err(|source| NetError::Io {
            target: target.clone(),
            source,
        })?;

    stream
        .shutdown()
        .await
        .map_err(|source| NetError::Io { target, source })?;

    Ok(payload.len())
}
