use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use tokio::sync::{Notify, broadcast};
use tracing::warn;

use crate::model::{SpoolEvent, SpoolHealth, SpoolJob, SpoolJobStatus};

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn sanitize_file_name(raw: &str) -> (String, String) {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("documento.pdf")
        .trim();

    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();

    let final_name = if cleaned.is_empty() {
        "documento.pdf".to_string()
    } else {
        cleaned
    };

    let ext = Path::new(&final_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("bin")
        .to_ascii_lowercase();

    (final_name, ext)
}

#[derive(Clone)]
pub struct SpoolStore {
    data_dir: PathBuf,
    started_at: u64,
    jobs: Arc<RwLock<Vec<SpoolJob>>>,
    notify: Arc<Notify>,
    events_tx: broadcast::Sender<SpoolEvent>,
    webhook_tx: broadcast::Sender<(String, SpoolJob)>,
}

impl SpoolStore {
    pub fn open(data_dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(data_dir.join("sources"))
            .context("impossibile creare cartella sources")?;
        fs::create_dir_all(data_dir.join("payloads"))
            .context("impossibile creare cartella payloads")?;

        let index_path = data_dir.join("index.json");
        let bak_path = data_dir.join("index.json.bak");
        let mut loaded: Vec<SpoolJob> = load_jobs_fail_closed(&index_path, &bak_path)?;

        // Eventuali job interrotti durante un riavvio improvviso vanno segnalati invece di ristampati alla cieca
        let mut dirty = false;
        let now = unix_now();
        for job in &mut loaded {
            if job.status == SpoolJobStatus::Printing {
                job.status = SpoolJobStatus::Error;
                job.last_error = Some(
                    "Spooler riavviato durante il trasferimento: controlla la stampante prima di riprovare."
                        .to_string(),
                );
                job.updated_at = now;
                dirty = true;
            }
        }

        let store = Self {
            data_dir,
            started_at: now,
            jobs: Arc::new(RwLock::new(loaded)),
            notify: Arc::new(Notify::new()),
            events_tx: broadcast::channel(64).0,
            webhook_tx: broadcast::channel(64).0,
        };

        if dirty {
            let guard = store.jobs.read().expect("lock jobs");
            store.persist_locked(&guard)?;
        }

        Ok(store)
    }

    pub fn notify_handle(&self) -> Arc<Notify> {
        Arc::clone(&self.notify)
    }

    pub fn wake_worker(&self) {
        self.notify.notify_one();
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<SpoolEvent> {
        self.events_tx.subscribe()
    }

    pub fn subscribe_webhooks(&self) -> broadcast::Receiver<(String, SpoolJob)> {
        self.webhook_tx.subscribe()
    }

    fn emit_changed(&self) {
        let _ = self.events_tx.send(SpoolEvent::JobsChanged);
    }

    pub fn source_path(&self, id: &str, ext: &str) -> PathBuf {
        let safe_ext = if ext.is_empty() { "bin" } else { ext };
        self.data_dir
            .join("sources")
            .join(format!("{id}.{safe_ext}"))
    }

    pub fn payload_path(&self, id: &str) -> PathBuf {
        self.data_dir.join("payloads").join(format!("{id}.prn"))
    }

    fn persist_locked(&self, jobs: &[SpoolJob]) -> Result<()> {
        use std::io::Write as _;

        let index_path = self.data_dir.join("index.json");
        let tmp_path = self.data_dir.join("index.json.tmp");
        let bak_path = self.data_dir.join("index.json.bak");
        let json = serde_json::to_string_pretty(jobs)?;
        {
            let mut f = fs::File::create(&tmp_path)?;
            f.write_all(json.as_bytes())?;
            f.sync_all()?;
        }
        if index_path.exists() {
            let _ = fs::copy(&index_path, &bak_path);
        }
        if fs::rename(&tmp_path, &index_path).is_err() {
            let _ = fs::remove_file(&index_path);
            fs::rename(&tmp_path, &index_path)?;
        }
        Ok(())
    }

    pub fn health(&self) -> SpoolHealth {
        let jobs = self.jobs.read().expect("lock jobs");
        let mut hold = 0;
        let mut processed = 0;
        let mut queued = 0;
        let mut printing = 0;
        let mut printed = 0;
        let mut error = 0;
        let mut active_job_id = None;

        for j in jobs.iter() {
            match j.status {
                SpoolJobStatus::Hold => hold += 1,
                SpoolJobStatus::Processed => processed += 1,
                SpoolJobStatus::Queued => queued += 1,
                SpoolJobStatus::Printing => {
                    printing += 1;
                    active_job_id = Some(j.id.clone());
                }
                SpoolJobStatus::Printed => printed += 1,
                SpoolJobStatus::Error => error += 1,
            }
        }

        SpoolHealth {
            version: env!("CARGO_PKG_VERSION").to_string(),
            uptime_secs: unix_now().saturating_sub(self.started_at),
            data_dir: self.data_dir.display().to_string(),
            hold_count: hold,
            processed_count: processed,
            queued_count: queued,
            printing_count: printing,
            printed_count: printed,
            error_count: error,
            active_job_id,
            auth_mode: "open".to_string(),
        }
    }

    pub fn list_jobs(&self) -> Vec<SpoolJob> {
        let mut out = self.jobs.read().expect("lock jobs").clone();
        out.sort_by(|a, b| {
            a.status
                .sort_rank()
                .cmp(&b.status.sort_rank())
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });
        out
    }

    pub fn get_job(&self, id: &str) -> Option<SpoolJob> {
        self.jobs
            .read()
            .expect("lock jobs")
            .iter()
            .find(|j| j.id == id)
            .cloned()
    }

    pub fn insert_job(&self, job: SpoolJob) -> Result<SpoolJob> {
        let should_wake = job.status == SpoolJobStatus::Queued;
        let mut jobs = self.jobs.write().expect("lock jobs");
        jobs.push(job.clone());
        self.persist_locked(&jobs)?;
        drop(jobs);
        self.emit_changed();
        let _ = self.webhook_tx.send(("job.created".to_string(), job.clone()));
        if should_wake {
            self.wake_worker();
        }
        Ok(job)
    }

    pub fn update_job<F>(&self, id: &str, f: F) -> Result<Option<SpoolJob>>
    where
        F: FnOnce(&mut SpoolJob),
    {
        let mut jobs = self.jobs.write().expect("lock jobs");
        let Some(job) = jobs.iter_mut().find(|j| j.id == id) else {
            return Ok(None);
        };
        f(job);
        job.updated_at = unix_now();
        let should_wake = job.status == SpoolJobStatus::Queued;
        let updated = job.clone();
        self.persist_locked(&jobs)?;
        drop(jobs);
        self.emit_changed();
        if should_wake {
            self.wake_worker();
        }
        Ok(Some(updated))
    }

    pub fn claim_next_queued(&self) -> Result<Option<SpoolJob>> {
        let mut jobs = self.jobs.write().expect("lock jobs");
        // Seleziona il job in coda più vecchio (FIFO)
        let idx = jobs
            .iter()
            .enumerate()
            .filter(|(_, j)| j.status == SpoolJobStatus::Queued && j.has_payload)
            .min_by_key(|(_, j)| (j.queued_at.unwrap_or(j.created_at), j.created_at))
            .map(|(i, _)| i);

        let Some(i) = idx else {
            return Ok(None);
        };

        jobs[i].status = SpoolJobStatus::Printing;
        jobs[i].bytes_sent = 0;
        jobs[i].last_error = None;
        jobs[i].updated_at = unix_now();
        let claimed = jobs[i].clone();
        self.persist_locked(&jobs)?;
        drop(jobs);
        self.emit_changed();
        Ok(Some(claimed))
    }

    /// Aggiorna solo in RAM i byte inviati durante la stampa (evita scritture continue su disco).
    pub fn set_progress_in_memory(&self, id: &str, bytes_sent: u64) {
        if let Ok(mut jobs) = self.jobs.write()
            && let Some(job) = jobs.iter_mut().find(|j| j.id == id)
        {
            job.bytes_sent = bytes_sent;
        }
        let _ = self.events_tx.send(SpoolEvent::JobProgress {
            id: id.to_string(),
            bytes_sent,
        });
    }

    pub fn mark_printed(&self, id: &str, total_bytes: u64) -> Result<()> {
        let now = unix_now();
        if let Some(updated) = self.update_job(id, |j| {
            j.status = SpoolJobStatus::Printed;
            j.bytes_sent = total_bytes;
            j.printed_at = Some(now);
            j.print_count = j.print_count.saturating_add(1);
            j.last_error = None;
        })? {
            let _ = self.webhook_tx.send(("job.printed".to_string(), updated));
        }
        Ok(())
    }

    pub fn mark_error(&self, id: &str, err: String) -> Result<()> {
        if let Some(updated) = self.update_job(id, |j| {
            j.status = SpoolJobStatus::Error;
            j.last_error = Some(err);
        })? {
            let _ = self.webhook_tx.send(("job.error".to_string(), updated));
        }
        Ok(())
    }

    pub fn delete_job(&self, id: &str) -> Result<bool> {
        let mut jobs = self.jobs.write().expect("lock jobs");
        let Some(pos) = jobs.iter().position(|j| j.id == id) else {
            return Ok(false);
        };
        if jobs[pos].status == SpoolJobStatus::Printing {
            anyhow::bail!("impossibile eliminare un job mentre è in trasferimento");
        }
        let removed = jobs.remove(pos);
        self.persist_locked(&jobs)?;
        drop(jobs);

        let _ = fs::remove_file(self.source_path(&removed.id, &removed.source_ext));
        let _ = fs::remove_file(self.payload_path(&removed.id));
        self.emit_changed();
        Ok(true)
    }

    pub fn clear_printed(&self) -> Result<usize> {
        let mut jobs = self.jobs.write().expect("lock jobs");
        let mut removed = Vec::new();
        jobs.retain(|j| {
            if j.status == SpoolJobStatus::Printed {
                removed.push((j.id.clone(), j.source_ext.clone()));
                false
            } else {
                true
            }
        });
        let count = removed.len();
        if count > 0 {
            self.persist_locked(&jobs)?;
        }
        drop(jobs);

        for (id, ext) in removed {
            let _ = fs::remove_file(self.source_path(&id, &ext));
            let _ = fs::remove_file(self.payload_path(&id));
        }
        if count > 0 {
            self.emit_changed();
        }
        Ok(count)
    }
}

fn load_jobs_fail_closed(index_path: &Path, bak_path: &Path) -> Result<Vec<SpoolJob>> {
    if !index_path.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(index_path).context("lettura index.json fallita")?;
    if raw.trim().is_empty() {
        if bak_path.exists()
            && let Ok(bak_raw) = fs::read_to_string(bak_path)
            && let Ok(recovered) = serde_json::from_str::<Vec<SpoolJob>>(&bak_raw)
        {
            warn!("index.json vuoto: coda ripristinata da index.json.bak");
            return Ok(recovered);
        }
        return Ok(Vec::new());
    }
    match serde_json::from_str::<Vec<SpoolJob>>(&raw) {
        Ok(list) => Ok(list),
        Err(primary_err) => {
            if bak_path.exists()
                && let Ok(bak_raw) = fs::read_to_string(bak_path)
                && let Ok(recovered) = serde_json::from_str::<Vec<SpoolJob>>(&bak_raw)
            {
                warn!(
                    error = %primary_err,
                    "index.json corrotto: coda ripristinata da index.json.bak"
                );
                let _ = fs::copy(bak_path, index_path);
                return Ok(recovered);
            }
            bail!("index.json corrotto ({primary_err}) e nessun backup valido in index.json.bak");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn fifo_queue_claims_oldest_job_first() {
        let dir = std::env::temp_dir().join(format!("kp_spool_test_{}", Uuid::new_v4()));
        let store = SpoolStore::open(dir.clone()).unwrap();

        let mk = |id: &str, q_at: u64| SpoolJob {
            id: id.to_string(),
            file_name: format!("{id}.pdf"),
            source_ext: "pdf".to_string(),
            status: SpoolJobStatus::Queued,
            printer_id: "c224e".to_string(),
            printer_name: "bizhub C224e".to_string(),
            printer_ip: "192.168.1.252".to_string(),
            raw_port: 9100,
            origin: "Test".to_string(),
            owner_user: None,
            project_tag: None,
            paper_label: "A4".to_string(),
            engine_label: "RIP ICC".to_string(),
            summary: "Test".to_string(),
            copies: 1,
            source_bytes: 0,
            payload_bytes: 128,
            payload_ext: Some("ps".to_string()),
            bytes_sent: 0,
            has_source: false,
            has_payload: true,
            settings_json: None,
            created_at: q_at,
            updated_at: q_at,
            queued_at: Some(q_at),
            printed_at: None,
            print_count: 0,
            last_error: None,
        };

        store.insert_job(mk("second", 200)).unwrap();
        store.insert_job(mk("first", 100)).unwrap();

        let claimed = store.claim_next_queued().unwrap().unwrap();
        assert_eq!(claimed.id, "first");
        assert_eq!(claimed.status, SpoolJobStatus::Printing);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn sanitize_strips_path_traversal_and_extracts_ext() {
        let (name, ext) = sanitize_file_name("../../etc/Brochure:2026.PDF");
        assert_eq!(name, "Brochure_2026.PDF");
        assert_eq!(ext, "pdf");
    }

    #[test]
    fn corrupted_index_json_fails_closed_and_update_emits_sse() {
        let dir = std::env::temp_dir().join(format!("kp_spool_fail_{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("index.json"), "{broken_json").unwrap();
        assert!(SpoolStore::open(dir.clone()).is_err());

        fs::remove_file(dir.join("index.json")).unwrap();
        let store = SpoolStore::open(dir.clone()).unwrap();
        let mut rx = store.subscribe_events();
        let job = SpoolJob {
            id: "j1".to_string(),
            file_name: "a.pdf".to_string(),
            source_ext: "pdf".to_string(),
            status: SpoolJobStatus::Hold,
            printer_id: String::new(),
            printer_name: "Test".to_string(),
            printer_ip: String::new(),
            raw_port: 9100,
            origin: "Test".to_string(),
            owner_user: None,
            project_tag: None,
            paper_label: "A4".to_string(),
            engine_label: String::new(),
            summary: String::new(),
            copies: 1,
            source_bytes: 10,
            payload_bytes: 0,
            payload_ext: None,
            bytes_sent: 0,
            has_source: true,
            has_payload: false,
            settings_json: None,
            created_at: 1,
            updated_at: 1,
            queued_at: None,
            printed_at: None,
            print_count: 0,
            last_error: None,
        };
        store.insert_job(job).unwrap();
        let _ = rx.try_recv(); // job.created
        store.update_job("j1", |j| j.status = SpoolJobStatus::Processed).unwrap();
        assert!(matches!(rx.try_recv(), Ok(SpoolEvent::JobsChanged)));

        let _ = fs::remove_dir_all(dir);
    }
}