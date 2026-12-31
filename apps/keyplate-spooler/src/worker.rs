use std::time::Duration;

use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tracing::{error, info};

use crate::accounting::AccountingStore;
use crate::model::SpoolJob;
use crate::store::SpoolStore;

const CHUNK_SIZE: usize = 64 * 1024;
const PROGRESS_STEP_BYTES: u64 = 512 * 1024;

/// Loop in background che svuota la coda `Queued` inviando un job alla volta via TCP Raw 9100.
pub async fn run_print_worker(store: SpoolStore, accounting: AccountingStore) {
    let notify = store.notify_handle();
    info!("Worker di stampa serializzato avviato.");

    loop {
        match store.claim_next_queued() {
            Ok(Some(job)) => {
                info!(
                    job_id = %job.id,
                    file = %job.file_name,
                    dest = %format!("{}:{}", job.printer_ip, job.raw_port),
                    bytes = job.payload_bytes,
                    "Avvio invio job alla stampante"
                );
                match stream_job_to_printer(&store, &job).await {
                    Ok(sent) => {
                        info!(job_id = %job.id, bytes = sent, "Invio completato");
                        if let Err(e) = store.mark_printed(&job.id, sent) {
                            error!(job_id = %job.id, error = %e, "Errore salvataggio stato Printed");
                        }
                        if let Err(e) = accounting.record_printed_job(&job, sent) {
                            error!(job_id = %job.id, error = %e, "Errore scrittura accounting");
                        }
                    }
                    Err(e) => {
                        error!(job_id = %job.id, error = %e, "Invio fallito");
                        let _ = store.mark_error(&job.id, e);
                    }
                }
            }
            Ok(None) => {
                // Resta fermo a 0% CPU finché non arriva un nuovo job (o controllo periodico ogni 30s)
                let _ = tokio::time::timeout(Duration::from_secs(30), notify.notified()).await;
            }
            Err(e) => {
                error!(error = %e, "Errore lettura coda spooler");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
}

async fn stream_job_to_printer(store: &SpoolStore, job: &SpoolJob) -> Result<u64, String> {
    let payload_path = store.payload_path(&job.id);
    let mut file = File::open(&payload_path)
        .await
        .map_err(|e| format!("stream elaborato non trovato su disco: {e}"))?;

    let addr = format!("{}:{}", job.printer_ip, job.raw_port);
    let mut stream = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(&addr))
        .await
        .map_err(|_| format!("timeout connessione TCP a {addr} (10 s)"))?
        .map_err(|e| format!("impossibile connettersi a {addr}: {e}"))?;

    let _ = stream.set_nodelay(true);

    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut sent_total: u64 = 0;
    let mut next_report: u64 = PROGRESS_STEP_BYTES;

    loop {
        let n = file
            .read(&mut buf)
            .await
            .map_err(|e| format!("errore lettura payload: {e}"))?;
        if n == 0 {
            break;
        }
        tokio::time::timeout(Duration::from_secs(30), stream.write_all(&buf[..n]))
            .await
            .map_err(|_| format!("timeout invio dati verso {addr}"))?
            .map_err(|e| format!("errore invio TCP a {addr}: {e}"))?;

        sent_total += n as u64;
        if sent_total >= next_report {
            store.set_progress_in_memory(&job.id, sent_total);
            next_report = sent_total + PROGRESS_STEP_BYTES;
        }
    }

    tokio::time::timeout(Duration::from_secs(15), stream.shutdown())
        .await
        .map_err(|_| format!("timeout chiusura connessione TCP verso {addr}"))?
        .map_err(|e| format!("errore chiusura stream TCP: {e}"))?;

    store.set_progress_in_memory(&job.id, sent_total);
    Ok(sent_total)
}